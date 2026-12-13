"""Verify automatic title improvements with replayed model responses."""

from dataclasses import replace
from unittest.mock import Mock

import pytest

from routesmith.ai import NamingError, usable_place
from routesmith.claims import canonical_suffix
from routesmith.curation import title_facts
from routesmith.library import (
    REVIEW_THRESHOLD,
    SPORT_TITLE_POLICY,
    TITLE_POLICY,
    Collection,
    assign,
    pattern,
    signature,
    style_penalty,
)
from routesmith.models import Decision, Evidence, Stop
from routesmith.quality import assess
from scripts.benchmark import Library
from tests.test_sync import route


def valley(name, station, ref):
    return Evidence(ref, "natural", name, "OSM", station, 0, "river", ("past",))


def test_constructions_ignore_place_words_case_and_punctuation():
    facts = (valley("Past River", 800, "e1"), valley("Via", 1800, "e2"))
    good = Decision("Past River & Via", "", facts, 85)
    bad = replace(good, title="Past Past River, Past Via", score=99)
    assert pattern(bad) == pattern(replace(bad, title="past Past River — past Via"))
    assert style_penalty(good, 2000, set()) == 0
    assert assign({1: [bad, good]}, {}, {1: bad.title}) == {1: good}
    early = replace(good, title="Via", evidence=(replace(facts[1], along_m=160),))
    assert style_penalty(early, 2000, set()) >= 12
    direction = Evidence("e3", "direction", "clockwise", "Geometry")
    oriented = replace(good, title="Clockwise Past River", evidence=(facts[0], direction))
    assert style_penalty(oriented, 2000, {"e3"}) == 0
    assert style_penalty(oriented, 2000, set()) >= 12


@pytest.mark.parametrize("improved", [True, False])
def test_review_only_weak_owners_once_even_when_incumbent_wins(runner, monkeypatch, improved):
    weak = Decision(
        "Past Poprad river and past Dunajec river",
        "",
        (valley("Poprad", 700, "e1"), valley("Dunajec", 1500, "e2")),
    )
    strong = Decision("Raba", "", (valley("Raba", 1300, "e1"),))
    protected = replace(weak, title="Past Poprad and past Dunajec", protected=True)
    owners = {1: weak, 2: strong, 3: protected}
    remote = Library({i: route(i, d.title, i) for i, d in owners.items()})
    sync = runner(remote)
    for i, d in owners.items():
        sync.cache.accept(i, signature(remote.items[i]), d)
    calls = []

    def candidates(*args, current, **kwargs):
        calls.append(current)
        return [weak, replace(weak, title="Poprad & Dunajec", score=83)] if improved else [weak]

    monkeypatch.setattr(sync.ai, "candidates", candidates)
    result = sync.run()
    assert not result.failed and result.renamed == int(improved)
    assert remote.items[1].tour.name == ("Poprad & Dunajec" if improved else weak.title)
    assert sync.decisions[1].title_policy == TITLE_POLICY
    sync.cache.clear()
    assert sync.run().skipped == 3 and calls == [weak.title]
    assert sync.decisions[3] == protected


@pytest.mark.parametrize("added_later", [False, True])
def test_same_track_sport_labels_require_independent_review(runner, monkeypatch, added_later):
    road, touring = route(1), route(2)
    touring = replace(touring, tour=replace(touring.tour, sport="touringbicycle"))
    remote = Library({1: road, 2: touring})
    sync = runner(remote)
    original = sync.enricher.build

    def build(detail):
        return original(detail) + [
            valley("Sanka", 1200, "e91"),
            Evidence("e92", "place", "Mała Morawica", "OSM", 700, 7, "hamlet"),
        ]

    monkeypatch.setattr(sync.enricher, "build", build)
    if added_later:
        remote.items.pop(2)
        assert sync.run().renamed == 1
        remote.items[2] = touring
    result = sync.run()
    assert result.renamed == 2 and result.deleted == result.failed == 0
    assert remote.items[1].tour.name == "Sanka & Mała Morawica — Road Bike"
    assert remote.items[2].tour.name == "Sanka & Mała Morawica — Touring"
    assert sync.run().skipped == 2
    assert sync.ai.usage.requests == (9 if added_later else 6)
    facts = {1: build(road), 2: original(touring)}
    assert not Collection(remote.items, facts, {}).sport_titles


def test_no_shared_name_for_partial_overlaps():
    road, touring = route(1), route(2)
    touring = replace(
        touring,
        tour=replace(touring.tour, sport="touringbicycle"),
        track=(((0, 0), (0.01, 0), (0.018, 0)),),
    )
    shared = valley("Sanka", 1200, "e1")
    facts = {
        d.tour.id: [shared, Evidence("e2", "sport", d.tour.sport, "Komoot")]
        for d in (road, touring)
    }
    collection = Collection({1: road, 2: touring}, facts, {})
    assert collection.families.groups == ((1, 2),)
    assert not collection.sport_titles


@pytest.mark.parametrize(
    "kind, name",
    [
        ("waypoint", "Public Toilet"),
        ("waypoint", "Bicycle Repair Station"),
        ("highlight", "WTR Bike Path Shortcut"),
        ("highlight", "Bistro Bella"),
        ("landmark", "ruina oficyny wschodniej"),
        ("natural", "Skurwysyn"),
    ],
)
def test_generic_map_labels_cannot_be_promoted_to_titles(kind, name):
    assert not usable_place(Evidence("e1", kind, name, "map"))


def test_shop_is_available_for_navigation_only():
    name = "Pod Dębem"
    shop = Stop(1, (0.01, 0), name, category=83, reference="poi:n1")
    park = replace(shop, name="Park Pod Dębem", category=49, reference="poi:n2")
    detail = replace(route(1), stops=(shop, park))
    facts = [
        Evidence("e1", "waypoint", name, "Komoot"),
        Evidence("e2", "waypoint", park.name, "Komoot"),
        Evidence("e3", "highlight", name, "Komoot"),
    ]
    assert title_facts(detail, facts) == [facts[1]]
    assert detail.stops == (shop, park)


def test_capitalization_respects_full_native_names():
    place = Evidence("e1", "landmark", "Tor kajakowy Kolna", "map")
    assert canonical_suffix("Tor kajakowy Kolna — touring loop", (place,)) == (
        "Tor kajakowy Kolna — Touring Loop"
    )
    named = replace(place, value="The loop")
    assert canonical_suffix(named.value, (named,)) == named.value


def test_editorial_refresh_distinguishes_minor_issues_from_clusters(runner, monkeypatch):
    one = valley("Raba", 1300, "e1")
    two = valley("Wisła", 1325, "e2")
    minor = Decision("Raba river", "", (one,), title_policy=2)
    cluster = Decision("Raba & Wisła", "", (one, two), title_policy=2)
    remote = Library({1: route(1, minor.title), 2: route(2, cluster.title, 0.2)})
    sync = runner(remote)
    for i, decision in enumerate((minor, cluster), 1):
        sync.cache.accept(i, signature(remote.items[i]), decision)
    assert style_penalty(minor, 2200, set()) < REVIEW_THRESHOLD
    assert assess(list(remote.items.values()), {1: minor, 2: cluster}).editorial_flags == 1
    calls = []

    def generate(*args, current, **kwargs):
        calls.append(current)
        return [cluster, Decision("Wisła", "", (two,), score=97)]

    monkeypatch.setattr(sync.ai, "candidates", generate)
    assert sync.run().renamed == 1
    assert remote.items[2].tour.name == "Wisła"
    assert sync.run().skipped == 2
    assert calls == [cluster.title]


@pytest.mark.parametrize(
    "label, pattern_text",
    [
        ("Dolina Mnikowska", "Loop past {}"),
        ("Park Miejski im. Józefa Piłsudskiego", "{} Loop"),
        ("Szaniec IS-29 1/2", "{}"),
        ("Diabelski Most", "{} Touring Loop"),
        ("Lasek Mogilski", "{} — Paved Circuit"),
    ],
)
def test_recognizable_place_beats_inventory_codes_and_metadata_templates(label, pattern_text):
    place = Evidence("e1", "landmark", label, "OSM", 700, 10, relations=("past",))
    shape = Evidence("e2", "shape", "loop", "Geometry")
    sport = Evidence("e3", "sport", "touringbicycle", "Komoot")
    paved = Evidence("e4", "terrain", "paved", "Komoot surface")
    old = Decision(pattern_text.format(label), "", (place, shape, sport, paved), score=93)
    alternative = Decision("Wisła", "", (valley("Wisła", 900, "e5"),), score=90)
    assert style_penalty(old, 2200, set()) >= REVIEW_THRESHOLD
    assert assign({1: [old, alternative]}, {}, {1: old.title}) == {1: alternative}


def test_sport_labels_require_a_meaningful_variant_and_respect_native_words():
    place = valley("Touring Canal", 1100, "e1")
    sport = Evidence("e2", "sport", "touringbicycle", "Komoot")
    plain = Decision(place.value, "", (place,))
    tagged = Decision("Touring Canal — Touring", "", (place, sport))
    assert style_penalty(plain, 2200, set()) == 0
    assert style_penalty(tagged, 2200, set()) >= REVIEW_THRESHOLD
    assert style_penalty(tagged, 2200, {"e2"}) == 0


def test_defining_places_reflect_actual_riverside_evidence():
    river = valley("Wisła", 1750, "e1")
    near = valley("Dunajec", 1100, "e2")

    def context(first):
        return Collection({1: route(1)}, {1: [first, near]}, {}).context(1)[1]

    crossing = context(river)
    assert "riverside" not in crossing["ride_character"]
    assert crossing["defining_ids"][0] == near.id
    riverside = context(replace(river, relations=("along",)))
    assert "riverside" in riverside["ride_character"]
    assert riverside["defining_ids"][0] == river.id


@pytest.mark.parametrize("outage", ["maps", "ai"])
@pytest.mark.parametrize("policy", [TITLE_POLICY - 2, SPORT_TITLE_POLICY])
def test_optional_review_keeps_valid_owners_during_outage_then_updates_once(
    runner, monkeypatch, policy, outage
):
    # Also covers a former pair when its other sport disappears from the library.
    peak = Evidence("e1", "waypoint", "Peak 1", "Komoot waypoint")
    sport = Evidence("e2", "sport", "racebike", "Komoot")
    first = Decision("Peak 1 — Road Bike", "", (peak, sport), title_policy=policy)
    strong = Decision(
        "Raba & Dunajec — MTB",
        "",
        (
            valley("Raba", 700, "e1"),
            valley("Dunajec", 1700, "e2"),
            replace(sport, id="e3", value="mtb"),
        ),
    )
    other = route(2, strong.title, 1)
    remote = Library(
        {1: route(1, first.title), 2: replace(other, tour=replace(other.tour, sport="mtb"))}
    )
    sync = runner(remote)
    key = signature(remote.items[1])
    sync.cache.accept(1, key, first)
    sync.cache.accept(2, signature(remote.items[2]), strong)
    with monkeypatch.context() as m:
        if outage == "maps":
            m.setattr(
                sync.enricher, "_fetch", Mock(side_effect=RuntimeError("Overpass unavailable"))
            )
        else:
            m.setattr(sync.ai, "candidates", Mock(side_effect=NamingError("model offline")))
        report = sync.run()
        assert report.map_titles == ({1} if outage == "maps" else set())
        assert report.failed == (outage == "ai")
        assert sync.decisions == {1: first, 2: strong}
        assert sync.cache.state.accepted(1, key) == first
        assert not remote.calls["writes"] and not sync.ai.usage.requests
    assert sync.run().renamed == 1
    assert sync.decisions[1].title_policy == TITLE_POLICY
    assert remote.items[1].tour.name == "Peak 1"
    sync.cache.clear()
    assert sync.run().skipped == 2
    assert remote.calls["writes"] == 1 and sync.ai.usage.requests == 3


def test_optional_review_reuses_paid_draft_after_map_recovery(runner, monkeypatch):
    peak = Evidence("e1", "waypoint", "Peak 1", "Komoot waypoint")
    sport = Evidence("e2", "sport", "racebike", "Komoot")
    old = Decision("Peak 1 — Road Bike", "", (peak, sport))
    detail = route(1, old.title)
    remote = Library({1: detail})
    sync = runner(remote)
    key = signature(detail)
    sync.cache.accept(1, key, old)
    draft = [Decision("Peak 1", "", (peak,))]
    sync.cache.stage(detail.tour, key, draft)
    with monkeypatch.context() as m:
        m.setattr(sync.enricher, "_fetch", Mock(side_effect=RuntimeError("Overpass unavailable")))
        assert sync.run().map_titles == {1}
        assert sync.cache.state.accepted(1, key) == old
        assert sync.cache.draft(detail.tour, key) == draft
    assert sync.run().renamed == 1
    assert remote.items[1].tour.name == "Peak 1"
    assert not sync.cache.draft(detail.tour, key)
    assert sync.run().skipped == 1 and not sync.ai.usage.requests
