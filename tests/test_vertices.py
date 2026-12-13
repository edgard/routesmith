"""Insertion keeps the track and the original planner legs recoverable."""

from copy import deepcopy
from dataclasses import replace
from unittest.mock import Mock

import pytest

from routesmith import vertices
from routesmith.anchors import Anchor
from routesmith.annotations import propose
from routesmith.cache import Cache
from routesmith.edits import Mark, Proposal
from routesmith.enrichment import Enricher
from routesmith.geometry import Geometry
from routesmith.highlights import Discovery
from routesmith.models import Detail, Highlight, Stop, Tour


def sample():
    points = tuple((50 + i / 1000, 19.0) for i in range(8))
    return Detail(
        Tour(5, "Ride", "racebike", "rev", 780, "private"),
        (points,),
        stops=(Stop(0, points[0]), Stop(7, points[-1])),
        routed_legs=((0, 7),),
        path_digest="baseline",
        timeline_complete=True,
    )


def body(detail):
    coords = [
        {"lat": lat, "lng": lng, "alt": 213.1, "time": i}
        for i, (lat, lng) in enumerate(detail.track[0])
    ]
    return {
        "_embedded": {"coordinates": {"items": coords}},
        "segments": [{"from": 0, "to": 7, "type": "Routed"}],
        "path": [
            {"index": i, "location": {k: v for k, v in coords[i].items() if k != "time"}}
            for i in [0, 7]
        ],
    }


def test_insertion_projection_rejects_repeated_non_routed_and_occupied_indices():
    d = sample()
    for changed, indices in [
        (d, {0}),
        (d, {7}),
        (d, {-1}),
        (replace(d, routed_legs=()), {1}),
        (replace(d, timeline_complete=False), {1}),
        (replace(d, track=((d.track[0][1], *d.track[0][1:]),)), {1}),
    ]:
        with pytest.raises(RuntimeError):
            vertices.project(changed, indices)


def test_two_new_stops_and_a_link_on_original_samples(monkeypatch):
    points = tuple((50 + i / 20, 19.0) for i in range(8))
    d = replace(sample(), track=(points,), stops=(Stop(0, points[0]), Stop(7, points[-1])))
    remote = Mock(return_value={"hlp:42": Highlight("Park", d.track[0][4], "highlight_point")})
    with Cache("x", isolated=True) as db:
        m = Enricher(db, Mock())
        geo = Geometry(d.track)
        monkeypatch.setattr(
            m,
            "anchors",
            lambda det, limit: [
                Anchor(i, name, "park", geo.stations[i], 0, True, "OSM node/8", insert=True)
                for i, name in ((2, "Garden"), (6, "Manor"))
            ],
        )
        discovery = Discovery(db, remote, print)
        p = propose(d, [d], m, None, discovery=discovery)
        assert p and p.links == 1
        assert [x.index for x in p.marks] == [2, 4, 6] and all(x.insert for x in p.marks)
        assert discovery.match(d, {})[4][0] == "hlp:42" and remote.call_count == 2
        before = body(d)
        before["description"] = ""
        original = deepcopy(before)
        after = p.update(before, False)
        assert original == before and after["_embedded"] == original["_embedded"]
        assert [(leg["from"], leg["to"]) for leg in after["segments"]] == [
            (0, 2),
            (2, 4),
            (4, 6),
            (6, 7),
        ]
        assert "time" not in after["path"][1]["location"]
        assert p.update(after, True) == before
        after["segments"][1]["type"] = "OffGrid"
        with pytest.raises(RuntimeError):
            p.update(after, True)
        m.close()


@pytest.mark.parametrize(
    "bad", ["competing", "flagged", "poor", "offtrack", "segment", "private", "loop"]
)
def test_discovery_only_reuses_verified_unambiguous_points(bad):
    d = sample()
    h = Highlight("Park", d.track[0][4], "highlight_point")
    records = {"hlp:42": h}
    if bad == "competing":
        records["hlp:43"] = replace(h, name="A different park")
    elif bad == "flagged":
        records["hlp:42"] = replace(h, flagged=True)
    elif bad == "poor":
        records["hlp:42"] = replace(h, poor_quality=True)
    elif bad == "segment":
        records["hlp:42"] = replace(h, kind="highlight_segment")
    elif bad == "private":
        records["hlp:42"] = replace(h, name="password=private")
    elif bad == "offtrack":
        records["hlp:42"] = replace(h, point=(50.0055, 19.1))
    elif bad == "loop":
        d = replace(d, track=((*d.track[0][:-1], d.track[0][0]),))
    with Cache("x", isolated=True) as db:
        assert not Discovery(db, lambda p, s: records, print).match(d, {})


@pytest.mark.parametrize("bad", ["opaque", "short", "wrong", "grid"])
def test_only_exact_planner_legs_can_be_split(bad):
    doc = body(sample())
    if bad == "opaque":
        doc["segments"][0]["reference"] = "hls:9"
    if bad == "short":
        doc["segments"] = []
    if bad == "wrong":
        doc["segments"][0]["to"] = 6
    if bad == "grid":
        doc["segments"][0]["type"] = "OffGrid"
    p = Proposal("", (Mark(4, "cnw:2", "Park", "At the park.", 32, insert=True),))
    with pytest.raises(RuntimeError):
        p.update(doc, False)
