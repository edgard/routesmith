"""Measurements and editorial hints are independent of titles, stop labels and IDs."""

from collections import Counter
from dataclasses import replace

import pytest

from routesmith.ai import _grounded
from routesmith.geometry import Geometry
from routesmith.library import assign
from routesmith.models import Decision, Detail, Evidence, Tour
from routesmith.rider import CHARACTERS, analyze, surroundings

RIDE = Detail(Tour(1, "Private", "touringbicycle", "v1"), (((0, 0), (0, 0.1), (0, 0.2)),))
ASPHALT = (("asphalt", 1.0),)


def test_evidence_is_measured_even_after_a_long_flat_approach():
    ride = replace(RIDE, track=(((0, 0), (0, 1.1), (0, 1.12)),), elevations=(50, 50, 180))
    profile = analyze(ride)
    assert profile.primary == "endurance" and "climbing" in profile.traits
    assert profile.climbs[0].grade == pytest.approx(0.05846, abs=0.0001)
    assert profile.climbs[0].start_m > 120000
    assert profile.ascent_m == 130
    assert not analyze(replace(ride, ascent_m=20)).climbs
    assert not analyze(replace(ride, elevations=(50, None, 180))).climbs
    assert (
        analyze(
            replace(
                ride, track=(ride.track[0][:2], ((0, 2), (0, 2.1))), elevations=(0, 0, 180, 185)
            )
        ).ascent_m
        == 5
    )


def test_recovery_requires_positive_support_and_no_planner_warnings():
    easy = replace(RIDE, ascent_m=20, surface_shares=ASPHALT)
    assert analyze(easy).traits == ("recovery", "road")
    assert analyze(replace(easy, route_info=(("FERRY", 0, 1),))).traits == ("road",)
    assert analyze(replace(easy, difficulty="expert")).primary == "road"
    assert analyze(RIDE).primary == "touring"
    assert analyze(
        replace(easy, tour=replace(easy.tour, name="Long Gravel Climb", distance_m=200000))
    ) == analyze(easy)


@pytest.mark.parametrize(
    "shares",
    [
        (("asphalt", 0.6), ("asphalt", 0.4)),
        (("gravel", 1.0), ("sand", 0.2)),
        (("dirt", -0.25),),
        (("unknown", 1.0),),
        (("gravel", float("nan")),),
    ],
)
def test_bad_or_unknown_surface_never_establishes_a_ride_type(shares):
    profile = analyze(replace(RIDE, surface_shares=shares))
    assert profile.unpaved_pct is profile.paved_pct is None
    assert profile.traits == ("touring",)


def test_mixed_terrain_never_invents_gravel():
    ride = replace(
        RIDE,
        surface_shares=(("asphalt", 0.6), ("unpaved", 0.1), ("compacted", 0.1), ("unknown", 0.2)),
    )
    profile = analyze(ride)
    assert profile.primary == "mixed" and profile.unpaved_pct == 20 and profile.paved_pct == 60
    assert analyze(replace(ride, surface_shares=(("fine_gravel", 0.3),))).primary == "gravel"


def test_reusable_area_context_distinguishes_crossings_from_riverside_segments():
    geo = Geometry(RIDE.track)
    river = Evidence("e1", "natural", "Wisła", "OSM", 9000, 3, "river", ("past",))
    parallel = replace(river, relations=("along",))
    urban = Evidence("e2", "terrain", "urban", "OSM land use (55%)", category="urban")
    for e in [river, replace(parallel, offset_m=200), replace(parallel, along_m=geo.length_m + 1)]:
        assert not surroundings(geo, [e])
    facts = surroundings(geo, [parallel, urban])
    assert "Wisła" not in repr(facts)
    assert analyze(RIDE, evidence=facts).traits == ("riverside", "urban")
    assert set(analyze(RIDE, evidence=facts).traits) <= CHARACTERS


def test_curator_gets_a_concise_independent_choice_only_if_the_name_is_grounded():
    place = Evidence("e1", "place", "Brzoskwinia", "OSM", 500, 10, "village")
    options = _grounded(
        [{"title": "Brzoskwinia Passage", "evidence": ["e1"]}], {"e1": place}, set(), "", Counter()
    )
    assert [r["title"] for r in options] == ["Brzoskwinia Passage", "Brzoskwinia"]
    assert options[1]["evidence"] == ["e1"]
    assert (
        _grounded(
            [{"title": "Bogus Sweep", "evidence": ["e1"]}], {"e1": place}, set(), "", Counter()
        )
        == []
    )


def test_one_incidental_cliff_does_not_displace_a_defining_village():
    cliff = Evidence("e1", "natural", "Urwisko", "OSM", 1000, 60, "cliff", ("past",))
    village = Evidence("e2", "place", "Wola", "OSM", 1300, 7, "village", ("past",))
    options = [
        Decision("Urwisko", "Supported", (cliff,), score=100),
        Decision("Wola", "Village", (village,), score=95),
    ]
    assert assign({1: options}, {}, {1: "Original"})[1].title == "Wola"
