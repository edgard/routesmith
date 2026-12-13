"""Simulate two offline syncs of 60 tours and check naming, deduplication and briefings."""

import argparse
import json
import math
import tempfile
import time
from collections import Counter
from contextlib import closing
from dataclasses import replace
from pathlib import Path

from routesmith import annotation_ai, geometry
from routesmith.ai import AI
from routesmith.anchors import Anchor
from routesmith.cache import Cache
from routesmith.claims import title_key, validate_title
from routesmith.enrichment import Enricher
from routesmith.library import Collection, assign, pattern
from routesmith.models import Detail, Evidence, Highlight, Point, Stop, Tour, Track
from routesmith.quality import assess
from routesmith.sync import Sync


def _synthetic() -> dict[int, Detail]:
    # Sixty loops sharing a start, with 1,201 points each.
    angles = [math.tau * i / 1200 for i in range(1201)]
    items = {}
    for i in range(1, 61):
        radius = 0.02 + i / 1000
        loop = tuple((radius * math.sin(t), radius * (1 - math.cos(t))) for t in angles)
        items[i] = Detail(
            Tour(i, "Planned route", "cycling", "1"), (loop,), waypoints=(f"Fixture Hill {i}",)
        )
    return items


class Library:
    """All simulated Komoot reads and writes stay in memory."""

    def __init__(self, items: dict[int, Detail]):
        self.items = items
        self.calls: Counter[str] = Counter()

    def discover(self) -> list[Tour]:
        self.calls["listings"] += 1
        return [item.tour for item in self.items.values()]

    def detail(self, tour_id: int) -> Detail:
        self.calls["reads"] += 1
        return self.items[tour_id]

    def exact_track(self, tour_id: int) -> Track:
        return self.detail(tour_id).track

    def nearby(self, center: Point, sport: str) -> dict[str, Highlight]:
        self.calls["nearby"] += 1
        return {}

    def exists(self, tour_id: int) -> bool:
        self.calls["reads"] += 1
        return tour_id in self.items

    def rename(self, tour_id: int, title: str) -> bool:
        self.calls["writes"] += 1
        item = self.items[tour_id]
        self.items[tour_id] = replace(item, tour=replace(item.tour, name=title, revision="2"))
        return True

    def delete(self, tour_id: int) -> bool:
        self.calls["writes"] += 1
        del self.items[tour_id]
        return True


class OfflineMaps(Enricher):
    calls = 0

    def _local(self, detail: Detail, geo: geometry.Geometry) -> list[Evidence]:
        # Fixtures with names alone represent public POIs. Keep explicit timelines intact.
        if detail.waypoints and not detail.stops and not detail.path_digest:
            track = detail.track[0]
            indices = detail.waypoint_indices or (len(track) // 2,)
            stops = tuple(
                Stop(i, track[i], name, reference=f"poi:n{i + 1}", protected=True)
                for i, name in zip(indices, detail.waypoints, strict=True)
            )
            detail = replace(detail, waypoint_indices=indices, stops=stops, timeline_complete=True)
        return super()._local(detail, geo)

    def _fetch(self, provider: str, payload: dict[str, str]) -> object:
        self.calls += 1
        return {"elements": []}


class Replay(AI):
    """Simulate model replies. The real validation and scoring still run."""

    def __init__(self) -> None:
        super().__init__()
        self.stages: Counter[str] = Counter()

    def check_config(self) -> None:
        pass

    def _ask(self, stage: str, instructions: str, data: dict, schema: dict) -> dict:
        self.usage.requests += 1
        self.stages[stage] += 1
        if stage == "waypoints":
            return {k: {"category": row["categories"][0], "phrase": 0} for k, row in data.items()}
        if stage == "briefing":
            return {"lead": 0, "details": list(range(min(2, len(data["details"]))))}
        if stage == "briefing_review":
            return {key: True for key in data["claims"]}
        anchors = [f for f in data["facts"] if f["kind"] == "waypoint"]
        if stage == "analyst":
            return {"ranked_ids": [a["id"] for a in anchors], "distinguishing_features": "Waypoint"}
        if stage == "editor":
            candidates = [
                {"title": prefix + a["name_or_fact"], "evidence": [a["id"]]}
                for prefix in ("", "Tour of ", "The ", "Exploring ", "Journey of ")
                for a in anchors[:5]
            ]
            # Exercise the editor's grounded alternative for a distinctive extension.
            names = {a["id"]: a["name_or_fact"] for a in anchors}
            for pair in data["library"].get("distinctive_pairs", ()):
                if set(pair) <= names.keys() and set(pair).intersection(
                    data["library"].get("variant_ids", ())
                ):
                    candidates.insert(
                        1, {"title": " – ".join(names[k] for k in pair), "evidence": pair}
                    )
                    break
            return {"candidates": candidates[:5]}
        if stage == "curator":
            return {
                "reviews": [
                    {
                        "index": index,
                        "supported": True,
                        "rationale": "First verified candidate" if not index else "Verified",
                        "geographic_relevance": 35,
                        "distinctiveness": 25 - 4 * index,
                        "memorability": 20,
                        "route_characteristics": 15,
                        "variety": 5,
                    }
                    for index in range(len(data["candidates"]))
                ]
            }
        raise ValueError("Unknown model phase")


def _run(remote: Library, db: Path) -> dict[str, int]:
    remote.calls.clear()
    start = time.perf_counter()
    with Cache("fixture", path=db) as cache, closing(Replay()) as ai:
        with closing(OfflineMaps(cache, lambda _: Highlight(""))) as maps:
            maps.reverse = ""
            sync = Sync(remote, cache, maps, ai, log=lambda _: None)
            report = sync.run()
            return {
                "ms": round(1000 * (time.perf_counter() - start)),
                "listings": remote.calls["listings"],
                "tour_reads": remote.calls["reads"],
                "remote_writes": remote.calls["writes"],
                "sqlite_changes": cache.db.total_changes + cache.state.db.total_changes,
                "map_calls": maps.calls,
                "ai_calls": ai.usage.requests,
                "renamed": report.renamed,
                "deleted": report.deleted,
                "failed": report.failed,
                "skipped": report.skipped,
                "retained": len(remote.items),
                "unique_titles": len({title_key(d.tour.name) for d in remote.items.values()}),
                "validated_titles": sum(
                    choice.title == remote.items[i].tour.name
                    and validate_title(choice.title, list(choice.evidence))
                    for i, choice in sync.decisions.items()
                ),
            }


def _regression() -> tuple[dict, bool]:
    """Exercise the actual title and briefing validators on known synthetic cases."""
    a, b, c = (0.0, 0.0), (0.01, 0.0), (0.02, 0.0)
    base = (a, b, c)
    cases = [
        (base, "Kraków", "racebike"),
        ((*base, (0.04, 0.0)), "Łąki", "racebike"),
        (base[::-1], "Chełm", "racebike"),
        ((a, c), "Tyniec", "racebike"),
        (base, "Podgórze", "hike"),
        ((a, b, (0.01, 0.005), (0.02, 0.005), c), "Wawel", "racebike"),
        (tuple((lat, 0.0004) for lat, _ in base), "Dąbie", "racebike"),
        (base, "Kraków", "racebike"),
    ]
    details = {
        i: Detail(
            Tour(i, "Planned route", sport, "1"),
            (line,),
            waypoints=("Wisła", name),
            waypoint_indices=(0, len(line) - 1),
        )
        for i, (line, name, sport) in enumerate(cases, 1)
    }
    duplicates = geometry.duplicates(list(details.values()))
    retained = {i: d for i, d in details.items() if i not in duplicates}
    with Cache("fixture", isolated=True) as db, closing(Replay()) as ai:
        with closing(OfflineMaps(db, lambda _: Highlight(""))) as maps:
            profiles = {i: maps.local(d) for i, d in retained.items()}
        collection = Collection(retained, profiles, {})
        options = {}
        for i, facts in profiles.items():
            peers, context = collection.context(i)
            options[i] = ai.candidates(facts, peers, set(), context=context)
        variants = {i: set(collection.variant_ids(i)) for i in retained}
        winners = assign(options, {}, {i: d.tour.name for i, d in retained.items()}, variants)
        quality = assess(list(retained.values()), winners, families=collection.families)
        templates = {pattern(d) for d in winners.values()}
        chosen_places = {
            e.value for d in winners.values() for e in d.evidence if e.kind == "waypoint"
        }
        # A private custom name must never be copied into an itinerary.
        route = replace(
            details[8],
            timeline_complete=True,
            stops=(Stop(0, a), Stop(1, b), Stop(2, c, "Private address", reference="cnw:1")),
            surface_intervals=(("gravel", 0, 1),),
        )
        anchor = Anchor(
            1, "Błonia", "park", geometry.Geometry(route.track).stations[1], 0, True, "OSM node/1"
        )
        notes = annotation_ai.compose(ai, route, [anchor])
        text = annotation_ai.briefing(ai, route, notes, [anchor])
        supported = annotation_ai.valid_briefing(route, notes, [anchor], text)
        rejected = not annotation_ai.valid_briefing(route, notes, [anchor], text + " Atlantis.")
        metrics = {
            "families": quality.families,
            "variants": quality.variants,
            "validated_titles": quality.validated_titles,
            "unique_titles": quality.unique_titles,
            "title_patterns": len(templates),
            "distinct_places": len(chosen_places),
            "false_deletions": len(set(duplicates.items()) - {(1, 8)}),
            "briefing_supported": supported,
            "unsupported_briefing_rejected": rejected,
            "simulated_stage_calls": dict(ai.stages),
        }
        passed = (
            duplicates == {1: 8}
            and quality.families == 1
            and quality.variants == 5
            and quality.validated_titles == quality.unique_titles == len(cases) - 1
            and len(chosen_places) >= len(cases) - 2
            and len(templates) >= 2
            and "Łąki" in winners[2].title
            and supported
            and rejected
            and "Błonia" in text
            and "Private" not in text
            and annotation_ai.valid_annotations(route, [anchor], notes)
            and all(ai.stages[s] == len(retained) for s in ("analyst", "editor", "curator"))
            and all(ai.stages[s] == 1 for s in ("waypoints", "briefing", "briefing_review"))
        )
        return metrics, passed


def main() -> int:
    argparse.ArgumentParser(description=__doc__).parse_args()
    remote = Library(_synthetic())
    expected = len(remote.items)
    with tempfile.TemporaryDirectory() as tmp:
        db = Path(tmp) / "benchmark.sqlite3"
        cold = _run(remote, db)
        warm = _run(remote, db)
    regression, regression_ok = _regression()
    metrics = {"input_tours": expected, "regression": regression, "first": cold, "second": warm}
    print(json.dumps(metrics, indent=2))
    work = ("tour_reads", "remote_writes", "ai_calls", "map_calls", "sqlite_changes")
    ok = all(
        not r["failed"]
        and not r["deleted"]
        and r["retained"] == r["unique_titles"] == r["validated_titles"] == expected
        for r in (cold, warm)
    )
    return int(
        not regression_ok or not ok or warm["skipped"] != expected or any(warm[k] for k in work)
    )


if __name__ == "__main__":
    raise SystemExit(main())
