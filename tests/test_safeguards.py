"""Private, durable deletion snapshots and retention boundaries."""

import json
import sqlite3
from dataclasses import asdict, replace

import pytest

from routesmith import safeguards
from routesmith.cache import Cache
from routesmith.models import Detail, Highlight, Stop, Tour
from routesmith.safeguards import archive_deletion, purge_backups

LINE = ((0.0, 0.0), (0.01, 0.0), (0.02, 0.0))
GPX = (LINE[:2], LINE[1:])
LOSER = Detail(
    Tour(2, "Łąki", "racebike", "v4", 2224, "private"),
    (LINE,),
    description="  My original route note.\n",
    stops=(
        Stop(0, LINE[0], "Start", "Original note", 32, "cnw:2", protected=True),
        Stop(
            1, LINE[1], reference="hlp:3", highlight=Highlight("Mill", LINE[1], "highlight_point")
        ),
    ),
    timeline_complete=True,
    highlights=("hlp:3",),
)
KEEPER = replace(LOSER, tour=replace(LOSER.tour, id=3, name="Newest"))


def test_private_snapshot_survives_restart_and_cache_clear(tmp_path):
    path = tmp_path / "cache.sqlite3"
    with Cache("one", path=path) as cache:
        archive_deletion(cache, LOSER, KEEPER, GPX)
        run_id = cache.state.run_id
        assert cache.state_path.stat().st_mode & 0o077 == 0
        assert not cache.state.db.in_transaction
        assert not cache.db.execute(
            "SELECT name FROM sqlite_master WHERE name='deletion_backups'"
        ).fetchall()
        cache.clear()
    with Cache("two", path=path) as reopened:
        reopened.state.run_id = run_id
        archive_deletion(reopened, LOSER, KEEPER, GPX)
        rows = reopened.state.db.execute(
            "SELECT account,id,keeper,run_id,detail,gpx FROM deletion_backups ORDER BY account"
        ).fetchall()
        assert len(rows) == 2 and rows[1][0] == "two"
        assert rows[0][:4] == ("one", 2, 3, run_id)
        assert json.loads(rows[0][4]) == json.loads(json.dumps(asdict(LOSER)))
        assert json.loads(rows[0][5]) == json.loads(json.dumps(GPX))


def test_preview_never_archives_or_removes_data(tmp_path):
    path = tmp_path / "cache.sqlite3"
    with Cache("one", path=path, read_only=True) as db:
        assert purge_backups(db) == 0
        with pytest.raises(RuntimeError, match="Preview"):
            archive_deletion(db, LOSER, KEEPER, GPX)
        assert not db.state_path.exists()


def test_expiration_atomic_with_failed_snapshot(tmp_path, monkeypatch):
    now = 400 * 86400
    monkeypatch.setattr(safeguards.time, "time", lambda: now)
    with Cache("test", path=tmp_path / "cache.sqlite3") as cache:
        archive_deletion(cache, LOSER, KEEPER, GPX)
        now += 365 * 86400
        assert purge_backups(cache) == 0
        now += 1
        db = cache.state.db
        db.execute("""CREATE TRIGGER reject_backup BEFORE INSERT ON deletion_backups
                   BEGIN SELECT RAISE(ABORT, 'no room'); END""")
        with pytest.raises(sqlite3.IntegrityError):
            archive_deletion(cache, LOSER, KEEPER, GPX)
        assert db.execute("SELECT id FROM deletion_backups").fetchall() == [(2,)]
        assert purge_backups(cache) == 1
        assert not db.execute("SELECT id FROM deletion_backups").fetchall()


def test_nonprivate_state_or_invalid_gpx_aborts_archive(tmp_path):
    with Cache("test", path=tmp_path / "cache.sqlite3") as cache:
        with pytest.raises(ValueError):
            archive_deletion(cache, LOSER, KEEPER, ())
        cache.state_path.chmod(0o644)
        with pytest.raises(RuntimeError, match="owner-only"):
            archive_deletion(cache, LOSER, KEEPER, GPX)
