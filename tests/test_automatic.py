"""Exercise automatic sync, late changes and durable archives without any live services."""

import json
import sqlite3
import sys
from contextlib import closing, contextmanager
from dataclasses import asdict, replace
from unittest.mock import patch

import pytest
from typer.testing import CliRunner

from routesmith import cli
from routesmith.anchors import Anchor
from routesmith.cache import Cache, cache_path
from routesmith.geometry import Geometry
from routesmith.library import signature
from routesmith.models import Detail, Stop
from routesmith.safeguards import purge_backups
from routesmith.state import state_path
from routesmith.sync import Sync
from scripts.benchmark import Library, OfflineMaps, Replay
from tests.test_edits import EditorialLibrary, editable
from tests.test_sync import route


class Account(EditorialLibrary):
    account = "tester"

    def close(self):
        pass


class Maps(OfflineMaps):
    def anchors(self, detail: Detail, limit: int = 3) -> list[Anchor]:
        station = Geometry(detail.track).stations[1]
        return [Anchor(1, "Błonia", "park", station, 0, True, "OSM node/1")]


@pytest.fixture
def account(monkeypatch):
    detail = editable()
    older = replace(detail, description="A private note from an old tour")
    newer = replace(detail, tour=replace(detail.tour, id=2, name="Weekend"))
    remote = Account({1: older, 2: newer})
    monkeypatch.setattr(cli.Komoot, "connect", lambda: remote)
    monkeypatch.setattr(cli, "Enricher", Maps)
    monkeypatch.setattr(cli, "AI", Replay)
    monkeypatch.setattr(cli.credentials, "configure", lambda ai, enricher: None)
    return remote


class UnattendedRunner(CliRunner):
    """Guard the input stream Typer creates, including reads from a prompt."""

    @contextmanager
    def isolation(self, *args, **kwargs):
        def reject(*_args, **_kwargs):
            pytest.fail("Automatic sync requested input")

        with super().isolation(*args, **kwargs) as streams:
            with patch.multiple(sys.stdin.buffer, read=reject, read1=reject, readline=reject):
                yield streams


def test_unattended_runner_rejects_input():
    with (
        UnattendedRunner().isolation(),
        pytest.raises(pytest.fail.Exception, match="requested input"),
    ):
        input()


@pytest.mark.parametrize("args", [[], ["sync"]])
def test_unattended_sync_plans_then_renames_deletes_and_enriches(account, monkeypatch, args):
    before = account.items.copy()
    ask = Replay._ask
    calls = []

    def observe_ai(self, stage, instructions, data, schema):
        assert not account.calls["writes"]
        calls.append(stage)
        return ask(self, stage, instructions, data, schema)

    monkeypatch.setattr(Replay, "_ask", observe_ai)
    result = UnattendedRunner().invoke(cli.app, args)
    assert result.exit_code == 0, result.output
    assert "private note" not in result.output
    assert {"editor", "waypoints", "briefing"} <= set(calls)
    assert account.calls["writes"] == 3 and set(account.items) == {2}
    assert account.items[2].tour.name == "Peak 1"
    assert account.items[2].stops[1].name == "Błonia"
    assert account.items[2].description and account.items[2].track == before[2].track
    again = UnattendedRunner().invoke(cli.app, args)
    assert again.exit_code == 0 and account.calls["writes"] == 3
    with Cache(account.account) as db:
        assert not db.state.pending() and not db.state.planned()
        assert db.state.db.execute("SELECT id FROM deletion_backups").fetchall() == [(1,)]


@pytest.mark.parametrize("target", ["last:unknown", "last:"])
def test_invalid_undo_field_fails_before_login(account, target):
    assert UnattendedRunner().invoke(cli.app, ["undo", target]).exit_code == 2
    assert not account.calls and not state_path().exists()


@pytest.mark.parametrize("ids", [(3, 1, 2), (10, 4, 2, 11, 6, 9, 3)])
def test_automatic_batch_archives_every_duplicate_and_retains_newest_id(account, ids):
    account.items = {i: route(i) for i in ids}
    keeper = max(ids)
    result = UnattendedRunner().invoke(cli.app, ["sync"])
    assert result.exit_code == 0, result.output
    assert set(account.items) == {keeper} and account.calls["writes"] == len(ids)
    assert account.items[keeper].tour.name == f"Peak {keeper}"
    with Cache(account.account) as db:
        archives = db.state.db.execute("SELECT id,keeper FROM deletion_backups").fetchall()
        assert sorted(archives) == sorted((i, keeper) for i in ids if i != keeper)
        assert not db.state.pending()


def test_read_only_planning_never_prompts_or_records_a_deletion(account):
    account.items = {i: route(i) for i in range(1, 8)}
    before = account.items.copy()
    progress = []
    with Cache(account.account, read_only=True) as db, closing(Replay()) as ai:
        with closing(Maps(db, account.highlight)) as maps:
            sync = Sync(account, db, maps, ai, on_progress=progress.append)
            report = sync.run()
            assert report.deleted == 6 and report.renamed == 1 and not report.failed
    assert account.items == before and not account.calls["writes"]
    assert not state_path().exists() and not cache_path().exists()
    assert progress and not any("Saving" in stage for stage in progress)


def test_mass_rename_uses_cached_decisions_and_rechecks_inventory(runner):
    remote = Library({i: route(i, offset=i) for i in range(1, 11)})
    sync = runner(remote)
    assert sync.run(limit=1).renamed == 1
    remote.items[1] = route(1, offset=1)
    remote.calls.clear()
    progress = []
    sync.on_progress = progress.append
    report = sync.run()
    assert not report.failed and report.renamed == 10 and remote.calls["writes"] == 10
    assert remote.calls["listings"] == 2 and sync.ai.usage.requests == 30
    assert progress and "Saving" in progress[-1]
    assert all("Peak" not in stage for stage in progress)
    progress.clear()
    remote.calls.clear()
    assert sync.run().skipped == 10
    assert remote.calls == {"listings": 1} and sync.ai.usage.requests == 30
    assert not any("Saving" in stage for stage in progress)


def change_during_planning(remote, monkeypatch, change):
    """Simulate a different client editing a route before the preflight listing."""
    discover = remote.discover

    def refresh():
        if remote.calls["listings"] == 1:
            change()
        return discover()

    monkeypatch.setattr(remote, "discover", refresh)


def test_recheck_library_even_for_metadata_only(runner, monkeypatch):
    remote = EditorialLibrary({1: editable()})
    sync = runner(remote)

    def add_route():
        remote.items[2] = editable(2)

    change_during_planning(remote, monkeypatch, add_route)
    with pytest.raises(RuntimeError, match="library changed"):
        sync.run()
    assert not remote.calls["writes"] and not sync.cache.state.pending()


@pytest.mark.parametrize("changed", [1, 2])
def test_silent_metadata_change_to_either_copy_blocks_deletion(runner, monkeypatch, changed):
    remote = Library({1: route(1), 2: route(2, name="Peak 2")})
    sync = runner(remote)

    def edit_note():
        remote.items[changed] = replace(remote.items[changed], description="Late edit")

    change_during_planning(remote, monkeypatch, edit_note)
    result = sync.run()
    assert result.failed == 1 and not result.deleted and not remote.calls["writes"]
    assert set(remote.items) == {1, 2}
    assert not sync.cache.state.db.execute("SELECT id FROM deletion_backups").fetchall()
    assert len(sync.problems) == 1 and "deletion of 1" in sync.problems[0]
    assert "Late edit" not in sync.problems[0]
    assert sync.run(force=True).deleted == 1 and not sync.problems


@pytest.mark.parametrize("after_send", [False, True])
def test_silent_waypoint_change_never_counts_as_verified_rename(runner, monkeypatch, after_send):
    item = editable()
    remote = EditorialLibrary({1: replace(item, tour=replace(item.tour, name="Weekend"))})
    sync = runner(remote)
    rename = remote.rename

    def drift():
        detail = remote.items[1]
        start, middle, finish = detail.stops
        remote.items[1] = replace(
            detail, stops=(start, replace(middle, description="New private note"), finish)
        )

    def rename_then_drift(tid, name):
        result = rename(tid, name)
        drift()
        return result

    if after_send:
        monkeypatch.setattr(remote, "rename", rename_then_drift)
    else:
        change_during_planning(remote, monkeypatch, drift)
    report = sync.run()
    assert report.failed == 1 and report.renamed == report.enriched == 0
    assert not remote.payloads and remote.calls["writes"] == int(after_send)
    assert not sync.cache.state.accepted(1, signature(item))
    if after_send:
        # A confirmed title cannot mask lost or altered waypoint data on restart.
        sync.cache.clear()
        retry = sync.run()
        assert retry.failed and not retry.renamed and not retry.enriched
        assert not sync.cache.state.accepted(1, signature(item))
        assert remote.calls["writes"] == 1


def test_archive_is_private_and_committed_before_deletion_and_survives_clear(runner, monkeypatch):
    line = route(2).track[0]
    track = ((*line, (0.03, 0.0)),)
    old = replace(route(2), track=track)
    point = Stop(1, old.track[0][1], "Łąki", "My stop", 32, "cnw:2", protected=True)
    old = replace(old, description="Personal note", stops=(point,), timeline_complete=True)
    remote = Library({2: old, 11: replace(route(11, name="Peak 11"), track=track)})
    sync = runner(remote)
    gpx = (old.track[0][:2], old.track[0][2:])
    monkeypatch.setattr(remote, "exact_track", lambda _: gpx)
    delete = remote.delete
    archives = []

    def inspect(tid):
        # A separate connection sees only data committed before the mutation.
        with closing(sqlite3.connect(sync.cache.state_path.as_uri() + "?mode=ro", uri=True)) as db:
            archives.extend(
                db.execute("SELECT account,id,keeper,run_id,detail,gpx FROM deletion_backups")
            )
        return delete(tid)

    monkeypatch.setattr(remote, "delete", inspect)
    report = sync.run()
    assert report.deleted == 1 and not report.failed and set(remote.items) == {11}
    assert sync.cache.state_path.stat().st_mode & 0o077 == 0
    (snapshot,) = archives
    assert snapshot[:4] == ("tester", 2, 11, report.run_id)
    assert json.loads(snapshot[4]) == json.loads(json.dumps(asdict(old)))
    assert json.loads(snapshot[5]) == json.loads(json.dumps(gpx))
    sync.cache.clear()
    assert sync.cache.state.db.execute("SELECT id FROM deletion_backups").fetchall() == [(2,)]


def test_failed_archive_blocks_delete_before_any_remote_mutation(runner):
    remote = Library({1: route(1), 2: route(2, name="Peak 2")})
    sync = runner(remote)
    purge_backups(sync.cache)
    sync.cache.state.db.execute(
        """CREATE TRIGGER no_space BEFORE INSERT ON deletion_backups
           BEGIN SELECT RAISE(ABORT, 'no room'); END"""
    )
    report = sync.run()
    assert report.failed == 1 and not report.deleted
    assert set(remote.items) == {1, 2} and not remote.calls["writes"]
    assert not sync.cache.state.pending()


def test_selective_waypoint_rollback_retains_description_title_and_geometry(account, monkeypatch):
    account.items.pop(1)
    before = account.items[2]
    runner = UnattendedRunner()
    first = runner.invoke(cli.app, ["sync"])
    assert first.exit_code == 0, first.output
    applied = account.items[2]
    assert applied.stops[1].name == "Błonia" and applied.description
    assert applied.tour.name != before.tour.name

    def unexpected_ai(*args, **kwargs):
        pytest.fail("Undo requested AI processing")

    monkeypatch.setattr(Replay, "_ask", unexpected_ai)
    result = runner.invoke(cli.app, ["undo", "last:waypoints"])
    assert result.exit_code == 0, result.output
    after = account.items[2]
    assert after.stops == before.stops and after.track == before.track
    assert after.description == applied.description and after.tour.name == applied.tour.name
    assert runner.invoke(cli.app, ["sync"]).exit_code == 0 and account.items[2] == after
    remaining = runner.invoke(cli.app, ["undo", "last:descriptions"])
    assert remaining.exit_code == 0, remaining.output
    assert not account.items[2].description and account.items[2].tour.name == applied.tour.name
    title = runner.invoke(cli.app, ["undo", "last:titles"])
    assert title.exit_code == 0, title.output
    assert replace(account.items[2], tour=before.tour) == before
