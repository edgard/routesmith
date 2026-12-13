"""Native places must resolve independently and verify in the saved timeline."""

import json
from dataclasses import asdict, replace

import pytest
import shapely as sh

from routesmith.anchors import Anchor
from routesmith.cache import Cache
from routesmith.edits import Mark, Proposal, apply_edit
from routesmith.komoot import _route_info, KomootError, _place
from routesmith.models import Place
from routesmith.places import NativePlaces
from tests.test_edits import EditorialLibrary, editable

POINT = (0.01004, 0.01)
CARD = Place("poi:Ax87", "Bicycle Repair Station", POINT, 245)
ANCHOR = Anchor(
    1, "Bicycle repair station", "bicycle_repair_station", 1111, 5, False, "OSM node/92"
)
RECORD = dict(
    name=ANCHOR.name,
    category=ANCHOR.category,
    source=ANCHOR.source,
    geometry=sh.to_wkb(sh.Point(*POINT[::-1]), hex=True),
)


class NativeRemote(EditorialLibrary):
    cards = [CARD]
    resolved = CARD
    saved_card = CARD

    def place_tile(self, layer, x, y):
        assert layer == 23
        self.calls["tiles"] += 1
        return self.cards

    def place(self, ref):
        assert ref == CARD.reference
        return self.resolved

    def metadata(self, tour_id):
        detail, raw = super().metadata(tour_id)
        # Native fields exist only in the timeline. The planner row carries the reference.
        card = self.saved_card
        stops = tuple(
            replace(s, name=card.name, category=card.category, poi_location=card.point)
            if s.reference == CARD.reference
            else s
            for s in detail.stops
        )
        return replace(detail, stops=stops), raw


def test_save_and_undo_native_place(tmp_path):
    d = editable()
    remote = NativeRemote({1: d})
    with Cache("x", path=tmp_path / "test.db") as db:
        resolver = NativePlaces(db, remote)
        for _ in range(2):
            assert resolver.resolve(d, ANCHOR, [RECORD]) == CARD
        assert remote.calls["tiles"] == 1
        proposal = Proposal.create(d, "", [], {}, places={1: CARD})
        assert Proposal.load(json.loads(json.dumps(asdict(proposal)))) == proposal
        assert proposal.places == 1 and not proposal.links
        saved = apply_edit(remote, db, d, proposal)
        assert saved.tour.id == d.tour.id and saved.track == d.track
        assert saved.stops[1].poi_location == POINT and saved.stops[1].location != POINT
        assert db.get_detail(saved.tour) == saved
        assert db.state.ownership.last(1)["marks"] == []
        assert set(remote.payloads[0]["path"][1]) == {
            "reference",
            "referenceKey",
            "location",
            "index",
        }
        (original,) = db.state.reversible(db.state.run_id)
        restored = apply_edit(remote, db, saved, proposal, original)
        assert restored.stops == d.stops and restored.track == d.track


@pytest.mark.parametrize(
    "change", ["ambiguous", "category", "displaced", "wrong_id", "missing", "osm", "unavailable"]
)
def test_match_fails_closed(change):
    d = editable()
    remote = NativeRemote({1: d})
    records = [RECORD]
    if change == "ambiguous":
        remote.cards = [CARD, replace(CARD, reference="poi:Other")]
    if change == "category":
        remote.cards = [replace(CARD, category=1)]
    if change == "displaced":
        remote.cards = [replace(CARD, point=(0.01014, 0.01))]
    if change == "wrong_id":
        remote.resolved = replace(CARD, reference="poi:Other")
    if change == "missing":
        remote.cards = []
    if change == "osm":
        records.append({**RECORD, "source": "OSM node/93"})
    if change == "unavailable":

        def failure(layer, x, y):
            raise KomootError("offline")

        remote.place_tile = failure
    with Cache("x", isolated=True) as db:
        assert NativePlaces(db, remote).resolve(d, ANCHOR, records) is None


def test_native_verification_before_and_after_save(tmp_path):
    d = editable()
    remote = NativeRemote({1: d})
    p = Proposal.create(d, "", [], {}, places={1: CARD})
    with Cache("x", path=tmp_path / "test.db") as db:
        remote.resolved = replace(CARD, point=(1, 2))
        with pytest.raises(RuntimeError, match="place moved"):
            apply_edit(remote, db, d, p)
        assert not remote.payloads
        remote.resolved = CARD
        remote.saved_card = replace(CARD, name="Other")
        with pytest.raises(RuntimeError, match="native place"):
            apply_edit(remote, db, d, p)
        assert len(remote.payloads) == len(db.state.pending()) == 1


def test_untrusted_ids_and_flags():
    with pytest.raises(ValueError):
        Mark(1, "poi:../abc", CARD.name, place=replace(CARD, reference="poi:../abc")).fields()
    with pytest.raises(KomootError):
        _place(dict(id=3, category=42, name="Coffee"), "point")
    flags = [
        {
            "type": "FERRY",
            "segments": [{"from": 1, "to": 2}, {"from": False, "to": 2}, {"from": 1, "to": 3}],
        },
        {"type": "UNKNOWN", "segments": [{"from": 0, "to": 1}]},
    ]
    assert _route_info(flags, 3) == (("FERRY", 1, 2),)


def test_another_tile_within_radius_may_disqualify_a_pin(monkeypatch):
    from routesmith.places import _tiles

    center = (0.01, 0.0)
    assert len(_tiles(center)) == 2
    remote = NativeRemote({1: editable()})
    calls = []

    def both(layer, x, y):
        calls.append(x)
        return [replace(CARD, reference=f"poi:id{x}")]

    monkeypatch.setattr("routesmith.places._tiles", lambda pt: _tiles(center))
    monkeypatch.setattr(remote, "place_tile", both)
    with Cache("x", isolated=True) as db:
        assert NativePlaces(db, remote).resolve(editable(), ANCHOR, [RECORD]) is None
        assert len(set(calls)) == 2


def test_automatic_place_reverification_and_repeat_run(monkeypatch, runner):
    from routesmith.library import signature
    from routesmith.models import Decision

    d = replace(editable(), description="Personal description")
    remote = NativeRemote({1: d})
    sync = runner(remote)
    sync.cache.accept(1, signature(d), Decision(d.tour.name, "restored", (), protected=True))
    monkeypatch.setattr(sync.enricher, "_records", lambda geo: [RECORD])
    report = sync.run()
    assert report.places == 1 and report.waypoints == report.links == report.failed == 0
    assert remote.metadata(1)[0].description == d.description
    assert len(remote.payloads) == 1
    assert sync.run().skipped == 1
    assert remote.calls["tiles"] == 1 and len(remote.payloads) == 1


def test_native_lookup_skips_flagged_waypoint_before_request():
    remote = NativeRemote({1: editable()})
    d = replace(editable(), route_info=(("MISPLACED_WAYPOINT_CHECK", 1, 2),))
    with Cache("x", isolated=True) as db:
        assert NativePlaces(db, remote).resolve(d, ANCHOR, [RECORD]) is None
        assert not remote.calls["tiles"]
