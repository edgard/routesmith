"""Integration of independent naming, route additions, recovery and combined rollback."""

from dataclasses import replace
from unittest.mock import Mock

import pytest

from routesmith import annotations
from routesmith.anchors import Anchor
from routesmith.cache import Cache
from routesmith.geometry import Geometry
from routesmith.komoot import KomootRejectedEdit
from routesmith.models import Decision, Highlight
from routesmith.library import signature
from routesmith.sync import Sync
from tests.test_edits import EditorialLibrary, editable


def configure(sync, monkeypatch, *, rename=False):
    for i, d in sync.remote.items.items():
        name = f"Updated {i}" if rename else d.tour.name
        sync.cache.accept(i, signature(d), Decision(name, "test", (), protected=True))

    def anchors(d, limit):
        return [Anchor(1, "Błonia", "park", Geometry(d.track).stations[1], 0, True, "OSM node/1")]

    def answer(stage, instructions, data, schema):
        if stage == "briefing":
            return {"lead": 0, "details": [0]}
        if stage == "briefing_review":
            return {key: True for key in data["claims"]}
        assert stage == "waypoints" and len(data) == 1
        return {"w1": {"category": "Park", "phrase": 0}}

    model = Mock(side_effect=answer)
    monkeypatch.setattr(sync.ai, "_ask", model)
    monkeypatch.setattr(sync.enricher, "anchors", anchors)
    return model


def test_waypoints_and_renames_are_reversible_without_rebilling(runner, monkeypatch):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    model = configure(sync, monkeypatch, rename=True)
    report = sync.run()
    assert report.renamed == report.enriched == report.descriptions == report.waypoints == 1
    assert remote.items[1].tour.name == "Updated 1"
    assert remote.items[1].stops[1].name == "Błonia"
    assert "Błonia" in remote.items[1].description
    assert remote.items[1].track == first.track
    sync.cache.clear()
    assert sync.run().skipped == 1 and remote.calls["writes"] == 2
    with Cache("tester", path=sync.cache.path, read_only=True) as db:
        preview = Sync(remote, db, sync.enricher, sync.ai).run(rollback="last")
        assert preview.restored == preview.notes_restored == 1
    assert remote.calls["writes"] == 2
    rollback = sync.run(rollback=report.run_id)
    assert rollback.notes_restored == rollback.restored == 1 and not rollback.failed
    assert remote.items[1].tour.name == first.tour.name
    assert remote.items[1].stops == first.stops and not remote.items[1].description
    sync.cache.clear()
    assert sync.run().skipped == 1 and remote.calls["writes"] == 4 and model.call_count == 3


def test_edit_preview_limit_and_cache_isolation(runner, monkeypatch, tmp_path):
    remote = EditorialLibrary({1: editable(), 2: editable(2)})
    sync = runner(remote)
    with Cache("tester", read_only=True, path=tmp_path / "absent") as cache:
        sync.cache = sync.enricher.cache = cache
        model = configure(sync, monkeypatch)
        report = sync.run(limit=1)
        assert report.enriched == report.descriptions == report.waypoints == 1
        assert report.skipped == report.failed == 0 and model.call_count == 3
        assert not cache.path.exists() and not cache.state_path.exists()
        assert not remote.calls["writes"] and not cache.state.pending()


def test_save_timeout_checkpoint_recovered_without_replay(runner, monkeypatch):
    remote = EditorialLibrary({1: editable(), 2: editable(2)})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    send = remote.save_metadata

    def timeout(*args):
        send(*args)
        raise TimeoutError

    with monkeypatch.context() as m:
        m.setattr(remote, "save_metadata", timeout)
        report = sync.run()
        assert report.failed == report.deferred == 1
    assert remote.calls["writes"] == 1 and len(sync.cache.state.pending()) == 1
    again = sync.run()
    assert not again.failed and again.enriched == 1 and remote.calls["writes"] == 2
    assert again.recovered_edits == {report.run_id: 1}
    assert model.call_count == 6 and not sync.cache.state.pending()
    unchanged = sync.run()
    assert unchanged.skipped == 2 and not unchanged.recovered_edits


def test_descriptions_save_first_and_uncertain_waypoint_stops_the_batch(runner, monkeypatch):
    remote = EditorialLibrary({i: editable(i) for i in range(1, 5)})
    sync = runner(remote)
    configure(sync, monkeypatch)
    anchors = sync.enricher.anchors
    monkeypatch.setattr(
        sync.enricher,
        "anchors",
        lambda d, limit: [] if d.tour.id in (2, 4) else anchors(d, limit),
    )
    saved = []
    progress = []
    sync.on_progress = progress.append
    send = remote.save_metadata

    def interrupt_first_stop(tid, payload):
        send(tid, payload)
        saved.append(tid)
        if "path" in payload:
            raise TimeoutError

    monkeypatch.setattr(remote, "save_metadata", interrupt_first_stop)
    result = sync.run()
    assert saved == [2, 4, 1]
    assert all(payload.keys() == {"description"} for payload in remote.payloads[:2])
    assert result.enriched == result.descriptions == 2 and not result.waypoints
    assert result.failed == result.deferred == 1
    assert [item.tour_id for item in sync.cache.state.pending()] == [1]
    assert remote.items[3] == editable(3)
    assert progress[-3:] == [f"Saving tour {i} of 4…" for i in (1, 2, 3)]


@pytest.mark.parametrize("changed", [False, True])
def test_rejected_edit_does_not_stop_unrelated_tours_only_after_full_verification(
    runner, monkeypatch, changed
):
    remote = EditorialLibrary({i: editable(i) for i in range(1, 4)})
    sync = runner(remote)
    configure(sync, monkeypatch)
    send = remote.save_metadata
    attempts = []

    def reject_one(tid, payload):
        attempts.append(tid)
        if tid == 1:
            if changed:
                remote.items[tid] = replace(remote.items[tid], description="Edited elsewhere")
            raise KomootRejectedEdit("Komoot rejected the route update (HTTP 400).")
        send(tid, payload)

    monkeypatch.setattr(remote, "save_metadata", reject_one)
    report = sync.run()
    assert report.failed == 1 and sync.cache.state.ownership.due(1, signature(editable()))
    if changed:
        assert attempts == [1] and report.deferred == 2 and not report.enriched
        assert [p.tour_id for p in sync.cache.state.pending()] == [1]
    else:
        assert attempts == [1, 2, 3] and report.deferred == 0 and report.enriched == 2
        assert not sync.cache.state.pending() and "HTTP 400" in sync.problems[0]
        assert remote.calls["gpx"] == 6 and remote.items[1] == editable()


@pytest.mark.parametrize("applied", [True, False])
@pytest.mark.parametrize("mixed", [False, True])
def test_interrupted_rollback_finishes_original_batch_first(runner, monkeypatch, applied, mixed):
    original = {1: editable(), 2: editable(2)}
    remote = EditorialLibrary(original.copy())
    sync = runner(remote)
    model = configure(sync, monkeypatch, rename=mixed)
    report = sync.run()
    send = remote.save_metadata

    def interrupt(*args):
        if applied:
            send(*args)
        raise KeyboardInterrupt

    with monkeypatch.context() as m:
        m.setattr(remote, "save_metadata", interrupt)
        with pytest.raises(KeyboardInterrupt):
            sync.run(rollback="last")
    assert sync.cache.state.rollback_intent() == report.run_id
    next_run = sync.run()
    assert not next_run.failed
    assert not sync.cache.state.rollback_intent() and not sync.cache.state.pending()
    assert len(remote.payloads) == 4 and model.call_count == 6
    for tid, detail in remote.items.items():
        assert detail.stops == original[tid].stops
        assert not detail.description and detail.tour.name == original[tid].tour.name
    assert sync.run().skipped == 2


def test_manual_description_survives_and_edited_stop_blocks_rollback(runner, monkeypatch):
    d = replace(editable(), description="My private description")
    remote = EditorialLibrary({1: d})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    report = sync.run()
    assert report.enriched == 1 and report.descriptions == 0
    assert d.description == remote.items[1].description
    assert d.description not in str(model.call_args)
    saved = remote.items[1]
    remote.items[1] = replace(
        saved, tour=replace(saved.tour, revision="manual"), description="New note"
    )
    assert sync.run(rollback="last").skipped == 1
    assert sync.run().skipped == 1
    assert remote.items[1].description == "New note" and remote.calls["writes"] == 1


def test_ambiguous_timeline_untouched(runner, monkeypatch):
    remote = EditorialLibrary({1: replace(editable(), timeline_complete=False)})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    assert not sync.run().enriched and not model.called and not remote.calls["writes"]


def _outage(sync, monkeypatch):
    def incomplete(detail, limit):
        sync.enricher.last_error = "no coverage"
        # A partial map response must not authorize even one speculative label.
        return [
            Anchor(1, "Museum", "museum", Geometry(detail.track).stations[1], 0, True, "OSM node/8")
        ]

    monkeypatch.setattr(sync.enricher, "anchors", incomplete)


@pytest.mark.parametrize("interrupted", [False, True])
def test_outage_adds_one_local_briefing_then_refills_only_after_maps_return(
    runner, monkeypatch, interrupted
):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    send = remote.save_metadata

    def timeout(*args):
        send(*args)
        raise TimeoutError

    with monkeypatch.context() as outage:
        _outage(sync, outage)
        if interrupted:
            outage.setattr(remote, "save_metadata", timeout)
        report = sync.run()
        assert report.failed == int(interrupted)
        assert report.map_notes == {1}
        partial = remote.items[1]
        assert "100% asphalt" in partial.description and "Museum" not in partial.description
        assert partial.stops == first.stops and partial.track == first.track
        assert remote.payloads == [{"description": partial.description}]
        assert not model.called
        sync.cache.clear()
        retry = sync.run()
        assert not retry.failed and not retry.enriched and retry.map_notes == {1}
        assert not model.called and not sync.cache.state.pending()
        assert remote.calls["writes"] == 1 and remote.items[1] == partial
        assert remote.calls["nearby"] == 1
        assert sync.cache.state.ownership.due(1, signature(partial))
        assert sync.cache.state.ownership.last(1)["needs_maps"]
        assert sync.cache.state.ownership.last(1)["description"] == partial.description
    recovered = sync.run()
    assert not recovered.failed and not recovered.map_notes
    assert recovered.waypoints == recovered.descriptions == 1 and model.call_count == 3
    assert "Błonia" in remote.items[1].description
    assert not sync.cache.state.ownership.due(1, signature(first))
    assert sync.run().skipped == 1 and remote.calls["writes"] == 2 and model.call_count == 3
    assert sync.run(rollback="last").notes_restored == 1
    assert (
        remote.items[1].description == partial.description and remote.items[1].stops == first.stops
    )
    assert sync.run().skipped == 1 and remote.calls["writes"] == 3


def test_refill_never_replaces_useful_local_copy_with_bare_stats(runner, monkeypatch):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    with monkeypatch.context() as outage:
        _outage(sync, outage)
        assert sync.run().descriptions == 1
    partial = remote.items[1]
    sync.enricher.last_error = ""
    model.side_effect = [
        {"w1": {"category": "Park", "phrase": 0}},
        {"lead": 0, "details": [0]},
        {"detail_0": False},
    ]
    report = sync.run()
    assert not report.failed and report.waypoints == 1
    assert not report.descriptions and remote.items[1].description == partial.description
    assert not sync.cache.state.ownership.due(1, signature(first))


@pytest.mark.parametrize("existing", ["", "My handwritten route notes"])
def test_outage_skips_bare_stats_or_manual_notes_without_marking_complete(
    runner, monkeypatch, existing
):
    first = replace(editable(), surface_shares=(), description=existing)
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    with monkeypatch.context() as outage:
        _outage(sync, outage)
        report = sync.run()
        assert not report.failed and report.map_notes == {1}
        assert remote.items[1] == first and not remote.calls["writes"] and not model.called
        assert sync.cache.state.ownership.due(1, signature(first))
    assert sync.run().waypoints == 1
    if existing:
        assert remote.items[1].description == existing


def test_refill_preserves_handwritten_replacement_and_stops_retrying_without_candidates(
    runner, monkeypatch
):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    with monkeypatch.context() as outage:
        _outage(sync, outage)
        assert sync.run().descriptions == 1
    partial = remote.items[1]
    edited = replace(partial, tour=replace(partial.tour, revision="outside"), description="My note")
    remote.items[1] = edited
    lookup = Mock(return_value=[])
    monkeypatch.setattr(sync.enricher, "anchors", lookup)
    assert sync.run().skipped == 1
    assert not sync.cache.state.ownership.due(1, signature(first))
    assert sync.run().skipped == 1 and lookup.call_count == 1
    assert remote.items[1] == edited and remote.calls["writes"] == 1 and not model.called


@pytest.mark.parametrize("manual", ["", "New handwritten directions"])
def test_refill_adds_waypoints_without_restoring_a_manually_edited_briefing(
    runner, monkeypatch, manual
):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    with monkeypatch.context() as outage:
        _outage(sync, outage)
        assert sync.run().descriptions == 1
    partial = remote.items[1]
    remote.items[1] = replace(
        partial, tour=replace(partial.tour, revision="outside"), description=manual
    )
    sync.enricher.last_error = ""
    report = sync.run()
    assert not report.failed and report.waypoints == 1
    assert not report.descriptions and remote.items[1].description == manual
    assert model.call_count == 1 and model.call_args.args[0] == "waypoints"


def test_outage_can_add_confirmed_highlight_without_repeating_discovery(runner, monkeypatch):
    first = replace(editable(), description="Private note")
    # Leave room for both the confirmed Highlight and a later map-based stop.
    points = tuple((lat * 6, lon) for lat, lon in first.track[0])
    first = replace(
        first,
        track=(points,),
        tour=replace(first.tour, distance_m=13344),
        stops=tuple(replace(s, location=points[s.index]) for s in first.stops),
    )
    remote = EditorialLibrary({1: first})
    remote.highlights["hlp:7"] = Highlight("Łąki", first.stops[1].location, "highlight_point")
    matches = Mock(return_value=remote.highlights)
    monkeypatch.setattr(remote, "nearby", matches)
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    _outage(sync, monkeypatch)
    report = sync.run()
    assert report.links == 1 and not report.failed and report.map_notes == {1}
    after = remote.items[1]
    assert after.stops[1].reference == "hlp:7" and after.description == first.description
    sync.cache.clear()
    assert not sync.run().enriched and matches.call_count == 1
    assert remote.calls["writes"] == 1 and not model.called
    assert sync.run(rollback="last:waypoints").notes_restored == 1
    assert remote.items[1].stops == first.stops
    assert sync.run().skipped == 1 and remote.calls["writes"] == 2
    assert not sync.cache.state.ownership.due(1, signature(first))


def test_malformed_model_answer_cannot_publish_partial_notes(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)

    with monkeypatch.context() as m:
        m.setattr(annotations.annotation_ai, "compose", lambda *args: [])
        assert sync.run().failed == 1 and not model.called
    assert not remote.calls["writes"]
    assert sync.run().enriched == 1


def test_manual_timeline_only_entry_blocks_full_save(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    configure(sync, monkeypatch)
    original = remote.metadata

    def metadata(i):
        d, body = original(i)
        body["path"][0].pop("description", None)
        return d, body

    old = remote.items[1]
    remote.items[1] = replace(
        old, stops=(replace(old.stops[0], description="protected"), *old.stops[1:])
    )
    monkeypatch.setattr(remote, "metadata", metadata)
    assert sync.run().failed == 1 and not remote.calls["writes"]


def test_drift_in_protected_timeline_blocks_further_edits(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    configure(sync, monkeypatch)
    original = remote.metadata

    def metadata(i):
        d, body = original(i)
        if i == 1 and remote.payloads:
            d = replace(d, stops=(replace(d.stops[0], name="changed"), *d.stops[1:]))
        return d, body

    monkeypatch.setattr(remote, "metadata", metadata)
    assert sync.run().failed == 1 and sync.cache.state.pending()
    remote.items[2] = editable(2)
    remote.items[3] = replace(
        remote.items[1], tour=replace(remote.items[1].tour, id=3, name="Peak 3")
    )
    original_anchors = sync.enricher.anchors
    monkeypatch.setattr(
        sync.enricher,
        "anchors",
        lambda d, limit: [] if d.tour.id == 3 else original_anchors(d, limit),
    )
    for i in [2, 3]:
        sync.cache.accept(
            i, signature(remote.items[i]), Decision(f"Peak {i}", "test", (), protected=True)
        )
    again = sync.run()
    assert again.failed == 1 and again.enriched == 1 and again.deleted == 0
    assert not again.recovered_edits
    assert len(remote.payloads) == 2 and sync.cache.state.pending()[0].tour_id == 1


def test_changed_geometry_does_not_silently_keep_old_distances(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    configure(sync, monkeypatch)
    assert sync.run().enriched == 1
    old = remote.items[1]
    points = tuple((lat * 2, lon) for lat, lon in old.track[0])
    new = replace(
        old,
        tour=replace(old.tour, revision="v4", distance_m=4448),
        track=(points,),
        stops=tuple(replace(s, location=points[s.index]) for s in old.stops),
    )
    remote.items[1] = new
    configure(sync, monkeypatch)
    result = sync.run()
    assert result.enriched == 1 and not result.failed
    assert "4.4 km" in remote.items[1].description
    assert remote.items[1].description != old.description
    assert remote.items[1].stops[1].description == old.stops[1].description == ""
    assert len(remote.payloads) == 2


def test_name_only_pin_round_trip_and_personal_note_protection(runner, monkeypatch):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    configure(sync, monkeypatch)
    assert sync.run().waypoints == 1
    saved = remote.items[1]
    pin = saved.stops[1]
    assert pin.name == "Błonia" and not pin.description
    assert "description" not in remote.payloads[-1]["path"][1]
    assert sync.cache.state.ownership.last(1)["marks"][0]["description"] == ""
    moved = replace(saved, stops=(replace(pin, index=2),))
    assert not annotations._available(moved, sync.cache.state.ownership.last(1))[1]
    manual = replace(pin, description="Meet up here")
    remote.items[1] = replace(
        saved,
        tour=replace(saved.tour, revision="personal"),
        stops=(saved.stops[0], manual, saved.stops[-1]),
    )
    monkeypatch.setattr(sync.enricher, "anchors", lambda d, limit: [])
    with sync.cache.state.db:
        sync.cache.state.db.execute("UPDATE field_ownership SET policy=0")
    assert not sync.run().failed
    assert remote.items[1].stops[1] == manual


def test_generated_filler_is_removed_and_cultural_context_is_retained():
    bridge = Anchor(1, "Most", "bridge", 500, 5, False, "OSM way/1")
    generic = annotations.Annotation(1, "Near Most", "", "Info")
    assert annotations._pin(bridge, generic) is None
    enriched = replace(bridge, wikidata="Q123", fact="The bridge spans Dunajec.")
    note = replace(generic, description=enriched.fact)
    assert annotations._pin(enriched, note) == note
    service = replace(bridge, name="Shop", category="convenience")
    label = replace(generic, name="Near Shop", description="")
    assert annotations._pin(service, label) == label


def test_verified_full_undo_allows_the_previous_pin_batch_to_be_undone(runner, monkeypatch):
    first = editable()
    remote = EditorialLibrary({1: first})
    sync = runner(remote)
    configure(sync, monkeypatch)
    original = sync.run()
    assert original.waypoints == 1
    after_first = remote.items[1]
    get = sync.enricher.anchors
    monkeypatch.setattr(
        sync.enricher,
        "anchors",
        lambda d, limit: [replace(a, name="Planty") for a in get(d, limit)],
    )

    with sync.cache.state.db:
        sync.cache.state.db.execute("UPDATE field_ownership SET policy=0")
    update = sync.run()
    assert update.waypoints == 1 and not update.failed
    assert remote.items[1].stops[1].name == "Planty"
    assert sync.run(rollback=update.run_id).notes_restored == 1
    assert remote.items[1].stops == after_first.stops
    assert sync.run(rollback=original.run_id).notes_restored == 1
    assert remote.items[1].stops == first.stops and remote.items[1].track == first.track
