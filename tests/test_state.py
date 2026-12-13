"""Recovery and rollback are tested with real private SQLite databases."""

import json
import sqlite3
import time
from dataclasses import asdict, replace
from unittest.mock import Mock

import pytest

from routesmith.cache import Cache
from routesmith.edits import Proposal
from routesmith.models import Decision
from routesmith.library import signature
from routesmith.sync import Sync
from scripts.benchmark import Library
from tests.test_sync import route


EDIT = {"proposal": json.loads(json.dumps(asdict(Proposal("Museum", ()))))}


def test_read_only_preview_and_cache_clear_preserve_account_state(tmp_path):
    path = tmp_path / "cache.db"
    first = route(10)
    key = signature(first)
    choice = Decision("Peak 10", "Supported title", ())
    with Cache("a", path=path) as cache:
        cache.accept(first.tour.id, key, choice)
        cache.put_detail(first)
        state = cache.state_path
    with Cache("b", path=path) as cache:
        seq = cache.state.begin_delete(first.tour, key, keeper=11)
    assert state.stat().st_mode & 0o077 == 0
    before = path.read_bytes(), state.read_bytes()
    with Cache("b", path=path, read_only=True) as preview:
        preview.state.finish(seq, "verified")
        preview.clear()
    assert before == (path.read_bytes(), state.read_bytes())
    with Cache("a", path=path) as cache:
        assert not cache.state.pending()
        cache.clear()
        assert cache.get_detail(first.tour) is None
        assert cache.state.accepted(10, key) == choice
    with Cache("b", path=path) as cache:
        assert cache.state.accepted(10, key) is None
        assert [row.seq for row in cache.state.pending()] == [seq]


def test_retention_and_state_lock_across_caches(monkeypatch, tmp_path):
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache-a"))
    with Cache("a") as c:
        data = route(1)
        for _ in range(2):
            c.state.begin_delete(data.tour, signature(data), keeper=5)
        c.state.finish(1, "verified")
        with c.state.db:
            c.state.db.execute("UPDATE history SET created=?", (int(time.time()) - 366 * 86400,))
        monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache-b"))
        with pytest.raises(RuntimeError, match="Another"):
            Cache("b")
    with Cache("a") as c:
        assert len(c.state.pending()) == 1
        assert c.state.db.execute("SELECT COUNT(*) FROM history").fetchone() == (1,)


def test_durable_edit_journal_is_private_and_cache_independent(tmp_path):
    path = tmp_path / "edit.db"
    tour = route(1).tour
    with Cache("a", path=path) as c:
        seq = c.state.begin_edit(tour, "shape", EDIT)
        assert c.state.ownership.due(1, "shape")
        c.clear()
    with Cache("b", path=path) as c:
        assert not c.state.pending()
        with pytest.raises(RuntimeError):
            c.state.verified_edit(seq, tour)
    with Cache("a", path=path) as c:
        [pending] = c.state.pending()
        assert pending.operation == "enrich" and pending.extra == EDIT
        assert pending.proposal is pending.keeper is pending.after is None
        assert pending.before == tour and pending.seq == seq
        assert not c.state.planned()
        with pytest.raises(RuntimeError):
            c.state.verified_edit(seq, replace(tour, id=2))
        after = replace(tour, revision="v2")
        c.state.verified_edit(seq, after)
        assert not c.state.pending() and not c.state.ownership.due(1, "shape")
        assert c.state.ownership.due(1, "changed")
        assert c.state.reversible("last") == [replace(pending, after=after)]
        with pytest.raises(RuntimeError):
            c.state.verified_edit(seq, after)
    with Cache("b", path=path) as c:
        assert c.state.ownership.due(1, "shape")
        with pytest.raises(RuntimeError):
            c.state.reversible("last")


def test_edit_and_undo_advance_only_matching_rename_revision(tmp_path):
    path = tmp_path / "mixed.db"
    tour = route(1).tour
    proposal = Decision("New title", "Reason", ())
    renamed = replace(tour, name=proposal.title, revision="v2")
    enriched = replace(renamed, revision="v3")
    restored = replace(renamed, revision="v4")
    with Cache("a", path=path) as c:
        s = c.state
        batch = s.run_id
        rename = s.plan([(tour, "shape", proposal, None)])[tour.id]
        s.guard_rename(rename, route(tour.id))
        s.verified(rename, renamed, "shape", proposal)
        edit = s.begin_edit(renamed, "shape", EDIT)
        s.verified_edit(edit, enriched)
        title, labels = s.reversible("last")
        assert (title.seq, title.proposal, title.extra) == (rename, proposal, None)
        assert (labels.seq, labels.extra) == (edit, EDIT)
        assert title.after == labels.after == enriched
        assert s.accepted(tour.id, "shape") == proposal
    with Cache("a", path=path) as c:
        s = c.state
        with pytest.raises(RuntimeError):
            s.begin_edit(enriched, "shape", EDIT, undo_seq=rename)
        undo = s.begin_edit(enriched, "shape", EDIT, undo_seq=edit)
        [pending] = s.pending()
        assert pending.operation == "unenrich" and pending.extra == EDIT
        assert s.reversible(batch) == [title, labels]
        s.verified_edit(undo, restored)
        with pytest.raises(RuntimeError):
            s.begin_edit(restored, "shape", EDIT, undo_seq=edit)
        assert not s.ownership.due(tour.id, "shape")
        assert s.reversible("last") == [replace(title, after=restored)]
        # An intervening outside edit must never become part of this rollback.
        external = replace(restored, revision="outside")
        newer = s.begin_edit(external, "new shape", EDIT)
        s.verified_edit(newer, replace(external, revision="v6"))
        assert s.reversible(batch) == [replace(title, after=restored)]
        assert [a.seq for a in s.reversible("last")] == [newer]
        assert not s.ownership.due(1, "new shape") and s.ownership.due(1, "shape")
        final = s.begin_edit(replace(external, revision="v6"), "new shape", EDIT, newer)
        s.verified_edit(final, replace(external, revision="v7"))
        with pytest.raises(RuntimeError, match="already"):
            s.reversible("last")
        assert s.reversible(batch) == [replace(title, after=restored)]


def test_failed_edit_commit_keeps_pending_and_previous_rename_snapshot():
    with Cache("a", isolated=True) as c:
        s = c.state
        tour = route(1).tour
        proposal = Decision("New title", "Reason", ())
        renamed = replace(tour, name=proposal.title, revision="v2")
        rename = s.plan([(tour, "shape", proposal, None)])[tour.id]
        s.guard_rename(rename, route(tour.id))
        with pytest.raises(RuntimeError):
            s.verified_edit(rename, renamed)
        s.verified(rename, renamed, "shape", proposal)
        edit = s.begin_edit(renamed, "shape", EDIT)
        s.db.executescript("""
            CREATE TEMP TRIGGER fail_write BEFORE INSERT ON field_ownership
            BEGIN SELECT RAISE(ABORT, 'interrupted'); END;
        """)
        with pytest.raises(sqlite3.IntegrityError, match="interrupted"):
            s.verified_edit(edit, replace(renamed, revision="v3"))
        assert s.ownership.due(1, "shape")
        assert [p.seq for p in s.pending()] == [edit]
        [original] = s.reversible("last")
        assert original.after == renamed


def test_history_expiry_preserves_edit_suppression_and_pending_undo(tmp_path):
    path = tmp_path / "edit.db"
    with Cache("a", path=path) as c:
        s = c.state
        for tid in (1, 2):
            before = route(tid).tour
            after = replace(before, revision="v2")
            seq = s.begin_edit(before, "shape", EDIT)
            s.verified_edit(seq, after)
            if tid == 2:
                s.begin_edit(after, "shape", EDIT, seq)
        with s.db:
            s.db.execute("UPDATE history SET created=0")
    with Cache("a", path=path) as c:
        s = c.state
        assert not s.ownership.due(1, "shape") and not s.ownership.due(2, "shape")
        assert [a.tour_id for a in s.reversible("last")] == [2]
        [pending] = s.pending()
        s.verified_edit(pending.seq, replace(pending.before, revision="v3"))
    with Cache("a", path=path) as c:
        assert not c.state.ownership.due(2, "shape")
        assert c.state.db.execute("SELECT COUNT(*) FROM history").fetchone() == (0,)


def test_rollback_preview_restore_and_protect(runner):
    remote = Library({1: route(1, "Weekend"), 2: route(2, "Sunday", 0.1)})
    sync = runner(remote)
    batch = sync.run().run_id
    before = sync.cache.state_path.read_bytes()
    calls = sync.ai.usage.requests
    with Cache("tester", path=sync.cache.path, read_only=True) as preview:
        run = Sync(remote, preview, sync.enricher, sync.ai, lambda _: None)
        assert run.run(rollback=batch).restored == 2
    assert remote.calls["writes"] == 2
    assert sync.cache.state_path.read_bytes() == before
    sync.cache.clear()
    assert sync.run(rollback="last").restored == 2
    assert [d.tour.name for d in remote.items.values()] == ["Weekend", "Sunday"]
    sync.cache.clear()
    assert sync.run().skipped == 2
    assert sync.ai.usage.requests == calls and remote.calls["writes"] == 4
    with pytest.raises(RuntimeError, match="already"):
        sync.run(rollback="last")
    assert sync.run(force=True).renamed == 2


@pytest.mark.parametrize(
    "change", ["name", "visibility", "sport", "revision", "track", "removed", "conflict"]
)
def test_rollback_refuses_conflicts(change, runner):
    remote = Library({1: route(1, "Weekend")})
    sync = runner(remote)
    batch = sync.run().run_id
    item = remote.items[1]
    if change == "removed":
        del remote.items[1]
    elif change == "track":
        remote.items[1] = replace(item, track=route(1, offset=1).track)
    elif change == "conflict":
        remote.items[2] = route(2, "Weekend", offset=1)
    else:
        remote.items[1] = replace(item, tour=replace(item.tour, **{change: "changed"}))
    result = sync.run(rollback=batch)
    assert result.restored == 0 and result.skipped + result.deferred == 1
    assert remote.calls["writes"] == 1


def test_rollback_never_deletes_or_contacts_ai(runner, monkeypatch):
    remote = Library({1: route(1, "Weekend")})
    sync = runner(remote)
    sync.run()
    remote.items[3] = route(3)
    delete = Mock(side_effect=AssertionError)
    check = Mock(side_effect=AssertionError)
    monkeypatch.setattr(remote, "delete", delete)
    monkeypatch.setattr(sync.ai, "check_config", check)
    report = sync.run(rollback="last")
    assert report.restored == 1 and not report.failed
    assert not delete.called and not check.called
    with pytest.raises(ValueError):
        sync.run(rollback="last", limit=1)
    with pytest.raises(ValueError):
        sync.run(rollback="last", force=True)


def test_rollback_reconciles_interrupted_verification(runner, monkeypatch):
    remote = Library({1: route(1, "Weekend")})
    sync = runner(remote)
    sync.run()
    rename = remote.rename

    def interrupt(*args):
        rename(*args)
        raise KeyboardInterrupt

    with monkeypatch.context() as m:
        m.setattr(remote, "rename", interrupt)
        with pytest.raises(KeyboardInterrupt):
            sync.run(rollback="last")
    assert sync.cache.state.pending()[0].operation == "rollback"
    sync.cache.clear()
    assert sync.run().skipped == 1
    assert remote.items[1].tour.name == "Weekend" and remote.calls["writes"] == 2
    assert not sync.cache.state.pending()


@pytest.mark.parametrize("cut", [0, 1, 2, 3])
def test_restore_three_way_swap_and_recover(cut, runner, monkeypatch):
    remote = Library({i: route(i, offset=i * 0.1) for i in [1, 2, 3]})
    sync = runner(remote)
    sync.run()
    for i in remote.items:
        remote.items[i] = route(i, f"Peak {i % 3 + 1}", offset=i * 0.1)
    assert sync.run(limit=2).deferred == 2
    remote.calls.clear()
    rename = remote.rename

    def interrupt(*args):
        if cut == 0:
            raise KeyboardInterrupt
        result = rename(*args)
        if remote.calls["writes"] == cut:
            raise KeyboardInterrupt
        return result

    with monkeypatch.context() as m:
        m.setattr(remote, "rename", interrupt)
        with pytest.raises(KeyboardInterrupt):
            sync.run()
    assert sync.cache.state.pending()
    sync.cache.clear()
    sync.run()
    assert sync.ai.usage.requests == 9
    assert remote.calls["writes"] == 3
    assert all(item.tour.name == f"Peak {i}" for i, item in remote.items.items())
    assert not sync.cache.state.pending() and not sync.cache.state.planned()


def test_rollback_does_not_restore_conflicting_names(runner):
    remote = Library({1: route(1), 2: route(2, offset=1)})
    sync = runner(remote)
    sync.run()
    remote.calls.clear()
    report = sync.run(rollback="last")
    assert report.skipped == 2 and not remote.calls["writes"]


def test_recover_interrupted_rollback_cycle_without_ai(runner, monkeypatch):
    remote = Library({i: route(i, f"Peak {i}", offset=i) for i in [1, 2]})
    sync = runner(remote)
    # First accept real titles, then swap their remote names manually.
    sync.run()
    remote.items = {i: route(i, f"Peak {3 - i}", offset=i) for i in [1, 2]}
    batch = sync.run().run_id
    original = remote.rename

    def interrupt(*args):
        original(*args)
        raise KeyboardInterrupt

    with monkeypatch.context() as m:
        m.setattr(remote, "rename", interrupt)
        with pytest.raises(KeyboardInterrupt):
            sync.run(rollback=batch)
    sync.cache.clear()
    assert sync.run().restored == 1
    assert not sync.cache.state.interrupted_undo()
    assert sync.run().skipped == 2
    assert remote.items[1].tour.name == "Peak 2" and remote.items[2].tour.name == "Peak 1"
    assert sync.ai.usage.requests == 6
