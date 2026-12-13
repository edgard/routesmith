"""Contract tests against the installed kompy, with no network or keychain access."""

import hashlib
import json
from collections.abc import Iterator
from contextlib import closing
from pathlib import Path
from typing import Any
from unittest.mock import Mock
from urllib.parse import parse_qs, urlsplit

import pytest
import requests
import responses

from routesmith import komoot
from routesmith.cache import Cache
from routesmith.komoot import Komoot, KomootError, login
from routesmith.models import Highlight, Stop

FIXTURES = Path(__file__).parent / "fixtures" / "komoot"
LOGIN = "https://api.komoot.de/v006/account/email/example@example.org/"
API = "https://api.komoot.de/v007"
LIST = f"{API}/users/42/tours/"
TOUR = f"{API}/tours/101"
GPX = (FIXTURES / "tour.gpx").read_bytes()


def fixture(name: str) -> dict[str, Any]:
    return json.loads((FIXTURES / f"{name}.json").read_bytes())


def request_json(request: requests.PreparedRequest) -> dict:
    assert isinstance(request.body, (bytes, str))
    return json.loads(request.body)


@pytest.fixture(autouse=True)
def isolated(monkeypatch: pytest.MonkeyPatch) -> Iterator[Mock]:
    for name in ("USERNAME", "TOKEN", "EMAIL", "PASSWORD"):
        monkeypatch.delenv(f"KOMOOT_{name}", raising=False)
    store = Mock()
    store.get_password.return_value = None
    monkeypatch.setattr(komoot, "keyring", store)
    with responses.mock:
        yield store


@pytest.fixture
def client(monkeypatch: pytest.MonkeyPatch) -> Iterator[Komoot]:
    monkeypatch.setenv("KOMOOT_USERNAME", "42")
    monkeypatch.setenv("KOMOOT_TOKEN", "test-token")
    with closing(Komoot.connect()) as api:
        yield api


def test_login_saves_only_token_and_username(isolated: Mock):
    responses.get(LOGIN, json={"username": 42, "password": "session-token"})
    isolated.get_password.side_effect = lambda *_: isolated.set_password.call_args.args[2]
    assert login("example@example.org", "example-password") == "42"
    service, label, value = isolated.set_password.call_args.args
    assert json.loads(value) == {"username": "42", "token": "session-token"}
    isolated.get_password.reset_mock()
    with closing(Komoot.connect()) as api:
        assert api.account == "42"
    isolated.get_password.assert_called_once_with(service, label)
    isolated.set_password.assert_called_once()


def test_disabled_keyring_fails_login():
    responses.get(LOGIN, json={"username": 42, "password": "session-token"})
    with pytest.raises(KomootError, match="Keyring"):
        login("example@example.org", "example-password")


def test_environment_login_does_not_persist(isolated: Mock, monkeypatch: pytest.MonkeyPatch):
    monkeypatch.setenv("KOMOOT_EMAIL", "example@example.org")
    monkeypatch.setenv("KOMOOT_PASSWORD", "test-password")
    responses.get(LOGIN, json={"username": "42", "password": "temporary"})
    with closing(Komoot.connect()) as api:
        assert api.account == "42"
    assert not isolated.mock_calls


def test_missing_or_incomplete_credentials(monkeypatch: pytest.MonkeyPatch, isolated: Mock):
    with pytest.raises(KomootError, match="login"):
        Komoot.connect()
    monkeypatch.setenv("KOMOOT_TOKEN", "partial")
    with pytest.raises(KomootError):
        Komoot.connect()
    assert isolated.get_password.call_count == 1
    assert not responses.calls


def test_login_errors_are_redacted(isolated: Mock):
    responses.get(LOGIN, status=401, json={"message": "example@example.org example-password"})
    with pytest.raises(KomootError, match="401") as exc:
        login("example@example.org", "example-password")
    assert "example" not in str(exc.value)
    assert not isolated.mock_calls


def test_full_catalogue_and_detail(client: Komoot, isolated: Mock):
    responses.get(LIST, json=fixture("page0"))
    responses.get(LIST, json=fixture("page1"))
    tours = client.discover()
    assert [t.id for t in tours] == [101, 102, 104]
    assert [t.visibility for t in tours] == ["private", "friends", "public"]
    assert tours[0].revision == "2026-03-01T09:00:00+00:00"
    assert tours[1].revision == ""
    for page, call in enumerate(responses.calls):
        params = parse_qs(urlsplit(str(call.request.url)).query)
        assert params["type"] == ["tour_planned"]
        assert params["page"] == [str(page)]
        assert "status" not in params
    responses.get(TOUR, json=fixture("detail"))
    detail = client.detail(101)
    assert detail.tour == tours[0]
    assert detail.track == (((0.0, 0.0), (0.01000000012, 0.0), (0.02, 0.0)),)
    assert detail.elevations == (1, None, 15.1)
    assert (detail.ascent_m, detail.descent_m) == (18.1, 4)
    assert detail.surfaces == ("asphalt 90.0%", "gravel 10.0%")
    assert detail.way_types == ("cycleway",)
    assert detail.waypoints == ("Bridge",)
    assert detail.highlights == ("hl:34",)
    assert detail.waypoint_indices == (1,)
    assert detail.highlight_indices == (("hl:34", 1),)
    assert detail.surface_shares == (("asphalt", 0.9), ("gravel", 0.1))
    assert detail.way_type_shares == (("cycleway", 1.0),)
    assert detail.difficulty == "easy"
    assert not isolated.mock_calls


def test_missing_summary_uses_lengths_and_rejects_misplaced_waypoint(client: Komoot):
    data = fixture("detail")
    data.pop("summary")
    data["_embedded"]["coordinates"]["items"][1]["lat"] = 0.005
    data["_embedded"]["surfaces"] = {
        "items": [
            {"from": 0, "to": 1, "element": "sb#gravel"},
            {"from": 1, "to": 2, "element": "sb#asphalt"},
        ]
    }
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.waypoints == () and detail.highlight_indices == ()
    assert dict(detail.surface_shares) == pytest.approx({"gravel": 0.25, "asphalt": 0.75})


def test_empty_listing_requires_valid_pagination(client: Komoot):
    responses.get(LIST, json={"page": {"number": 0, "totalPages": 0, "totalElements": 0}})
    assert client.discover() == []
    responses.get(LIST, json={})
    with pytest.raises(KomootError):
        client.discover()


@pytest.mark.parametrize(
    "defect", ["skipped", "duplicate", "missing", "changed", "repeated", "empty"]
)
def test_reject_partial_listings(client: Komoot, defect: str):
    page = fixture("page1")
    rows = page["_embedded"]["tours"]
    if defect == "skipped":
        rows[0].pop("id")  # kompy silently skips this row
    if defect == "duplicate":
        rows[0]["id"] = 101
    if defect == "missing":
        rows.pop()
    if defect == "changed":
        page["page"]["totalElements"] += 1
    if defect == "repeated":
        page = fixture("page0")
    if defect == "empty":
        rows.clear()
    responses.get(LIST, json=fixture("page0"))
    responses.get(LIST, json=page)
    with pytest.raises(KomootError):
        client.discover()
    assert len(responses.calls) == 2


@pytest.mark.parametrize(
    "defect", ["owner", "recorded", "wrong_id", "index", "length", "gap", "page"]
)
def test_reject_invalid_details(client: Komoot, defect: str):
    data = fixture("detail")
    if defect == "owner":
        data["_embedded"]["creator"]["username"] = "43"
    if defect == "recorded":
        data["type"] = "tour_recorded"
    if defect == "wrong_id":
        data["id"] = 102
    if defect == "index":
        data["path"][2]["index"] = 3
    if defect == "length":
        data["distance"] *= 2
    if defect == "gap":
        data["_embedded"]["coordinates"]["items"].insert(1, {"lat": 99, "lng": 0})
    if defect == "page":
        data["_embedded"]["coordinates"]["page"] = {"totalElements": 40}
    responses.get(TOUR, json=data)
    with pytest.raises(KomootError):
        client.detail(101)


def test_coordinate_endpoint_checks_raw_entries_too(client: Komoot):
    data = fixture("detail")
    coords = data["_embedded"].pop("coordinates")
    responses.get(TOUR, json=data)
    responses.get(f"{TOUR}/coordinates", json=coords)
    assert len(client.detail(101).track[0]) == 3
    coords["items"].insert(1, None)
    responses.get(f"{TOUR}/coordinates", json=coords)
    with pytest.raises(KomootError):
        client.detail(101)


def test_highlight(client: Komoot):
    responses.get(
        f"{API}/highlights/34",
        json={
            "id": 34,
            "type": "highlight_point",
            "name": "Bridge",
            "mid_point": {"lat": 0.01, "lng": 0},
        },
    )
    assert client.highlight("hl:34") == Highlight("Bridge", (0.01, 0), "highlight_point")
    with pytest.raises(KomootError):
        client.highlight("osm:34")
    assert len(responses.calls) == 1


def linked_tour(kind: str, ref: str, **fields: Any) -> dict[str, Any]:
    """Synthetic v007 payload. Only the middle stop carries a reference."""
    data = fixture("detail")
    data["segments"][0].pop("reference")
    path = data["path"]
    path[2].pop("reference")
    path[1].pop("name")
    path[1].update(reference=ref, referenceKey=ref.split(":")[0])
    events = [
        {"index": i, "type": "point", "_embedded": {"reference": {"location": row["location"]}}}
        for i, row in enumerate(path)
    ]
    events[1].update(type=kind, _embedded={"reference": fields})
    data["_embedded"]["timeline"] = {
        "_embedded": {"items": events},
        "page": {"number": 0, "totalPages": 1, "totalElements": len(events)},
    }
    return data


def test_timeline_preserves_custom_fields_and_path_guard(client: Komoot):
    metadata = {"name": "Łąki", "description": "  A private note.\n", "category": 32}
    data = linked_tour("point", "cnw:1", location={"lat": 0.01, "lng": 0}, **metadata)
    data["path"][1].update(metadata)
    data["description"] = "  Notes about the route.\n"
    data["potential_route_update"] = False
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert "timeline" in str(responses.calls[0].request.url)
    assert detail.timeline_complete and len(detail.stops) == 3
    assert detail.stops[1] == Stop(
        1, (0.01, 0), "Łąki", "  A private note.\n", 32, "cnw:1", protected=True
    )
    assert detail.waypoints == ("Łąki",) and detail.waypoint_indices == (1,)
    assert detail.description == data["description"] and detail.potential_route_update is False
    assert (
        detail.path_digest
        == hashlib.sha256(
            json.dumps([data["path"], data["segments"]], sort_keys=True).encode()
        ).hexdigest()
    )


def test_timeline_protects_custom_fields_only_present_on_event(client: Komoot):
    data = linked_tour(
        "point", "cnw:1", location={"lat": 0.01, "lng": 0}, description="My private note"
    )
    data["path"][1].pop("reference")
    data["path"][1].pop("referenceKey")
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.timeline_complete and not detail.waypoints
    assert detail.stops[1] == Stop(1, (0.01, 0), description="My private note", protected=True)
    data["_embedded"]["timeline"]["_embedded"]["items"].pop(1)
    data["_embedded"]["timeline"]["page"]["totalElements"] -= 1
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.timeline_complete and detail.stops[1] == Stop(1, (0.01, 0))


def test_timeline_names_poi_without_other_embedded_fields(client: Komoot):
    data = linked_tour(
        "poi",
        "poi:w123ca",
        id="w123ca",
        name="Museum",
        location={"lat": 0.01, "lng": 0},
        category=7,
        images=[{"user": "private-user"}],
    )
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.timeline_complete and detail.waypoints == ("Museum",)
    assert detail.stops[1].protected and detail.stops[1].category == 7
    assert "private-user" not in repr(detail)


@pytest.mark.parametrize("defect", ["omitted", "missing_name", "changed", "next", "page", "count"])
def test_incomplete_custom_timeline_cannot_authorize_edits(client: Komoot, defect: str):
    fields = {"category": 32, "name": "Mill", "description": "Notes"}
    data = linked_tour("point", "cnw:1", location={"lat": 0.01, "lng": 0}, **fields)
    data["path"][1].update(fields)
    timeline = data["_embedded"]["timeline"]
    events = timeline["_embedded"]["items"]
    if defect == "omitted":
        events.pop(1)
        timeline["page"]["totalElements"] -= 1
    if defect == "missing_name":
        events[1]["_embedded"]["reference"].pop("name")
    if defect == "changed":
        events[1]["_embedded"]["reference"]["description"] = "Changed"
    if defect == "next":
        timeline["_links"] = {"next": {"href": "https://example.test/next"}}
    if defect == "page":
        timeline["page"]["number"] += 1
    if defect == "count":
        timeline["page"]["totalElements"] += 1
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert not detail.timeline_complete
    assert detail.stops[1].protected and detail.stops[1].description == "Notes"


def test_repeated_path_index_blocks_edits_and_preserves_unambiguous_evidence(client: Komoot):
    data = linked_tour(
        "highlight",
        "hlp:34",
        id=34,
        type="highlight_point",
        name="Church",
        mid_point={"lat": 0.01, "lng": 0},
    )
    data["path"].append(data["path"][-1])
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert not detail.timeline_complete
    assert [stop.index for stop in detail.stops] == [0, 1, 2, 2]
    assert detail.stops[1].highlight == Highlight("Church", (0.01, 0), "highlight_point")


def paired_poi() -> dict[str, Any]:
    data = linked_tour(
        "poi",
        "poi:w123ca",
        id="w123ca",
        name="Museum",
        category=7,
        description="Original note",
        location={"lat": 0.01005, "lng": 0},
    )
    data["_embedded"]["coordinates"]["items"][1]["lat"] = 0.01
    data["path"].insert(2, {"index": 1, "location": {"lat": 0.01, "lng": 0}})
    data["segments"] = [{"type": "Routed", "from": a, "to": b} for a, b in ((0, 1), (1, 1), (1, 2))]
    data["_embedded"].update(surfaces={"items": []}, directions={"items": []})
    return data


def test_single_poi_event_protects_both_coincident_planner_rows(client: Komoot):
    data = paired_poi()
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.timeline_complete
    assert detail.stops[1:3] == (
        Stop(
            1,
            (0.01, 0),
            "Museum",
            "Original note",
            7,
            "poi:w123ca",
            protected=True,
            poi_location=(0.01005, 0.0),
        ),
        Stop(1, (0.01, 0), protected=True),
    )
    assert detail.waypoints == ("Museum",) and detail.waypoint_indices == (1,)
    fresh, body = client.metadata(101)
    assert fresh == detail
    assert body["path"] == data["path"] and body["segments"] == data["segments"]
    with Cache("test", isolated=True) as db:
        db.put_detail(detail)
        assert db.get_detail(detail.tour) == detail


@pytest.mark.parametrize(
    "defect",
    [
        "reversed",
        "location",
        "off_sample",
        "reference",
        "named",
        "custom",
        "blank_key",
        "segment",
        "extra_segment_field",
        "unrouted",
        "triple",
        "another_pair",
        "missing",
        "extra",
        "wrong_id",
        "wrong_type",
        "wrong_location",
    ],
)
def test_other_repeated_poi_indices_remain_incomplete(client: Komoot, defect: str):
    data = paired_poi()
    path = data["path"]
    legs = data["segments"]
    timeline = data["_embedded"]["timeline"]
    events = timeline["_embedded"]["items"]
    event = events[1]
    if defect == "reversed":
        path[1], path[2] = path[2], path[1]
    elif defect == "location":
        path[2]["location"]["lat"] += 0.00001
    elif defect == "off_sample":
        data["_embedded"]["coordinates"]["items"][1]["lat"] += 0.00001
    elif defect == "reference":
        path[2].update(reference="poi:w123ca", referenceKey="poi")
    elif defect == "named":
        path[1]["name"] = "Museum"
    elif defect == "custom":
        path[2]["description"] = "A private note"
    elif defect == "blank_key":
        path[1].pop("referenceKey")
    elif defect == "segment":
        legs.pop(1)
    elif defect == "extra_segment_field":
        legs[1]["reference"] = "hl:34"
    elif defect == "unrouted":
        legs[1]["type"] = "OffGrid"
    elif defect == "triple":
        path.insert(3, path[2])
        legs.insert(2, legs[1])
    elif defect == "another_pair":
        path.append(path[-1])
        legs.append({"type": "Routed", "from": 2, "to": 2})
    elif defect == "missing":
        events.pop(1)
    elif defect == "extra":
        events.append(event)
    elif defect == "wrong_id":
        event["_embedded"]["reference"]["id"] = "w123cb"
    elif defect == "wrong_type":
        event["type"] = "point"
    elif defect == "wrong_location":
        event["_embedded"]["reference"]["location"]["lat"] += 0.01
    timeline["page"]["totalElements"] = len(events)
    responses.get(TOUR, json=data)
    assert not client.detail(101).timeline_complete
    with pytest.raises(KomootError):
        client.metadata(101)


@pytest.mark.parametrize("prefix", ["hl", "hlp", "hls"])
def test_timeline_highlights_and_cache_roundtrip(client: Komoot, prefix: str):
    ref = f"{prefix}:34"
    kind = "highlight_segment" if prefix == "hls" else "highlight_point"
    data = linked_tour(
        "highlight",
        ref,
        id=34,
        type=kind,
        name="Meadows",
        base_name="Łąki",
        mid_point={"lat": 0.01, "lng": 0},
        poor_quality=True,
        flagged=True,
        _embedded={"creator": {"username": "private-user"}, "tips": ["private-tip"]},
    )
    if prefix == "hls":
        data["path"][1].update(end_index=3, segment_type="Routed")
    data["path"][1]["name"] = "Unmoderated label"
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert detail.timeline_complete and detail.highlights == (ref,)
    assert not detail.waypoints
    assert detail.highlight_indices == (() if prefix == "hls" else ((ref, 1),))
    assert detail.stops[1].highlight == Highlight("Łąki", (0.01, 0), kind, True, True)
    assert detail.stops[1].protected and "private-" not in repr(detail)
    with Cache("test", isolated=True) as cache:
        cache.put_detail(detail)
        assert cache.get_detail(detail.tour) == detail
        assert cache.get_detail(detail.tour, previous=True) == detail
        for field in ("_version", "timeline_complete", "routed_legs"):
            cache.put_detail(detail)
            row = json.loads(cache.db.execute("SELECT data FROM detail").fetchone()[0])
            del row[field]
            cache.db.execute("UPDATE detail SET data=?", (json.dumps(row),))
            assert cache.get_detail(detail.tour) is None
            assert cache.get_detail(detail.tour, previous=True) is None


@pytest.mark.parametrize("defect", ["page", "duplicate", "index", "id", "kind", "location", "poi"])
def test_inconsistent_timeline_never_authorizes_edits(client: Komoot, defect: str):
    data = linked_tour(
        "highlight",
        "hlp:34",
        id=34,
        type="highlight_point",
        name="Wrong",
        mid_point={"lat": 0.01, "lng": 0},
    )
    timeline = data["_embedded"]["timeline"]
    entry = timeline["_embedded"]["items"][1]
    reference = entry["_embedded"]["reference"]
    if defect == "page":
        timeline["page"]["totalPages"] = 2
    if defect == "duplicate":
        entry["index"] = 0
    if defect == "index":
        entry["index"] = 8
    if defect == "id":
        reference["id"] = 38
    if defect == "kind":
        reference["type"] = "highlight_segment"
    if defect == "location":
        reference["mid_point"]["lat"] = 500
    if defect == "poi":
        data = linked_tour("poi", "poi:w123ca", id="w124ca", location={"lat": 0.01, "lng": 0})
    responses.get(TOUR, json=data)
    detail = client.detail(101)
    assert not detail.timeline_complete
    assert detail.stops[1].protected and detail.stops[1].highlight is None
    assert len(detail.track[0]) == 3 and not detail.waypoints
    with Cache("test", isolated=True) as cache:
        cache.put_detail(detail)
        assert cache.get_detail(detail.tour) is None
        assert cache.get_detail(detail.tour, previous=True) == detail


def test_highlight_fallback_checks_explicit_type_and_id(client: Komoot):
    url = f"{API}/highlights/34"
    data = {"id": 34, "type": "highlight_point", "name": "Bridge", "poor_quality": True}
    responses.get(url, json=data)
    assert client.highlight("hlp:34") == Highlight("Bridge", None, "highlight_point", True)
    with pytest.raises(KomootError):
        client.highlight("hls:34")
    responses.get(url, json={**data, "id": 32})
    with pytest.raises(KomootError):
        client.highlight("hlp:34")


def test_remote_writes_have_minimal_payload_and_no_retry(client: Komoot):
    responses.patch(TOUR, status=200)
    assert client.rename(101, "River Road")
    assert request_json(responses.calls[0].request) == {"name": "River Road"}
    responses.delete(TOUR, status=503, json={"message": "test-token"})
    with pytest.raises(KomootError, match="503") as exc:
        client.delete(101)
    assert "test-token" not in str(exc.value)
    assert len(responses.calls) == 2
    responses.delete(TOUR, status=204)
    assert client.delete(101)


def editable_tour() -> dict[str, Any]:
    data = linked_tour("point", "cnw:1", location={"lat": 0.01, "lng": 0}, name="Mill")
    data["path"][1]["name"] = "Mill"
    data.update(
        description="Original description",
        potential_route_update=False,
        map_image={"src": "private-image"},
        _links={"self": {"href": "private-tour"}},
    )
    data["_embedded"].update(
        surfaces={"items": [{"from": 0, "to": 2, "element": "sb#asphalt"}]},
        directions={"items": [{"index": 1, "type": "straight"}], "_links": {}},
    )
    return data


@pytest.mark.parametrize("visibility", ["private", "friends", "public"])
def test_metadata_roundtrip_preserves_body_and_omits_read_only_fields(
    client: Komoot, visibility: str
):
    data = editable_tour()
    data["status"] = visibility
    if visibility == "public":
        data.update(routing_version="v2", query="route", tour_information=[])
    responses.get(TOUR, json=data)
    detail, body = client.metadata(101)
    query = parse_qs(urlsplit(str(responses.calls[0].request.url)).query)
    assert query["_embedded"] == ["coordinates,way_types,surfaces,directions,timeline"]
    assert query["directions"] == ["v2"]
    assert detail.timeline_complete and detail.tour.visibility == visibility
    assert detail.description == "Original description"
    assert detail.stops[1].name == "Mill"
    for field in ("changed_at", "map_image", "_links", "potential_route_update"):
        data.pop(field)
    data["_embedded"].pop("timeline")
    data["_embedded"].pop("creator")
    assert body == data
    body["description"] = "Łąki"
    responses.put(TOUR, status=200)
    client.save_metadata(101, body)
    request = responses.calls[1].request
    assert request.method == "PUT"
    assert request.headers["Accept"] == "application/hal+json"
    assert "If-Match" not in request.headers
    assert request_json(request) == body


def test_metadata_document_cannot_change_original_read(client: Komoot, monkeypatch):
    item = komoot.kompy.Tour(editable_tour())
    monkeypatch.setattr(client._client, "get_tour_by_id", Mock(return_value=item))
    _, body = client.metadata(101)
    body["path"][1].clear()
    body["_embedded"]["coordinates"]["items"].clear()
    assert item.raw == editable_tour()


@pytest.mark.parametrize(
    "defect",
    [
        "creator",
        "other_owner",
        "revision",
        "unknown_visibility",
        "sport",
        "wrong_id",
        "recorded",
        "unknown",
        "unknown_embedded",
        "missing_path",
        "missing_segments",
        "timeline",
        "partial_timeline",
        "coordinates",
        "surfaces",
        "way_types",
        "directions",
        "missing_items",
        "malformed_items",
        "malformed_surface",
        "next",
        "page",
        "count",
    ],
)
def test_metadata_never_falls_back_to_partial_tour(client: Komoot, defect: str):
    data = editable_tour()
    embedded = data["_embedded"]
    if defect in embedded:
        embedded.pop(defect)
    elif defect == "other_owner":
        embedded["creator"]["username"] = 10
    elif defect == "revision":
        data.pop("changed_at")
    elif defect == "unknown_visibility":
        data["status"] = "not-a-status"
    elif defect == "sport":
        data["sport"] = "unknown"
    elif defect == "wrong_id":
        data["id"] = 102
    elif defect == "recorded":
        data["type"] = "tour_recorded"
    elif defect == "unknown":
        data["other_planner_data"] = {"private": "do not upload"}
    elif defect == "unknown_embedded":
        embedded["participants"] = {"items": []}
    elif defect in ("missing_path", "missing_segments"):
        data.pop(defect.removeprefix("missing_"))
    elif defect == "partial_timeline":
        embedded["timeline"]["page"]["totalPages"] = 2
    elif defect == "missing_items":
        embedded["directions"].pop("items")
    elif defect == "malformed_items":
        embedded["directions"]["items"].append(None)
    elif defect == "malformed_surface":
        embedded["surfaces"]["items"].append({"element": "sb#gravel"})
    elif defect == "next":
        embedded["way_types"]["_links"] = {"next": {"href": "private-page"}}
    elif defect in ("page", "count"):
        embedded["directions"]["page"] = {
            "number": 0,
            "totalPages": 2 if defect == "page" else 1,
            "totalElements": 2 if defect == "count" else 1,
        }
    else:
        pytest.fail("Unknown defect")
    responses.get(TOUR, json=data)
    with pytest.raises(KomootError):
        client.metadata(101)
    assert len(responses.calls) == 1


def test_description_only_patch_can_also_clear_an_existing_annotation(client: Komoot):
    for value in ("A wooded loop.", ""):
        responses.patch(TOUR, status=200)
        client.save_metadata(101, {"description": value})
        request = responses.calls[-1].request
        assert request.method == "PATCH"
        assert request.headers["Accept"] == "application/hal+json"
        assert request_json(request) == {"description": value}


def test_invalid_metadata_payloads_never_reach_komoot(client: Komoot):
    responses.get(TOUR, json=editable_tour())
    _, body = client.metadata(101)
    for payload in (
        {"description": None},
        {"description": "Notes", "name": "New title"},
        {"id": 101, "type": "tour_planned", "status": "private"},
        {**body, "id": 102},
        {**body, "type": "tour_recorded"},
        {**body, "status": "unknown"},
        {**body, "path": [{}]},
        {**body, "segments": [{}]},
        {**body, "_embedded": {}},
        {**body, "other_field": "private"},
    ):
        with pytest.raises(KomootError):
            client.save_metadata(101, payload)
    assert len(responses.calls) == 1


@pytest.mark.parametrize("applied", [True, False])
def test_missing_save_response_is_verified_immediately_without_a_second_send(
    client, monkeypatch, applied
):
    from routesmith.edits import Proposal, apply_edit

    before = {**editable_tour(), "description": ""}
    note = "Gravel in the middle section."
    for _ in range(3):
        responses.get(TOUR, json=before)
    responses.patch(TOUR, body=requests.Timeout())
    responses.get(TOUR, json={**before, "description": note if applied else ""})
    detail, _ = client.metadata(101)
    export = Mock(return_value=detail.track)
    monkeypatch.setattr(client, "exact_track", export)
    with Cache("test") as db:
        edit = Proposal(note, ())
        if applied:
            assert apply_edit(client, db, detail, edit).description == note
            assert not db.state.pending() and len(db.state.reversible("last")) == 1
        else:
            with pytest.raises(KomootError):
                apply_edit(client, db, detail, edit)
            assert len(db.state.pending()) == 1
    assert export.call_count == 2
    assert [r.request.method for r in responses.calls] == ["GET", "GET", "GET", "PATCH", "GET"]


@pytest.mark.parametrize("method", ["PATCH", "PUT"])
@pytest.mark.parametrize(
    "body,limit",
    [
        (
            {
                "status": 400,
                "error": "validation",
                "message": "cnw:1 name must be at most 30 characters. test-token",
            },
            True,
        ),
        (
            {
                "status": 400,
                "error": "validation",
                "message": "cnw:1 description is limited to 30 characters. test-token",
            },
            False,
        ),
        ({"message": "test-token"}, False),
        ({"message": ["test-token"]}, False),
        ("test-token", False),
    ],
)
def test_metadata_rejection_has_only_safe_guidance_and_no_replay(client, method, body, limit):
    responses.get(TOUR, json=editable_tour())
    _, document = client.metadata(101)
    if isinstance(body, str):
        responses.add(method, TOUR, status=400, body=body)
    else:
        responses.add(method, TOUR, status=400, json=body)
    with pytest.raises(KomootError) as error:
        client.save_metadata(101, document if method == "PUT" else {"description": "Test"})
    assert isinstance(error.value, komoot.KomootRejectedEdit)
    message = str(error.value)
    assert "HTTP 400" in message and "test-token" not in message and "cnw:" not in message
    assert ("30 characters" in message) == (limit and method == "PUT")
    assert [call.request.method for call in responses.calls] == ["GET", method]


def test_bad_request_during_metadata_read_is_not_a_rejected_save(client):
    responses.get(TOUR, status=400, json={"message": "test-token"})
    with pytest.raises(KomootError) as error:
        client.metadata(101)
    assert type(error.value) is KomootError and "test-token" not in str(error.value)


@pytest.mark.parametrize("method", ["PATCH", "PUT"])
@pytest.mark.parametrize("status", [204, 307, 503, "timeout"])
def test_ambiguous_metadata_writes_are_not_repeated(client: Komoot, method: str, status: int | str):
    responses.get(TOUR, json=editable_tour())
    _, body = client.metadata(101)
    if status == "timeout":
        responses.add(method, TOUR, body=requests.Timeout())
    else:
        responses.add(
            method,
            TOUR,
            status=int(status),
            headers={"Location": f"{API}/tours/102"},
            json={"message": "test-token"},
        )
    with pytest.raises(KomootError) as error:
        client.save_metadata(101, body if method == "PUT" else {"description": "Test"})
    assert not isinstance(error.value, komoot.KomootRejectedEdit)
    assert "test-token" not in str(error.value)
    assert len(responses.calls) == 2


def test_no_redirected_writes_or_partial_reads(client: Komoot):
    responses.delete(TOUR, status=307, headers={"Location": f"{API}/tours/102"})
    with pytest.raises(KomootError, match="redirected"):
        client.delete(101)
    assert len(responses.calls) == 1
    responses.get(TOUR, status=302, headers={"Location": f"{API}/login"})
    with pytest.raises(KomootError, match="redirected"):
        client.exists(101)
    responses.get(TOUR, json=fixture("detail"), status=206)
    with pytest.raises(KomootError, match="partial"):
        client.detail(101)


def test_ambiguous_write_and_only_404_means_absent(client: Komoot):
    responses.delete(TOUR, body=requests.Timeout())
    with pytest.raises(KomootError, match="timed out"):
        client.delete(101)
    assert len(responses.calls) == 1
    responses.get(TOUR, status=403)
    with pytest.raises(KomootError, match="403"):
        client.exists(101)
    responses.get(TOUR, json={"id": 101})
    assert client.exists(101)
    responses.get(TOUR, status=404)
    assert not client.exists(101)


def test_gpx_retains_segment_boundaries(client: Komoot):
    responses.get(f"{TOUR}.gpx", body=GPX)
    track = client.exact_track(101)
    assert len(track) == 2 and track[0][-1] == (0.01000000012, 0.0)


@pytest.mark.parametrize("invalid", [b"<html>failure</html>", GPX.replace(b"0.02", b"nan")])
def test_corrupt_gpx_rejected(client: Komoot, invalid: bytes):
    responses.get(f"{TOUR}.gpx", body=invalid)
    with pytest.raises(KomootError):
        client.exact_track(101)


def test_incomplete_poi_does_not_enable_writes(client: Komoot):
    data = linked_tour(
        "poi", "poi:w123ca", id="w123ca", name="Museum", location={"lat": 0.01, "lng": 0}
    )
    timeline = data["_embedded"]["timeline"]
    timeline["_embedded"]["items"].pop(1)
    timeline["page"]["totalElements"] -= 1
    responses.get(TOUR, json=data)
    assert not client.detail(101).timeline_complete


def test_nearby_only_complete_high_quality_public_points(client: Komoot):
    good = {
        "id": 5,
        "name": "Planty",
        "type": "highlight_point",
        "sport": "racebike",
        "routable": True,
        "score": 0.95,
        "flagged": False,
        "poor_quality": False,
        "mid_point": {"lat": 50.065, "lng": 19.935},
    }
    rows = [good] + [
        dict(good, **change)
        for change in (
            {"score": 0.3},
            {"flagged": True},
            {"poor_quality": True},
            {"sport": "hike"},
            {"routable": False},
            {"type": "highlight_segment"},
            {"mid_point": {"lat": 51.0, "lng": 20.0}},
        )
    ]
    page = {"number": 0, "totalPages": 1, "totalElements": len(rows)}
    url = f"{API}/highlights/"
    responses.get(url, json={"page": page, "_embedded": {"items": rows}})
    assert list(client.nearby((50.06, 19.94), "racebike")) == ["hlp:5"]
    query = parse_qs(urlsplit(str(responses.calls[0].request.url)).query)
    assert query == {
        "center": ["50.06,19.94"],
        "max_distance": ["1650"],
        "limit": ["100"],
        "sport": ["racebike"],
    }
    responses.get(url, json={"page": {**page, "totalPages": 2}, "_embedded": {"items": rows}})
    assert not client.nearby((50.06, 19.94), "racebike")


def test_native_place_tiles_do_not_share_komoot_login(client: Komoot):
    url = "https://www.komoot.com/api/mapicons/pois/by_category/T23/16/8090/6501.json"
    card = {"id": "K123a", "name": "Bicycle Repair Station", "category": 245}
    point = {"lat": 50.0, "lng": 20.0}
    responses.get(url, json=[{**card, "point": point}])
    (found,) = client.place_tile(23, 8090, 6501)
    assert found.reference == "poi:K123a"
    assert "Authorization" not in responses.calls[-1].request.headers
    responses.get(f"{API}/pois/K123a", json={**card, "location": point})
    assert client.place(found.reference) == found
    responses.get(f"{API}/pois/K123a", json={**card, "id": "another", "location": point})
    with pytest.raises(KomootError, match="identity"):
        client.place(found.reference)
    with pytest.raises(KomootError, match="reference"):
        client.place("poi:../another")
    responses.get(url, status=429)
    with pytest.raises(KomootError, match="unavailable"):
        client.place_tile(23, 8090, 6501)
