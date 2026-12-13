"""Durable, account-scoped snapshots of the individual route fields we wrote."""

import json
import re
import sqlite3
import time
from collections import Counter

from .models import Stop

_RECHECK_SECONDS = 30 * 86400
# No successful map check yet. Keep ownership of any verified local additions.
_NEEDS_MAPS = 0
_NOTES_POLICY = 4


def _marks(items: object) -> dict[str, dict]:
    """Keep only complete custom waypoint snapshots, never community Highlights."""
    result = {}
    if not isinstance(items, (list, tuple)):
        return result
    for row in items:
        if not isinstance(row, dict):
            continue
        ref = row.get("reference")
        if (
            not isinstance(ref, str)
            or not re.fullmatch(r"cnw:[1-9][0-9]*", ref)
            or type(row.get("index")) is not int
            or row["index"] <= 0
            or type(row.get("category")) is not int
            or type(row.get("insert")) is not bool
            or not isinstance(row.get("name"), str)
            or not row["name"].strip()
            or not isinstance(row.get("description"), str)
        ):
            continue
        result[ref] = {
            "index": row["index"],
            "reference": ref,
            "name": row["name"],
            "description": row["description"],
            "category": row["category"],
            "insert": row["insert"],
            "place": None,
        }
    return result


class Ownership:
    def __init__(self, db: sqlite3.Connection, account: str):
        self.db = db
        self.account = account
        # execute(), unlike executescript(), leaves any enclosing transaction intact.
        db.execute("""
            CREATE TABLE IF NOT EXISTS field_ownership (
                account TEXT NOT NULL, id INTEGER NOT NULL, signature TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '', marks TEXT NOT NULL DEFAULT '[]',
                paused INTEGER NOT NULL DEFAULT 0, checked INTEGER NOT NULL,
                policy INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY(account, id))
        """)
        if "policy" not in {r[1] for r in db.execute("PRAGMA table_info(field_ownership)")}:
            db.execute("ALTER TABLE field_ownership ADD COLUMN policy INTEGER NOT NULL DEFAULT 0")

    def last(self, tid: int) -> dict:
        """Return ownership evidence, never authority to overwrite a fresh remote field."""
        row = self.db.execute(
            """SELECT description,marks,signature,paused,checked FROM field_ownership
               WHERE account=? AND id=?""",
            (self.account, tid),
        ).fetchone()
        if row is None:
            return {
                "description": "",
                "marks": [],
                "signature": "",
                "paused": False,
                "needs_maps": False,
            }
        try:
            marks = list(_marks(json.loads(row[1])).values())
        except (ValueError, TypeError):
            marks = []
        return {
            "description": row[0] if isinstance(row[0], str) else "",
            "marks": marks,
            "signature": row[2],
            "paused": bool(row[3]),
            "needs_maps": row[4] == _NEEDS_MAPS,
        }

    def record(
        self, tid: int, signature: str, proposal: dict, undo: bool, *, stops: tuple[Stop, ...] = ()
    ) -> None:
        """Merge a verified delta in the journal's transaction. The caller commits."""
        previous = self.last(tid)
        description = previous["description"]
        target = proposal.get("description")
        if isinstance(target, str) and target:
            original = proposal.get("previous_description", "")
            description = original if undo else target
            if not isinstance(description, str):
                description = ""
        owned = _marks(previous["marks"])
        if previous["signature"] != signature:
            # A resampled track may shift a label without any waypoint write.
            owned.update(matching_marks(previous, signature, stops))
        removed = _marks(proposal.get("previous_marks"))
        added = _marks(proposal.get("marks"))
        if undo:
            removed, added = added, removed
        for ref in removed:
            owned.pop(ref, None)
        owned.update(added)
        marks = sorted(owned.values(), key=lambda row: (row["index"], row["reference"]))
        needs_maps = not undo and proposal.get("needs_maps") is True
        self.db.execute(
            """INSERT OR REPLACE INTO field_ownership
               (account,id,signature,description,marks,paused,checked,policy) VALUES(?,?,?,?,?,?,?,?)""",
            (
                self.account,
                tid,
                signature,
                description,
                json.dumps(marks),
                int(undo),
                _NEEDS_MAPS if needs_maps else int(time.time()),
                _NOTES_POLICY,
            ),
        )

    def needs_rewrite(self, tid: int) -> bool:
        row = self.db.execute(
            "SELECT policy FROM field_ownership WHERE account=? AND id=?",
            (self.account, tid),
        ).fetchone()
        return bool(row and row[0] != _NOTES_POLICY)

    def due(self, tid: int, signature: str, *, retitled: bool = False) -> bool:
        """A new track or sport ends a pause. Reading never extends freshness."""
        row = self.db.execute(
            "SELECT signature,paused,checked,policy FROM field_ownership WHERE account=? AND id=?",
            (self.account, tid),
        ).fetchone()
        if row is None or row[0] != signature:
            return True
        return not row[1] and (
            retitled
            or row[3] != _NOTES_POLICY
            or row[2] == _NEEDS_MAPS
            or row[2] <= int(time.time()) - _RECHECK_SECONDS
        )

    def checked(self, tid: int, signature: str, *, stops: tuple[Stop, ...] = ()) -> None:
        """A successful no-op recheck, including a forced one, starts a new interval."""
        with self.db:
            self.record(tid, signature, {}, False, stops=stops)


def matching_marks(owned: dict, signature: str, stops: tuple[Stop, ...]) -> dict[str, dict]:
    """Only align unchanged, unambiguous custom fields. Respect a manually moved pin."""
    counts = Counter(s.reference for s in stops)
    records = _marks(owned["marks"])
    result = {}
    for stop in stops:
        mark = records.get(stop.reference)
        if (
            mark
            and counts[stop.reference] == 1
            and (stop.index == mark["index"] or owned["signature"] != signature)
            and stop.index > 0
            and stop.end_index is None
            and not stop.highlight
            and (stop.name, stop.description, stop.category)
            == (mark["name"], mark["description"], mark["category"])
        ):
            result[stop.reference] = {**mark, "index": stop.index}
    return result
