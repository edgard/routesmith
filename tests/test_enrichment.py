import json
from contextlib import closing
from dataclasses import replace
from pathlib import Path
from urllib.parse import parse_qs

import pytest
import requests
import responses

from routesmith import annotations, enrichment
from routesmith.cache import Cache
from routesmith.enrichment import Enricher
from routesmith.models import Detail, Highlight, Stop, Tour

OSM = "https://osm.example.test/api/interpreter"
REVERSE = "https://nominatim.openstreetmap.org/reverse"
DETAIL = Detail(
    Tour(1, "Planned tour", "bike", "", visibility="public"), (((0.0, 0.0), (0.0, 0.1)),)
)
PLACES = json.loads((Path(__file__).parent / "fixtures/osm/places.json").read_text())


class Clock:
    def __init__(self) -> None:
        self.now = 10.0
        self.delays: list[float] = []

    def time(self) -> float:
        return self.now

    def sleep(self, delay: float) -> None:
        self.delays.append(delay)
        self.now += delay


@pytest.fixture(autouse=True)
def clock(monkeypatch):
    clock = Clock()
    monkeypatch.setattr(enrichment, "time", clock)
    monkeypatch.setenv("ROUTESMITH_OVERPASS_URL", OSM)
    monkeypatch.setenv("ROUTESMITH_USER_AGENT", "Routesmith Tests")
    monkeypatch.delenv("ROUTESMITH_NOMINATIM_URL", raising=False)
    monkeypatch.delenv("ROUTESMITH_NEXTGIS_KEY", raising=False)
    return clock


@pytest.fixture
def cache(tmp_path):
    with Cache("test", path=tmp_path / "test.sqlite3") as cache:
        yield cache


@pytest.fixture
def http():
    with responses.RequestsMock() as mock:
        yield mock


def unexpected(ref: str) -> Highlight:
    raise AssertionError(f"Unexpected highlight {ref}")


def test_verified_features_with_source_identity_and_native_name(cache, http):
    http.post(OSM, json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.build(DETAIL)
        assert enricher.build(DETAIL) == facts
    assert len(http.calls) == 1
    request = http.calls[0].request
    assert request.headers["User-Agent"] == "Routesmith Tests"
    query = parse_qs(request.body)["data"][0]
    assert 'nwr["name"]["historic"' in query
    assert "[bbox:" in query and "around:" not in query
    assert "out body geom(" in query
    assert [f.id for f in facts] == [f"e{i}" for i in range(1, len(facts) + 1)]
    osm = {f.source: f for f in facts if f.source.startswith("OSM ")}
    assert set(osm) == {"OSM node/1", "OSM way/1", "OSM relation/1"}
    assert osm["OSM node/1"].value == "Łąki"
    castle = osm["OSM way/1"]
    assert castle.kind == "landmark" and castle.category == "castle"
    assert castle.along_m == pytest.approx(5560, abs=20)
    assert castle.offset_m == pytest.approx(167, abs=2)
    assert osm["OSM relation/1"].category == "lake"


def test_komoot_facts_referenced_highlights_and_missing_optional_data(cache, http):
    http.post(OSM, json={"elements": []})
    detail = replace(
        DETAIL,
        ascent_m=30.2,
        descent_m=0.0,
        elevations=(12.0, 42.0),
        difficulty="easy",
        surfaces=("gravel", "asphalt"),
        way_types=("track",),
        highlights=("hl:1", "hl:1", "hl:2", "hl:3", "hl:4"),
        stops=(Stop(0, DETAIL.track[0][0], "Mill", reference="poi:1"),),
        waypoints=("Mill", "Mill", "hl:1234", "coordinates 0.12345,0.56789"),
        waypoint_indices=(0, 0, 0, 0),
        timeline_complete=True,
    )
    calls = []

    def lookup(ref: str) -> Highlight:
        calls.append(ref)
        if ref == "hl:2":
            raise RuntimeError("Unavailable")
        return {
            "hl:1": Highlight("Summit", (0.0001, 0.025), "highlight_point"),
            "hl:3": Highlight("Wrong route", (3, 5)),
            "hl:4": Highlight("Missing location"),
        }[ref]

    with closing(Enricher(cache, lookup)) as enricher:
        facts = enricher.build(detail)
        assert enricher.build(detail) == facts
    assert calls.count("hl:1") == 1
    assert calls.count("hl:2") == 2  # Transient failure wasn't cached.
    assert [e.value for e in facts if e.kind == "waypoint"] == ["Mill"]
    highlights = [e for e in facts if e.kind == "highlight"]
    assert [e.value for e in highlights] == ["Summit", "Missing location"]
    assert highlights[0].offset_m == pytest.approx(11, abs=1)
    assert highlights[1].offset_m is None
    assert {"easy", "gravel, asphalt", "track", "30 m", "0 m", "bike", "point to point"} <= {
        e.value for e in facts
    }


def test_missing_only_highlight_retries_without_repeating_map_requests(cache, http):
    http.post(OSM, json={"elements": []})
    detail = replace(DETAIL, highlights=("hlp:1",))
    attempts = 0

    def lookup(ref: str) -> Highlight:
        nonlocal attempts
        attempts += 1
        if attempts == 1:
            raise RuntimeError("private response body")
        return Highlight("Fort", (0, 0.03), "highlight_point")

    with closing(Enricher(cache, lookup)) as enricher:
        with pytest.raises(RuntimeError, match="^Komoot Highlight unavailable$") as caught:
            enricher.build(detail)
        assert type(caught.value) is RuntimeError
        assert any(e.value == "Fort" for e in enricher.build(detail))
        assert not enricher.last_error and attempts == 2 and len(http.calls) == 1


@pytest.mark.parametrize(
    "bad",
    [
        None,
        {},
        {"elements": {}, "version": 1},
        {"remark": "timeout", "elements": PLACES["elements"]},
        {
            "elements": [
                {
                    "type": "node",
                    "id": 9,
                    "lat": 100,
                    "lon": 0,
                    "tags": {"name": "Invalid", "place": "town"},
                }
            ]
        },
    ],
)
def test_partial_or_malformed_results_fail_without_poisoning_cache(cache, http, bad):
    http.post(OSM, body=json.dumps(bad))
    http.post(OSM, json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        with pytest.raises(RuntimeError, match="Overpass"):
            enricher.build(DETAIL)
        assert "Łąki" in {fact.value for fact in enricher.build(DETAIL)}


def test_later_segment_failure_preserves_successful_cells_only(cache, http):
    detail = replace(DETAIL, track=DETAIL.track + (((0.0, 0.2), (0.0, 0.3)),))
    http.post(OSM, json=PLACES)
    http.post(OSM, json={"remark": "timed out", "elements": []})
    http.post(OSM, json={"elements": []})
    with closing(Enricher(cache, unexpected)) as enricher:
        assert "Łąki" in {e.value for e in enricher.build(detail)}
        assert "Łąki" in {e.value for e in enricher.build(detail)}
    assert len(http.calls) == 3  # Retried only the failed segment.


def test_bounded_retries_and_retry_after(cache, http, clock):
    http.post(OSM, status=429, headers={"Retry-After": "9"})
    http.post(OSM, status=503, headers={"Retry-After": "Thu, 01 Jan 1970 00:00:25 GMT"})
    http.post(OSM, status=504)
    with closing(Enricher(cache, unexpected)) as enricher:
        with pytest.raises(RuntimeError, match="unavailable"):
            enricher.build(DETAIL)
    assert len(http.calls) == 3
    assert clock.delays == [9, 6]


def test_endpoint_is_part_of_cache_key(cache, http, monkeypatch):
    http.post(OSM, json={"elements": []})
    with closing(Enricher(cache, unexpected)) as enricher:
        assert not any(e.kind == "landmark" for e in enricher.build(DETAIL))
    monkeypatch.setenv("ROUTESMITH_OVERPASS_URL", OSM + "/other")
    http.post(OSM + "/other", json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        assert any(e.kind == "landmark" for e in enricher.build(DETAIL))


def test_ranking_spreads_names_along_route_and_ignores_response_order(cache, http):
    elements = [
        {
            "type": "node",
            "id": i,
            "lat": 0,
            "lon": i / 100000,
            "tags": {"name": f"View {i}", "tourism": "viewpoint"},
        }
        for i in range(1, 41)
    ]
    elements.append(
        {
            "type": "node",
            "id": 42,
            "lat": 0,
            "lon": 0.099,
            "tags": {"name": "Final viewpoint", "tourism": "viewpoint"},
        }
    )
    http.post(OSM, json={"elements": elements})
    http.post(OSM, json={"elements": elements[::-1]})
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.build(DETAIL)
        cache.clear()
        assert facts == enricher.build(DETAIL)
    labels = [e.value for e in facts if e.kind == "landmark"]
    assert len(labels) == 24 and "Final viewpoint" in labels


def test_nominatim_paces_every_public_attempt_and_caches_only_names(
    cache, http, monkeypatch, clock
):
    monkeypatch.setenv("ROUTESMITH_NOMINATIM_URL", REVERSE)
    http.post(OSM, json={"elements": []})
    http.get(REVERSE, status=503)
    http.get(REVERSE, json={"address": {"city": "Dolina", "road": "Private road"}})
    http.get(REVERSE, json={"address": {"village": "Góra"}})
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.build(DETAIL)
        assert facts == enricher.build(DETAIL)
    assert [e.value for e in facts if e.kind == "place"] == ["Dolina", "Góra"]
    assert len(http.calls) == 4
    assert clock.delays == pytest.approx([15.1, 15.1])
    assert all("Private road" not in row[0] for row in cache.db.execute("SELECT data FROM geo"))


def test_no_public_geocoding_or_cache_creation_in_preview(tmp_path, http, monkeypatch):
    monkeypatch.setenv("ROUTESMITH_NOMINATIM_URL", REVERSE)
    path = tmp_path / "preview.sqlite3"
    http.post(OSM, json=PLACES)
    with (
        Cache("test", read_only=True, path=path) as cache,
        closing(Enricher(cache, unexpected)) as enricher,
    ):
        assert any(e.kind == "landmark" for e in enricher.build(DETAIL))
    assert len(http.calls) == 1
    assert not path.exists()


def test_public_pacing_survives_cache_clear_and_account_change(tmp_path, http, monkeypatch, clock):
    monkeypatch.setenv("ROUTESMITH_NOMINATIM_URL", REVERSE)
    http.post(OSM, json={"elements": []})
    http.get(REVERSE, json={"address": {"city": "Example"}})
    for account in ("first", "second"):
        with (
            Cache(account, path=tmp_path / "cache.sqlite3") as cache,
            closing(Enricher(cache, unexpected)) as enricher,
        ):
            cache.clear()
            enricher.build(DETAIL)
    assert clock.delays == pytest.approx([15.1, 15.1, 15.1])


def test_optional_reverse_failure_does_not_discard_verified_results(cache, http, monkeypatch):
    monkeypatch.setenv("ROUTESMITH_NOMINATIM_URL", REVERSE)
    http.post(OSM, json=PLACES)
    http.get(REVERSE, status=404)
    http.get(REVERSE, json={"address": {"road": "Not a locality"}})
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.build(DETAIL)
    assert len(http.calls) == 3
    assert "Staw" in {e.value for e in facts}
    assert not any(e.source == "Nominatim" for e in facts)


def test_loop_farthest_and_natural_features(cache, http):
    types = [
        ("natural", "valley"),
        ("water", "lake"),
        ("waterway", "river"),
        ("landuse", "forest"),
        ("leisure", "park"),
    ]
    elements = [
        {
            "type": "node",
            "id": i,
            "lat": 0.0,
            "lon": i / 100,
            "tags": {"name": f"Feature {i}", k: v},
        }
        for i, (k, v) in enumerate(types, 1)
    ]
    http.post(OSM, json={"elements": elements})
    detail = replace(DETAIL, track=(((0, 0), (0, 0.1), (0.1, 0.1), (0, 0)),))
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.build(detail)
    assert {e.category for e in facts if e.kind == "natural"} == {v for _, v in types}
    assert {e.value for e in facts if e.kind == "farthest"} == {"22.2 km along route"}


def way(identifier: int, name: str, points: list[tuple[float, float]], **tags: str) -> dict:
    return {
        "type": "way",
        "id": identifier,
        "geometry": [{"lat": lat, "lon": lon} for lat, lon in points],
        "tags": {"name": name, **tags},
    }


def test_crossing_a_river_does_not_prove_following_it(cache, http):
    features = [
        way(1, "Parallel", [(0.0007, 0.01), (0.0007, 0.05)], waterway="river"),
        way(2, "Crossing", [(-0.02, 0.02), (0.02, 0.02)], waterway="river"),
        way(3, "Short", [(0, 0.02), (0, 0.025)], waterway="river"),
        way(4, "Nearby", [(0.0012, 0.02), (0.0012, 0.025)], waterway="river"),
        way(5, "Separated", [(0.002, 0.02), (0.002, 0.08)], waterway="river"),
    ]
    http.post(OSM, json={"elements": features})
    with closing(Enricher(cache, unexpected)) as enricher:
        relations = {e.value: e.relations for e in enricher.build(DETAIL) if e.category == "river"}
    assert relations == {
        "Parallel": ("near", "past", "along"),
        "Crossing": ("near", "past"),
        "Short": ("near", "past"),
        "Nearby": ("near",),
    }


def test_disjoint_spans_do_not_make_a_continuous_river_corridor(cache, http):
    feature = way(1, "River", [(0.0001, 0), (0.0001, 0.05)], waterway="river")
    track = (((0, 0), (0, 0.006)), ((0, 0.01), (0, 0.016)))
    http.post(OSM, json={"elements": [feature]})
    with closing(Enricher(cache, unexpected)) as enricher:
        rivers = [e for e in enricher.build(replace(DETAIL, track=track)) if e.category == "river"]
    assert len(rivers) == 2 and not any("along" in e.relations for e in rivers)


def test_to_via_from_need_true_area_containment(cache, http):
    def village(i: int, name: str, lon: float) -> dict:
        return way(
            i,
            name,
            [
                (-0.001, lon - 0.001),
                (-0.001, lon + 0.001),
                (0.001, lon + 0.001),
                (0.001, lon - 0.001),
                (-0.001, lon - 0.001),
            ],
            place="village",
        )

    broken = village(4, "Broken", 0.02)
    broken["geometry"].pop()
    element = {
        "type": "node",
        "id": 9,
        "lat": 0,
        "lon": 0.1,
        "tags": {"name": "Node", "place": "city"},
    }
    http.post(
        OSM,
        json={
            "elements": [
                village(1, "Start", 0),
                village(2, "Middle", 0.05),
                village(3, "Destination", 0.1),
                broken,
                element,
            ]
        },
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        places = {e.value: e.relations for e in enricher.build(DETAIL) if e.kind == "place"}
    assert set(places) == {"Start", "Middle", "Destination", "Node"}
    assert "from" in places["Start"] and "via" in places["Middle"]
    assert "via" not in places["Destination"] and "to" in places["Destination"]
    assert "to" not in places["Node"]


def test_incomplete_multipolygons_and_inner_holes_do_not_prove_traversal(cache, http):
    def ring(x: float, y: float, role: str) -> dict:
        outline = [(-y, 0.1 - x), (-y, 0.1 + x), (y, 0.1 + x), (y, 0.1 - x), (-y, 0.1 - x)]
        return {"role": role, "ref": 5, "type": "way", "geometry": way(1, "", outline)["geometry"]}

    shell = ring(0.004, 0.004, "outer")
    hole = ring(0.002, 0.002, "inner")
    reserve = {
        "type": "relation",
        "id": 22,
        "members": [shell, hole],
        "tags": {"name": "Reserve", "type": "multipolygon", "leisure": "nature_reserve"},
    }
    broken = {**reserve, "id": 24, "members": [shell, {"type": "way", "role": "inner"}]}
    http.post(OSM, json={"elements": [reserve, broken]})
    with closing(Enricher(cache, unexpected)) as enricher:
        reserves = [e for e in enricher.build(DETAIL) if e.value == "Reserve"]
    assert [r.feature_id for r in reserves] == ["OSM relation/22"]
    assert "via" in reserves[0].relations and "to" not in reserves[0].relations


def test_repeat_encounters_and_same_named_features_are_distinct(cache, http):
    points = [
        {
            "type": "node",
            "id": i,
            "lat": 0,
            "lon": x,
            "tags": {"name": "Bridge", "man_made": "bridge"},
        }
        for i, x in enumerate((0.015, 0.035), 1)
    ]
    http.post(OSM, json={"elements": points})
    detail = replace(DETAIL, track=(((0, 0), (0, 0.05), (0, 0)),))
    with closing(Enricher(cache, unexpected)) as enricher:
        stops = [e for e in enricher.build(detail) if e.value == "Bridge"]
    assert len(stops) == 4
    assert {e.feature_id for e in stops} == {"OSM node/1", "OSM node/2"}
    assert sorted(e.along_m for e in stops if e.along_m is not None) == pytest.approx(
        [1668, 3892, 7228, 9452], abs=1
    )


def test_cache_shares_areas_and_reprojects_for_new_route(cache, http):
    http.post(OSM, json=PLACES)
    second = replace(DETAIL, track=(((0.001, 0.000123456), (0.001, 0.09654321)),))
    with closing(Enricher(cache, unexpected)) as enricher:
        first = next(e for e in enricher.build(DETAIL) if e.category == "castle")
        another = next(e for e in enricher.build(second) if e.category == "castle")
        assert enricher.requests == 1 and enricher.cache_hits > 0
    assert first.offset_m == pytest.approx(167, abs=1)
    assert another.offset_m == pytest.approx(56, abs=1)
    assert len(http.calls) == 1


def test_automatic_nextgis_backup_without_raw_track_or_secrets_in_cache(cache, http, monkeypatch):
    nextgis = "https://overpass.nextgis.com/test-key/api/interpreter"
    monkeypatch.setenv("ROUTESMITH_NEXTGIS_KEY", "test-key")
    http.post(OSM, status=502)
    http.post(nextgis, json=PLACES)
    detail = replace(
        DETAIL,
        tour=replace(DETAIL.tour, visibility="private"),
        track=(((0, 0.00002345), (0, 0.09123456)),),
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        first = enricher.build(detail)
        assert not enricher.last_error
        assert any(e.feature_id == "OSM node/1" for e in first)
        assert enricher.build(detail) == first
        assert enricher.requests == 2 and enricher.cache_hits > 0
    assert len(http.calls) == 2
    assert str(http.calls[-1].request.url) == nextgis
    body = parse_qs(http.calls[-1].request.body)["data"][0]
    assert "[bbox:" in body and ".000023" not in body and ".091234" not in body
    assert "test-key" not in str(cache.db.execute("SELECT * FROM geo").fetchall())
    # A missing optional credential must not hide valid, previously fetched cells.
    monkeypatch.delenv("ROUTESMITH_NEXTGIS_KEY")
    with closing(Enricher(cache, unexpected)) as without_key:
        assert without_key.build(detail) == first
        assert not without_key.requests


def test_unavailable_provider_goes_into_cooldown_without_losing_komoot(cache, http):
    http.post(OSM, status=503)
    detail = replace(
        DETAIL,
        stops=(Stop(1, DETAIL.track[0][1], "Fort", reference="poi:1"),),
        waypoints=("Fort",),
        waypoint_indices=(1,),
        timeline_complete=True,
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        for _ in range(3):
            assert any("to" in e.relations and e.value == "Fort" for e in enricher.build(detail))
    assert len(http.calls) == 6


def test_local_profile_requires_no_network(cache, http):
    line = ((0, 0), (0, 0.02), (0, 0))
    names = ("Park", "Mill", "Park")
    detail = replace(
        DETAIL,
        waypoints=names,
        waypoint_indices=(0, 1, 2),
        track=(line,),
        stops=tuple(
            Stop(i, line[i], name, reference=f"poi:{i + 1}") for i, name in enumerate(names)
        ),
        timeline_complete=True,
        highlights=("hl:1",),
        surface_shares=(("gravel", 0.7), ("asphalt", 0.3)),
        way_type_shares=(("cycleway", 1),),
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        profile = enricher.local(detail)
        assert enricher.requests == 0
    assert not http.calls
    stops = [e for e in profile if e.kind == "waypoint"]
    assert [e.relations[0] for e in stops] == ["from", "via", "to"]
    assert [e.along_m for e in stops] == pytest.approx([0, 2224, 4448], abs=1)
    assert {"gravel", "gravel 70.0%, asphalt 30.0%", "cycleway 100.0%"} <= {
        e.value for e in profile
    }


def test_embedded_highlights_use_verified_visits_without_extra_calls(cache, http):
    http.post(OSM, json={"elements": []})
    mill = Highlight("Łąki", (0, 0), "highlight_point")
    trail = Highlight("Forest trail", (0, 0.02), "highlight_segment")
    detail = replace(
        DETAIL,
        track=(((0, 0), (0, 0.02), (0, 0.03), (0, 0)),),
        highlights=("hlp:1", "hls:2"),
        highlight_indices=(("hlp:1", 0), ("hlp:1", 3)),
        description="A private route note",
        stops=(
            Stop(0, (0, 0), reference="hlp:1", highlight=mill),
            Stop(1, (0, 0.02), reference="hls:2", end_index=3, highlight=trail),
            Stop(2, (0, 0.03), reference="cnw:1", description="A private stop note"),
            Stop(3, (0, 0), reference="hlp:1"),
        ),
        timeline_complete=True,
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        facts = enricher.local(detail)
        assert not http.calls
        assert facts == enricher.build(detail)
    assert len(http.calls) == 1
    assert "private" not in repr(facts)
    visits = [e for e in facts if e.value == "Łąki"]
    assert [v.relations[0] for v in visits] == ["from", "to"]
    assert visits[0].along_m == 0 and visits[1].along_m == pytest.approx(6672, abs=1)
    segment = next(e for e in facts if e.value == "Forest trail")
    assert segment.category == "highlight_segment" and segment.relations == ("near",)


@pytest.mark.parametrize("visibility", ["private", "friends", "public"])
def test_only_linked_poi_names_become_title_facts(cache, http, visibility):
    http.post(OSM, json={"elements": []})
    points = ((0, 0), (0, 0.01), (0, 0.02), (0, 0.03))
    stops = (
        Stop(0, points[0], "Jane’s house", "Meet at the side door", reference="cnw:1"),
        Stop(1, points[1], "Anna's workplace", protected=True),
        Stop(2, points[2], "Museum", reference="poi:w23ca", protected=True),
        Stop(3, points[3], "Apartment building", reference="special:back"),
    )
    detail = replace(
        DETAIL,
        tour=replace(DETAIL.tour, visibility=visibility),
        track=(points,),
        stops=stops,
        waypoints=tuple(s.name for s in stops),
        waypoint_indices=tuple(s.index for s in stops),
        timeline_complete=True,
        path_digest="saved-path",
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        for facts in (enricher.local(detail), enricher.build(detail)):
            assert [e.value for e in facts if e.kind == "waypoint"] == ["Museum"]
            assert "side door" not in repr(facts)
        # A stale label cannot inherit the authority of a POI at the same index.
        stale = replace(detail, waypoints=("Home",), waypoint_indices=(2,))
        assert not any(e.kind == "waypoint" for e in enricher.local(stale))


@pytest.mark.parametrize("have_stops", [False, True])
@pytest.mark.parametrize("digest", ["", "saved-path"])
def test_no_raw_waypoint_names_when_timeline_missing(cache, http, have_stops, digest):
    http.post(OSM, json={"elements": []})
    detail = replace(
        DETAIL,
        stops=(Stop(0, (0, 0), "Home", reference="poi:w23ca"),) if have_stops else (),
        waypoints=("Home", "Personal destination"),
        waypoint_indices=(0, 1),
        path_digest=digest,
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        assert not any(e.kind == "waypoint" for e in enricher.local(detail))
        assert not any(e.kind == "waypoint" for e in enricher.build(detail))


@pytest.mark.parametrize(
    "item",
    [
        Highlight("Removed", (0, 0), flagged=True),
        Highlight("Low quality", (0, 0), poor_quality=True),
        Highlight("Wrong route", (3, 5)),
        Highlight("hlp:111"),
    ],
)
def test_unusable_highlights_are_not_facts_or_fetched_again(cache, http, item):
    http.post(OSM, json={"elements": []})
    detail = replace(
        DETAIL,
        highlights=("hlp:1",),
        stops=(Stop(0, (0, 0), reference="hlp:1", highlight=item),),
        waypoints=("hlp:123", "hls:123", "poi:w123ca", "cnw:2", "special:back"),
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        assert not any(e.kind in ("highlight", "waypoint") for e in enricher.build(detail))


def test_highlight_fallback_does_not_turn_stretches_or_missing_points_into_stops(cache, http):
    http.post(OSM, json={"elements": []})
    detail = replace(
        DETAIL,
        highlights=("hl:1", "hl:2"),
        highlight_indices=(("hl:1", 0), ("hl:2", 0)),
    )

    def lookup(ref: str) -> Highlight:
        if ref == "hl:1":
            return Highlight("Forest trail", (0, 0), "highlight_segment")
        return Highlight("Gate", None, "highlight_point")

    with closing(Enricher(cache, lookup)) as enricher:
        highlights = [e for e in enricher.build(detail) if e.kind == "highlight"]
    assert [e.relations for e in highlights] == [("near",), ()]


def test_wrong_highlight_position_cannot_prove_destination(cache, http):
    http.post(OSM, json={"elements": []})
    detail = replace(DETAIL, highlights=("hl:7",), highlight_indices=(("hl:7", 1),))
    with closing(Enricher(cache, lambda _: Highlight("Museum", (0, 0)))) as enricher:
        highlight = next(e for e in enricher.build(detail) if e.kind == "highlight")
    assert "to" not in highlight.relations


@pytest.mark.parametrize("visibility", ["private", "friends", ""])
def test_private_stops_do_not_reach_public_nominatim(visibility, cache, http, monkeypatch):
    monkeypatch.setenv("ROUTESMITH_NOMINATIM_URL", REVERSE)
    http.post(OSM, json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        enricher.build(replace(DETAIL, tour=replace(DETAIL.tour, visibility=visibility)))
    assert len(http.calls) == 1


@pytest.mark.parametrize(
    ("landuse", "description"),
    [("meadow", "rural"), ("forest", "forested"), ("residential", "urban")],
)
def test_terrain_by_measured_land_use_coverage(landuse, description, cache, http):
    region = way(
        1,
        "",
        [(-0.002, 0), (-0.002, 0.08), (0.002, 0.08), (0.002, 0), (-0.002, 0)],
        landuse=landuse,
    )
    http.post(OSM, json={"elements": [region]})
    with closing(Enricher(cache, unexpected)) as enricher:
        terrain = next(e for e in enricher.build(DETAIL) if e.kind == "terrain")
    assert terrain.value == description and "80%" in terrain.source


def test_overpass_runtime_error_in_http_200_recovers_without_caching_html(cache, http, clock):
    http.post(
        OSM, body="<html>runtime error: unavailable Unix_Socket</html>", content_type="text/html"
    )
    http.post(OSM, json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        first = enricher.build(DETAIL)
        assert any(e.feature_id == "OSM node/1" for e in first)
        assert enricher.build(DETAIL) == first
        assert enricher.requests == 2
    assert clock.delays == [3]


def test_wikimedia_pacing_respects_retry_after_without_redirects(cache, http, clock):
    endpoint = "https://wiki.example.test/api.php"
    http.get(endpoint, status=429, headers={"Retry-After": "9"})
    http.get(endpoint, json={"success": 1})
    http.get(endpoint, status=302, headers={"Location": "https://other.example.test"})
    with closing(Enricher(cache, unexpected)) as enricher:
        enricher.wikidata = endpoint
        assert enricher._fetch("wikidata", {"ids": "Q123"}) == {"success": 1}
        with pytest.raises(RuntimeError, match="302"):
            enricher._fetch("wikidata", {"ids": "Q124"})
        assert enricher.requests == len(http.calls) == 3
    assert clock.delays == [9, 3]


def test_database_outage_keeps_cached_cells_but_blocks_partial_note_updates(cache, http):
    http.post(OSM, json=PLACES)
    http.post(OSM, body="<html>runtime error: No such file or directory Unix_Socket</html>")
    line = ((0, 0), (0, 0.05), (0, 0.15))
    detail = replace(
        DETAIL,
        tour=replace(DETAIL.tour, revision="changed"),
        track=(line,),
        stops=tuple(Stop(i, p) for i, p in enumerate(line)),
        timeline_complete=True,
        path_digest="saved-path",
        description="A previous ride briefing",
    )
    ownership = cache.state.ownership
    with ownership.db:
        ownership.record(1, "shape", {"description": detail.description, "marks": []}, False)
    with closing(Enricher(cache, unexpected)) as enricher:
        first = enricher.build(DETAIL)
        assert any(e.feature_id == "OSM node/1" for e in enricher.build(detail))
        assert "database unavailable" in enricher.last_error
        assert annotations.propose(detail, [detail], enricher, None, force=True) is None
        assert "database unavailable" in enricher.last_error
        assert ownership.last(1)["description"] == detail.description
        assert enricher.build(DETAIL) == first
        assert not enricher.last_error and len(http.calls) == 2


def test_overpass_timeout_does_not_repeat_long_wait_for_every_route(cache, http):
    http.post(OSM, body=requests.ReadTimeout())
    with closing(Enricher(cache, unexpected)) as enricher:
        for _ in range(2):
            with pytest.raises(RuntimeError):
                enricher.build(DETAIL)
    assert len(http.calls) == 1


def test_outage_preserves_both_causes_for_entire_run_then_recovers(cache, http, clock):
    backup = "https://overpass.nextgis.com/private-token/api/interpreter"
    http.post(OSM, body="<html>runtime error: No such file /private/Unix_Socket</html>")
    http.post(backup, body=requests.ReadTimeout(backup))
    distant = replace(DETAIL, track=(((0, 0), (0, 0.6)),))
    with closing(Enricher(cache, unexpected)) as enricher:
        enricher.nextgis_key = "private-token"
        for detail in (distant, DETAIL):
            with pytest.raises(RuntimeError) as caught:
                enricher.build(detail)
            assert str(caught.value) == enricher.last_error
            assert "Overpass database unavailable" in enricher.last_error
            assert "NextGIS timed out" in enricher.last_error
            assert "private" not in enricher.last_error and "https" not in enricher.last_error
            assert isinstance(caught.value, enrichment.MapUnavailable)
            clock.now += 600
    assert len(http.calls) == 2
    http.post(OSM, json=PLACES)
    with closing(Enricher(cache, unexpected)) as retry:
        assert any(e.feature_id == "OSM node/1" for e in retry.build(DETAIL))
        assert not retry.last_error and len(http.calls) == 3


@pytest.mark.parametrize("status", [401, 403, 404, 408, 504])
def test_hard_http_errors_do_not_repeat_or_disable_healthy_backup(cache, http, status, clock):
    http.post(OSM, status=status, body="private server details")
    http.post("https://overpass.nextgis.com/test-key/api/interpreter", json=PLACES)
    with closing(Enricher(cache, unexpected)) as enricher:
        enricher.nextgis_key = "test-key"
        assert any(e.feature_id == "OSM node/1" for e in enricher.build(DETAIL))
        clock.now += 600
        enricher.build(replace(DETAIL, track=(((0, 0.6), (0, 0.7)),)))
        assert not enricher.last_error
    assert len(http.calls) == 3


def test_exhausted_transient_errors_keep_original_cause_instead_of_cooldown(cache, http, clock):
    http.post(OSM, status=503, body="private server details")
    with closing(Enricher(cache, unexpected)) as enricher:
        for _ in range(3):
            with pytest.raises(RuntimeError, match="Overpass.*503"):
                enricher.build(DETAIL)
            assert "private" not in enricher.last_error
            clock.now += 90
        assert len(http.calls) <= 6


def test_full_query_timeout_in_overpass_json_blocks_further_requests(cache, http):
    http.post(
        OSM,
        json={
            "remark": "runtime error: Query timed out in private query after 35 seconds",
            "elements": PLACES["elements"],
        },
    )
    with closing(Enricher(cache, unexpected)) as enricher:
        for _ in range(2):
            with pytest.raises(enrichment.MapUnavailable, match="Overpass timed out"):
                enricher.build(DETAIL)
            assert "private" not in enricher.last_error
    assert len(http.calls) == 1
    assert not cache.db.execute("SELECT key FROM geo").fetchall()


def test_connection_failure_does_not_repeat_or_echo_the_map_url(cache, http):
    http.post(OSM, body=requests.ConnectionError(f"unreachable host {OSM}"))
    with closing(Enricher(cache, unexpected)) as enricher:
        for _ in range(2):
            with pytest.raises(enrichment.MapUnavailable, match="connection failed"):
                enricher.build(DETAIL)
            assert OSM not in enricher.last_error
    assert len(http.calls) == 1


def test_summit_settlements_survive_a_crowded_profile():
    from routesmith.enrichment import _rank
    from routesmith.models import Evidence

    features = [
        Evidence("", "place", f"District {i}", "map", i * 500, 0, "neighbourhood")
        for i in range(100)
    ]
    summit = Evidence("", "place", "Doliny", "map", 41540, 80, "village")
    ranked = list(_rank([*features, summit], 50_000, 25_000, (41800,)))
    assert summit in ranked[:4]
    assert summit not in list(_rank([*features, summit], 50_000, 25_000, (26_000,)))[:4]
