"""Small, cached area searches for existing community point Highlights."""

import math
import re
from collections import Counter
from collections.abc import Callable
from dataclasses import asdict

from .ai import _safe
from .anchors import (
    _positions,
    _reserved_names,
    _single_visit,
    _useful_highlight,
    eligible,
    highlight_budget,
    insertable,
    warned,
)
from .cache import Cache
from .claims import title_key
from .geometry import Geometry, _distance
from .models import Detail, Highlight, Point

Links = dict[int, tuple[str, Highlight]]
Search = Callable[[Point, str], dict[str, Highlight]]


def areas(geo: Geometry) -> list[Point]:
    """Round the midpoints of equal-distance sections to a 0.02° grid."""
    count = min(4, max(1, math.ceil(geo.length_m / 20000)))
    return list(
        dict.fromkeys(
            (round(lat * 50) / 50, round(lng * 50) / 50)
            for lat, lng in (geo._at(geo.length_m * (i + 0.5) / count) for i in range(count))
        )
    )


class Discovery:
    def __init__(self, cache: Cache, search: Search, log: Callable[[str], None]):
        self.cache, self.search, self.log = cache, search, log
        self.failures = 0

    def _area(self, center: Point, sport: str) -> dict[str, Highlight]:
        key = f"komoot-area-v1:{sport}:{center}"
        hit = self.cache.get_geo(key)
        if isinstance(hit, dict):
            try:
                return {
                    ref: Highlight(**{**row, "point": tuple(row["point"])})
                    for ref, row in hit.items()
                }
            except (TypeError, KeyError):
                pass
        if self.failures >= 2:
            return {}
        try:
            records = self.search(center, sport)
        except RuntimeError:
            self.failures += 1
            self.log("Komoot area search unavailable · retaining existing Highlight links")
            return {}
        self.failures = 0
        self.cache.put_geo(key, {ref: asdict(h) for ref, h in records.items()})
        return records

    def match(self, detail: Detail, existing: Links) -> Links:
        if (
            len(detail.track) != 1
            or not detail.timeline_complete
            or len(existing) >= highlight_budget(detail)
        ):
            return {}
        stops = {s.index: s.location for s in eligible(detail)}
        allowed = set(stops) | {
            i for i in insertable(detail) if any(a < i < b for a, b in detail.routed_legs)
        }
        allowed.difference_update(existing)
        allowed = {i for i in allowed if not warned(detail, i)}
        if not allowed:
            return {}
        geo = Geometry(detail.track)
        pool = {}
        for center in areas(geo):
            pool.update(self._area(center, detail.tour.sport))
        return closest(detail, geo, allowed, stops, existing, pool)


def closest(
    detail: Detail,
    geo: Geometry,
    allowed: set[int],
    stops: dict[int, Point],
    existing: Links,
    pool: dict[str, Highlight],
) -> Links:
    reserved = _reserved_names(detail) | {title_key(h.name) for _, h in existing.values()}
    linked = (
        set(detail.highlights)
        | {s.reference for s in detail.stops}
        | {r for r, _ in existing.values()}
    )
    track = detail.track[0]
    matches = []
    for ref, item in pool.items():
        p = item.point
        if (
            not re.fullmatch(r"hlp:[1-9][0-9]*", ref)
            or not p
            or not _useful_highlight(item)
            or item.kind != "highlight_point"
            or not _safe(item.name)
            or title_key(item.name) in reserved
            or ref in linked
            or ref.replace("hlp:", "hl:") in linked
        ):
            continue
        candidates = [
            (max(_distance(track[i], p), _distance(stops.get(i, track[i]), p)), i)
            for i in allowed
            if abs(track[i][0] - p[0]) < 0.0001
        ]
        if not candidates:
            continue
        gap, i = min(candidates)
        if gap > 10 or not _single_visit(detail.track, p) or warned(detail, i):
            continue
        at = geo.stations[i]
        margin = min(5000, geo.length_m * 0.1)
        if min(at, geo.length_m - at) < margin:
            continue
        matches.append((i, ref, item, gap))
    names = Counter(title_key(h.name) for _, _, h, _ in matches)
    occupied = [*_positions(detail, geo), *(geo.stations[i] for i in existing)]
    spacing = min(5_000, geo.length_m * 0.1)
    # Reject competing claims in the same immediate area. Leave room for practical stops.
    choices = [
        (abs(geo.stations[i] - geo.length_m / 2), gap, i, ref)
        for i, ref, h, gap in matches
        if names[title_key(h.name)] == 1
        and not any(
            r != ref and abs(geo.stations[j] - geo.stations[i]) < 25 for j, r, _, _ in matches
        )
        and not any(abs(at - geo.stations[i]) < spacing for at in occupied)
    ]
    if not choices:
        return {}
    _, _, i, ref = min(choices)
    return {i: (ref, pool[ref])}
