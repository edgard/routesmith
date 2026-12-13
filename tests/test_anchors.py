from contextlib import closing
from dataclasses import replace
from unittest.mock import Mock

import pytest
import shapely as sh

from routesmith.anchors import (
    Anchor,
    _single_visit,
    insertable,
    match,
    match_highlights,
    service_role,
    stop_budget,
)
from routesmith.cache import Cache
from routesmith.enrichment import Enricher
from routesmith.geometry import Geometry
from routesmith.models import Detail, Evidence, Highlight, Stop, Tour
from routesmith.rider import analyze

STOP = Stop(1, (0.0, 0.01))
DETAIL = Detail(
    Tour(1, "Planned tour", "bike", "v1"),
    (((0.0, 0.0), STOP.location, (0.0, 0.02)),),
    stops=(STOP,),
    timeline_complete=True,
)


@pytest.fixture
def fetch():
    return Mock(
        return_value={
            "elements": [
                {
                    "type": "node",
                    "id": 11,
                    "lat": 0.0,
                    "lon": 0.01,
                    "tags": {"tourism": "museum", "name": "Muzeum Łąki"},
                }
            ]
        }
    )


@pytest.fixture
def enricher(monkeypatch, fetch):
    with Cache("test", isolated=True) as cache, closing(Enricher(cache, Mock())) as enricher:
        monkeypatch.setattr(enricher, "_fetch", fetch)
        yield enricher


@pytest.mark.parametrize(
    "detail",
    [
        replace(DETAIL, timeline_complete=False),
        replace(DETAIL, stops=()),
        replace(DETAIL, stops=(STOP, replace(STOP, name="Existing"))),
        replace(DETAIL, waypoint_indices=(1,)),
        replace(DETAIL, highlight_indices=(("hlp:1", 1),)),
        replace(DETAIL, stops=(Stop(0, (0.0, 0.0)), Stop(2, (0.0, 0.02)))),
        replace(DETAIL, track=((STOP.location, STOP.location, (0.0, 0.02)),)),
        replace(DETAIL, track=(((0.0, 0.0), STOP.location, STOP.location),)),
        replace(DETAIL, track=(((0.0, 0.0), STOP.location), (STOP.location, (0.0, 0.02)))),
        *[
            replace(DETAIL, stops=(replace(STOP, **change),))
            for change in (
                {"index": -1},
                {"index": 3},
                {"index": True},
                {"protected": True},
                {"reference": "hlp:1"},
                {"highlight": Highlight("Summit")},
                {"name": "Already named"},
                {"category": 0},
                {"description": "Take a break"},
                {"end_index": 2},
                {"location": (float("nan"), 0.01)},
                {"location": (0.0002, 0.01)},  # over 20 m from the track sample
            )
        ],
    ],
)
def test_ineligible_stops_make_no_map_requests(enricher, fetch, detail):
    assert enricher.anchors(detail) == []
    fetch.assert_not_called()


def test_use_the_same_verified_map_cells_for_titles_and_stops(enricher, fetch):
    assert any(e.value == "Muzeum Łąki" for e in enricher.build(DETAIL))
    expected = Anchor(
        1, "Muzeum Łąki", "museum", Geometry(DETAIL.track).stations[1], 0, True, "OSM node/11"
    )
    assert enricher.anchors(DETAIL) == [expected]
    assert enricher.anchors(DETAIL) == [expected]
    fetch.assert_called_once()


def test_incomplete_coverage_suppresses_labels_then_retries_missing_cells(enricher, fetch):
    detail = replace(DETAIL, track=(((0.0, 0.0), STOP.location, (0.0, 0.2)),))
    fetch.side_effect = [fetch.return_value, RuntimeError("unavailable"), fetch.return_value]
    assert enricher.anchors(detail) == []
    assert enricher.last_error == "unavailable"
    assert enricher.anchors(detail)[0].name == "Muzeum Łąki"
    assert not enricher.last_error and fetch.call_count == 3


def feature(shape, name="Park Łąki", category="park", source="OSM way/1"):
    return {"name": name, "category": category, "source": source, "geometry": shape.wkb_hex}


@pytest.mark.parametrize(
    "shape,expected",
    [
        (sh.Point(0.01, -0.00015), None),  # only the sample is within 25 m
        (sh.Point(0.01, 0.00030), None),  # only the planner stop is within 25 m
        (sh.Point(0.01, 0.00022), 24.46),
        (sh.box(0.009, -0.001, 0.011, 0.00005), 5.56),  # only sample inside
        (sh.box(0.009, -0.001, 0.011, 0.001), 0.0),
    ],
)
def test_require_both_indexed_track_point_and_stop_near_feature(
    enricher, monkeypatch, shape, expected
):
    detail = replace(DETAIL, stops=(replace(STOP, location=(0.0001, 0.01)),))
    monkeypatch.setattr(enricher, "_records", lambda _: [feature(shape)])
    result = enricher.anchors(detail)
    if expected is None:
        assert result == []
    else:
        [anchor] = result
        assert anchor.offset_m == pytest.approx(expected, abs=0.1)
        assert anchor.direct is (expected == 0.0)


@pytest.mark.parametrize(
    "record",
    [
        feature(sh.Point(0.01, 0), name)
        for name in (
            "",
            "test@example.com",
            "Brewer 50.1234, 20.3456",
            "hlp:1",
            "token=abc",
            "Field=Value",
            "National Park 123456",
            "X" * 31,
            "Park\u202eLake",
        )
    ]
    + [
        feature(sh.Point(0.01, 0.00001), "X" * 26),
        feature(sh.Point(0.01, 0), category="residential"),
        feature(sh.Point(0.01, 0), source="Nominatim"),
    ],
)
def test_reject_unsafe_or_unsupported_labels(enricher, monkeypatch, record):
    monkeypatch.setattr(enricher, "_records", lambda _: [record])
    assert enricher.anchors(DETAIL) == []


@pytest.mark.parametrize(("offset", "size"), [(0, 30), (0.00001, 25)])
def test_waypoint_limit_allows_full_native_name_and_counts_near_prefix(
    enricher, monkeypatch, offset, size
):
    name = "Ł" * size
    records = [
        feature(sh.Point(0.01, 0), "Extra" + "A" * 26, source="OSM node/1"),
        feature(sh.Point(0.01, offset), name, source="OSM node/2"),
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    [place] = enricher.anchors(DETAIL)
    assert place.name == name and place.direct == (offset == 0)


def test_match_route_position_by_index_even_when_revisiting_a_place(enricher):
    track = (*DETAIL.track[0], STOP.location, (0.0, 0.0))
    detail = replace(DETAIL, track=(track,), stops=(replace(STOP, index=3),))
    [anchor] = enricher.anchors(detail)
    assert anchor.along_m == Geometry(detail.track).stations[3]
    assert enricher.anchors(replace(detail, waypoints=("Near MUZEUM LAKI",))) == []


def test_prefer_distinct_and_distributed_matches_in_route_order(enricher, monkeypatch):
    track = tuple((0.0, i / 20) for i in range(7))
    detail = replace(DETAIL, track=(track,), stops=tuple(Stop(i, track[i]) for i in range(1, 6)))
    records = [
        feature(sh.Point(0.05, 0), "Most Łąki", "bridge", "OSM way/1"),
        feature(sh.Point(0.1, 0), "MOST LAKI", "bridge", "OSM way/2"),
        feature(sh.Point(0.15, 0), "Park", "park", "OSM relation/3"),
        feature(sh.Point(0.2, 0), "Park East", "park", "OSM way/4"),
        feature(sh.Point(0.25, 0), "Museum", "museum", "OSM node/5"),
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    anchors = enricher.anchors(detail)
    assert [a.index for a in anchors] == [1, 3, 5]
    records.reverse()
    assert enricher.anchors(detail) == anchors


ENDPOINTS = replace(
    DETAIL, stops=(Stop(0, (0.0, 0.0)), Stop(2, (0.0, 0.02))), routed_legs=((0, 2),)
)


def test_additional_candidates_require_opt_in_and_verified_routed_leg(enricher, fetch):
    assert not enricher.anchors(ENDPOINTS)
    enricher.prepare_library([ENDPOINTS], allow_insert=True)
    for changed in (
        replace(ENDPOINTS, timeline_complete=False),
        replace(ENDPOINTS, routed_legs=()),
        replace(ENDPOINTS, routed_legs=((1, 2),)),
        replace(ENDPOINTS, stops=ENDPOINTS.stops[::-1]),
        replace(ENDPOINTS, waypoint_indices=(1,)),
        replace(ENDPOINTS, highlight_indices=(("hlp:1", 1),)),
    ):
        assert not enricher.anchors(changed)
    fetch.assert_not_called()
    [a] = enricher.anchors(ENDPOINTS)
    assert a.insert and a.index == 1 and a.direct
    assert a.along_m == Geometry(ENDPOINTS.track).stations[1]
    assert not enricher.anchors(DETAIL)[0].insert
    fetch.assert_called_once()
    enricher.prepare_library([ENDPOINTS])
    assert not enricher.anchors(ENDPOINTS)


def test_never_insert_at_revisited_vertices_or_inside_highlight_segments():
    track = ((0.0, 0.0), (0.0, 0.01), (0.0, 0.02), (0.0, 0.01), (0.0, 0.03))
    stops = (Stop(0, track[0]), Stop(4, track[4]))
    route = replace(DETAIL, track=(track,), stops=stops)
    assert insertable(route) == {2}
    segment = replace(stops[0], reference="hls:22", end_index=3)
    assert not insertable(replace(route, stops=(segment, stops[1])))
    assert not insertable(replace(route, track=(track, track)))


def test_library_prefers_fresh_names_and_remembers_this_runs_choices(enricher, monkeypatch):
    other = replace(DETAIL, tour=replace(DETAIL.tour, id=2))
    records = [
        feature(sh.Point(0.01, 0), "Łąki", source="OSM way/1"),
        feature(sh.Point(0.01, 0), "Meadows", source="OSM way/2"),
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    enricher.prepare_library([DETAIL, replace(other, waypoints=("Near LAKI",))])
    assert enricher.anchors(DETAIL)[0].name == "Meadows"
    enricher.prepare_library([DETAIL, other])
    assert enricher.anchors(DETAIL)[0].name == "Łąki"
    assert enricher.anchors(other)[0].name == "Meadows"
    assert enricher.anchors(DETAIL)[0].name == "Łąki"


def test_prefer_distinct_midride_services_and_landmarks_to_start_and_finish(enricher, monkeypatch):
    track = tuple((0.0, lon) for lon in (0, 0.01, 0.12, 0.25, 0.38, 0.49, 0.50))
    route = replace(
        DETAIL, track=(track,), stops=(Stop(0, track[0]), Stop(6, track[-1])), routed_legs=((0, 6),)
    )
    kinds = ("cafe", "drinking_water", "castle", "bicycle_repair_station", "ferry_terminal")
    records = [
        feature(sh.Point(*track[i][::-1]), f"Point {i}", category, f"OSM node/{i}")
        for i, category in enumerate(kinds, 1)
    ]
    records.append(feature(sh.Point(0.12, 0.0003), "Too far", "drinking_water", "OSM node/6"))
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    enricher.prepare_library([route], allow_insert=True)
    anchors = enricher.anchors(route)
    assert [a.index for a in anchors] == [2, 3, 4]
    assert all(a.insert and a.offset_m == 0 for a in anchors)
    assert {a.category for a in anchors} == {"drinking_water", "castle", "bicycle_repair_station"}


def test_shortlist_keeps_best_remaining_stop_before_sorting_by_distance(enricher, monkeypatch):
    track = tuple((0.0, i / 20) for i in range(7))
    route = replace(DETAIL, track=(track,), stops=tuple(Stop(i, track[i]) for i in range(1, 6)))
    records = [
        feature(sh.Point(0.05, 0), "Park", "park", "OSM way/1"),
        feature(sh.Point(0.15, 0), "Water point", "water_point", "OSM node/3"),
        feature(sh.Point(0.25, 0), "Bridge", "bridge", "OSM way/5"),
    ]
    fetch = Mock(return_value=records)
    monkeypatch.setattr(enricher, "_records", fetch)
    assert enricher.anchors(route, 0) == []
    fetch.assert_not_called()
    assert [a.index for a in enricher.anchors(route, 1)] == [3]
    assert [a.index for a in enricher.anchors(route)] == [1, 3, 5]


def test_ambiguous_feature_across_cached_cells_is_skipped(enricher, monkeypatch):
    records = [
        feature(sh.Point(0.01, 0), "Park", "park", "OSM way/1"),
        feature(sh.Point(0.01, 0), "Other", "park", "OSM way/1"),
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert not enricher.anchors(DETAIL)


@pytest.mark.parametrize(
    "tags,expected",
    [
        ({"amenity": "drinking_water"}, "Drinking water"),
        ({"amenity": "water_point"}, "Water point"),
        ({"amenity": "bicycle_repair_station"}, "Bicycle repair station"),
        ({"shop": "bicycle", "name": "Warsztat Łąki"}, "Warsztat Łąki"),
        ({"amenity": "cafe", "name": "Kawa"}, "Kawa"),
        ({"shop": "bakery"}, "Bakery"),
        ({"railway": "halt"}, "Railway halt"),
        ({"amenity": "ferry_terminal"}, "Ferry terminal"),
        ({"amenity": "fountain"}, None),
        ({"amenity": "drinking_water", "drinking_water": "no"}, None),
        ({"amenity": "cafe", "access": "private"}, None),
        ({"shop": "bicycle", "disused": "yes"}, None),
        ({"amenity": "cafe", "opening_hours": "closed"}, None),
        ({"amenity": "cafe", "name": "https://example.test"}, None),
    ],
)
def test_verified_cycling_facilities_stay_out_of_title_evidence(enricher, fetch, tags, expected):
    node = fetch.return_value["elements"][0]
    node.update(lat=0.0001, tags=tags)
    anchors = enricher.anchors(DETAIL)
    if expected:
        [a] = anchors
        assert not a.direct and a.name == expected
        assert a.offset_m == pytest.approx(11.12, abs=0.1)
    else:
        assert not anchors
    assert not any(e.source == "OSM node/11" for e in enricher.build(DETAIL))
    fetch.assert_called_once()
    query = fetch.call_args.args[1]["data"]
    assert 'nwr["amenity"' in query and 'nwr["shop"' in query and 'nwr["railway"' in query


HIGHLIGHT = Highlight("Muzeum Łąki", STOP.location, "highlight_point")
LINKED = replace(STOP, reference="hlp:10", protected=True, highlight=HIGHLIGHT)
SOURCE = replace(DETAIL, tour=replace(DETAIL.tour, id=2), stops=(LINKED,))


def test_share_only_once_and_only_from_another_route():
    second = replace(SOURCE, tour=replace(SOURCE.tour, id=3))
    assert match_highlights([DETAIL, SOURCE, second], DETAIL) == {1: ("hlp:10", HIGHLIGHT)}
    assert match_highlights([replace(SOURCE, tour=DETAIL.tour)], DETAIL) == {}


@pytest.mark.parametrize(
    "target",
    [
        replace(DETAIL, timeline_complete=False),
        replace(DETAIL, stops=(replace(STOP, protected=True),)),
        replace(DETAIL, stops=(replace(STOP, description="My note"),)),
        replace(DETAIL, stops=(replace(STOP, category=0),)),
        replace(DETAIL, stops=(replace(STOP, reference="cnw:4"),)),
        replace(DETAIL, stops=(replace(STOP, end_index=3),)),
        replace(DETAIL, stops=(replace(STOP, index=0, location=(0, 0)),)),
        replace(DETAIL, stops=(replace(STOP, location=(0.0001, 0.01)),)),
        replace(DETAIL, track=(((0, 0), (0.0001, 0.01), (0, 0.02)),)),
        replace(DETAIL, highlights=("hlp:10",)),
        replace(DETAIL, highlights=("hl:10",)),
        replace(DETAIL, highlight_indices=(("hlp:10", 2),)),
        replace(DETAIL, waypoints=("Near MUZEUM LAKI",)),
        replace(DETAIL, stops=(STOP, replace(LINKED, index=0, reference="hlp:33"))),
    ],
)
def test_no_overwrites_duplicates_or_distant_matches(target):
    assert not match_highlights([SOURCE], target)


@pytest.mark.parametrize(
    "source",
    [
        replace(SOURCE, timeline_complete=False),
        replace(SOURCE, highlights=("hlp:99",)),
        replace(SOURCE, highlight_indices=(("hlp:10", 2),)),
        replace(SOURCE, tour=replace(SOURCE.tour, sport="hike")),
        replace(SOURCE, stops=(LINKED, replace(LINKED, index=2))),
        replace(SOURCE, track=(((0, 0), (0.0001, 0.01), (0, 0.02)),)),
        *[
            replace(SOURCE, stops=(replace(LINKED, **change),))
            for change in (
                {"location": (0.0001, 0.01)},
                {"location": (float("nan"), 0.01)},
                {"reference": "cnw:1", "name": "Private"},
                {"reference": "hls:10"},
                {"reference": "hl:10"},
                {"reference": "hlp:0"},
                {"reference": "hlp:10/other"},
                {"name": "My stop"},
                {"end_index": 3},
                {"highlight": None},
                {"highlight": replace(HIGHLIGHT, kind="highlight_segment")},
                {"highlight": replace(HIGHLIGHT, name="user@example.com")},
                {"highlight": replace(HIGHLIGHT, name="hlp:10")},
                {"highlight": replace(HIGHLIGHT, flagged=True)},
                {"highlight": replace(HIGHLIGHT, poor_quality=True)},
                {"highlight": replace(HIGHLIGHT, point=None)},
                {"highlight": replace(HIGHLIGHT, point=(float("nan"), 0.01))},
                {"highlight": replace(HIGHLIGHT, point=(0.0001, 0.01))},
            )
        ],
    ],
)
def test_reject_unverified_or_personal_highlight_sources(source):
    assert not match_highlights([source], DETAIL)


@pytest.mark.parametrize(
    "other",
    [
        replace(LINKED, reference="hlp:20", highlight=replace(HIGHLIGHT, name="Another")),
        replace(LINKED, highlight=replace(HIGHLIGHT, flagged=True)),
        replace(LINKED, highlight=replace(HIGHLIGHT, name="Another")),
        replace(LINKED, highlight=replace(HIGHLIGHT, point=(0.2, 0.1))),
    ],
)
def test_competing_or_contradictory_evidence_fails_closed(other):
    second = replace(SOURCE, tour=replace(SOURCE.tour, id=3), stops=(other,))
    assert not match_highlights([SOURCE, second], DETAIL)
    assert not match_highlights([second, SOURCE], DETAIL)


def test_return_visits_include_track_crossings_between_samples():
    outward = DETAIL.track[0]
    for extra in ((STOP.location,), ((0, 0.0),)):
        target = replace(DETAIL, track=((*outward, *extra),))
        assert not match_highlights([SOURCE], target)
    # Dense adjacent track samples form one visit unless several stops compete.
    dense = replace(DETAIL, track=(((0, 0), STOP.location, (0, 0.01001), (0, 0.02)),))
    assert match_highlights([SOURCE], dense) == {1: ("hlp:10", HIGHLIGHT)}
    both = replace(dense, stops=(STOP, Stop(2, (0, 0.01001))))
    assert not match_highlights([SOURCE], both)
    protected = replace(dense, stops=(STOP, Stop(2, (0, 0.01001), protected=True)))
    assert not match_highlights([SOURCE], protected)


def test_native_places_use_the_requested_radius_for_a_return_crossing():
    # The return leg passes 17 m away. A native place 25 m away has two
    # possible visits even though only one qualifies for a 10 m Highlight.
    track = (((0.0, 0.0), (0.0, 0.02), (0.00015, 0.02), (0.00015, 0.0)),)
    assert _single_visit(track, STOP.location)
    assert not _single_visit(track, STOP.location, radius_m=25)


def test_enrichment_caps_distinct_point_matches_in_track_order():
    track = tuple((0.0, i / 5) for i in range(7))
    target = replace(DETAIL, track=(track,), stops=tuple(Stop(i, track[i]) for i in range(1, 6)))
    names = ["Park Łąki", "PARK LAKI", "River", "Valley", "Church"]
    stops = tuple(
        replace(
            stop,
            reference=f"hlp:{stop.index}",
            highlight=Highlight(name, stop.location, "highlight_point"),
        )
        for stop, name in zip(target.stops, names, strict=True)
    )
    source = replace(SOURCE, track=(track,), stops=stops)
    assert list(match_highlights([source], target)) == [3, 4, 5]
    unique = replace(stops[1], highlight=Highlight("Forest", track[2], "highlight_point"))
    source = replace(source, stops=(unique, stops[0], *stops[2:]))
    assert list(match_highlights([source], target)) == [1, 2, 3]


def test_osm_anchors_reserve_existing_highlight_names(enricher):
    target = replace(DETAIL, stops=(replace(LINKED, index=0), STOP))
    assert not enricher.anchors(target)


def _route(points_km):
    track = tuple((0.0, km / 111.195) for km in points_km)
    return replace(DETAIL, track=(track,), stops=tuple(Stop(i, p) for i, p in enumerate(track)))


@pytest.mark.parametrize(
    ("distance", "expected"), [(4, 1), (23, 2), (43, 3), (85, 5), (139, 8), (233, 10)]
)
def test_budget_uses_track_length_instead_of_stale_tour_distance(distance, expected):
    assert stop_budget(_route([0, distance])) == expected


def test_existing_places_cover_separate_parts_of_the_route():
    route = _route([0, 15, 15.3, 35, 40])
    a, b, c, d, e = route.stops
    b = replace(b, reference="poi:n2", name="Museum", protected=True)
    c = replace(c, name="Coffee", protected=True)
    d = replace(d, name="Bakery", protected=True)
    assert stop_budget(route) == 3
    assert stop_budget(replace(route, stops=(a, b, c, e))) == 2
    assert stop_budget(replace(route, stops=(a, b, c, d, e))) == 1
    scenic = tuple(replace(s, highlight=HIGHLIGHT) for s in route.stops)
    assert stop_budget(replace(route, stops=scenic)) == 2


def test_long_ride_fills_large_gaps_between_existing_stops(enricher, monkeypatch):
    route = _route([0, 15, 48, 74, 96, 126, 139])
    records = [
        feature(sh.Point(*route.track[0][i][::-1]), name, category, f"OSM node/{i}")
        for i, (name, category) in enumerate(
            (
                ("First Park", "park"),
                ("Zdrowy Chleb", "bakery"),
                ("Repair", "bicycle_repair_station"),
                ("Shelter", "shelter"),
                ("Bike shop", "bicycle"),
            ),
            1,
        )
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    picks = enricher.anchors(route)
    assert [a.index for a in picks] == [1, 2, 3, 4, 5]
    assert picks[1].waypoint_name == "Bakery · Zdrowy Chleb"
    assert picks[2].source == "OSM node/3"
    assert picks[4].waypoint_name == "Bike shop"
    marked = replace(route, waypoints=("Bakery · Zdrowy Chleb",))
    assert 2 not in [a.index for a in enricher.anchors(marked)]


def test_only_one_shop_on_a_short_ride_even_with_several_candidates(enricher, monkeypatch):
    route = _route([0, 1.2, 1.8, 2.5, 4.1])
    records = [
        feature(sh.Point(*route.track[0][i][::-1]), f"Shop {i}", "convenience", f"OSM node/{i}")
        for i in [1, 2, 3]
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert [a.index for a in enricher.anchors(route)] == [2]


def test_place_anchored_to_closest_eligible_sample_even_with_better_spacing_elsewhere(
    enricher, monkeypatch
):
    route = _route([0, 8.0, 8.009, 20])
    records = [feature(sh.Point(*route.track[0][1][::-1]), "Shop", "bicycle")]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    [anchor] = enricher.anchors(route)
    assert anchor.index == 1 and anchor.direct


def test_known_crossing_can_displace_a_less_useful_generated_stop(enricher, monkeypatch):
    route = _route([0, 29, 32, 54])
    saved = replace(route.stops[1], reference="cnw:1", name="Near Shop", protected=True)
    original = replace(route, stops=(route.stops[0], saved, *route.stops[2:]))
    records = [
        feature(sh.Point(*route.track[0][1][::-1]), "Shop", "convenience", "OSM node/1"),
        feature(sh.Point(*route.track[0][2][::-1]), "Ferry", "ferry_terminal", "OSM node/2"),
    ]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    enricher.prepare_library([original])
    assert enricher.anchors(route, 1)[0].index == 1
    crossing = replace(route, route_info=(("FERRY", 2, 3),))
    assert enricher.anchors(crossing, 1)[0].index == 2


def test_full_itinerary_can_add_a_service_but_not_scenic_clutter(enricher, monkeypatch):
    route = _route([0, 7, 17, 25, 33, 40, 50])
    stops = list(route.stops)
    for i in (1, 2, 4, 5):
        stops[i] = replace(
            stops[i], reference=f"poi:p{i}", name=f"Park {i}", category=49, protected=True
        )
    route = replace(route, stops=tuple(stops))
    assert stop_budget(route) == 1
    records = [feature(sh.Point(*route.track[0][3][::-1]), "One more park")]
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert enricher.anchors(route) == []
    records.append(
        feature(sh.Point(*route.track[0][3][::-1]), "Tools", "bicycle_repair_station", "OSM node/3")
    )
    assert [a.name for a in enricher.anchors(route)] == ["Tools"]


def test_long_gap_reserves_a_service_between_existing_custom_labels(enricher, monkeypatch):
    route = _route([0, 9, 21, 33, 51, 65])
    records = []
    saved = list(route.stops)
    for i, category in enumerate(["fort", "cafe", "park", "restaurant"], 1):
        name = f"Point {i}"
        records.append(feature(sh.Point(*route.track[0][i][::-1]), name, category, f"OSM node/{i}"))
        if i != 2:
            saved[i] = replace(saved[i], reference=f"cnw:{i}", name=name)
    enricher.prepare_library([replace(route, stops=tuple(saved))])
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert [a.index for a in enricher.anchors(route, stop_budget(route, previous_count=3))] == [
        1,
        2,
        3,
        4,
    ]


@pytest.mark.parametrize(
    "kind", ["MISPLACED_WAYPOINT_CHECK", "UNSUITABLE", "RESTRICTED", "STEPS", "OFF_GRID"]
)
def test_no_automatic_marker_at_a_flagged_stop(enricher, kind):
    route = replace(DETAIL, route_info=((kind, 0, 2),))
    assert not match_highlights([SOURCE], route)
    assert not enricher.anchors(route)


def test_poor_and_duplicate_highlights_do_not_use_up_all_service_slots():
    route = _route([0, 6, 12, 21, 32, 40])
    stops = tuple(
        replace(
            s,
            highlight=replace(HIGHLIGHT, poor_quality=s.index > 2),
        )
        for s in route.stops
    )
    assert stop_budget(replace(route, stops=stops)) == 2
    rejected = replace(LINKED, highlight=replace(HIGHLIGHT, name="Auto Myjnia InnWash"))
    assert not match_highlights([replace(SOURCE, stops=(rejected,))], DETAIL)


@pytest.mark.parametrize(
    "ref,code,label,role",
    [
        ("poi:a", 164, "Water point", "water"),
        ("poi:b", 245, "Tools", "repair"),
        ("poi:c", 6, "Bike business", "shop"),
        ("poi:d", 219, "Station", "rail"),
        ("poi:e", 41, "Lunch", "food"),
        ("poi:f", 999, "Drinking water", ""),
        ("cnw:1", 27, "Near Water point", "water_point"),
        ("cnw:2", 27, "Drinking water · Source", "water"),
        ("cnw:3", 27, "Shop · First", "food"),
        ("cnw:4", 27, "Rail · Central", "rail"),
        ("cnw:5", 27, "Near Bike shop", "shop"),
        ("cnw:6", 27, "Park by the water", ""),
        ("hlp:1", None, "Bike shop", ""),
    ],
)
def test_service_roles_do_not_infer_utility_from_unstructured_names(ref, code, label, role):
    assert service_role(replace(STOP, reference=ref, category=code, name=label)) == role


def _native(route, codes):
    return replace(
        route,
        stops=tuple(
            replace(s, reference=f"poi:a{s.index}", category=codes[s.index], protected=True)
            if s.index in codes
            else s
            for s in route.stops
        ),
    )


def _records(route, rows):
    return [
        feature(sh.Point(*route.track[0][i][::-1]), name, category, f"OSM node/{i}")
        for i, category, name in rows
    ]


def test_multiple_anonymous_fountains_cover_different_stretches(enricher, monkeypatch):
    route = _route([0, 15, 23, 45, 70, 79, 111, 130])
    route = _native(route, {1: 164})
    fountain = replace(route.stops[1], name="Drinking water")
    route = replace(route, stops=(route.stops[0], fountain, *route.stops[2:]))
    records = _records(route, [(i, "drinking_water", "Drinking water") for i in range(2, 7)])
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    selected = enricher.anchors(route)
    assert [a.index for a in selected] == [3, 4, 6]
    assert len({a.source for a in selected}) == 3
    records.reverse()
    assert enricher.anchors(route) == selected
    assert not enricher.anchors(_native(route, {3: 164, 4: 164, 6: 164}))


def test_full_ride_with_repair_still_reserves_space_for_water_and_rail(enricher, monkeypatch):
    route = _route([0, 10, 17, 26, 42, 50, 59, 71, 76, 80])
    route = _native(route, {1: 83, 3: 245, 4: 40, 6: 49, 7: 83})
    records = _records(
        route,
        [
            (2, "supermarket", "Food"),
            (5, "station", "Train station"),
            (8, "water_point", "Water point"),
            (2, "drinking_water", "Drinking water"),
        ],
    )
    records[-1]["source"] = "OSM node/100"
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert [a.category for a in enricher.anchors(route)] == ["drinking_water", "station"]
    # A full set of verified native stops must not attract new filler on rechecks.
    assert not enricher.anchors(_native(route, {2: 164, 5: 219}))


def test_food_closes_gaps_between_resupply_points_even_with_other_support(enricher, monkeypatch):
    route = _route([0, 12, 24, 35, 44, 49, 56, 70, 80, 90])
    route = _native(route, {1: 89, 2: 164, 3: 245, 6: 219, 8: 40})
    records = _records(
        route,
        [(4, "supermarket", "Market"), (5, "bakery", "Bread"), (7, "convenience", "Grocer")],
    )
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert [a.category for a in enricher.anchors(route)] == ["bakery"]


def test_ride_character_changes_stop_order_with_equal_evidence(enricher, monkeypatch):
    route = _route([0, 15, 27, 38, 55])
    records = _records(
        route,
        [(1, "bicycle_repair_station", "Tools"), (2, "bakery", "Bread"), (3, "castle", "Castle")],
    )
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert enricher.anchors(route, 1)[0].category == "bakery"
    rough = replace(route, surface_shares=(("gravel", 0.41),))
    assert enricher.anchors(rough, 1)[0].category == "bicycle_repair_station"
    records.append(
        feature(sh.Point(*route.track[0][3][::-1]), "Well", "drinking_water", "OSM node/9")
    )
    assert enricher.anchors(rough, 1)[0].category == "drinking_water"


def test_short_ride_prefers_sights_over_stores_or_tools(enricher, monkeypatch):
    route = _route([0, 6, 10, 15, 22])
    records = _records(
        route,
        [
            (1, "museum", "Museum"),
            (2, "convenience", "Shop"),
            (3, "bicycle_repair_station", "Tools"),
        ],
    )
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert enricher.anchors(route, 1)[0].category == "museum"


@pytest.mark.parametrize(
    "evidence,category",
    [
        (Evidence("u", "terrain", "urban", "OSM corridor", category="urban"), "museum"),
        (
            Evidence("r", "natural", "Raba", "OSM", 12_000, 20, "river", ("along",)),
            "viewpoint",
        ),
    ],
)
def test_sights_reflect_shared_ride_evidence(evidence, category):
    route = _route([0, 14, 21, 35])
    records = _records(route, [(1, "museum", "Museum"), (2, "viewpoint", "Lookout")])
    geo = Geometry(route.track)
    ride = analyze(route, geo=geo, evidence=[evidence])
    [stop] = match(route, geo, list(route.stops[1:-1]), records, ride=ride, limit=1)
    assert stop.category == category


def test_new_service_can_share_an_area_with_a_verified_cultural_pin(enricher, monkeypatch):
    route = _route([0, 10, 25, 28, 41, 58])
    route = _native(route, {1: 245, 4: 83})
    stops = list(route.stops)
    stops[2] = replace(stops[2], reference="cnw:1", name="Fort")
    enricher.prepare_library([replace(route, stops=tuple(stops))])
    records = _records(route, [(2, "fort", "Fort"), (3, "drinking_water", "Drinking water")])
    monkeypatch.setattr(enricher, "_records", lambda _: records)
    assert [a.index for a in enricher.anchors(route, stop_budget(route, previous_count=1))] == [
        2,
        3,
    ]
