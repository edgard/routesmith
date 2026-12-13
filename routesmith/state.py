"""Private, account-scoped title and waypoint ownership and remote change journal."""

import hashlib
import json
import os
import sqlite3
import time
from dataclasses import asdict, dataclass
from pathlib import Path
from uuid import uuid4

from .models import Decision, Detail, Evidence, Stop, Tour
from .ownership import Ownership


def state_path() -> Path:
    root = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
    return root / "routesmith" / "state.sqlite3"


@dataclass(frozen=True)
class Action:
    seq: int
    operation: str
    tour_id: int
    keeper: int | None
    signature: str
    before: Tour
    proposal: Decision | None
    after: Tour | None
    run_id: str
    extra: dict | None = None


def evidence_from_dict(record: dict) -> Evidence:
    return Evidence(**{**record, "relations": tuple(record["relations"])})


def decode_decision(record: dict) -> Decision:
    return Decision(
        record["title"],
        record["rationale"],
        tuple(evidence_from_dict(item) for item in record["evidence"]),
        record["score"],
        record["protected"],
        title_policy=record.get("title_policy", 0),
    )


class State:
    """The journal is authoritative for local intent, never for Komoot geometry."""

    def __init__(self, account: str, db: sqlite3.Connection):
        self.account, self.db = account, db
        self.run_id = uuid4().hex[:16]
        self.db.executescript("""
            CREATE TABLE IF NOT EXISTS titles (
                account TEXT, id INTEGER, signature TEXT, decision TEXT, retry INTEGER DEFAULT 0,
                PRIMARY KEY(account,id));
            CREATE TABLE IF NOT EXISTS history (
                seq INTEGER PRIMARY KEY, account TEXT, operation TEXT, id INTEGER, keeper INTEGER,
                signature TEXT, previous TEXT, proposal TEXT, status TEXT, created INTEGER,
                run_id TEXT, after TEXT, undo_seq INTEGER);
            CREATE INDEX IF NOT EXISTS by_run ON history(account,run_id);
            CREATE INDEX IF NOT EXISTS by_tour ON history(account,id);
            CREATE TABLE IF NOT EXISTS rename_checks (
                seq INTEGER PRIMARY KEY REFERENCES history(seq) ON DELETE CASCADE,
                digest TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS rollback_intent (account TEXT PRIMARY KEY, run_id TEXT);
        """)
        self.ownership = Ownership(db, account)
        with self.db:
            self.db.execute(
                """DELETE FROM history WHERE created < ? AND status NOT IN ('pending','planned')
                AND seq NOT IN (SELECT undo_seq FROM history WHERE status IN ('pending','planned') AND undo_seq IS NOT NULL)""",
                (int(time.time()) - 365 * 86400,),
            )

    def owner(self, tid: int) -> tuple[str, Decision, bool] | None:
        row = self.db.execute(
            "SELECT signature,decision,retry FROM titles WHERE account=? AND id=?",
            (self.account, tid),
        ).fetchone()
        return (row[0], decode_decision(json.loads(row[1])), bool(row[2])) if row else None

    def accepted(self, tid: int, signature: str) -> Decision | None:
        row = self.owner(tid)
        return row[1] if row and row[0] == signature and not row[2] else None

    def retry_title(self, tid: int) -> None:
        with self.db:
            self.db.execute(
                "UPDATE titles SET retry=1 WHERE account=? AND id=?", (self.account, tid)
            )

    def accept(self, tid: int, signature: str, decision: Decision) -> None:
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO titles VALUES(?,?,?,?,0)",
                (self.account, tid, signature, json.dumps(asdict(decision))),
            )

    @staticmethod
    def _metadata_digest(detail: Detail) -> str:
        data = asdict(detail)
        for key in ("revision", "name"):
            data["tour"].pop(key)
        return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()

    def guard_rename(self, seq: int, detail: Detail) -> None:
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO rename_checks VALUES(?,?)",
                (seq, self._metadata_digest(detail)),
            )
            updated = self.db.execute(
                """UPDATE history SET status='pending'
                WHERE account=? AND id=? AND seq=? AND operation IN ('rename','rollback') AND status='planned'""",
                (self.account, detail.tour.id, seq),
            )
            if updated.rowcount != 1:
                raise RuntimeError("Missing planned rename")

    def preserved(self, seq: int, detail: Detail) -> bool:
        row = self.db.execute("SELECT digest FROM rename_checks WHERE seq=?", (seq,)).fetchone()
        return row is not None and row[0] == self._metadata_digest(detail)

    def verified(self, seq: int, after: Tour, signature: str, decision: Decision) -> None:
        """Publish the new owner and its rollback preconditions atomically."""
        with self.db:
            self.db.execute(
                "INSERT OR REPLACE INTO titles VALUES(?,?,?,?,0)",
                (self.account, after.id, signature, json.dumps(asdict(decision))),
            )
            updated = self.db.execute(
                """UPDATE history SET status='verified',after=?
                WHERE account=? AND id=? AND seq=? AND status='pending'
                AND operation IN ('rename','rollback')""",
                (json.dumps(asdict(after)), self.account, after.id, seq),
            )
            if updated.rowcount != 1:
                raise RuntimeError("Missing pending title change")
            self.db.execute("DELETE FROM rename_checks WHERE seq=?", (seq,))
            # A title-only restoration advances the revision of the same untouched notes.
            self.db.execute(
                """UPDATE history SET after=?
                WHERE account=? AND id=? AND operation='enrich' AND status='verified'
                AND after=(SELECT previous FROM history WHERE seq=? AND operation='rollback')""",
                (json.dumps(asdict(after)), self.account, after.id, seq),
            )

    def verified_edit(
        self,
        seq: int,
        after: Tour,
        residual: dict | None = None,
        *,
        checkpoint: dict | None = None,
        stops: tuple[Stop, ...] = (),
    ) -> None:
        """Commit a verified write and advance only uninterrupted snapshots."""
        snapshot = json.dumps(asdict(after))
        with self.db:
            updated = self.db.execute(
                """UPDATE history SET status='verified',after=?,proposal=COALESCE(?,proposal)
                WHERE account=? AND id=? AND seq=? AND status='pending'
                AND operation IN ('enrich','unenrich')""",
                (
                    snapshot,
                    json.dumps(checkpoint, allow_nan=False) if checkpoint else None,
                    self.account,
                    after.id,
                    seq,
                ),
            )
            if updated.rowcount != 1:
                raise RuntimeError("Missing pending waypoint change")
            self.db.execute(
                """UPDATE history SET after=?
                WHERE account=? AND id=? AND operation='rename' AND status='verified'
                AND after=(SELECT previous FROM history WHERE seq=?)""",
                (snapshot, self.account, after.id, seq),
            )
            operation, signature, extra, undo = self.db.execute(
                "SELECT operation,signature,proposal,undo_seq FROM history WHERE seq=? AND account=?",
                (seq, self.account),
            ).fetchone()
            proposal = json.loads(extra)["proposal"]
            self.ownership.record(
                after.id, signature, proposal, operation == "unenrich", stops=stops
            )
            if operation == "unenrich" and residual is None:
                # Undoing a later batch restores the preceding edit's exact
                # tour under a new revision. A subsequent undo must still
                # pass the full planner, timeline and GPX checks in apply_edit.
                self.db.execute(
                    """UPDATE history SET after=?
                    WHERE account=? AND id=? AND signature=? AND operation='enrich'
                    AND status='verified' AND seq<? AND after=(
                        SELECT previous FROM history WHERE account=? AND id=? AND seq=?
                        AND operation='enrich' AND status='verified')""",
                    (
                        snapshot,
                        self.account,
                        after.id,
                        signature,
                        undo,
                        self.account,
                        after.id,
                        undo,
                    ),
                )
            if residual is not None:
                # A partially undone change leaves one independently reversible action
                # in the original batch, even when the first reply was lost.
                added = self.db.execute(
                    """INSERT INTO history
                    (account,operation,id,signature,previous,proposal,status,created,run_id,after)
                    SELECT account,'enrich',id,signature,previous,?,'verified',created,run_id,?
                    FROM history WHERE account=? AND id=? AND seq=? AND operation='enrich'""",
                    (json.dumps(residual, allow_nan=False), snapshot, self.account, after.id, undo),
                )
                if added.rowcount != 1:
                    raise RuntimeError("Missing original enrichment")

    def interrupted_undo(self) -> dict[int, str]:
        return dict(
            self.db.execute(
                """SELECT r.seq, original.run_id FROM history r JOIN history original
            ON r.undo_seq=original.seq AND r.account=original.account
            WHERE r.account=? AND r.operation='rollback' AND r.status='planned'""",
                (self.account,),
            )
        )

    def _insert(
        self,
        tour: Tour,
        signature: str,
        proposal: Decision | dict | None,
        keeper: int | None,
        undo_seq: int | None,
        status: str,
    ) -> int:
        if (proposal is None) == (keeper is None):
            raise ValueError("Expected exactly one remote action")
        if isinstance(proposal, dict):
            operation = "unenrich" if undo_seq is not None else "enrich"
            payload = json.dumps(proposal, allow_nan=False)
        else:
            operation = "rollback" if undo_seq is not None else "rename" if proposal else "delete"
            payload = json.dumps(asdict(proposal)) if proposal else None
        row = self.db.execute(
            """INSERT INTO history
            (account,operation,id,keeper,signature,previous,proposal,status,created,run_id,undo_seq)
            VALUES(?,?,?,?,?,?,?,?,?,?,?)""",
            (
                self.account,
                operation,
                tour.id,
                keeper,
                signature,
                json.dumps(asdict(tour)),
                payload,
                status,
                int(time.time()),
                self.run_id,
                undo_seq,
            ),
        )
        assert row.lastrowid is not None
        return row.lastrowid

    def begin_delete(self, tour: Tour, signature: str, keeper: int) -> int:
        with self.db:
            return self._insert(tour, signature, None, keeper, None, "pending")

    def begin_edit(
        self, tour: Tour, signature: str, extra: dict, undo_seq: int | None = None
    ) -> int:
        """Checkpoint the exact expected metadata before calling Komoot."""
        if not isinstance(extra.get("proposal"), dict):
            raise ValueError("Expected a waypoint change object")
        with self.db:
            if undo_seq is not None:
                original = self.db.execute(
                    """SELECT 1 FROM history WHERE account=? AND id=? AND seq=? AND signature=?
                    AND operation='enrich' AND status='verified' AND after IS NOT NULL
                    AND NOT EXISTS (SELECT 1 FROM history WHERE undo_seq=?
                        AND status IN ('pending','verified'))""",
                    (self.account, tour.id, undo_seq, signature, undo_seq),
                ).fetchone()
                if original is None:
                    raise RuntimeError("Missing or already restored waypoint change")
            return self._insert(tour, signature, extra, None, undo_seq, "pending")

    def plan(self, changes: list[tuple[Tour, str, Decision, int | None]]) -> dict[int, int]:
        """Journal one connected group of renames before its first write."""
        with self.db:
            return {t.id: self._insert(t, s, d, None, undo, "planned") for t, s, d, undo in changes}

    def finish(self, seq: int, status: str) -> None:
        with self.db:
            self.db.execute(
                "DELETE FROM rename_checks WHERE seq=? AND seq IN (SELECT seq FROM history WHERE account=?)",
                (seq, self.account),
            )
            self.db.execute(
                "UPDATE history SET status=? WHERE account=? AND seq=?",
                (status, self.account, seq),
            )

    def _actions(self, where: str, params: tuple = ()) -> list[Action]:
        rows = self.db.execute(
            f"""SELECT seq,operation,id,keeper,signature,previous,proposal,
                after,run_id FROM history WHERE account=? AND {where} ORDER BY seq""",
            (self.account, *params),
        )
        return [
            Action(
                r[0],
                r[1],
                r[2],
                r[3],
                r[4],
                Tour(**json.loads(r[5])),
                decode_decision(json.loads(r[6]))
                if r[6] and r[1] in ("rename", "rollback")
                else None,
                Tour(**json.loads(r[7])) if r[7] else None,
                r[8],
                json.loads(r[6]) if r[1] in ("enrich", "unenrich") else None,
            )
            for r in rows
        ]

    def pending(self) -> list[Action]:
        return self._actions("status='pending'")

    def planned(self) -> list[Action]:
        return self._actions("status='planned'")

    def rollback_intent(self) -> str | None:
        row = self.db.execute(
            "SELECT run_id FROM rollback_intent WHERE account=?", (self.account,)
        ).fetchone()
        return row[0] if row else None

    def track_rollback(self, run_id: str | None) -> None:
        with self.db:
            if run_id is None:
                self.db.execute("DELETE FROM rollback_intent WHERE account=?", (self.account,))
            else:
                self.db.execute(
                    "INSERT OR REPLACE INTO rollback_intent VALUES(?,?)", (self.account, run_id)
                )

    def reversible(self, run_id: str) -> list[Action]:
        if run_id == "last":
            row = self.db.execute(
                """SELECT run_id FROM history WHERE account=? AND operation IN ('rename','enrich')
                AND status='verified' AND after IS NOT NULL ORDER BY seq DESC LIMIT 1""",
                (self.account,),
            ).fetchone()
            if not row:
                raise RuntimeError("No verified rename or waypoint batch to undo")
            run_id = row[0]
        rows = self._actions(
            """operation IN ('rename','enrich') AND run_id=? AND status='verified'
            AND after IS NOT NULL AND seq NOT IN
            (SELECT undo_seq FROM history WHERE account=? AND operation IN ('rollback','unenrich')
            AND status='verified' AND undo_seq IS NOT NULL)""",
            (run_id, self.account),
        )
        if not rows and (self.rollback_intent() or "").partition(":")[0] != run_id:
            raise RuntimeError("Unknown or already restored batch")
        return rows
