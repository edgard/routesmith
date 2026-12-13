"""Verify scoped undo and automatic maintenance through the complete offline sync."""

import time
from dataclasses import replace
from itertools import permutations

import pytest

from routesmith.anchors import eligible
from routesmith.cache import Cache
from routesmith.komoot import path_digest
from routesmith.models import Decision, Evidence
from routesmith.library import signature
from routesmith.sync import Sync
from tests.test_edit_sync import configure
from tests.test_edits import EditorialLibrary, _body, editable

FIELDS = ("titles", "descriptions", "waypoints")


def _assert_fields(original, enriched, current, undone):
    """Only the requested metadata and the revision may have changed."""
    shape = original if "waypoints" in undone else enriched
    title = original if "titles" in undone else enriched
    description = original if "descriptions" in undone else enriched
    assert current == replace(
        shape,
        tour=replace(title.tour, revision=current.tour.revision),
        description=description.description,
    )


@pytest.mark.parametrize("order", list(permutations(FIELDS)))
def test_three_independent_undos_survive_intervening_sync_and_cache_clear(
    runner, monkeypatch, order
):
    original = editable()
    untouched = editable(2)
    remote = EditorialLibrary({1: original, 2: untouched})
    sync = runner(remote)
    model = configure(sync, monkeypatch, rename=True)
    initial = sync.run(limit=1)
    assert initial.renamed == initial.enriched == 1
    enriched = remote.items[1]
    undone = set()
    for field in order:
        sync.cache.clear()
        report = sync.run(rollback=f"last:{field}")
        assert report.restored == int(field == "titles")
        assert report.notes_restored == int(field != "titles")
        assert not report.failed and not sync.cache.state.pending()
        undone.add(field)
        _assert_fields(original, enriched, remote.items[1], undone)
        assert remote.items[2] == untouched
        assert sync.run(limit=1).skipped == 1
        assert model.call_count == 3 and remote.calls["writes"] == 2 + len(undone)
    with pytest.raises(RuntimeError, match="already restored"):
        sync.run(rollback=initial.run_id)


@pytest.mark.parametrize("field", FIELDS)
@pytest.mark.parametrize("applied", [False, True])
@pytest.mark.parametrize("explicit", [False, True])
def test_interrupted_undo_resumes_only_original_scope_for_whole_batch(
    runner, monkeypatch, field, applied, explicit
):
    original = {1: editable(), 2: editable(2)}
    remote = EditorialLibrary(original.copy())
    sync = runner(remote)
    model = configure(sync, monkeypatch, rename=True)
    initial = sync.run()
    assert initial.renamed == initial.enriched == 2
    enriched = remote.items.copy()
    method = "rename" if field == "titles" else "save_metadata"
    save = getattr(remote, method)

    def interrupt(*args):
        if applied:
            save(*args)
        raise KeyboardInterrupt

    with monkeypatch.context() as m:
        m.setattr(remote, method, interrupt)
        with pytest.raises(KeyboardInterrupt):
            sync.run(rollback=f"last:{field}")
    assert len(sync.cache.state.pending()) == 1
    sync.cache.clear()
    recovered = sync.run(rollback=f"last:{field}" if explicit else None)
    assert not recovered.failed and not sync.cache.state.pending()
    assert sync.cache.state.rollback_intent() is None
    for i, current in remote.items.items():
        _assert_fields(original[i], enriched[i], current, {field})
    assert remote.calls["writes"] == 6 and model.call_count == 6
    assert sync.run().skipped == 2 and remote.calls["writes"] == 6
    remaining = sync.run(rollback=initial.run_id)
    assert not remaining.failed
    for i, current in remote.items.items():
        _assert_fields(original[i], enriched[i], current, set(FIELDS))


@pytest.mark.parametrize("field", FIELDS)
def test_scoped_preview_and_apply_skip_a_concurrently_edited_tour(runner, monkeypatch, field):
    original = editable()
    remote = EditorialLibrary({1: original, 2: editable(2)})
    sync = runner(remote)
    model = configure(sync, monkeypatch, rename=True)
    assert sync.run().enriched == 2
    changed = remote.items[2]
    remote.items[2] = replace(
        changed, tour=replace(changed.tour, revision="outside"), description="Manual change"
    )
    before = remote.items.copy()
    actions = sync.cache.state.reversible("last")
    with Cache("tester", read_only=True, path=sync.cache.path) as cache:
        preview = Sync(remote, cache, sync.enricher, sync.ai).run(rollback=f"last:{field}")
        assert preview.skipped == preview.notes_restored + preview.restored == 1
    assert remote.items == before and remote.calls["writes"] == 4
    assert sync.cache.state.reversible("last") == actions
    assert not sync.cache.state.rollback_intent()
    report = sync.run(rollback=f"last:{field}")
    assert report.skipped == report.notes_restored + report.restored == 1
    _assert_fields(original, before[1], remote.items[1], {field})
    assert remote.items[2] == before[2]
    assert remote.calls["writes"] == 5 and model.call_count == 6


def _keep_title(sync, monkeypatch):
    # A forced recheck also includes the title. Keep this independent of copy generation.
    peak = Evidence("e1", "waypoint", "Peak 1", "Komoot")
    decision = Decision(peak.value, "Named destination", (peak,))
    monkeypatch.setattr(sync.ai, "candidates", lambda *args, **kwargs: [decision])


def _lengthen(detail):
    track = tuple((lat * 2, lon) for lat, lon in detail.track[0])
    changed = replace(
        detail,
        tour=replace(detail.tour, revision="outside", distance_m=4448),
        track=(track,),
        stops=tuple(replace(s, location=track[s.index]) for s in detail.stops),
    )
    return replace(changed, path_digest=path_digest(_body(changed)))


@pytest.mark.parametrize("field", ["descriptions", "waypoints"])
@pytest.mark.parametrize("resume", ["force", "geometry"])
def test_partial_undo_suppresses_recreation_even_after_expiry_until_resume(
    runner, monkeypatch, field, resume
):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    assert sync.run().enriched == 1
    before = remote.items[1]
    assert sync.run(rollback=f"last:{field}").notes_restored == 1
    undone = remote.items[1]
    sync.cache.clear()
    now = time.time() + 45 * 86400
    monkeypatch.setattr(time, "time", lambda: now)
    assert sync.run().skipped == 1
    assert remote.items[1] == undone and model.call_count == 3 and remote.calls["writes"] == 2
    if resume == "geometry":
        remote.items[1] = _lengthen(undone)
    _keep_title(sync, monkeypatch)
    restored = sync.run(force=resume == "force")
    assert restored.enriched == 1 and not restored.failed and not restored.renamed
    current = remote.items[1]
    assert current.stops[1].name == before.stops[1].name and "Błonia" in current.description
    assert ("4.4 km" if resume == "geometry" else "2.2 km") in current.description
    assert not sync.cache.state.ownership.last(1)["paused"]
    assert sync.run().skipped == 1 and remote.calls["writes"] == 3


@pytest.mark.parametrize("manual", ["description", "stop", "both"])
def test_forced_reassessment_only_replaces_exact_generated_fields(runner, monkeypatch, manual):
    original = editable()
    unrelated = editable(2)
    remote = EditorialLibrary({1: original, 2: unrelated})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    assert sync.run(limit=1).enriched == 1
    current = _lengthen(remote.items[1])
    modified = current
    if manual in ("description", "both"):
        modified = replace(modified, description="My private packing list")
    if manual in ("stop", "both"):
        first, stop, last = current.stops
        modified = replace(
            modified, stops=(first, replace(stop, description="My handwritten note"), last)
        )
    modified = replace(modified, path_digest=path_digest(_body(modified)))
    remote.items[1] = modified
    _keep_title(sync, monkeypatch)
    # Simulate fresh evidence for a renamed park. A change of distance alone
    # no longer makes a verified waypoint note stale. Preserve protected stops.
    anchors = sync.enricher.anchors
    monkeypatch.setattr(
        sync.enricher,
        "anchors",
        lambda d, limit: [replace(a, name="New Park") for a in anchors(d, limit)]
        if eligible(d)
        else [],
    )
    sync.cache.clear()
    report = sync.run(limit=1, force=True)
    assert not report.failed and not report.renamed and not report.deleted
    assert report.enriched == int(manual != "both")
    after = remote.items[1]
    if manual in ("description", "both"):
        assert after.description == modified.description
    else:
        assert "4.4 km" in after.description and remote.payloads[-1].keys() == {"description"}
    if manual in ("stop", "both"):
        assert after.stops == modified.stops
    else:
        assert after.stops[1].reference == current.stops[1].reference
        assert after.stops[1].name == "New Park"
        assert after.stops[1].description == ""
        assert after.stops[0] == modified.stops[0] and after.stops[-1] == modified.stops[-1]
    assert after.track == current.track and remote.items[2] == unrelated
    assert "private packing list" not in str(model.call_args_list)
    assert "handwritten note" not in str(model.call_args_list)
    assert sync.run(limit=1).skipped == 1
    assert remote.calls["writes"] == (1 if manual == "both" else 2)


def test_thirty_day_refresh_renews_unchanged_fields_then_retires_stale_label(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    assert sync.run().enriched == 1
    generated = remote.items[1]
    now = time.time() + 31 * 86400
    monkeypatch.setattr(time, "time", lambda: now)
    assert sync.cache.state.ownership.due(1, signature(generated))
    assert sync.run().skipped == 1 and remote.items[1] == generated
    assert not sync.cache.state.ownership.due(1, signature(generated))
    calls = model.call_count
    assert sync.run().skipped == 1 and model.call_count == calls and remote.calls["writes"] == 1

    now += 31 * 86400

    def offline(detail, limit):
        sync.enricher.last_error = "missing coverage"
        return []

    monkeypatch.setattr(sync.enricher, "anchors", offline)
    outage = sync.run()
    assert not outage.failed and outage.map_notes == {1} and remote.items[1] == generated
    assert model.call_count == calls and remote.calls["writes"] == 1
    assert sync.cache.state.ownership.due(1, signature(generated))
    sync.enricher.last_error = ""
    monkeypatch.setattr(sync.enricher, "anchors", lambda d, limit: [])
    refreshed = sync.run()
    assert refreshed.retired == refreshed.descriptions == 1 and not refreshed.failed
    current = remote.items[1]
    assert "Błonia" not in current.description and current.stops == editable().stops
    assert current.track == generated.track
    assert sync.run(rollback="last:waypoints").notes_restored == 1
    assert remote.items[1].stops == generated.stops
    assert remote.items[1].description == current.description
    assert sync.run().skipped == 1 and remote.calls["writes"] == 3


def test_monthly_refresh_preserves_accepted_icon_without_resampling_ai(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    assert sync.run().waypoints == 1
    original = remote.items[1]
    model.reset_mock()
    future = time.time() + 32 * 86400
    monkeypatch.setattr(time, "time", lambda: future)
    model.side_effect = AssertionError("Must not reselect an equally accurate icon")
    report = sync.run()
    assert report.skipped == 1 and not report.failed
    assert remote.items[1] == original and not model.call_count


def test_cultural_lookup_outage_keeps_existing_note_and_retries(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)
    model = configure(sync, monkeypatch)
    source = sync.enricher.anchors

    def anchors(d, limit):
        return [
            replace(a, wikidata="Q123", fact="Wikidata dates its origins to 1650.")
            for a in source(d, limit)
        ]

    monkeypatch.setattr(sync.enricher, "anchors", anchors)
    assert sync.run().enriched == 1
    original = remote.items[1]
    assert "1650" in original.stops[1].description
    future = time.time() + 32 * 86400
    monkeypatch.setattr(time, "time", lambda: future)
    model.reset_mock()
    monkeypatch.setattr(sync.enricher, "anchors", source)
    sync.enricher.culture_unavailable = True
    report = sync.run()
    assert report.map_notes == {1} and not report.enriched and not report.failed
    assert sync.cache.state.ownership.due(1, signature(original))
    assert remote.items[1] == original and not model.call_count
