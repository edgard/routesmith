"""Simulate reads, interruptions, and remote changes against the real sync engine."""

import json
from contextlib import closing
from dataclasses import replace
from unittest.mock import Mock

import pytest

from routesmith.ai import NamingError
from routesmith.cache import Cache
from routesmith.enrichment import MapUnavailable
from routesmith.models import Decision, Detail, Evidence, Highlight, Tour
from routesmith.library import signature
from routesmith.sync import Sync
from scripts.benchmark import Library, OfflineMaps, Replay


def route(tid: int, name: str = "Planned route", offset: float = 0.0) -> Detail:
    return Detail(
        Tour(tid, name, "racebike", "v1", 2000, "private"),
        (((0.0, offset), (0.01, offset), (0.02, offset)),),
        waypoints=(f"Peak {tid}",),
    )


def test_sync_and_reuse(runner):
    remote = Library({2: route(2), 10: route(10), 3: route(3, offset=0.1)})
    sync = runner(remote)
    report = sync.run()
    assert report.deleted == 1 and report.renamed == 2 and not report.failed
    assert {10, 3} == remote.items.keys()
    assert {d.tour.name for d in remote.items.values()} == {"Peak 10", "Peak 3"}
    assert sync.ai.usage.requests == 6 and not sync.cache.state.pending()
    before = sync.cache.db.total_changes
    remote.calls.clear()
    assert sync.run().skipped == 2
    assert remote.calls == {"listings": 1}
    assert sync.ai.usage.requests == 6 and sync.cache.db.total_changes == before


def test_interrupted_planning_resumes_without_repeat_billing(runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2, offset=0.1)})
    sync = runner(remote)
    first = remote.items[2]
    with monkeypatch.context() as m:
        candidates = sync.ai.candidates

        def interrupted(*args, **kwargs):
            if sync.ai.usage.requests:
                raise KeyboardInterrupt
            return candidates(*args, **kwargs)

        m.setattr(sync.ai, "candidates", interrupted)
        with pytest.raises(KeyboardInterrupt):
            sync.run()
    assert sync.ai.usage.requests == 3 and not remote.calls["writes"]
    assert sync.cache.state.accepted(2, signature(first)) is None
    assert sync.cache.draft(first.tour, signature(first)) is not None
    assert sync.run().renamed == 2 and sync.ai.usage.requests == 6
    assert sync.cache.draft(first.tour, signature(first)) is None


def test_rename_failure_preserves_accepted_title(runner, monkeypatch):
    remote = Library({1: route(1)})
    sync = runner(remote)
    sync.run()
    remote.items[1] = route(1, "Manual edit")
    with monkeypatch.context() as m:
        m.setattr(remote, "rename", lambda *_: False)
        assert sync.run().failed == 1
    assert sync.run().renamed == 1 and sync.ai.usage.requests == 3
    assert remote.items[1].tour.name == "Peak 1"


def test_restores_accepted_title_then_reassesses_changed_geometry(runner):
    remote = Library({2: route(2)})
    sync = runner(remote)
    sync.run()
    remote.items[2] = route(2, "My new name")
    assert sync.run().renamed == 1
    assert remote.items[2].tour.name == "Peak 2" and sync.ai.usage.requests == 3
    remote.items[2] = replace(route(2, offset=0.02), waypoints=("Forest",))
    assert sync.run().renamed == 1
    assert remote.items[2].tour.name == "Forest" and sync.ai.usage.requests == 6
    sync.run(force=True)
    assert sync.ai.usage.requests == 9


def test_limit_targets_only_keeps_full_library(runner):
    remote = Library({2: route(2), 3: route(3, "Peak 2", 0.1), 5: route(5, offset=0.2)})
    sync = runner(remote)
    result = sync.run(limit=1)
    assert (result.total, result.selected, result.renamed) == (3, 1, 1)
    assert remote.items[2].tour.name == "Tour of Peak 2"
    assert remote.items[3].tour.name == "Peak 2"
    assert sync.cache.get_detail(remote.items[5].tour) is not None
    remote.items[8] = route(8)
    report = sync.run(limit=1)
    assert report.deleted == 1 and remote.items.keys() == {3, 5, 8}


def test_library_title_conflict_reassessed(runner):
    remote = Library({10: route(10)})
    sync = runner(remote)
    sync.run()
    remote.items[8] = route(8, "PEAK-10", 2.0)
    assert sync.run().renamed == 1
    assert sync.ai.usage.requests == 6
    assert remote.items[10].tour.name == "Peak 10"
    assert remote.items[8].tour.name == "Peak 8"


def test_failed_forced_refresh_retries(runner, monkeypatch):
    remote = Library({10: route(10)})
    sync = runner(remote)
    sync.run()
    with monkeypatch.context() as m:
        m.setattr(sync.ai, "candidates", Mock(side_effect=NamingError("model offline")))
        assert sync.run(force=True).failed == 1
    assert remote.calls["writes"] == 1
    sync.run()
    assert sync.ai.usage.requests == 6


def test_partial_title_failure_retries_only_the_unresolved_route(runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2, offset=0.1)})
    sync = runner(remote)
    messages = []
    sync.log = messages.append
    generate = sync.ai.candidates

    def generate_one(facts, *args, **kwargs):
        if any(f.value == "Peak 2" for f in facts):
            raise NamingError("No grounded title")
        return generate(facts, *args, **kwargs)

    with monkeypatch.context() as patch:
        patch.setattr(sync.ai, "candidates", generate_one)
        first = sync.run()
    assert first.failed == first.renamed == 1
    assert any("1 tour keeps its title" in message and "retry" in message for message in messages)
    assert remote.items[2].tour.name == "Planned route"
    assert remote.items[1].tour.name == "Peak 1"
    second = sync.run()
    assert not second.failed and second.skipped == second.renamed == 1
    assert sync.ai.usage.requests == 6
    assert remote.items[2].tour.name == "Peak 2"
    assert sync.run().skipped == 2 and sync.ai.usage.requests == 6


def test_outage_and_only_unusable_highlight_wait_for_maps_without_calling_ai(runner, monkeypatch):
    item = replace(route(1), waypoints=(), highlights=("hlp:1",))
    sync = runner(Library({1: item}))
    monkeypatch.setattr(sync.enricher, "highlight", lambda _: Highlight("River: East bank"))
    monkeypatch.setattr(
        sync.enricher, "_fetch", Mock(side_effect=MapUnavailable("Overpass timed out"))
    )
    report = sync.run()
    assert report.map_titles == {1} and not report.failed and not sync.problems
    assert not sync.ai.usage.requests and not report.renamed


def test_missing_map_title_retries_on_next_run_and_reuses_paid_draft(runner, monkeypatch):
    detail = replace(route(1), waypoints=())
    remote = Library({1: detail})
    sync = runner(remote)
    key = signature(detail)
    name = "Łąki"
    place = Evidence("e1", "place", name, "OSM", category="village", feature_id="OSM node/1")
    sync.cache.stage(detail.tour, key, [Decision(name, "A nearby village", (place,))])
    node = {
        "type": "node",
        "id": 1,
        "lat": 0.01,
        "lon": 0,
        "tags": {"name": name, "place": "village"},
    }
    fetch = Mock(side_effect=[MapUnavailable("Overpass timed out"), {"elements": [node]}])
    monkeypatch.setattr(sync.enricher, "_fetch", fetch)
    first = sync.run()
    assert first.map_titles == {1} and not first.failed and not first.map_notes
    assert sync.cache.draft(detail.tour, key) and not remote.calls["writes"]
    second = sync.run()
    assert not second.awaiting_maps and second.renamed == 1 and not second.failed
    assert remote.items[1].tour.name == name and not sync.cache.draft(detail.tour, key)
    assert sync.run().skipped == 1 and remote.calls["writes"] == 1
    assert not sync.ai.usage.requests and fetch.call_count == 2


def test_distinct_gpx_boundaries_even_if_embedded_geometry_identical(runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2), 3: route(3)})
    line = remote.items[1].track[0]
    monkeypatch.setattr(
        remote, "exact_track", lambda tid: (line[:2], line[1:]) if tid == 3 else (line,)
    )
    report = runner(remote).run()
    assert report.deleted == 1 and report.similar == 1
    assert remote.items.keys() == {2, 3}


@pytest.mark.parametrize(
    "failure", ["changed", "different-gpx", "mismatched-exports", "stale", "partial"]
)
def test_verify_before_deletion(failure, runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2)})
    sync = runner(remote)
    if failure == "changed":
        monkeypatch.setattr(
            remote,
            "detail",
            Mock(
                side_effect=[
                    route(1),
                    route(2),
                    route(1),
                    route(2),
                    route(1),
                    route(2),
                    route(1, offset=1.0),
                    route(2),
                ]
            ),
        )
    if failure == "mismatched-exports":
        # Identical exports of the wrong track must never authorize deletion.
        monkeypatch.setattr(remote, "exact_track", lambda _: route(1, offset=0.1).track)
    if failure == "different-gpx":
        monkeypatch.setattr(
            remote,
            "exact_track",
            Mock(
                side_effect=[
                    route(1).track,
                    route(1).track,
                    route(1).track,
                    route(1, offset=1.0).track,
                ]
            ),
        )
    if failure == "stale":
        sync.cache.put_detail(route(1))
        remote.items[1] = route(1, offset=1.0)
        monkeypatch.setattr(remote, "exact_track", lambda _: route(1).track)
    if failure == "partial":
        remote.items[3] = replace(route(3), track=())
    report = sync.run(limit=1)
    assert report.failed and report.deleted == 0
    assert not remote.calls["writes"]


@pytest.mark.parametrize("metadata", [{"distance_m": 2900}, {"visibility": "public"}])
def test_inconsistent_listing_refetches_and_stops_before_writing(metadata, runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2)})
    sync = runner(remote)
    sync.cache.put_detail(remote.items[1])
    stale = replace(remote.items[1].tour, **metadata)
    monkeypatch.setattr(remote, "discover", lambda: [stale, remote.items[2].tour])
    report = sync.run()
    assert report.failed == 1 and remote.calls["reads"] == 2
    assert not remote.calls["writes"] and not sync.ai.usage.requests


def test_listing_changes_during_analysis(runner, monkeypatch):
    remote = Library({1: route(1)})
    monkeypatch.setattr(remote, "discover", Mock(side_effect=[[route(1).tour], []]))
    with pytest.raises(RuntimeError, match="library changed"):
        runner(remote).run()
    assert not remote.calls["writes"]


def test_delete_declined_is_never_counted(runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2)})
    sync = runner(remote)
    with monkeypatch.context() as m:
        m.setattr(remote, "delete", lambda _: False)
        result = sync.run(limit=1)
    assert result.failed == 1 and not result.deleted and len(remote.items) == 2
    assert len(sync.cache.state.pending()) == 1
    # The next run reconciles and rechecks, even after clearing disposable data.
    sync.cache.clear()
    assert len(sync.cache.state.pending()) == 1
    remote.items[2] = route(2, offset=0.1)
    assert not sync.run().deleted
    assert len(remote.items) == 2 and not sync.cache.state.pending()


@pytest.mark.parametrize("operation", ["rename", "delete"])
def test_interrupted_after_write_recovers_without_replay(operation, runner, monkeypatch):
    remote = Library({1: route(1), 2: route(2)})
    sync = runner(remote)
    original = getattr(remote, operation)

    def interrupted(*args):
        original(*args)
        raise KeyboardInterrupt

    if operation == "rename":
        remote.items[2] = route(2, offset=0.1)
    else:
        keeper = replace(route(2), tour=replace(route(2).tour, name="Peak 2"))
        remote.items[2] = keeper
        sync.cache.accept(
            2,
            signature(keeper),
            Decision("Peak 2", "Known", (Evidence("e1", "waypoint", "Peak 2", "Komoot"),)),
        )
    with monkeypatch.context() as m:
        m.setattr(remote, operation, interrupted)
        with pytest.raises(KeyboardInterrupt):
            sync.run(limit=1)
    assert len(sync.cache.state.pending()) == 1
    before = sync.ai.usage.requests
    with Cache("tester", read_only=True, path=sync.cache.path) as preview:
        assert len(preview.state.pending()) == 1
    result = sync.run(limit=1)
    assert not result.failed and not sync.cache.state.pending()
    assert remote.calls["writes"] == 1 and sync.ai.usage.requests == before


def test_unconfirmed_rename_does_not_save_proposal(runner, monkeypatch):
    remote = Library({1: route(1)})
    sync = runner(remote)
    monkeypatch.setattr(remote, "rename", lambda *_: True)
    report = sync.run()
    assert report.failed == 1 and not report.renamed
    assert sync.cache.state.accepted(1, signature(remote.items[1])) is None


def test_read_only_sync_plans_changes_without_writing_to_disk_or_komoot(tmp_path):
    path = tmp_path / "empty" / "test.db"
    remote = Library({1: route(1), 2: route(2)})
    with Cache("tester", path=path, read_only=True) as db, closing(Replay()) as ai:
        with closing(OfflineMaps(db, lambda _: Highlight(""))) as maps:
            maps.reverse = ""
            report = Sync(remote, db, maps, ai).run()
            assert (report.renamed, report.deleted) == (1, 1)
    assert not path.parent.exists() and not remote.calls["writes"]


def test_account_isolation_and_lock(tmp_path):
    path = tmp_path / "cache.db"
    with Cache("a", path=path) as db:
        db.put_detail(route(1))
        db.put_geo("key", "secret")
        with pytest.raises(RuntimeError, match="Another"):
            Cache("b", path=path)
    before = path.read_bytes()
    with Cache("a", path=path, read_only=True) as preview:
        assert preview.get_detail(route(1).tour) == route(1)
        preview.clear()
    assert path.read_bytes() == before
    with Cache("b", path=path) as db:
        assert db.get_detail(route(1).tour) is None and db.get_geo("key") is None


def test_temporary_duplicate_does_not_change_accepted_title(runner):
    remote = Library({10: route(10)})
    sync = runner(remote)
    sync.run()
    remote.items[3] = route(3, "Peak 10")
    before = sync.ai.usage.requests
    report = sync.run()
    assert report.deleted == 1 and not report.renamed
    assert sync.ai.usage.requests == before


def test_reconcile_externally_removed_tours(runner):
    remote = Library({4: route(4)})
    sync = runner(remote)
    lost = route(1)
    proposal = sync.ai.candidates([Evidence("e1", "waypoint", "Oak", "Komoot")], [], set())[0]
    state = sync.cache.state
    seq = state.plan([(lost.tour, signature(lost), proposal, None)])[lost.tour.id]
    state.guard_rename(seq, lost)
    state.begin_delete(route(2).tour, signature(lost), keeper=3)
    report = sync.run()
    assert not report.failed and not sync.cache.state.pending()


def test_reconcile_visibility_mismatch(runner):
    remote = Library({1: route(1)})
    sync = runner(remote)
    old = remote.items[1]
    proposal = sync.ai.candidates([Evidence("e1", "waypoint", "Oak", "Komoot")], [], set())[0]
    state = sync.cache.state
    seq = state.plan([(old.tour, signature(old), proposal, None)])[old.tour.id]
    state.guard_rename(seq, old)
    remote.items[1] = replace(old, tour=replace(old.tour, name=proposal.title, visibility="public"))
    with pytest.raises(RuntimeError, match="Visibility changed"):
        sync.run()
    assert not sync.cache.state.accepted(1, signature(old)) and not remote.calls["writes"]


def test_missing_rename_digest_prevents_recovery_and_further_writes(runner):
    detail = route(1)
    remote = Library({1: detail})
    sync = runner(remote)
    state = sync.cache.state
    proposal = Decision("Peak 1", "Verified place", ())
    seq = state.plan([(detail.tour, signature(detail), proposal, None)])[1]
    state.guard_rename(seq, detail)
    with state.db:
        state.db.execute("DELETE FROM rename_checks WHERE seq=?", (seq,))
    remote.items[1] = replace(detail, tour=replace(detail.tour, name=proposal.title))
    assert sync.run().failed == 1
    assert [row.seq for row in state.pending()] == [seq]
    assert not state.owner(1) and not remote.calls["writes"]


@pytest.mark.parametrize("defect", ["json", "stops", "fields", "geometry"])
def test_damaged_detail_refetches_without_reusing_unverified_geometry(runner, defect):
    remote = Library({1: route(1)})
    sync = runner(remote)
    assert sync.run().renamed == 1
    with sync.cache.db as db:
        data = json.loads(db.execute("SELECT data FROM detail").fetchone()[0])
        if defect == "stops":
            data["stops"] = [{}]
        elif defect == "geometry":
            data["track"] = [[[0, 0], [100, 200]]]
        elif defect == "fields":
            del data["track"]
        db.execute(
            "UPDATE detail SET data=?", ("invalid" if defect == "json" else json.dumps(data),)
        )
    remote.calls.clear()
    result = sync.run()
    assert not result.failed and not sync.previous
    assert remote.calls == {"listings": 1, "reads": 1}
    assert sync.cache.get_detail(remote.items[1].tour) == remote.items[1]


def test_same_revision_conflict_refetches_automatically_on_next_sync(runner):
    first = route(1)
    changed = replace(first, description="Handwritten note")
    remote = Library({1: changed})
    sync = runner(remote)
    sync.cache.put_detail(first)
    assert sync.run().failed == 1 and not remote.calls["writes"]
    assert not sync.cache.get_detail(first.tour)
    again = sync.run()
    assert not again.failed and again.renamed == 1 and remote.calls["writes"] == 1
    assert remote.items[1].description == changed.description
    assert sync.ai.usage.requests == 3
