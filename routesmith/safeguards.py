"""Retain private snapshots before deleting exact duplicates."""

import json
import sqlite3
import time
from dataclasses import asdict

from .cache import Cache
from .geometry import validate
from .models import Detail, Track

_RETENTION_SECONDS = 365 * 86400
_SCHEMA = """
    CREATE TABLE IF NOT EXISTS deletion_backups (
        account TEXT NOT NULL, id INTEGER NOT NULL, keeper INTEGER NOT NULL,
        run_id TEXT NOT NULL, created INTEGER NOT NULL, detail TEXT NOT NULL,
        gpx TEXT NOT NULL, PRIMARY KEY (account,run_id,id)
    )
"""


def _expire(db: sqlite3.Connection, now: int) -> int:
    # Avoid leaving private notes and tracks on SQLite's reusable pages.
    db.execute("PRAGMA secure_delete=ON")
    db.execute(_SCHEMA)
    return db.execute(
        "DELETE FROM deletion_backups WHERE created < ?", (now - _RETENTION_SECONDS,)
    ).rowcount


def purge_backups(cache: Cache) -> int:
    """Expire private archives even on a routine run with nothing to delete."""
    if cache.read_only:
        return 0
    with cache.state.db as db:
        return _expire(db, int(time.time()))


def archive_deletion(cache: Cache, detail: Detail, keeper: Detail, track: Track) -> None:
    """Commit a fresh local copy before any remote delete. This cannot restore the Komoot ID."""
    if cache.read_only:
        raise RuntimeError("Preview cannot archive a deletion")
    if cache.state_path.stat().st_mode & 0o077:
        raise RuntimeError("Deletion archive requires owner-only state file permissions")
    validate(track)
    # Detail captures annotations and references. The independent GPX export
    # supplies the segment boundaries missing from Komoot's coordinate list.
    snapshot = json.dumps(
        asdict(detail), ensure_ascii=False, allow_nan=False, separators=(",", ":")
    )
    gpx = json.dumps(track, allow_nan=False, separators=(",", ":"))
    db = cache.state.db
    now = int(time.time())
    with db:
        _expire(db, now)
        db.execute(
            """INSERT INTO deletion_backups (account,id,keeper,run_id,created,detail,gpx)
               VALUES (?,?,?,?,?,?,?)""",
            (cache.account, detail.tour.id, keeper.tour.id, cache.state.run_id, now, snapshot, gpx),
        )
