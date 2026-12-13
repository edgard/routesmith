"""Evaluate up to five saved tours using live map services and paid AI.

The evaluation starts with empty in-memory state. It cannot edit Komoot.
Output can include private locations.
"""

import argparse
import logging
import time
from collections import Counter
from contextlib import closing
from typing import Protocol

from routesmith import credentials, geometry
from routesmith.ai import AI
from routesmith.cache import Cache
from routesmith.claims import title_key
from routesmith.enrichment import Enricher
from routesmith.families import Families
from routesmith.geometry import _distance as distance
from routesmith.komoot import Komoot
from routesmith.models import Detail, Highlight, Place, Point, Tour, Track
from routesmith.places import PlacePort
from routesmith.sync import Sync


def representative(details: dict[int, Detail]) -> list[int]:
    """Prefer a conflicting pair, similar alternatives, a climbing route and a distant ride."""
    ids = sorted(details)
    counts = Counter(title_key(d.tour.name) for d in details.values())
    chosen: list[int] = []

    def add(i: int) -> None:
        if i not in chosen and len(chosen) < 5:
            chosen.append(i)

    for i in ids:
        name = title_key(details[i].tour.name)
        if counts[name] > 1:
            for j in ids:
                if title_key(details[j].tour.name) == name:
                    add(j)
                    if len(chosen) == 2:
                        break
            break
    for a, b, _ in geometry.similar(list(details.values())):
        add(a)
        add(b)
        break
    else:
        # A longer variant can share the entire shorter route and still
        # escape the close-length comparison used for the similarity log.
        families = Families(list(details.values()))
        if families.groups:
            a, b, *_ = max(families.groups, key=len)
            add(a)
            add(b)
    if ids:
        add(max(ids, key=lambda i: details[i].ascent_m or 0))
    geos = {i: geometry.Geometry(d.track) for i, d in details.items()}

    def diversity(i: int) -> float:
        return min(
            distance(geos[i].farthest, geos[j].farthest)
            + abs(geos[i].length_m - geos[j].length_m) * 0.1
            for j in chosen
        )

    while len(chosen) < min(len(ids), 5):
        add(max((i for i in ids if i not in chosen), key=diversity))
    return chosen


class ReadAPI(Protocol):
    def discover(self) -> list[Tour]: ...
    def detail(self, tour_id: int) -> Detail: ...
    def exact_track(self, tour_id: int) -> Track: ...
    def nearby(self, center: Point, sport: str) -> dict[str, Highlight]: ...


class Snapshot:
    def __init__(self, source: ReadAPI, full: bool):
        tours = source.discover()
        self.items = {}
        for tour in tours:
            detail = source.detail(tour.id)
            if not tour.matches_detail(detail.tour) or tour.id in self.items:
                raise RuntimeError("The live library changed or was incomplete")
            self.items[tour.id] = detail
        self.source = source
        duplicates = geometry.duplicates(list(self.items.values()))
        survivors = {i: d for i, d in self.items.items() if i not in duplicates}
        self.selected = sorted(self.items) if full else representative(survivors)
        self.population = len(survivors)

    def discover(self) -> list[Tour]:
        ids = self.selected + sorted(self.items.keys() - set(self.selected))
        return [self.items[i].tour for i in ids]

    def detail(self, tour_id: int) -> Detail:
        return self.items[tour_id]

    def exact_track(self, tour_id: int) -> Track:
        return self.source.exact_track(tour_id)

    def nearby(self, center: Point, sport: str) -> dict[str, Highlight]:
        return self.source.nearby(center, sport)

    def place_tile(self, layer: int, x: int, y: int) -> list[Place]:
        if isinstance(self.source, PlacePort):
            return self.source.place_tile(layer, x, y)
        return []

    def place(self, ref: str) -> Place:
        if isinstance(self.source, PlacePort):
            return self.source.place(ref)
        raise RuntimeError("No Komoot place service")

    def rename(self, tour_id: int, title: str) -> bool:
        raise AssertionError("Benchmark forbids writes")

    def delete(self, tour_id: int) -> bool:
        raise AssertionError("Benchmark forbids writes")

    def exists(self, tour_id: int) -> bool:
        return tour_id in self.items


def benchmark(source: Komoot, full: bool) -> int:
    start = time.monotonic()
    snap = Snapshot(source, full)
    size = len(snap.selected)
    print(f"Planned tours {len(snap.items)} · selected {size} · read-only", flush=True)
    if not size:
        return 0
    # Fresh in-memory state evaluates the selected incumbents without mutating
    # or reconciling any outstanding operation from a real installation.
    with Cache(source.account, isolated=True) as db, closing(AI()) as ai:
        with closing(Enricher(db, source.highlight)) as maps:
            credentials.configure(ai, maps)

            def log(msg: str) -> None:
                if msg.startswith(("Failed ", "Limited map coverage")):
                    print(msg.split(" · ")[-1], flush=True)
                if msg.startswith("Analyze "):
                    print("Profiling a selected tour", flush=True)
                if msg.startswith(("Enrich ", "  Description ·", "  Highlight ·", "  Waypoint ·")):
                    print(msg, flush=True)

            sync = Sync(snap, db, maps, ai, log)
            report = sync.run(force=True, limit=size)
            print("Local review · geographic data © OpenStreetMap contributors")
            for idx, i in enumerate(snap.selected, 1):
                old = snap.items[i].tour.name
                winner = sync.decisions.get(i)
                if winner:
                    print(f"{idx}. {old} → {winner.title} · {winner.score}/100")
                    print("  ", winner.rationale)
                    for e in winner.evidence:
                        print("  ", e.value, e.category, ", ".join(e.relations), e.source)
                else:
                    print(f"{idx}. {old} · no publishable candidate")
            print(
                f"Validated {len(sync.decisions)}/{size} · failed {report.failed} · deferred {report.deferred}"
            )
            if report.awaiting_maps:
                print(f"Waiting for maps on {report.awaiting_maps} tours · {report.map_reason}")
            print(
                f"Enrichment · {report.descriptions} descriptions · "
                f"{report.waypoints} waypoints · {report.places} native places · "
                f"{report.links} Highlight links · "
                f"{report.inserted} new stops"
            )
            if q := report.quality:
                print(
                    f"Library · {q.variants} tours in {q.families} families · "
                    f"{q.incomplete_timelines} incomplete timelines · "
                    f"{q.editorial_flags} titles flagged for editorial review"
                )
            print(f"Map requests {maps.requests} · cached areas {maps.cache_hits}")
            print(f"AI requests {ai.usage.requests} · tokens {ai.usage.tokens}")
            for (stage, model), usage in ai.usage.by_stage.items():
                print(
                    stage,
                    model,
                    "requests",
                    usage.requests,
                    "input",
                    usage.input_tokens,
                    "cached",
                    usage.cached_input_tokens,
                    "output",
                    usage.output_tokens,
                    "estimated USD",
                    f"{usage.estimated_cost:.4f}"
                    if usage.estimated_cost is not None
                    else "unknown",
                )
            price = ai.usage.estimated_cost
            if price is not None:
                print(f"Estimated sample USD {price:.4f}")
                if ai.usage.requests and not report.awaiting_maps:
                    print(
                        f"Projected {snap.population} tours at the observed rate USD {price * snap.population / size:.2f}"
                    )
                if len(sync.decisions) < size or report.awaiting_maps:
                    print("Partial sample · some routes still need work.")
            else:
                print("Pricing unavailable")
            print(f"Elapsed {time.monotonic() - start:.1f} s")
            return int(bool(report.failed or report.deferred or report.awaiting_maps))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--all", action="store_true", help="Evaluate every tour using live providers"
    )
    args = parser.parse_args()
    logging.getLogger("kompy").setLevel(logging.ERROR)
    try:
        with closing(Komoot.connect()) as api:
            return benchmark(api, args.all)
    except Exception as exc:
        print(str(exc) if isinstance(exc, RuntimeError) else type(exc).__name__)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
