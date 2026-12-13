import math

import pytest

from routesmith.geometry import Geometry, duplicates, fingerprint, similar, validate
from routesmith.models import Detail, Tour, Track

A = (0.0, 0.0)
B = (0.0, 0.01)
C = (0.01, 0.01)
D = (0.01, 0.0)
SQUARE = ((A, B, C, D, A),)


def detail(tour_id: int, track: Track = SQUARE, sport: str = "cycling") -> Detail:
    return Detail(Tour(tour_id, "Route", sport, "rev"), track)


@pytest.mark.parametrize(
    "track",
    [
        (),
        ((),),
        ((A,),),
        ((A, A),),
        ((A, B), (C, C)),
        ((A, (0, math.nan)),),
        ((A, (math.inf, 0)),),
        ((A, (91, 0)),),
        ((A, (0, -181)),),
    ],
)
def test_invalid_tracks_cannot_be_fingerprinted(track: Track):
    with pytest.raises(ValueError):
        validate(track)
    with pytest.raises(ValueError):
        fingerprint(track)


def test_exact_ordered_fingerprints_preserve_every_vertex_and_segment():
    tracks = [
        ((A, B, C, D),),
        ((A, B), (C, D)),
        ((A, B, B, C, D),),
        ((D, C, B, A),),
        ((A, (0.0, math.nextafter(B[1], 1)), C, D),),
    ]
    assert len({fingerprint(track) for track in tracks}) == len(tracks)
    assert len(fingerprint(SQUARE)) == 64


def test_exact_groups_keep_highest_numeric_id_independent_of_metadata_and_order():
    original = Detail(Tour(8, "Edited title", "cycling", "older"), SQUARE, (1, 2, 3, 4, 5))
    tours = [original, detail(100), detail(99), detail(200, sport="hiking")]
    assert duplicates(tours) == duplicates(tours[::-1]) == {8: 100, 99: 100}
    assert similar(tours[:3]) == []


@pytest.mark.parametrize("sport", ["", "unknown", "  "])
def test_missing_sport_never_qualifies_for_deletion(sport: str):
    tours = [detail(1, sport=sport), detail(2, sport=sport)]
    assert not duplicates(tours)
    assert "unknown sport" in similar(tours)[0][2]


@pytest.mark.parametrize(
    ("candidate", "reason"),
    [
        (detail(2, ((A, D, C, B, A),)), "reversed"),
        (detail(2, ((A, (0.0, 0.005), B, C, D, A),)), "resampled"),
        (detail(2, ((A, B, C), (C, D, A))), "near"),
        (detail(2, sport="hiking"), "different sport"),
    ],
)
def test_approximate_and_cross_sport_matches_are_review_only(candidate: Detail, reason: str):
    tours = [candidate, detail(1)]
    assert not duplicates(tours)
    [(first, second, why)] = similar(tours)
    assert (first, second) == (1, 2)
    assert reason in why


def test_different_paths_and_transitive_near_neighbors_stay_separate():
    assert not similar([detail(1, ((A, B, C),)), detail(2, ((A, D, C),))])
    tours = [
        detail(i, (((lat, 0.0), (lat, 0.01)),)) for i, lat in enumerate((0.0, 0.0007, 0.0014), 1)
    ]
    assert [(a, b) for a, b, _ in similar(tours)] == [(1, 2), (2, 3)]
    assert not duplicates(tours)


def test_distance_sampling_interpolates_across_uneven_spacing_and_repeated_points():
    g = Geometry(((A, A, (0.0, 0.001), (0.0, 0.002), B),))
    assert g.length_m == pytest.approx(1111.95, abs=0.1)
    assert g.sample(g.length_m / 2)[1] == pytest.approx((0, 0.005))
    assert len(g.sample(g.length_m / 57)) == 58
    assert g.sample(2 * g.length_m) == [A, B]
    with pytest.raises(ValueError):
        g.sample(0)


def test_segment_breaks_never_contribute_distance_projection_or_climb():
    g = Geometry(((A, B), (C, D)))
    assert g.length_m == pytest.approx(2223.9, abs=0.1)
    assert g.project((0.01, 0.005)) == pytest.approx((1667.9, 0), abs=0.1)
    assert g.project((0.005, 0.01))[1] > 550
    assert g.sample(g.length_m / 4)[3] == pytest.approx((0.01, 0.005))
    assert g.facts((10, 15, 100, 96))["elevation"] == "10–100 m, 5 m ascent, 4 m descent"
    assert "elevation" not in g.facts((10, None, 100, 96))
    assert "elevation" not in g.facts((10, 15))


def test_projection_interpolation_and_direction_across_antimeridian():
    g = Geometry((((0, 179.99), (0, -179.99)),))
    assert g.length_m == pytest.approx(2223.9, abs=0.1)
    assert abs(g.sample(g.length_m / 2)[1][1]) == pytest.approx(180)
    assert g.project((0.001, -180)) == pytest.approx((1111.95, 111.195), abs=0.1)
    assert g.facts(())["direction"] == "E"


def test_shapes_distinguish_short_transfers_loops_and_retraced_tracks():
    assert Geometry(((A, (0.0, 0.001)),)).shape == "point to point"
    assert Geometry(SQUARE).shape == "loop"
    out = Geometry(((A, B, C, B, (0.0, 0.002), A),))
    assert out.shape == "out and back"
    assert out.farthest == C
    assert out.facts(()) == {
        "shape": "out and back",
        "distance": "4.4 km",
        "direction": "NE to farthest point",
    }


def test_loop_direction_requires_a_clear_rotation():
    assert Geometry(SQUARE).facts(())["direction"] == "counterclockwise"
    assert Geometry(((A, D, C, B, A),)).facts(())["direction"] == "clockwise"
    assert "clockwise" not in Geometry(((A, C, D, B, A),)).facts(())["direction"]


def test_climb_location_uses_all_segments_and_no_phantom_rise():
    geo = Geometry(((A, B), (C, D)))
    assert geo.facts((0, 100, 800, 810))["climb"] == "km 0.0–1.1, +100 m, 9.0% average"
    assert "climb" not in geo.facts((0, 5, 800, 810))
    assert "climb" not in geo.facts((0, None, 800, 810))


def test_climbs_ranked_by_gain_even_with_duplicate_points():
    route = Geometry(((A, A, B, C, D),))
    assert route.stations == pytest.approx((0, 0, 1112, 2224, 3336), abs=1)
    assert route.at_stop(1, A) and not route.at_stop(3, A)
    heights: list[float] = [200, 200, 300, 220, 900]
    climbs = route.climbs(heights)
    assert [r.gain_m for r in climbs] == [680, 100]
    assert climbs[1].grade == pytest.approx(0.09, abs=0.001)
    facts = route.facts(tuple(heights))
    assert facts["terrain"] == "mountainous" and "250–500 m" in facts["elevation_distribution"]
