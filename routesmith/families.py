"""Distance-weighted comparisons for naming. Never decide duplicate deletion here."""

import math
from collections import defaultdict
from itertools import pairwise

import shapely

from .geometry import Geometry, _Line
from .models import Detail, Point

_RADIUS_M = 10.0
_STEP_M = 75.0


def _boxes(bounds: list[tuple[float, float, float, float]]):
    west, south, east, north = zip(*bounds)
    return shapely.box(west, south, east, north)


def _hits(
    tracks: dict[int, Geometry], samples: dict[int, list[Point]]
) -> dict[int, dict[int, set[int]]]:
    """Project samples onto actual peer edges, independent of vertex spacing."""
    lines: list[_Line] = []
    owners: list[int] = []
    bounds = []
    dy = _RADIUS_M / 111_000
    for tid, geo in tracks.items():
        for segment in geo.track:
            for a, b in pairwise(segment):
                edge = _Line(a, b)
                # Insert both representations of edges near the date line.
                lo, hi = sorted((a[1], a[1] + edge.dlon))
                tolerance = min(180.0, dy / max(1e-8, edge.scale / 111_195))
                for shift in (0, -360, 360):
                    if lo + shift > 180 + tolerance or hi + shift < -180 - tolerance:
                        continue
                    bounds.append((lo + shift, min(a[0], b[0]), hi + shift, max(a[0], b[0])))
                    owners.append(tid)
                    lines.append(edge)
    if not bounds:
        return {}
    tree = shapely.STRtree(_boxes(bounds))
    result = {}
    for tid, points in samples.items():
        windows = []
        for lat, lon in points:
            dx = min(180.0, dy / max(1e-8, math.cos(math.radians(lat))))
            windows.append((lon - dx, lat - dy, lon + dx, lat + dy))
        hits: dict[int, set[int]] = defaultdict(set)
        query, edges = tree.query(_boxes(windows))
        for station, edge in zip(query.tolist(), edges.tolist()):
            other = owners[edge]
            if other == tid:
                continue
            if lines[edge].nearest(points[station])[1] <= _RADIUS_M**2:
                hits[other].add(station)
        result[tid] = dict(hits)
    return result


class Families:
    """Group mutually similar routes without joining unrelated branches via a third ride."""

    def __init__(self, details: list[Detail]):
        tracks = {d.tour.id: Geometry(d.track) for d in sorted(details, key=lambda x: x.tour.id)}
        self.lengths = {i: g.length_m for i, g in tracks.items()}
        # Equal-length station intervals give each metre the same weight. Use
        # their centres to avoid over-counting a shared start or finish.
        self.steps = {
            i: length / max(20, math.ceil(length / _STEP_M)) for i, length in self.lengths.items()
        }
        self.samples = {
            i: [g._at((k + 0.5) * self.steps[i]) for k in range(round(g.length_m / self.steps[i]))]
            for i, g in tracks.items()
        }
        self.hits = _hits(tracks, self.samples)
        candidates = []
        for i in tracks:
            for j in self.hits[i]:
                if j <= i:
                    continue
                low, high = sorted((self.coverage(i, j), self.coverage(j, i)))
                # Allow a significant detour or an extension of a shared route.
                # A short common approach on two unrelated rides is insufficient.
                if low >= 0.65 or (low >= 0.35 and high >= 0.85):
                    candidates.append((-(low + high), i, j))
        related = {(i, j) for _, i, j in candidates}
        groups = {i: frozenset({i}) for i in tracks}
        for _, i, j in sorted(candidates):
            left, right = groups[i], groups[j]
            if left == right or not all(
                (min(a, b), max(a, b)) in related for a in left for b in right
            ):
                continue
            merged = left | right
            for member in merged:
                groups[member] = merged
        self.groups = tuple(sorted({tuple(sorted(g)) for g in groups.values() if len(g) > 1}))
        self.peers = {i: group - {i} for i, group in groups.items()}

    def coverage(self, tid: int, peer: int) -> float:
        """Fraction of this route near its peer, not the reciprocal fraction."""
        return len(self.hits[tid].get(peer, ())) / len(self.samples[tid])

    def station(self, tid: int, along_m: float) -> int:
        return max(0, min(len(self.samples[tid]) - 1, int(along_m / self.steps[tid])))
