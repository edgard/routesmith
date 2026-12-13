"""A read-only check of the actual listing and saved content, with no paid APIs."""

from dataclasses import asdict, replace

import pytest

from routesmith.cache import Cache
from routesmith.edits import Mark, Proposal
from routesmith.library import signature
from routesmith.models import Decision, Detail, Evidence, Stop, Tour
from scripts import benchmark_live, benchmark_saved
from scripts.benchmark import Library
from scripts.benchmark_saved import measure, read

POINTS = ((0.0, 0.0), (0.0, 0.1), (0.0, 0.5), (0.0, 0.9))
TITLE = "Góra"
BASE = Detail(
    Tour(1041324, TITLE, "racebike", "v1"),
    (POINTS,),
    ascent_m=12,
    timeline_complete=True,
    surface_shares=(("unpaved", 0.125), ("asphalt", 0.875)),
    route_info=(("BICYCLE_DISMOUNT", 0, 1),),
    description="Góra on a 100.1 km ride (+12 m). 12.5% of the route is unpaved. Allow for a 11.1 km dismount section near the start.",
)


def test_current_accepted_title_and_factual_measurements_only():
    with Cache("private", isolated=True) as db:
        db.accept(
            BASE.tour.id,
            signature(BASE),
            Decision(TITLE, "Good", (Evidence("e1", "place", TITLE, "OSM"),)),
        )
        report = measure([BASE], db.state)
        assert report["descriptions_with_title_place"] == report["validated_saved_titles"] == 1
        assert report["distance_and_available_ascent_mentioned"] == 1
        assert report["dismount_300m_or_more"]["correct_count_longest_and_position"] == 1
        assert report["unpaved_10pct_or_more"]["correct_share_mentioned"] == 1
        assert TITLE not in str(report) and "1041324" not in str(report)
        other = replace(
            BASE,
            tour=replace(BASE.tour, name="Edited"),
            description=BASE.description.replace("12 m", "112 m")
            .replace("12.5%", "112.5%")
            .replace("11.1 km", "11.2 km"),
        )
        changed = measure([other], db.state)
        assert (
            not changed["validated_saved_titles"]
            and not changed["distance_and_available_ascent_mentioned"]
        )
        assert not changed["dismount_300m_or_more"]["correct_count_longest_and_position"]
        assert not changed["unpaved_10pct_or_more"]["correct_share_mentioned"]


def test_separate_native_and_owned_pins_include_first_and_last_gap():
    water = Stop(1, POINTS[1], "Water", category=164, reference="poi:n4")
    repair = Stop(2, POINTS[2], "Bicycle repair station", category=27, reference="cnw:2")
    ride = replace(BASE, stops=(water, repair))
    with Cache("tester", isolated=True) as db:
        initial = measure([ride], db.state)["marked_services_over_50km"]
        assert initial["water"] == {
            "tours": 1,
            "longest_gap_km": 89.0,
            "median_longest_gap_km": 89.0,
        }
        assert initial["repair"]["tours"] == 0 and initial["repair"]["longest_gap_km"] == 100.1
        mark = Mark(2, repair.reference, repair.name, category=27)
        db.state.ownership.record(
            ride.tour.id, signature(ride), asdict(Proposal("", (mark,))), False
        )
        marked = measure([ride], db.state)["marked_services_over_50km"]
        assert marked["repair"]["tours"] == 1 and marked["repair"]["longest_gap_km"] == 55.6
        assert marked["water"] == initial["water"]


def test_no_coverage_and_normalized_wording():
    with Cache("test", isolated=True) as db:
        assert (
            measure([], db.state)["marked_services_over_50km"]["water"]["median_longest_gap_km"]
            is None
        )
        a = replace(BASE, description="This 45 km loop. Look for Góra.")
        b = replace(
            BASE,
            tour=replace(BASE.tour, id=2),
            description="This 50.3 km loop. Komoot flags steps.",
        )
        report = measure([a, b], db.state)
        assert (
            report["distinct_four_word_openings"] == 1 and report["most_common_opening_count"] == 2
        )
        assert report["tours_using_phrase"] == {"look_for": 1, "komoot_flags": 1}


@pytest.mark.parametrize("script", [benchmark_saved, benchmark_live])
def test_benchmark_help_never_connects(script, monkeypatch):
    monkeypatch.setattr("sys.argv", [script.__name__, "--help"])
    monkeypatch.setattr(script.Komoot, "connect", lambda: pytest.fail("Unexpected connection"))
    with pytest.raises(SystemExit) as exc:
        script.main()
    assert exc.value.code == 0


def test_read_only_snapshot_rejects_mixed_revisions_and_repeated_ids(monkeypatch):
    api = Library({BASE.tour.id: BASE})
    assert read(api) == [BASE] and api.calls["writes"] == 0
    monkeypatch.setattr(api, "discover", lambda: [BASE.tour, BASE.tour])
    with pytest.raises(RuntimeError, match="Repeated"):
        read(api)
    sequence = iter([[BASE.tour], [replace(BASE.tour, revision="v2")]])
    monkeypatch.setattr(api, "discover", lambda: next(sequence))
    with pytest.raises(RuntimeError, match="changed"):
        read(api)
