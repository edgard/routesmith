"""Private, read-only family comparisons and offline quality gates."""

from dataclasses import asdict, replace

import pytest

from routesmith import geometry
from routesmith.edits import Mark, Proposal
from routesmith.families import Families
from routesmith.library import Collection, assign
from routesmith.models import Decision, Evidence, Highlight, Stop
from routesmith.quality import Quality, assess
from scripts.benchmark import _regression
from scripts.benchmark_live import representative
from tests.test_sync import route


def test_family_uses_both_lengths_and_distinguishes_shared_and_unique_sections():
    short = route(1)
    long = replace(route(2), track=(((0, 0), (0.008, 0), (0.04, 0)),))
    facts = {
        1: [Evidence("e1", "place", "Kraków", "Komoot", 100, 0)],
        2: [
            Evidence("e1", "place", "Kraków", "Komoot", 100, 0),
            Evidence("e2", "landmark", "Łąki", "OSM", 3400, 5),
            Evidence("e3", "place", "Village", "OSM", 200, 1),
            Evidence("e4", "place", "Far away", "OSM", 3500, 500),
        ],
    }
    collection = Collection({1: short, 2: long}, facts, {})
    families = collection.families
    assert families.groups == ((1, 2),)
    assert families.coverage(1, 2) == 1
    assert families.coverage(2, 1) == pytest.approx(0.5, abs=0.02)
    _, context = collection.context(2)
    assert context["family_size"] == 2 and context["variant_ids"] == ["e2"]
    assert collection.context(1)[1]["variant_ids"] == []
    familiar = Decision("Kraków", "Shared", (facts[2][0],), score=95)
    precise = Decision("Łąki", "Extension", (facts[2][1],), score=92)
    assert assign({2: [familiar, precise]}, {}, {2: "Old"}, {2: {"e2"}}) == {2: precise}
    assert not geometry.duplicates([short, long])


def test_family_requires_direct_overlap_not_transitive_contact():
    # The long ride includes both halves. Their only contact with each other is one point.
    first = route(1)
    second = replace(route(2), track=(((0.02, 0), (0.04, 0)),))
    bridge = replace(route(3), track=(((0, 0), (0.04, 0)),))
    other = route(4, offset=0.00015)
    rides = [first, second, bridge, other]
    assert Families(rides).groups == Families(rides[::-1]).groups == ((1, 3),)
    assert Families([]).groups == ()


def test_five_route_sample_includes_a_longer_variant_without_extra_requests():
    rides = {i: route(i, str(i), i) for i in range(1, 10)}
    rides[7] = replace(rides[7], track=(((0, 0), (0.02, 0)),))
    rides[8] = replace(rides[8], track=(((0, 0), (0.04, 0)),))
    assert representative(rides)[:2] == [7, 8]
    assert len(representative(rides)) == 5


def test_date_line_and_segment_boundaries():
    a, b = (0, 179.99), (0, -179.99)
    east = replace(route(1), track=((a, b),))
    west = replace(route(2), track=((b, a),))
    elsewhere = replace(route(3), track=(((0, -0.01), (0, 0.01)),))
    gapped = replace(route(4), track=((a, (0.01, a[1])), ((0.01, b[1]), b)))
    assert Families([east, west, elsewhere, gapped]).groups == ((1, 2),)
    assert not geometry.duplicates([east, west, elsewhere, gapped])


def test_variant_facts_must_be_supported_even_for_reversed_routes():
    a = route(1)
    b = route(2)
    b = replace(b, tour=replace(b.tour, sport="touringbicycle"), track=(a.track[0][::-1],))
    start = Evidence("e1", "waypoint", "Łódź", "Komoot", 0, 0, relations=("from",))
    finish = replace(start, along_m=2200, relations=("to",))
    sport = Evidence("e2", "sport", "racebike", "Komoot")
    profiles = {1: [start, sport], 2: [finish, replace(sport, value="touringbicycle")]}
    pair = Collection({1: a, 2: b}, profiles, {})
    assert not pair.sport_titles  # No common mid-ride place for a shared title.
    _, info = pair.context(1)
    assert info["endpoint_ids"] == ["e1"] and info["variant_ids"] == ["e2"]
    # A shared approach alone does not justify a sport suffix.
    longer = replace(b, track=(((0.04, 0), (0.008, 0), (0, 0)),))
    overlap = Collection({1: a, 2: longer}, profiles, {})
    assert overlap.families.groups == ((1, 2),) and not overlap.variant_ids(1)
    profiles[2] = []
    _, info = Collection({1: a, 2: b}, profiles, {}).context(1)
    assert not info["variant_ids"] and not info["endpoint_ids"]


def test_quality_counts_coverage_once_and_reports_only_aggregates():
    site = Evidence("e1", "waypoint", "Łódź", "OSM")
    decisions = {
        1: Decision("Łódź", "Valid", (site,)),
        2: Decision("LODZ", "Restored", (), protected=True),
        3: Decision("Atlantis", "Unsupported", (site,)),
    }
    stop = Stop(1, (0.01, 0), name="Private", reference="cnw:2")
    first = replace(route(1), stops=(stop,), description="Private", timeline_complete=True)
    bad = replace(stop, name="", reference="hlp:7", highlight=Highlight("Bad", flagged=True))
    second = replace(route(2, offset=0.00002), stops=(bad,), timeline_complete=True)
    third = route(3, offset=0.03)
    edits = {1: Proposal("", (Mark(2, "hlp:5", "Hill"),)), 2: Proposal("New", ())}
    result = assess([first, second, third], decisions, edits)
    assert result == Quality(3, 1, 2, 1, 2, 2, 1, 1, 1)
    assert all(type(count) is int for count in asdict(result).values())


def test_benchmark_checks_real_title_and_briefing_validation():
    report, passed = _regression()
    assert passed and report["false_deletions"] == 0
    assert report["unique_titles"] == report["validated_titles"] == 7
    assert report["title_patterns"] >= 2
    assert report["briefing_supported"] and report["unsupported_briefing_rejected"]
    assert report["simulated_stage_calls"]["briefing_review"] == 1
