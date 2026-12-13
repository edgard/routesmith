"""Distance-based track analysis. Only exact, ordered matches can be duplicates."""

import hashlib
import math
import struct
from bisect import bisect_left
from dataclasses import dataclass
from functools import cached_property
from itertools import chain, combinations, pairwise

from .models import Detail, Point, Track

_EARTH_M = 6_371_008.8
_M_PER_DEGREE = _EARTH_M * math.pi / 180
_MIN_EDGE_M = 1e-8  # Ignore floating-point noise at poles and ±180°.


def _distance(a: Point, b: Point) -> float:
    lat1, lat2 = math.radians(a[0]), math.radians(b[0])
    dlon = math.radians(math.remainder(b[1] - a[1], 360))
    h = math.sin((lat2 - lat1) / 2) ** 2 + (
        math.cos(lat1) * math.cos(lat2) * math.sin(dlon / 2) ** 2
    )
    return 2 * _EARTH_M * math.asin(min(1.0, math.sqrt(h)))


def _validate_point(point: Point) -> None:
    if (
        not isinstance(point, (tuple, list))
        or len(point) != 2
        or any(type(v) not in (int, float) for v in point)
        or not (-90 <= point[0] <= 90 and -180 <= point[1] <= 180)
    ):
        raise ValueError("Invalid track coordinate")


def validate(track: Track) -> None:
    if not track or not isinstance(track, (tuple, list)):
        raise ValueError("Empty track")
    for segment in track:
        if not isinstance(segment, (tuple, list)) or len(segment) < 2:
            raise ValueError("Each segment needs at least two points")
        for point in segment:
            _validate_point(point)
        if not any(_distance(a, b) > _MIN_EDGE_M for a, b in pairwise(segment)):
            raise ValueError("Each segment needs at least two distinct points")


def fingerprint(track: Track) -> str:
    """Hash segment lengths and unrounded binary64 lat/lon pairs in travel order."""
    validate(track)
    digest = hashlib.sha256()
    for segment in track:
        digest.update(struct.pack(">Q", len(segment)))
        for point in segment:
            digest.update(struct.pack(">dd", *point))
    return digest.hexdigest()


def matches_export(track: Track, export: Track) -> bool:
    """Komoot's embedded coordinate list has no GPX segment boundaries."""
    return tuple(chain.from_iterable(track)) == tuple(chain.from_iterable(export))


def _known(sport: str) -> bool:
    return bool(sport and sport.strip().lower() not in ("", "unknown"))


def duplicates(details: list[Detail]) -> dict[int, int]:
    """Map each exact duplicate to the highest ID directly, never via another loser."""
    winners: dict[tuple[str, str], int] = {}
    result: dict[int, int] = {}
    for detail in sorted(details, key=lambda d: d.tour.id, reverse=True):
        tour = detail.tour
        if _known(tour.sport):
            winner = winners.setdefault((tour.sport, fingerprint(detail.track)), tour.id)
            if winner != tour.id:
                result[tour.id] = winner
    return result


class _Line:
    """Local metric plane per edge for projection."""

    __slots__ = ("start", "dlon", "scale", "dx", "dy", "norm2")

    def __init__(self, a: Point, b: Point):
        self.start = a
        self.dlon = math.remainder(b[1] - a[1], 360)
        self.scale = _M_PER_DEGREE * math.cos(math.radians((a[0] + b[0]) / 2))
        self.dx = self.dlon * self.scale
        self.dy = (b[0] - a[0]) * _M_PER_DEGREE
        self.norm2 = self.dx**2 + self.dy**2

    def nearest(self, point: Point) -> tuple[float, float]:
        """Return fractional position and squared offset, clipping to both ends."""
        x = math.remainder(point[1] - self.start[1], 360) * self.scale
        y = (point[0] - self.start[0]) * _M_PER_DEGREE
        t = (x * self.dx + y * self.dy) / self.norm2 if self.norm2 else 0.0
        t = min(1.0, max(0.0, t))
        return t, (x - t * self.dx) ** 2 + (y - t * self.dy) ** 2


@dataclass(frozen=True)
class Climb:
    start_m: float
    end_m: float
    gain_m: float

    @property
    def grade(self) -> float:
        return self.gain_m / (self.end_m - self.start_m)

    def describe(self) -> str:
        return (
            f"km {self.start_m / 1000:.1f}–{self.end_m / 1000:.1f}, +{self.gain_m:.0f} m, "
            f"{self.grade:.1%} average"
        )


class Geometry:
    """Measure once and reuse for sampling, projection and route descriptions."""

    def __init__(self, track: Track):
        validate(track)
        self.track = track
        self._edges: list[_Line] = []
        self._meters = [0.0]
        stations = []
        for segment in track:
            stations.append(self._meters[-1])
            for a, b in pairwise(segment):
                length = _distance(a, b)
                if length > _MIN_EDGE_M:
                    self._edges.append(_Line(a, b))
                    self._meters.append(self._meters[-1] + length)
                stations.append(self._meters[-1])
        # Komoot waypoint indices include repeated points. The edge index does not.
        self.stations = tuple(stations)
        self.length_m = self._meters[-1]
        self.start = track[0][0]
        self.end = track[-1][-1]

    def _at(self, meters: float) -> Point:
        if meters <= 0:
            return self.start
        if meters >= self.length_m:
            return self.end
        i = bisect_left(self._meters, meters) - 1
        edge = self._edges[i]
        t = (meters - self._meters[i]) / (self._meters[i + 1] - self._meters[i])
        return (
            edge.start[0] + t * edge.dy / _M_PER_DEGREE,
            math.remainder(edge.start[1] + t * edge.dlon, 360),
        )

    def sample(self, spacing_m: float) -> list[Point]:
        """Interpolate at fixed distances, carrying the remainder across edges."""
        if not math.isfinite(spacing_m) or spacing_m <= 0:
            raise ValueError("Expected positive finite sample spacing")
        # Avoid duplicating the end when spacing was computed as length / n.
        n = max(1, math.ceil(math.nextafter(self.length_m / spacing_m, 0.0)))
        return [self._at(i * spacing_m) for i in range(n)] + [self.end]

    def project(self, point: Point) -> tuple[float, float]:
        """Nearest distance along the original track and lateral offset, in meters."""
        _validate_point(point)
        best, along = math.inf, 0.0
        for i, edge in enumerate(self._edges):
            fraction, offset2 = edge.nearest(point)
            if offset2 < best:
                best = offset2
                start = self._meters[i]
                along = start + fraction * (self._meters[i + 1] - start)
        return along, math.sqrt(best)

    def at_stop(self, index: int, point: Point) -> bool:
        """Check the specified occurrence, even when a track doubles back."""
        for segment in self.track:
            if 0 <= index < len(segment):
                return _distance(segment[index], point) <= 100
            index -= len(segment)
        return False

    @cached_property
    def farthest(self) -> Point:
        points = (p for segment in self.track for p in segment)
        return max(points, key=lambda p: _distance(self.start, p))

    @cached_property
    def shape(self) -> str:
        if _distance(self.start, self.end) > min(500, self.length_m * 0.05):
            return "point to point"
        # A returning route is an out-and-back only if most of its two halves
        # retrace one another at equal distances from the start and finish.
        steps = [self.length_m * i / 40 for i in range(1, 20)]
        retraced = sum(
            _distance(self._at(m), self._at(self.length_m - m)) <= min(75, self.length_m * 0.02)
            for m in steps
        )
        return "out and back" if retraced >= 16 else "loop"

    def _direction(self) -> str:
        if self.shape == "loop" and len(self.track) == 1:
            # Signed area relative to the start. Avoid assigning a rotation to
            # figure eights or retraced paths where opposing areas cancel out.
            vectors = [_Line(self.start, p) for p in self.track[0]]
            areas = [a.dx * b.dy - b.dx * a.dy for a, b in pairwise(vectors)]
            signed = sum(areas)
            if abs(signed) > max(0.001 * self.length_m**2, 0.2 * sum(map(abs, areas))):
                return "clockwise" if signed < 0 else "counterclockwise"
        target = self.end if self.shape == "point to point" else self.farthest
        direction = _Line(self.start, target)
        degrees = math.degrees(math.atan2(direction.dx, direction.dy))
        cardinal = ("N", "NE", "E", "SE", "S", "SW", "W", "NW")
        heading = cardinal[math.floor((degrees + 22.5) / 45) % 8]
        return heading if target == self.end else f"{heading} to farthest point"

    def climbs(self, heights: list[float]) -> list[Climb]:
        """Strongest sustained rises, allowing small dips in noisy elevation data."""
        if len(heights) != len(self.stations):
            return []
        result = []
        index = 0
        for segment in self.track:
            end = index + len(segment)
            low = peak = heights[index]
            start = top = self.stations[index]
            index += 1
            while index < end:
                meters = self.stations[index]
                height = heights[index]
                index += 1
                # The final low point of a flat approach starts the rise. Otherwise
                # the entire approach dilutes the grade of a later climb.
                if height == peak == low:
                    start = top = meters
                if height > peak:
                    peak, top = height, meters
                # End the ascent on a drop of 15 m or a new low, or at segment end.
                if height < low or height <= peak - 15 or index == end:
                    gain = peak - low
                    span = top - start
                    if gain >= 50 and span >= 300 and gain >= 0.02 * span:
                        result.append(Climb(start, top, gain))
                    low = peak = height
                    start = top = meters
        return sorted(result, key=lambda rise: -rise.gain_m)

    def facts(self, elevations: tuple[float | None, ...]) -> dict[str, str]:
        facts = {
            "shape": self.shape,
            "distance": f"{self.length_m / 1000:.1f} km",
            "direction": self._direction(),
        }
        # Never invent a climb across a discontinuity or missing measurements.
        heights = [e for e in elevations if e is not None and math.isfinite(e)]
        if len(heights) == len(elevations) == sum(map(len, self.track)):
            ascent, descent, i = 0.0, 0.0, 0
            for segment in self.track:
                for a, b in pairwise(heights[i : i + len(segment)]):
                    ascent += max(b - a, 0)
                    descent += max(a - b, 0)
                i += len(segment)
            facts["elevation"] = (
                f"{min(heights):.0f}–{max(heights):.0f} m, "
                f"{ascent:.0f} m ascent, {descent:.0f} m descent"
            )
            if climbs := self.climbs(heights):
                facts["climb"] = "; ".join(c.describe() for c in climbs[:3])
            # Weight the distribution by track distance rather than vertex density.
            bands: dict[int, float] = {}
            for i, (start, end) in enumerate(pairwise(self.stations)):
                if end > start:
                    band = math.floor((heights[i] + heights[i + 1]) / 500) * 250
                    bands[band] = bands.get(band, 0) + (end - start) / self.length_m
            facts["elevation_distribution"] = ", ".join(
                f"{band}–{band + 250} m {portion:.0%}"
                for band, portion in sorted(bands.items(), key=lambda item: -item[1])[:5]
            )
            if max(heights) >= 800 and max(heights) - min(heights) >= 400:
                facts["terrain"] = "mountainous"
        return facts


def _separation(a: Geometry, b: Geometry, reverse: bool) -> float:
    """Worst sampled separation, stopping as soon as the pair is disqualified."""
    start, end = (b.end, b.start) if reverse else (b.start, b.end)
    worst = max(_distance(a.start, start), _distance(a.end, end))
    steps = max(4, math.ceil(max(a.length_m, b.length_m) / 25))
    for i in range(1, steps):
        if worst > 100:
            break
        p = a._at(i / steps * a.length_m)
        q = b._at((steps - i if reverse else i) / steps * b.length_m)
        worst = max(worst, _distance(p, q))
    return worst


def similar(details: list[Detail]) -> list[tuple[int, int, str]]:
    """Report pairs worth reviewing. These comparisons never authorize deletion."""
    items = [
        (d.tour, fingerprint(d.track), Geometry(d.track))
        for d in sorted(details, key=lambda d: d.tour.id)
    ]
    result = []
    for (a, fa, ga), (b, fb, gb) in combinations(items, 2):
        if a.id == b.id:
            continue
        sport = ""
        if not _known(a.sport) or not _known(b.sport):
            sport = "unknown sport"
        elif a.sport != b.sport:
            sport = "different sport"
        if fa == fb:
            if sport:
                result.append((a.id, b.id, f"identical track, {sport}"))
            continue
        if abs(ga.length_m - gb.length_m) > 0.02 * max(ga.length_m, gb.length_m):
            continue
        forward = _separation(ga, gb, reverse=False)
        backward = _separation(ga, gb, reverse=True)
        gap = min(forward, backward)
        if gap > 100:
            continue
        reason = "reversed track" if backward < forward else "near or resampled track"
        reason += f", max sampled gap {gap:.0f} m"
        result.append((a.id, b.id, f"{reason}, {sport}" if sport else reason))
    return result
