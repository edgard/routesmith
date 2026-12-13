"""Field provenance survives cache cleanup, interrupted commits and partial undo."""

import sqlite3
from contextlib import closing
from dataclasses import asdict, replace

import pytest

from routesmith.cache import Cache
from routesmith.edits import Mark, Proposal
from routesmith.models import Tour
from routesmith.ownership import Ownership

FIRST = Mark(1, "cnw:1", "Błonia", "About 8 km to the finish.", 32)
SECOND = Mark(2, "cnw:3", "Near Wisła", "About 4 km to the finish.", 27, True)
LINK = Mark(3, "hlp:7", "Komoot Highlight")
INITIAL = Proposal("Original", (FIRST, SECOND, LINK))
EMPTY = {"description": "", "marks": [], "signature": "", "paused": False, "needs_maps": False}
MONTH = 30 * 86400


@pytest.fixture
def db():
    with closing(sqlite3.connect(":memory:")) as connection:
        yield connection


def test_record_and_read_are_account_scoped_and_do_not_commit_other_changes(db):
    a = Ownership(db, "a")
    b = Ownership(db, "b")
    assert a.last(10) == EMPTY and a.due(10, "one")
    with pytest.raises(RuntimeError, match="interrupted"), db:
        a.record(10, "one", asdict(INITIAL), False)
        assert db.in_transaction and a.last(10)["description"] == "Original"
        assert b.last(10) == a.last(11) == EMPTY
        raise RuntimeError("interrupted")
    assert a.last(10) == EMPTY
    with db:
        a.record(10, "one", asdict(INITIAL), False)
    assert a.last(10) == {
        "description": "Original",
        "marks": [asdict(FIRST), asdict(SECOND)],
        "signature": "one",
        "paused": False,
        "needs_maps": False,
    }
    assert b.last(10) == EMPTY and b.due(10, "one")
    assert not db.in_transaction


def test_replacement_removal_and_selective_undo_preserve_untouched_fields(db):
    owner = Ownership(db, "a")
    changed = replace(FIRST, description="About 5 km to the finish.")
    delta = Proposal("Refreshed", (changed,), "Original", (FIRST, SECOND))
    with db:
        owner.record(1, "one", asdict(INITIAL), False)
        owner.record(1, "two", asdict(delta), False)
        assert owner.last(1)["marks"] == [asdict(changed)]
        owner.record(1, "two", asdict(delta.select("descriptions")), True)
        assert owner.last(1) == {
            "description": "Original",
            "marks": [asdict(changed)],
            "signature": "two",
            "paused": True,
            "needs_maps": False,
        }
        owner.record(1, "two", asdict(delta.select("waypoints")), True)
        assert owner.last(1)["marks"] == [asdict(FIRST), asdict(SECOND)]
        owner.record(1, "two", asdict(INITIAL.select("waypoints")), True)
        assert owner.last(1)["marks"] == [] and owner.last(1)["description"] == "Original"
        owner.record(1, "two", asdict(INITIAL.select("descriptions")), True)
        assert owner.last(1) == {**EMPTY, "signature": "two", "paused": True}


def test_map_refill_is_atomic_and_undo_pauses_it(db):
    owner = Ownership(db, "a")
    partial = Proposal("Measured local note", (LINK,), needs_maps=True)
    with pytest.raises(RuntimeError), db:
        owner.record(1, "shape", asdict(partial), False)
        assert owner.last(1)["needs_maps"]
        raise RuntimeError
    assert owner.last(1) == EMPTY
    with db:
        owner.record(1, "shape", asdict(partial), False)
    assert owner.due(1, "shape") and owner.last(1)["needs_maps"]
    assert not Ownership(db, "b").last(1)["needs_maps"]
    assert owner.last(1)["description"] == partial.description
    with db:
        owner.record(1, "shape", asdict(partial.select("descriptions")), True)
    assert not owner.due(1, "shape") and not owner.last(1)["needs_maps"]
    assert owner.last(1)["paused"] and owner.due(1, "new")


def test_expiry_noop_refresh_forced_resume_and_track_change(db, monkeypatch):
    now = 1_800_000_000
    monkeypatch.setattr("routesmith.ownership.time.time", lambda: now)
    owner = Ownership(db, "a")
    owner.checked(7, "shape")
    assert not db.in_transaction and not owner.due(7, "shape")
    with db:
        owner.record(1, "shape", asdict(INITIAL), False)
    changes = db.total_changes
    now += MONTH - 1
    assert not owner.due(1, "shape") and owner.due(1, "different")
    now += 1
    assert owner.due(1, "shape") and owner.due(7, "shape")
    assert db.total_changes == changes
    owner.checked(1, "shape")
    assert not owner.due(1, "shape") and owner.last(1)["description"] == "Original"
    with db:
        owner.record(1, "shape", asdict(INITIAL.select("waypoints")), True)
    now += 24 * MONTH
    assert not owner.due(1, "shape") and owner.due(1, "new")
    owner.checked(1, "shape")  # Explicitly forced refresh with no new edits.
    assert not owner.last(1)["paused"] and not owner.due(1, "shape")
    now += MONTH
    assert owner.due(1, "shape")


def test_malformed_payloads_never_claim_personal_fields_or_highlights(db):
    owner = Ownership(db, "a")
    with db:
        owner.record(1, "shape", {"items": [{"name": "Private"}]}, False)
        owner.record(1, "shape", {"description": {}, "marks": {"name": "Private"}}, False)
        owner.record(
            1,
            "shape",
            {
                "marks": [
                    None,
                    "invalid",
                    {"category": 32},
                    {k: v for k, v in asdict(FIRST).items() if k != "insert"},
                    asdict(LINK),
                    {**asdict(FIRST), "reference": "hlp:7"},
                    {**asdict(FIRST), "category": True},
                    {**asdict(FIRST), "index": False},
                    {**asdict(FIRST), "insert": 1},
                    {**asdict(FIRST), "description": None},
                ]
            },
            False,
        )
    assert owner.last(1) == {**EMPTY, "signature": "shape"}
    with db:
        db.execute("UPDATE field_ownership SET marks='malformed'")
    assert owner.last(1)["marks"] == []


def test_verified_fields_survive_cache_clear_and_history_expiry(tmp_path):
    path = tmp_path / "cache.db"
    before = Tour(1, "Trip", "racebike", "v1")
    with Cache("a", path=path) as cache:
        state = cache.state
        seq = state.begin_edit(before, "shape", {"proposal": asdict(INITIAL)})
        assert state.ownership.last(1) == EMPTY
        state.verified_edit(seq, replace(before, revision="v2"))
        with state.db:
            state.db.execute("UPDATE history SET created=0")
        cache.clear()
    with Cache("a", path=path) as cache:
        assert cache.state.db.execute("SELECT COUNT(*) FROM history").fetchone() == (0,)
        assert cache.state.ownership.last(1)["marks"] == [asdict(FIRST), asdict(SECOND)]
        assert cache.state.ownership.last(1)["description"] == "Original"


def test_changed_writing_rules_recheck_once_unless_restored(db):
    owner = Ownership(db, "a")
    owner.checked(7, "shape")
    with db:
        owner.record(9, "shape", asdict(INITIAL), True)
        db.execute("UPDATE field_ownership SET policy=0")
    assert owner.due(7, "shape")
    assert not owner.due(9, "shape")
    owner.checked(7, "shape")
    assert not owner.due(7, "shape")


@pytest.mark.parametrize("with_edit", [True, False])
@pytest.mark.parametrize("manual", [True, False])
def test_refresh_across_changed_track_preserves_exact_name_only_pin(db, with_edit, manual):
    from routesmith.models import Stop
    from routesmith.ownership import matching_marks

    owner = Ownership(db, "a")
    name_only = replace(FIRST, description="")
    with db:
        owner.record(1, "a", asdict(Proposal("", (name_only,))), False)
    stop = Stop(
        5,
        (0, 0),
        name_only.name,
        "Own note" if manual else "",
        name_only.category,
        name_only.reference,
    )
    assert matching_marks(owner.last(1), "a", (stop,)) == {}
    assert matching_marks(owner.last(1), "b", (stop, stop)) == {}
    if with_edit:
        with db:
            owner.record(1, "b", asdict(Proposal("New description", ())), False, stops=(stop,))
    else:
        owner.checked(1, "b", stops=(stop,))
    owned = owner.last(1)
    assert owned["marks"][0]["index"] == (1 if manual else 5)
    assert bool(matching_marks(owned, "b", (stop,))) != manual
    assert not owner.due(1, "b")
