"""Read all saved Komoot tours and report aggregate metrics without edits, map queries or AI."""

import argparse
import json
import logging
import re
from collections import Counter
from contextlib import closing
from itertools import pairwise
from statistics import median
from typing import Protocol

from routesmith.anchors import service_role
from routesmith.cache import Cache
from routesmith.claims import NAMED, title_key
from routesmith.geometry import Geometry
from routesmith.komoot import Komoot
from routesmith.library import signature
from routesmith.models import Detail, Tour
from routesmith.ownership import matching_marks
from routesmith.quality import assess
from routesmith.rider import Ride, analyze
from routesmith.state import State


class Inventory(Protocol):
    def discover(self) -> list[Tour]: ...
    def detail(self, tour_id: int) -> Detail: ...


def read(source: Inventory) -> list[Detail]:
    """Never include stale, deleted or concurrently edited tours in an assessment."""
    tours = source.discover()
    first = {t.id: t for t in tours}
    if len(first) != len(tours):
        raise RuntimeError("Repeated tour in Komoot listing")
    details = []
    for tour in tours:
        detail = source.detail(tour.id)
        if not tour.matches_detail(detail.tour):
            raise RuntimeError("Tour changed while reading Komoot")
        details.append(detail)
    latest = source.discover()
    if len(latest) != len(first) or first != {t.id: t for t in latest}:
        raise RuntimeError("Komoot library changed during measurement")
    return details


def _profile_present(text: str, ride: Ride) -> bool:
    distance = (
        f"{max(1, round(ride.distance_km * 1000))} m"
        if ride.distance_km < 1
        else f"{ride.distance_km:.1f} km"
    )
    options = {distance, distance.replace(".0 km", " km")}
    if not any(re.search(r"(?<![\d.])" + re.escape(d) + r"\b", text) for d in options):
        return False
    if ride.ascent_m is None:
        return True
    return bool(re.search(rf"(?<![\d.]){ride.ascent_m:.0f} m\b", text))


def _dismount(detail: Detail, geo: Geometry) -> bool | None:
    spans = {
        (i, j)
        for kind, i, j in detail.route_info
        if kind == "BICYCLE_DISMOUNT"
        and 0 <= i < j < len(geo.stations)
        and geo.stations[j] > geo.stations[i]
    }
    if not spans or len(detail.track) != 1:
        return None
    longest, start = max((geo.stations[j] - geo.stations[i], geo.stations[i]) for i, j in spans)
    if longest < 300:
        return None
    length = f"{longest:.0f} m" if longest < 1000 else f"{longest / 1000:.1f} km"
    position = f"km {start / 1000:.1f}" if start >= 50 else "the start"
    expected = (
        f"a {length} dismount section near {position}"
        if len(spans) == 1
        else f"{len(spans)} dismount sections (longest {length} from {position})"
    )
    return bool(re.search(r"(?<!\d)" + re.escape(expected) + r"(?!\d)", detail.description))


def _services(d: Detail, geo: Geometry, state: State, key: str) -> dict[str, list[float]]:
    points = {k: [] for k in ("water", "food", "repair", "shop", "rail")}
    owned = matching_marks(state.ownership.last(d.tour.id), key, d.stops)
    if d.timeline_complete:
        for stop in d.stops:
            if (
                0 < stop.index < len(geo.stations) - 1
                and (stop.reference.startswith("poi:") or stop.reference in owned)
                and stop.end_index is None
                and not stop.highlight
                and (role := service_role(stop)) in points
            ):
                points[role].append(geo.stations[stop.index] / 1000)
    return points


def _gap(km: float, positions: list[float]) -> float:
    return max(b - a for a, b in pairwise(sorted([0.0, *positions, km])))


def measure(details: list[Detail], state: State) -> dict:
    """Only output aggregate counts. Absence of a pin is not evidence of no service."""
    owners = {}
    starts: Counter[tuple[str, ...]] = Counter()
    facts = anchors = dismounts = significant = unpaved = rough = 0
    phrases = {"look_for": 0, "komoot_flags": 0}
    gaps: dict[str, list[float]] = {k: [] for k in ("water", "food", "repair", "shop", "rail")}
    marked: Counter[str] = Counter()
    for d in details:
        key = signature(d)
        geo = Geometry(d.track)
        decision = state.accepted(d.tour.id, key)
        if decision and decision.title == d.tour.name:
            owners[d.tour.id] = decision
        else:
            decision = None
        ride = analyze(d, geo=geo, evidence=decision.evidence if decision else ())
        text = d.description.casefold()
        if text:
            tokens = re.findall(r"\d+(?:\.\d+)?|[^\W\d_]+", text)
            starts[tuple("#" if w[0].isdigit() else w for w in tokens[:4])] += 1
            for phrase in phrases:
                phrases[phrase] += phrase.replace("_", " ") in text
        facts += _profile_present(text, ride)
        if decision and not decision.protected:
            anchors += any(
                e.kind in NAMED and title_key(e.value) in title_key(text) for e in decision.evidence
            )
        if (ok := _dismount(d, geo)) is not None:
            significant += 1
            dismounts += ok
        if (fraction := dict(d.surface_shares).get("unpaved", 0)) >= 0.1:
            rough += 1
            expected = f"{fraction:.1%}".replace(".0%", "%")
            unpaved += bool(
                re.search(
                    r"(?<![\d.])" + re.escape(expected) + r"(?: of the route is)? unpaved\b", text
                )
            )
        if ride.distance_km > 50:
            for role, stops in _services(d, geo, state, key).items():
                gaps[role].append(_gap(geo.length_m / 1000, stops))
                marked[role] += bool(stops)

    quality = assess(details, owners)
    return {
        "tours": quality.total,
        "distinct_titles": quality.unique_titles,
        "validated_saved_titles": quality.validated_titles,
        "editorial_flags": quality.editorial_flags,
        "descriptions": quality.descriptions,
        "descriptions_with_title_place": anchors,
        "distance_and_available_ascent_mentioned": facts,
        "distinct_four_word_openings": len(starts),
        "most_common_opening_count": max(starts.values(), default=0),
        "tours_using_phrase": phrases,
        "dismount_300m_or_more": {
            "correct_count_longest_and_position": dismounts,
            "total": significant,
        },
        "unpaved_10pct_or_more": {"correct_share_mentioned": unpaved, "total": rough},
        "incomplete_timelines": quality.incomplete_timelines,
        "over_50km": len(gaps["water"]),
        "marked_services_over_50km": {
            name: {
                "tours": marked[name],
                "median_longest_gap_km": round(median(values), 1) if values else None,
                "longest_gap_km": round(max(values), 1) if values else None,
            }
            for name, values in gaps.items()
        },
    }


def main() -> int:
    argparse.ArgumentParser(description=__doc__).parse_args()
    logging.getLogger("kompy").setLevel(logging.ERROR)
    try:
        with closing(Komoot.connect()) as api, Cache(api.account, read_only=True) as db:
            report = measure(read(api), db.state)
        print(json.dumps(report, indent=2))
        return 0
    except Exception as exc:
        print(str(exc) if isinstance(exc, RuntimeError) else type(exc).__name__)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
