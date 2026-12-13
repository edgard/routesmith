"""Replay Komoot metadata reads, writes and uncertain outcomes without network access."""

from copy import deepcopy
from dataclasses import replace

import pytest

from routesmith.annotation_ai import Annotation
from routesmith.cache import Cache
from routesmith.edits import Edit, Mark, Proposal, WritePort, apply_edit
from routesmith.komoot import path_digest
from routesmith.library import signature
from routesmith.models import Detail, Highlight, Stop, Tour, Track
from scripts.benchmark import Library


def _row(stop: Stop) -> dict:
    lat, lng = stop.location
    row = {"index": stop.index, "location": {"lat": lat, "lng": lng}}
    if stop.reference:
        row.update(reference=stop.reference, referenceKey=stop.reference.partition(":")[0])
    if stop.end_index is not None:
        row["end_index"] = stop.end_index
    if stop.name:
        row["name"] = stop.name
    if stop.description:
        row["description"] = stop.description
    if stop.category is not None:
        row["category"] = stop.category
    return row


def _body(detail: Detail) -> dict:
    points = [
        {
            "lat": lat,
            "lng": lon,
            "alt": detail.elevations[i] if i < len(detail.elevations) else None,
        }
        for i, (lat, lon) in enumerate(detail.track[0])
    ]
    return {
        "id": detail.tour.id,
        "type": "tour_planned",
        "name": detail.tour.name,
        "sport": detail.tour.sport,
        "status": detail.tour.visibility,
        "description": detail.description,
        "path": [_row(s) for s in detail.stops],
        "segments": [{"from": 0, "to": 2, "type": "Routed", "opaque": {"mode": 1}}],
        "_embedded": {
            "coordinates": {"items": points},
            "surfaces": {"items": [{"from": 0, "to": 2, "element": "sb#asphalt"}]},
            "way_types": {"items": [{"from": 0, "to": 2, "element": "wt#cycleway"}]},
            "directions": {"items": []},
        },
    }


def editable(tid: int = 1) -> Detail:
    """A distinct trip per ID, with a named destination and an empty midpoint."""
    points = tuple((n / 100, tid / 100) for n in range(3))
    name = f"Peak {tid}"
    detail = Detail(
        Tour(tid, name, "racebike", "v1", 2224, "private"),
        (points,),
        elevations=(100, 120, 115),
        ascent_m=20,
        surface_shares=(("asphalt", 1.0),),
        waypoints=(name,),
        waypoint_indices=(2,),
        stops=(
            Stop(0, points[0]),
            Stop(1, points[1]),
            Stop(2, points[2], name, reference=f"poi:n{tid}", protected=True),
        ),
        timeline_complete=True,
        potential_route_update=False,
    )
    return replace(detail, path_digest=path_digest(_body(detail)))


class EditorialLibrary(Library):
    """In-memory WritePort with independent API, GPX and Highlight reads."""

    def __init__(self, items: dict[int, Detail]):
        super().__init__(items)
        self.payloads: list[dict] = []
        self.highlights = {
            s.reference: s.highlight for d in items.values() for s in d.stops if s.highlight
        }

    def highlight(self, ref: str) -> Highlight:
        self.calls["highlight"] += 1
        return self.highlights[ref]

    def exact_track(self, tour_id: int) -> Track:
        self.calls["gpx"] += 1
        return self.items[tour_id].track

    def metadata(self, tour_id: int) -> tuple[Detail, dict]:
        self.calls["metadata"] += 1
        detail = self.items[tour_id]
        return detail, _body(detail)

    def save_metadata(self, tour_id: int, payload: dict) -> None:
        self.calls["writes"] += 1
        self.payloads.append(deepcopy(payload))
        detail = self.items[tour_id]
        body = {**_body(detail), **payload}
        stops = []
        for row, original in zip(body["path"], detail.stops, strict=True):
            if row == _row(original):
                stops.append(original)
                continue
            ref = row.get("reference", "")
            stops.append(
                Stop(
                    row["index"],
                    (row["location"]["lat"], row["location"]["lng"]),
                    row.get("name", ""),
                    row.get("description", ""),
                    row.get("category"),
                    ref,
                    protected=bool(ref),
                    highlight=self.highlights.get(ref),
                )
            )
        self.items[tour_id] = replace(
            detail,
            tour=replace(detail.tour, revision=f"v{len(self.payloads) + 1}"),
            description=body["description"],
            path_digest=path_digest(body),
            stops=tuple(stops),
            waypoints=tuple(s.name for s in stops if s.name),
            waypoint_indices=tuple(s.index for s in stops if s.name),
            highlights=tuple(s.reference for s in stops if s.highlight),
            highlight_indices=tuple((s.reference, s.index) for s in stops if s.highlight),
        )


NOTE = Annotation(1, "Błonia", "About 1.1 km to the finish.", "Park")
DESCRIPTION = "2.2 km point-to-point route with 20 m of ascent."


@pytest.fixture
def cache(tmp_path):
    with Cache("tester", path=tmp_path / "test.db") as db:
        yield db


def test_round_trip_only_changes_intended_fields_and_caches_verified_read(cache):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    assert isinstance(remote, WritePort)
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    assert proposal.links == 0
    expected = _body(detail)
    expected["description"] = DESCRIPTION
    expected["path"][1].update(
        name=NOTE.name,
        description=NOTE.description,
        reference="cnw:1",
        referenceKey="cnw",
        category=32,
    )
    after = apply_edit(remote, cache, detail, proposal)
    assert remote.payloads == [expected]
    assert after == cache.get_detail(after.tour) == remote.items[1]
    assert remote.calls == {"metadata": 3, "writes": 1, "gpx": 2}
    assert after.track == detail.track and after.stops[-1] == detail.stops[-1]
    assert not cache.state.ownership.due(1, signature(detail)) and not cache.state.pending()
    (action,) = cache.state.reversible("last")
    assert action.before == detail.tour and action.after == after.tour
    edit = Edit.from_record(action)
    assert edit.proposal == proposal
    restored = apply_edit(remote, cache, after, edit.proposal, action)
    assert remote.payloads == [expected, _body(detail)]
    assert replace(restored, tour=detail.tour) == detail
    assert restored == cache.get_detail(restored.tour)
    assert not cache.state.ownership.due(1, signature(detail)) and not cache.state.pending()
    with pytest.raises(RuntimeError, match="already restored"):
        cache.state.reversible("last")


def test_description_only_never_resubmits_path_and_undo_sends_only_clear(cache):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [], {})
    after = apply_edit(remote, cache, detail, proposal)
    assert after.stops == detail.stops and after.path_digest == detail.path_digest
    (action,) = cache.state.reversible("last")
    apply_edit(remote, cache, after, proposal, action)
    assert remote.payloads == [{"description": DESCRIPTION}, {"description": ""}]


def test_oversized_custom_name_fails_before_journaling_or_writing(cache):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [replace(NOTE, name="Ł" * 31)], {})
    with pytest.raises(ValueError, match="waypoint"):
        apply_edit(remote, cache, detail, proposal)
    assert not remote.payloads and not cache.state.pending()


def test_shared_planner_index_allows_only_a_reversible_description_patch(cache):
    from routesmith.annotations import propose
    from scripts.benchmark import OfflineMaps

    original = editable()
    start, middle, finish = original.stops
    poi = replace(middle, reference="poi:n1", protected=True, name="Museum")
    blank = Stop(2, (0.015, 0.01))
    detail = replace(
        original,
        stops=(start, poi, replace(middle, protected=True), blank, replace(finish, index=3)),
        track=((start.location, middle.location, blank.location, finish.location),),
        waypoints=("Museum", finish.name),
        waypoint_indices=(1, 3),
    )
    remote = EditorialLibrary({1: detail})
    maps = OfflineMaps(cache, remote.highlight)
    try:
        edit = propose(detail, [detail], maps, None)
        assert edit and edit.description and not edit.stop_change and not edit.needs_maps
        assert not maps.calls
    finally:
        maps.close()
    with pytest.raises(RuntimeError, match="repeated planner"):
        apply_edit(remote, cache, detail, Proposal("", (Mark(2, "cnw:4", "Name", "Info", 27),)))
    assert not remote.payloads and not cache.state.pending()
    after = apply_edit(remote, cache, detail, edit)
    assert after.stops == detail.stops and after.track == detail.track
    assert remote.payloads == [{"description": edit.description}]
    (action,) = cache.state.reversible("last")
    restored = apply_edit(remote, cache, after, edit, action)
    assert restored.stops == detail.stops and not restored.description
    assert remote.payloads[-1] == {"description": ""}


def _timed(remote, monkeypatch, times):
    read = remote.metadata

    def metadata(tid):
        current, body = read(tid)
        for row, t in zip(body["_embedded"]["coordinates"]["items"], times, strict=True):
            row["t"] = t
        return current, body

    monkeypatch.setattr(remote, "metadata", metadata)


def test_planner_journal_keeps_a_checksum_without_point_times_across_interruption(
    cache, monkeypatch
):
    from routesmith.edits import _edit_digest

    detail = editable()
    remote = EditorialLibrary({1: detail})
    times = (0, 1001, 2002)
    _timed(remote, monkeypatch, times)
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})

    def interrupt(*args):
        raise TimeoutError

    monkeypatch.setattr(remote, "save_metadata", interrupt)
    with pytest.raises(TimeoutError):
        apply_edit(remote, cache, detail, proposal)
    cache.clear()
    (pending,) = cache.state.pending()
    expected = proposal.update(remote.metadata(1)[1], False)
    for row in expected["_embedded"]["coordinates"]["items"]:
        row["t"] = int(row["t"] / 1000 * 1000)
    assert Edit.from_record(pending).planner_digest == _edit_digest(expected)
    assert pending.extra and "elapsed_ms" not in pending.extra


@pytest.mark.parametrize("interrupt", [False, True])
@pytest.mark.parametrize("scope", ["all", "waypoints", "descriptions"])
def test_planner_time_rounding_is_verified_once_and_undo_remains_exact(
    cache, monkeypatch, interrupt, scope
):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    times = [0, 1035570, 8286309]
    _timed(remote, monkeypatch, times)
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    save = remote.save_metadata

    def rounded(tid, payload):
        save(tid, payload)
        if "path" in payload:
            times[:] = [int(t / 1000 * 1000) for t in times]
        if interrupt and len(remote.payloads) == 1:
            raise TimeoutError

    monkeypatch.setattr(remote, "save_metadata", rounded)
    if interrupt:
        with pytest.raises(TimeoutError):
            apply_edit(remote, cache, detail, proposal)
        cache.clear()
        (pending,) = cache.state.pending()
        result = Edit.from_record(pending).check(remote, pending.before, False)
        assert result
        after, confirmed = result
        confirmed.verified(cache, pending.seq, after)
    else:
        after = apply_edit(remote, cache, detail, proposal)
    assert times == [0, 1035569, 8286308]
    assert not cache.state.pending() and len(remote.payloads) == 1
    (action,) = cache.state.reversible("last")
    assert not Edit.from_record(action).planner_digest
    # Even a plausible change to timing after verification must prevent undo.
    times[1] += 1
    with pytest.raises(RuntimeError, match="changed since"):
        apply_edit(remote, cache, after, proposal, action)
    times[1] -= 1
    restored = apply_edit(remote, cache, after, proposal.select(scope), action)
    if scope != "all":
        (remaining,) = cache.state.reversible("last")
        restored = apply_edit(
            remote, cache, restored, Edit.from_record(remaining).proposal, remaining
        )
    assert replace(restored, tour=detail.tour) == detail
    assert not cache.state.pending() and len(remote.payloads) == (2 if scope == "all" else 3)


def test_timing_converted_only_on_partial_undo_preserves_remaining_description(cache, monkeypatch):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    times = [0, 1035570, 8286309]
    _timed(remote, monkeypatch, times)
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    after = apply_edit(remote, cache, detail, proposal)
    (action,) = cache.state.reversible("last")
    save = remote.save_metadata

    def rounded(tid, payload):
        save(tid, payload)
        if "path" in payload:
            times[:] = [int(t / 1000 * 1000) for t in times]

    monkeypatch.setattr(remote, "save_metadata", rounded)
    partial = apply_edit(remote, cache, after, proposal.select("waypoints"), action)
    assert partial.description == DESCRIPTION and partial.stops == detail.stops
    (rest,) = cache.state.reversible("last")
    restored = apply_edit(remote, cache, partial, Edit.from_record(rest).proposal, rest)
    assert replace(restored, tour=detail.tour) == detail
    assert remote.payloads[-1] == {"description": ""} and not cache.state.pending()


@pytest.mark.parametrize(
    "defect",
    ["patch", "up", "too far", "unexplained", "float", "unordered", "alt", "leg", "partial"],
)
def test_rounding_cannot_mask_unrelated_changes(cache, monkeypatch, defect):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    times = [0, 1035570, 8286309]
    _timed(remote, monkeypatch, times)
    read = remote.metadata

    def changed(tid):
        current, body = read(tid)
        if remote.payloads:
            items = body["_embedded"]["coordinates"]["items"]
            items[1]["t"] -= 1
            if defect != "partial":
                items[2]["t"] -= 1
            if defect == "up":
                items[2]["t"] += 2
            elif defect == "too far":
                items[1]["t"] -= 1
            elif defect == "unexplained":
                items[0]["t"] = 1
            elif defect == "float":
                items[1]["t"] = float(items[1]["t"])
            elif defect == "unordered":
                items[2]["t"] = 1
            elif defect == "alt":
                items[2]["alt"] += 0.01
            elif defect == "leg":
                body["segments"][0]["opaque"]["mode"] = 3
        return current, body

    monkeypatch.setattr(remote, "metadata", changed)
    proposal = Proposal.create(detail, DESCRIPTION, [] if defect == "patch" else [NOTE], {})
    with pytest.raises(RuntimeError, match="Unexpected route change"):
        apply_edit(remote, cache, detail, proposal)
    assert len(remote.payloads) == len(cache.state.pending()) == 1


def test_missing_refill_marker_does_not_prevent_undo_of_a_complete_edit(cache):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    after = apply_edit(remote, cache, detail, proposal)
    (action,) = cache.state.reversible("last")
    assert action.extra
    data = action.extra["proposal"]
    assert data.pop("needs_maps") is False
    assert Edit.from_record(action).proposal == proposal
    for bad in (1, "true", None):
        data["needs_maps"] = bad
        with pytest.raises(RuntimeError, match="Invalid metadata checkpoint"):
            Edit.from_record(action)
    del data["needs_maps"]
    restored = apply_edit(remote, cache, after, proposal, action)
    assert replace(restored, tour=detail.tour) == detail


@pytest.mark.parametrize("field", ["previous_description", "previous_marks", "insert", "remaining"])
def test_incomplete_checkpoint_cannot_authorize_undo(cache, field):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    after = apply_edit(remote, cache, detail, proposal)
    (action,) = cache.state.reversible("last")
    data = action.extra
    assert data
    if field == "remaining":
        del data[field]
    elif field == "insert":
        del data["proposal"]["marks"][0][field]
    else:
        del data["proposal"][field]
    with pytest.raises(RuntimeError, match="Invalid metadata checkpoint"):
        apply_edit(remote, cache, after, proposal, action)
    assert remote.items[1] == after and len(remote.payloads) == 1 and not cache.state.pending()


def test_preexisting_custom_reference_and_manual_description_are_preserved(cache):
    original = editable()
    last = replace(original.stops[2], reference="cnw:1", description="My note", category=36)
    detail = replace(original, stops=(*original.stops[:2], last), description="My description")
    remote = EditorialLibrary({1: detail})
    with pytest.raises(ValueError):
        Proposal.create(detail, DESCRIPTION, [NOTE], {})
    proposal = Proposal.create(detail, "", [NOTE], {})
    assert proposal.marks == (Mark(1, "cnw:2", NOTE.name, NOTE.description, 32),)
    after = apply_edit(remote, cache, detail, proposal)
    assert after.stops[-1] == last and after.description == detail.description


@pytest.mark.parametrize(
    "patch",
    [
        {"protected": True},
        {"reference": "cnw:2"},
        {"name": "Private"},
        {"category": 0},
        {"description": "Manual note"},
        {"end_index": 2},
    ],
)
def test_protected_stops_block_even_a_previously_valid_proposal(cache, patch):
    original = editable()
    first, middle, last = original.stops
    detail = replace(original, stops=(first, replace(middle, **patch), last))
    remote = EditorialLibrary({1: detail})
    with pytest.raises(ValueError):
        Proposal.create(detail, "", [NOTE], {})
    stale = Proposal.create(original, "", [NOTE], {})
    with pytest.raises(RuntimeError):
        apply_edit(remote, cache, detail, stale)
    assert not remote.payloads and not cache.state.pending()


def test_conflicting_links_and_opaque_path_fields_are_never_overwritten():
    detail = editable()
    item = Highlight("Łąki", detail.stops[1].location, "highlight_point")
    with pytest.raises(ValueError):
        Proposal.create(detail, "", [NOTE], {1: ("hlp:7", item)})
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    raw = _body(detail)
    raw["path"][1]["unknown"] = {}
    with pytest.raises(RuntimeError, match="Waypoint changed"):
        proposal.update(raw, False)
    assert raw["description"] == ""  # A failed delta must not mutate the source.


def test_attach_existing_highlight_by_reference_only_and_remove_on_undo(cache):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    item = Highlight("Łąki", detail.stops[1].location, "highlight_point")
    remote.highlights["hlp:7"] = item
    proposal = Proposal.create(detail, "", [], {1: ("hlp:7", item)})
    assert proposal.links == 1
    after = apply_edit(remote, cache, detail, proposal)
    expected = _body(detail)
    expected["path"][1].update(reference="hlp:7", referenceKey="hlp")
    assert remote.payloads == [expected] and remote.calls["highlight"] == 1
    assert after.stops[1].highlight == item and after.highlight_indices == (("hlp:7", 1),)
    (action,) = cache.state.reversible("last")
    restored = apply_edit(remote, cache, after, proposal, action)
    assert restored.stops == detail.stops and remote.highlights == {"hlp:7": item}


@pytest.mark.parametrize("when", ["before", "after"])
@pytest.mark.parametrize(
    "changes",
    [
        {"name": "Changed"},
        {"kind": "highlight_segment"},
        {"point": None},
        {"point": (0.011, 0.01)},
        {"poor_quality": True},
        {"flagged": True},
    ],
)
def test_highlight_checked_before_and_after_the_write(cache, monkeypatch, when, changes):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    item = Highlight("Łąki", detail.stops[1].location, "highlight_point")
    proposal = Proposal.create(detail, "", [], {1: ("hlp:7", item)})
    modified = replace(item, **changes)
    remote.highlights["hlp:7"] = modified if when == "before" else item
    save = remote.save_metadata

    def update(tid, payload):
        remote.highlights["hlp:7"] = modified
        save(tid, payload)

    monkeypatch.setattr(remote, "save_metadata", update)
    with pytest.raises(RuntimeError):
        apply_edit(remote, cache, detail, proposal)
    assert len(remote.payloads) == len(cache.state.pending()) == int(when == "after")
    assert cache.state.ownership.due(1, signature(detail))


@pytest.mark.parametrize("bad", [(), (((0, 0), (0, 1)),)])
def test_empty_or_mismatched_gpx_stops_send(cache, monkeypatch, bad):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    monkeypatch.setattr(remote, "exact_track", lambda _: bad)
    with pytest.raises((ValueError, RuntimeError)):
        apply_edit(remote, cache, detail, Proposal.create(detail, DESCRIPTION, [], {}))
    assert not remote.payloads and not cache.state.pending()


@pytest.mark.parametrize("defect", ["gpx", "opaque", "visibility", "timeline", "title"])
def test_post_write_drift_keeps_pending_without_caching_an_unverified_edit(
    cache, monkeypatch, defect
):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    get = remote.metadata

    def read(tid):
        current, body = get(tid)
        if remote.payloads:
            if defect == "opaque":
                body["segments"][0]["opaque"]["mode"] = 2
            elif defect == "visibility":
                current = replace(current, tour=replace(current.tour, visibility="public"))
            elif defect == "timeline":
                current = replace(current, timeline_complete=False)
            elif defect == "title":
                body["name"] = "Unrelated change"
        return current, body

    if defect == "gpx":
        line = detail.track[0]
        tracks = iter([detail.track, (line[:2], line[1:])])
        monkeypatch.setattr(remote, "exact_track", lambda _: next(tracks))
    monkeypatch.setattr(remote, "metadata", read)
    with pytest.raises(RuntimeError):
        apply_edit(remote, cache, detail, Proposal.create(detail, DESCRIPTION, [NOTE], {}))
    assert len(remote.payloads) == len(cache.state.pending()) == 1
    assert cache.get_detail(remote.items[1].tour) is None
    assert cache.state.ownership.due(1, signature(detail))


def test_second_read_catches_silent_changes_after_gpx_verification(cache, monkeypatch):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    get = remote.metadata

    def read(tid):
        current, raw = get(tid)
        if remote.calls["gpx"]:
            raw["_embedded"]["surfaces"]["items"][0]["element"] = "sb#gravel"
        return current, raw

    monkeypatch.setattr(remote, "metadata", read)
    with pytest.raises(RuntimeError):
        apply_edit(remote, cache, detail, Proposal.create(detail, "", [NOTE], {}))
    assert not remote.payloads and not cache.state.pending()


def test_rotating_hal_links_do_not_mask_timeline_disagreement(cache, monkeypatch):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    get = remote.metadata

    def read(tid):
        current, raw = get(tid)
        raw["_embedded"]["coordinates"]["_links"] = {
            "self": {"href": str(remote.calls["metadata"])}
        }
        if remote.payloads:
            first, point, last = current.stops
            current = replace(current, stops=(first, replace(point, description="Other"), last))
        return current, raw

    monkeypatch.setattr(remote, "metadata", read)
    with pytest.raises(RuntimeError, match="timeline"):
        apply_edit(remote, cache, detail, Proposal.create(detail, "", [NOTE], {}))
    assert len(remote.payloads) == len(cache.state.pending()) == 1
    assert cache.state.ownership.due(1, signature(detail))


def test_success_response_without_any_remote_change_stays_unverified(cache, monkeypatch):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    monkeypatch.setattr(
        remote, "save_metadata", lambda tid, payload: remote.payloads.append(payload)
    )
    with pytest.raises(RuntimeError, match="did not confirm"):
        apply_edit(remote, cache, detail, Proposal.create(detail, DESCRIPTION, [], {}))
    assert len(remote.payloads) == len(cache.state.pending()) == 1
    assert cache.state.ownership.due(1, signature(detail))


@pytest.mark.parametrize("sent", [False, True])
@pytest.mark.parametrize("undo", [False, True])
def test_interrupted_response_reconciles_after_restart_without_replay(
    tmp_path, monkeypatch, sent, undo
):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    db = tmp_path / "journal-test.db"
    save = remote.save_metadata

    def interrupted(tid, payload):
        assert cache.state.pending()  # The journal must be committed before the network call.
        if sent:
            save(tid, payload)
        raise TimeoutError

    with Cache("tester", path=db) as cache:
        action = None
        if undo:
            detail = apply_edit(remote, cache, detail, proposal)
            (action,) = cache.state.reversible("last")
        monkeypatch.setattr(remote, "save_metadata", interrupted)
        with pytest.raises(TimeoutError):
            apply_edit(remote, cache, detail, proposal, action)
    with Cache("tester", path=db) as reopened:
        (pending,) = reopened.state.pending()
        assert pending.operation == ("unenrich" if undo else "enrich")
        observed = Edit.from_record(pending).check(remote, pending.before, undo)
        assert (observed[0] if observed else None) == (remote.items[1] if sent else None)
        assert len(remote.payloads) == int(undo) + int(sent)


@pytest.mark.parametrize("where", ["description", "waypoint", "revision", "elevation"])
def test_undo_never_discards_intervening_changes(cache, where):
    detail = editable()
    remote = EditorialLibrary({1: detail})
    proposal = Proposal.create(detail, DESCRIPTION, [NOTE], {})
    after = apply_edit(remote, cache, detail, proposal)
    (action,) = cache.state.reversible("last")
    first, point, last = after.stops
    modified = {
        "description": replace(after, description="My description"),
        "waypoint": replace(after, stops=(first, replace(point, description="My notes"), last)),
        "revision": replace(after, tour=replace(after.tour, revision="v3")),
        "elevation": replace(after, elevations=(100, 120, 114)),
    }[where]
    remote.items[1] = modified
    with pytest.raises(RuntimeError):
        apply_edit(remote, cache, modified, proposal, action)
    assert remote.items[1] == modified and len(remote.payloads) == 1 and not cache.state.pending()


def test_preview_never_calls_write_port():
    original = editable()
    remote = EditorialLibrary({1: original})
    with Cache("tester", isolated=True) as db, pytest.raises(RuntimeError, match="Preview"):
        apply_edit(remote, db, original, Proposal.create(original, "", [NOTE], {}))
    assert not remote.calls
