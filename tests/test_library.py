"""Cross-tour decisions use distance evidence but cannot change deletion eligibility."""

from dataclasses import replace
from itertools import permutations, product
from random import Random
from unittest.mock import Mock

import pytest

from routesmith import geometry
from routesmith.library import Collection, _matching, assign, minor_edit, signature
from routesmith.models import Decision, Evidence
from scripts.benchmark import Library
from scripts.benchmark_live import Snapshot, representative
from tests.test_sync import route


def proof(name):
    return Decision(name, "Supported", (Evidence("e1", "waypoint", name, "Komoot"),), score=93)


def test_weighted_matching_against_exhaustive_search():
    random = Random(311)
    for _ in range(50):
        weights = {
            i: {key: random.randint(10, 100) for key in ["a", "b", "c"] if random.random() > 0.3}
            for i in [3, 2, 1, 4]
        }
        selected = _matching(weights)
        assert len(selected) == len(set(selected.values()))
        score = sum(weights[i][k] for i, k in selected.items())
        rows = list(weights.values())
        best = max(
            sum(row[key] for row, key in zip(rows, keys) if key is not None)
            for keys in product(*[list(row) + [None] for row in rows])
            if len(set(keys) - {None}) == len(keys) - keys.count(None)
        )
        assert score == best


def test_assignment_order_independence_variety_and_ownership():
    common = proof("Forest")
    routes = {
        1: [common, proof("Peak")],
        2: [common],
        3: [proof("Town"), replace(proof("Lake"), score=85)],
    }
    for order in permutations(routes):
        result = assign({i: routes[i] for i in order}, {}, {1: "A", 2: "B", 3: "Lake"})
        assert {i: d.title for i, d in result.items()} == {1: "Peak", 2: "Forest", 3: "Lake"}
    fixed = {i: replace(proof(f"Place {i}"), title=f"Tour of Place {i}") for i in range(6)}
    repeated = replace(proof("Town"), title="Tour of Town")
    result = assign({7: [repeated, replace(proof("Lake"), score=90)]}, fixed, {7: repeated.title})
    assert result[7].title == "Lake"


def test_whole_collection_context_is_order_independent_and_private():
    details = {1: route(1), 2: route(2, offset=0.00005), 3: route(3, offset=1)}
    facts = {
        i: [
            Evidence("e1", "place", "Town", "OSM", along_m=130),
            Evidence("e2", "landmark", f"Peak {i}", "OSM", along_m=150),
        ]
        for i in details
    }
    owners = {2: proof("Peak 2"), 3: replace(proof("Private"), protected=True)}
    peers, info = Collection(details, facts, owners).context(1)
    assert peers == ["Peak 2"]
    assert info["rare_ids"] == ["e2"] and info["shared_ids"] == ["e1"]
    assert info["overlap_percent"] == 100 and not info["distinctive_km"]
    reverse = {i: details[i] for i in reversed(details)}
    assert Collection(reverse, facts, owners).context(1) == (peers, info)
    _, other = Collection(reverse, facts, owners).context(3)
    assert other["distinctive_ids"] == ["e1", "e2"] and other["distinctive_km"]


def test_distinctive_pairs_use_shared_names_once_in_travel_order():
    details = {i: route(i) for i in [1, 2, 3]}
    first = Evidence("e1", "place", "Kraków", "OSM", 250, 12, relations=("past",))
    stop = Evidence("e2", "landmark", "Wawel", "Komoot", 1700, 0, relations=("via",))
    revisit = replace(stop, id="e3", along_m=0, offset_m=90, relations=("past",))
    profiles = {1: [revisit, stop, first], 2: [first], 3: [stop]}
    _, context = Collection(details, profiles, {}).context(1)
    assert not context["rare_ids"] and not context["distinctive_ids"]
    assert context["distinctive_pairs"] == [["e1", "e2"]]
    # Another profile contains both places in reverse, with different spelling.
    profiles[2] = [revisit, replace(first, value="KRAKOW")]
    assert not Collection(details, profiles, {}).context(1)[1]["distinctive_pairs"]


def test_distinctive_pairs_are_short_separate_and_located():
    start = Evidence("e1", "place", "Town", "OSM", 0, 0)
    end = Evidence("e2", "landmark", "A" * 41, "OSM", 1800, 0)

    def pairs(other):
        return Collection({1: route(1)}, {1: [start, other]}, {}).context(1)[1]["distinctive_pairs"]

    assert pairs(end) == [["e1", "e2"]]
    assert not pairs(replace(end, value="A" * 42))
    assert not pairs(replace(end, along_m=100))
    assert not pairs(replace(end, along_m=None))
    assert not pairs(replace(end, value="Wa🚲wel"))
    # Far apart along the track, but two labels at the same physical stop.
    loop = replace(route(1), track=(((0, 0), (0.01, 0), (0, 0)),))
    stops = [start, replace(end, along_m=2200)]
    assert not Collection({1: loop}, {1: stops}, {}).context(1)[1]["distinctive_pairs"]


def test_distinctive_pair_ranking_is_bounded_and_stable():
    features = [
        Evidence(f"e{i + 1}", "place", f"Town {i}", "OSM", 350 * i, 80, relations=("past",))
        for i in range(6)
    ]
    features[1] = replace(features[1], relations=("via",), offset_m=0)
    features[4] = replace(features[4], offset_m=5)

    def pairs(facts):
        return Collection({1: route(1)}, {1: facts}, {}).context(1)[1]["distinctive_pairs"]

    result = pairs(features)
    assert len(result) == 5 and result[0] == ["e2", "e5"]
    assert result == pairs(features[::-1])


def test_closest_peer_sport_can_distinguish_otherwise_familiar_ride():
    details = {i: route(i) for i in [1, 2, 3]}
    details[2] = replace(details[2], tour=replace(details[2].tour, sport="touringbicycle"))
    details[3] = replace(details[3], track=(((0, 0), (0.01, 0), (0.01, 0.01)),))
    sport = Evidence("e1", "sport", "racebike", "Komoot")
    profiles = {1: [sport], 2: [replace(sport, value="touringbicycle")], 3: [sport]}
    _, context = Collection(details, profiles, {}).context(1)
    assert context["peer_count"] == 2 and not context["distinctive_ids"]
    assert context["contrast_ids"] == ["e1"]
    distant = Collection({i: details[i] for i in (2, 3)}, {i: profiles[i] for i in (2, 3)}, {})
    assert not distant.context(3)[1]["contrast_ids"]
    # All closest peers must have comparable information and differ.
    details[3] = route(3)
    assert not Collection(details, profiles, {}).context(1)[1]["contrast_ids"]
    profiles[3] = []
    assert not Collection(details, profiles, {}).context(1)[1]["contrast_ids"]


@pytest.mark.parametrize("offset,minor", [(0.0002, True), (0.0004, False)])
def test_minor_track_corrections_never_count_as_duplicates(offset, minor):
    a = route(1)
    b = route(2, offset=offset)
    assert minor_edit(a, b) is minor
    assert not geometry.duplicates([a, b])
    assert not minor_edit(a, replace(a, track=(tuple(reversed(a.track[0])),)))
    assert not minor_edit(a, replace(a, tour=replace(a.tour, sport="hike")))
    assert not minor_edit(a, replace(a, track=(((0, 0), (0.021, 0)),)))


def test_minor_edit_rechecks_citations_and_reuses_only_if_supported(runner):
    remote = Library({1: route(1)})
    sync = runner(remote)
    sync.run()
    remote.items[1] = route(1, "Peak 1", 0.00005)
    assert sync.run().skipped == 1 and sync.ai.usage.requests == 3
    assert sync.cache.state.accepted(1, signature(remote.items[1]))
    remote.items[1] = replace(
        route(1, "Peak 1", 0.00010),
        waypoints=("Lake",),
        tour=replace(remote.items[1].tour, revision="v3"),
    )
    assert sync.run().renamed == 1 and sync.ai.usage.requests == 6
    assert remote.items[1].tour.name == "Lake"


def test_reappearing_route_reassesses_only_the_conflicting_title(runner):
    remote = Library({1: route(1)})
    sync = runner(remote)
    assert sync.run().renamed == 1
    absent = remote.items.pop(1)
    remote.items[2] = replace(route(2, offset=0.1), waypoints=("Peak 1",))
    assert sync.run().renamed == 1
    assert remote.items[2].tour.name == absent.tour.name

    remote.items[1] = absent
    report = sync.run()
    assert report.renamed == 1 and not report.deferred and not report.failed
    assert remote.items[2].tour.name == "Peak 1"
    assert remote.items[1].tour.name == "Tour of Peak 1"
    assert sync.run().skipped == 2 and sync.ai.usage.requests == 9


@pytest.mark.parametrize("protected", [False, True])
def test_reappearing_owner_respects_restorations_and_current_holder(runner, protected):
    remote = Library({1: route(1, "Peak 1"), 2: route(2, "Manual", 0.1)})
    sync = runner(remote)
    sync.cache.accept(1, signature(remote.items[1]), proof("Peak 1"))
    other = replace(proof("PEAK-1"), protected=protected)
    sync.cache.accept(2, signature(remote.items[2]), other)
    result = sync.run()
    assert not result.failed and not result.deferred
    assert remote.items[1].tour.name == ("Tour of Peak 1" if protected else "Peak 1")
    assert remote.items[2].tour.name == ("PEAK-1" if protected else "Peak 2")
    assert sync.run().skipped == 2 and sync.ai.usage.requests == 3


def test_minor_track_edit_cannot_reclaim_another_owners_title(runner):
    original = route(1, "Peak 1")
    remote = Library({1: route(1, "Peak 1", 0.00005), 2: route(2, "Peak 1", 0.1)})
    sync = runner(remote)
    sync.cache.put_detail(original)
    sync.cache.accept(1, signature(original), proof("Peak 1"))
    sync.cache.accept(2, signature(remote.items[2]), proof("Peak 1"))
    remote.items[1] = replace(remote.items[1], tour=replace(original.tour, revision="changed"))
    assert sync.run().renamed == 1
    assert remote.items[2].tour.name == "Peak 1" and remote.items[1].tour.name != "Peak 1"
    assert sync.ai.usage.requests == 3


def test_nameless_profile_rebuilds_without_billing_until_names_are_available(runner, monkeypatch):
    item = route(1)
    sync = runner(Library({1: item}))
    unnamed = [Evidence("e1", "sport", "racebike", "Komoot")]
    with monkeypatch.context() as m:
        m.setattr(sync.enricher, "build", lambda _: unnamed)
        assert sync.run().failed == 1 and sync.run().failed == 1
        assert sync.cache.db.execute("SELECT COUNT(*) FROM profiles").fetchone() == (0,)
        assert sync.ai.usage.requests == 0
    monkeypatch.setattr(sync.cache, "profile", lambda *_: unnamed)
    assert sync.run().renamed == 1 and sync.ai.usage.requests == 3


def test_missing_highlight_does_not_cache_partial_profile_or_churn_valid_title(runner, monkeypatch):
    item = replace(route(1), highlights=("hl:1",))
    sync = runner(Library({1: item}))
    fetch = Mock(side_effect=RuntimeError("unavailable"))
    monkeypatch.setattr(sync.enricher, "highlight", fetch)
    assert sync.run().renamed == 1
    assert sync.cache.db.execute("SELECT COUNT(*) FROM profiles").fetchone() == (0,)
    assert sync.run().skipped == 1
    assert sync.ai.usage.requests == 3 and fetch.call_count == 1


def test_degraded_profile_is_not_checkpointed(runner, monkeypatch):
    item = route(1)
    sync = runner(Library({1: item}))
    monkeypatch.setattr(
        sync.enricher, "_fetch", Mock(side_effect=RuntimeError("Overpass unavailable"))
    )
    assert sync.run().renamed == 1
    assert sync.cache.db.execute("SELECT COUNT(*) FROM profiles").fetchone() == (0,)


def test_all_profiles_before_first_ai_and_limit(runner, monkeypatch):
    remote = Library({i: route(i, offset=i) for i in range(1, 5)})
    sync = runner(remote)
    generate = sync.ai.candidates

    def check(*args, **kwargs):
        assert sync.cache.db.execute("SELECT COUNT(*) FROM profiles").fetchone() == (2,)
        assert kwargs["context"]["overlap_percent"] == 0
        return generate(*args, **kwargs)

    monkeypatch.setattr(sync.ai, "candidates", check)
    assert sync.run(limit=2).renamed == 2
    assert sync.ai.usage.requests == 6


def test_live_benchmark_bound_and_read_barrier():
    details = {i: route(i, str(i), offset=i) for i in range(1, 10)}
    details[2] = route(2, "Same", 2)
    details[3] = route(3, "Same", 3)
    details[4] = route(4, "Parallel", 3.0001)
    details[5] = replace(route(5, "Hill", 5), ascent_m=2400)
    assert representative(details) == [2, 3, 4, 5, 9]
    reverse = {i: details[i] for i in reversed(details)}
    assert representative(reverse) == representative(details)
    remote = Library(details)
    snap = Snapshot(remote, False)
    assert len(snap.selected) == 5
    center = (50.0, 20.0)
    assert snap.nearby(center, "touringbicycle") == {}
    lookup = Mock(return_value={})
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(remote, "nearby", lookup, raising=False)
        assert snap.nearby(center, "touringbicycle") == {}
        lookup.assert_called_once_with(center, "touringbicycle")
    with pytest.raises(AssertionError):
        snap.delete(1)
    with pytest.raises(AssertionError):
        snap.rename(1, "Test")
    assert not remote.calls["writes"]


def test_interrupted_proposals_rechecked_on_name_conflict(runner, monkeypatch):
    remote = Library({1: route(1)})
    sync = runner(remote)
    with monkeypatch.context() as m:
        m.setattr(remote, "discover", Mock(side_effect=[[route(1).tour], []]))
        with pytest.raises(RuntimeError):
            sync.run()
    remote.items[2] = route(2, "Peak 1", 1)
    sync.run(limit=1)
    assert remote.items[1].tour.name != "Peak 1"
    assert remote.items[2].tour.name == "Peak 1"


def test_related_rides_emphasize_differences_in_direction_and_terrain():
    details = {1: route(1), 2: route(2, offset=0.00005), 3: route(3, offset=2)}
    profiles = {
        i: [
            Evidence("e1", "direction", direction, "Geometry"),
            Evidence("e2", "terrain", terrain, "Komoot"),
            Evidence("e3", "difficulty", "easy", "Komoot"),
        ]
        for i, direction, terrain in [
            (1, "clockwise", "gravel"),
            (2, "counterclockwise", "paved"),
            (3, "clockwise", "gravel"),
        ]
    }
    _, context = Collection(details, profiles, {}).context(1)
    assert context["peer_count"] == 1
    assert context["distinctive_ids"] == ["e1", "e2"]


def test_draft_must_still_match_verified_stops(runner, monkeypatch):
    item = route(1)
    remote = Library({1: item})
    sync = runner(remote)
    with monkeypatch.context() as m:
        m.setattr(remote, "discover", Mock(side_effect=[[item.tour], []]))
        with pytest.raises(RuntimeError):
            sync.run()
    remote.items[1] = replace(item, tour=replace(item.tour, revision="v2"), waypoints=("New Stop",))
    assert sync.run().renamed == 1
    assert remote.items[1].tour.name == "New Stop" and sync.ai.usage.requests == 6
