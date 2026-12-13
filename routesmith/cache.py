"""Disposable SQLite data and access to durable account state."""

import fcntl
import json
import os
import sqlite3
import time
from contextlib import ExitStack
from dataclasses import asdict, fields
from pathlib import Path
from typing import Self

from . import geometry
from .models import Decision, Detail, Evidence, Highlight, Stop, Tour
from .state import State, decode_decision, evidence_from_dict, state_path


NOMINATIM_NEXT_CALL = "geo-v1:nominatim:public-next-call"
_DETAIL_VERSION = 4
_DETAIL_FIELDS = {field.name for field in fields(Detail)}


def cache_path() -> Path:
    root = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    return root / "routesmith" / "cache.sqlite3"


class Cache:
    """One writer across accounts. Benchmarks use an in-memory copy or empty databases."""

    def __init__(
        self,
        account: str,
        *,
        read_only: bool = False,
        path: Path | None = None,
        isolated: bool = False,
    ):
        self.account = account
        self.read_only = read_only or isolated
        self.isolated = isolated
        self.path = path or cache_path()
        self.state_path = path.with_suffix(".state.sqlite3") if path else state_path()
        self._stack = ExitStack()
        try:
            persistent = self._open(self.state_path, lock=True)
            self.db = self._open(self.path)
            self.db.executescript("""
                CREATE TABLE IF NOT EXISTS detail (
                    account TEXT, id INTEGER, revision TEXT, data TEXT, PRIMARY KEY(account,id));
                CREATE TABLE IF NOT EXISTS drafts (
                    account TEXT, id INTEGER, signature TEXT, original TEXT, decision TEXT,
                    PRIMARY KEY(account,id));
                CREATE TABLE IF NOT EXISTS geo (
                    account TEXT, key TEXT, fetched INTEGER, data TEXT, PRIMARY KEY(account,key));
                CREATE TABLE IF NOT EXISTS profiles (
                    account TEXT, id INTEGER, signature TEXT, fetched INTEGER, data TEXT,
                    PRIMARY KEY(account,id));
            """)
            self.state = State(account, persistent)
        except Exception:
            self.close()
            raise

    def _open(self, path: Path, *, lock: bool = False) -> sqlite3.Connection:
        if self.read_only:
            conn = sqlite3.connect(":memory:")
            self._stack.callback(conn.close)
            if not self.isolated and path.is_file():
                src = sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)
                try:
                    src.backup(conn)
                finally:
                    src.close()
            return conn

        path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
        if lock:
            fd = os.open(path.with_suffix(".lock"), os.O_CREAT | os.O_RDWR, 0o600)
            self._stack.callback(os.close, fd)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as exc:
                raise RuntimeError("Another Routesmith operation is running") from exc
        if not path.exists():
            path.touch(mode=0o600, exist_ok=False)
        conn = sqlite3.connect(path)
        self._stack.callback(conn.close)
        return conn

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *args: object) -> None:
        self.close()

    def close(self) -> None:
        self._stack.close()

    def get_detail(self, tour: Tour, *, previous: bool = False) -> Detail | None:
        if not previous and not tour.revision:
            return None
        row = self.db.execute(
            "SELECT data FROM detail WHERE account=? AND id=? AND (revision=? OR ?)",
            (self.account, tour.id, tour.revision, previous),
        ).fetchone()
        if row is None:
            return None
        try:
            return self._decode_detail(tour, json.loads(row[0]), previous)
        except (KeyError, TypeError, ValueError):
            return None

    @staticmethod
    def _decode_detail(tour: Tour, data: dict, previous: bool) -> Detail | None:
        if not isinstance(data, dict) or data.pop("_version", None) != _DETAIL_VERSION:
            return None
        if data.keys() != _DETAIL_FIELDS:
            return None
        recorded = Tour(**data.pop("tour"))
        if recorded.id != tour.id:
            return None
        if not previous and (
            not tour.matches_detail(recorded)
            or (data["path_digest"] and not data["timeline_complete"])
        ):
            return None
        data["track"] = tuple(tuple(tuple(point) for point in seg) for seg in data["track"])
        geometry.validate(data["track"])
        for key in (
            "elevations",
            "surfaces",
            "way_types",
            "waypoints",
            "highlights",
            "waypoint_indices",
        ):
            data[key] = tuple(data[key])
        for key in (
            "highlight_indices",
            "surface_shares",
            "way_type_shares",
            "surface_intervals",
            "routed_legs",
            "route_info",
        ):
            data[key] = tuple(tuple(entry) for entry in data[key])
        stops = []
        for stop in data["stops"]:
            stop["location"] = tuple(stop["location"])
            if stop.get("poi_location"):
                stop["poi_location"] = tuple(stop["poi_location"])
            if highlight := stop["highlight"]:
                if highlight["point"]:
                    highlight["point"] = tuple(highlight["point"])
                stop["highlight"] = Highlight(**highlight)
            stops.append(Stop(**stop))
        data["stops"] = tuple(stops)
        return Detail(tour=recorded, **data)

    def invalidate(self, *tour_ids: int) -> None:
        """A conflicting readback must trigger fresh analysis even if the revision is unchanged."""
        with self.db:
            self.db.executemany(
                "DELETE FROM detail WHERE account=? AND id=?",
                [(self.account, tid) for tid in tour_ids],
            )

    def put_detail(self, detail: Detail) -> None:
        data = asdict(detail)
        data["_version"] = _DETAIL_VERSION
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO detail VALUES(?,?,?,?)",
                (self.account, detail.tour.id, detail.tour.revision, json.dumps(data)),
            )

    def get_geo(self, key: str) -> object | None:
        row = self.db.execute(
            "SELECT data FROM geo WHERE account=? AND key=? AND fetched>?",
            ("" if key == NOMINATIM_NEXT_CALL else self.account, key, time.time() - 30 * 86400),
        ).fetchone()
        return json.loads(row[0]) if row else None

    def put_geo(self, key: str, value: object) -> None:
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO geo VALUES(?,?,?,?)",
                (
                    "" if key == NOMINATIM_NEXT_CALL else self.account,
                    key,
                    int(time.time()),
                    json.dumps(value),
                ),
            )

    def profile(self, tid: int, signature: str) -> list[Evidence] | None:
        row = self.db.execute(
            "SELECT data FROM profiles WHERE account=? AND id=? AND signature=? AND fetched>?",
            (self.account, tid, signature, time.time() - 30 * 86400),
        ).fetchone()
        return [evidence_from_dict(e) for e in json.loads(row[0])] if row else None

    def put_profile(self, tid: int, signature: str, evidence: list[Evidence]) -> None:
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO profiles VALUES(?,?,?,?,?)",
                (
                    self.account,
                    tid,
                    signature,
                    int(time.time()),
                    json.dumps([asdict(e) for e in evidence]),
                ),
            )

    def stage(self, tour: Tour, signature: str, choices: list[Decision]) -> None:
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO drafts VALUES(?,?,?,?,?)",
                (
                    self.account,
                    tour.id,
                    signature,
                    tour.name,
                    json.dumps([asdict(d) for d in choices]),
                ),
            )

    def draft(self, tour: Tour, signature: str) -> list[Decision] | None:
        row = self.db.execute(
            "SELECT decision FROM drafts WHERE account=? AND id=? AND signature=? AND original=?",
            (self.account, tour.id, signature, tour.name),
        ).fetchone()
        return [decode_decision(d) for d in json.loads(row[0])] if row else None

    def discard(self, tid: int) -> None:
        with self.db:
            self.db.execute("DELETE FROM drafts WHERE account=? AND id=?", (self.account, tid))

    def retry_title(self, tid: int) -> None:
        self.discard(tid)
        self.state.retry_title(tid)

    def accept(self, tour_id: int, signature: str, decision: Decision) -> None:
        self.state.accept(tour_id, signature, decision)
        self.discard(tour_id)

    def clear(self) -> None:
        """Invalidate derived data across all accounts without touching ownership or history."""
        with self.db:
            for table in ("detail", "profiles", "drafts"):
                self.db.execute(f"DELETE FROM {table}")
            self.db.execute("DELETE FROM geo WHERE key!=?", (NOMINATIM_NEXT_CALL,))
        self.db.execute("VACUUM")
