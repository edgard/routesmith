"""Find sourced stops and optional additional labels on the exact saved track."""

import math
import re
import unicodedata
from collections import Counter, defaultdict
from dataclasses import dataclass
from itertools import chain, pairwise
from typing import cast

import shapely as sh
from shapely.geometry.base import BaseGeometry
from shapely.ops import nearest_points

from . import maps
from .ai import _safe
from .claims import title_key
from .geometry import Geometry, _distance, _Line
from .models import Detail, Highlight, Point, Stop, Track
from .rider import Ride, analyze

MAX_WAYPOINT_NAME = 30
MAX_STOPS = 10

# Prefer specific landmarks over broad regions at the same distance. In
# particular a river's presence alone says nothing about drinking water.
_CATEGORIES = (
    *maps.FACILITIES,
    "bridge",
    "castle",
    "monastery",
    "fort",
    "museum",
    "viewpoint",
    "attraction",
    "manor",
    "ruins",
    "monument",
    "park",
    "nature_reserve",
    "mountain_pass",
    "lake",
    "river",
    "canal",
    "wood",
    "forest",
)
_BROAD = {"wood", "forest", "river", "canal", "lake", "nature_reserve"}
_RIDE_SERVICES = {
    "ferry_terminal",
    "drinking_water",
    "water_point",
    "bicycle_repair_station",
    "bicycle",
}
_LANDMARKS = {"castle", "monastery", "fort", "museum", "viewpoint", "ruins", "mountain_pass"}
_SHORT_SERVICE = {
    "convenience": "Shop",
    "supermarket": "Market",
    "station": "Rail",
    "halt": "Rail",
    "bicycle_repair_station": "Repair",
}
_GROUPS = {
    "drinking_water": "water",
    "bicycle_repair_station": "repair",
    "bicycle": "shop",
    "station": "rail",
    "halt": "rail",
    **dict.fromkeys(
        ("cafe", "bakery", "restaurant", "fast_food", "supermarket", "convenience"), "food"
    ),
    **dict.fromkeys(_BROAD, "landscape"),
}
_SERVICE_LABELS = {
    label: _GROUPS.get(kind, kind)
    for kind, label in (*maps.FACILITIES.items(), *_SHORT_SERVICE.items())
}


def service_role(stop: Stop) -> str:
    """Classify a native card or a typed custom label for spacing, never as proof of access."""
    from .places import NATIVE_CATEGORIES

    if stop.reference.startswith("poi:"):
        for kind, codes in NATIVE_CATEGORIES.items():
            if stop.category in codes:
                return _GROUPS.get(kind, kind)
    if stop.reference.startswith("cnw:"):
        prefix = stop.name.removeprefix("Near ").partition(" · ")[0]
        return _SERVICE_LABELS.get(prefix, "")
    return ""


@dataclass(frozen=True)
class Anchor:
    index: int
    name: str
    category: str
    along_m: float
    offset_m: float
    direct: bool
    source: str
    insert: bool = False
    wikidata: str = ""
    fact: str = ""

    @property
    def waypoint_name(self) -> str:
        service = maps.FACILITIES.get(self.category)
        if service and title_key(self.name) != title_key(service):
            for label in (service, _SHORT_SERVICE.get(self.category)):
                typed = f"{label} · {self.name}"
                if label and len(typed) <= MAX_WAYPOINT_NAME:
                    return typed
        return self.name if self.direct else f"Near {self.name}"


def _place_key(name: str) -> str:
    """Compare a named service to its raw map label as well as a saved waypoint."""
    prefix, separator, label = name.partition(" · ")
    if separator and prefix in (*maps.FACILITIES.values(), *_SHORT_SERVICE.values()):
        return title_key(label)
    return title_key(name.removeprefix("Near "))


def _target(length: float) -> int:
    # One stop on a short outing, then roughly one per 20 km on long rides.
    return min(MAX_STOPS, math.ceil((length + 10_000) / 20_000))


def warned(detail: Detail, index: int) -> bool:
    """Keep automatic additions away from planner warnings. Never block removal or undo."""
    return any(
        (
            flag in {"MISPLACED_WAYPOINT_CHECK", "UNSUITABLE", "RESTRICTED", "STEPS"}
            and start <= index <= end
        )
        or (flag == "OFF_GRID" and start < index < end)
        for flag, start, end in detail.route_info
    )


def _useful_highlight(item: Highlight) -> bool:
    return (
        not item.poor_quality
        and not item.flagged
        and bool(title_key(item.name))
        and not re.search(
            r"\b(?:myjnia|car wash|autowäsche|tankstelle)\b|^(?:view|viewpoint|punkt widokowy)$",
            item.name.strip(),
            re.IGNORECASE,
        )
    )


def _positions(detail: Detail, geo: Geometry, *, useful_only: bool = False) -> list[float]:
    positions = []
    seen = set()
    for stop in detail.stops:
        if not 0 < stop.index < len(geo.stations) - 1:
            continue
        if useful_only and stop.highlight:
            key = title_key(stop.highlight.name)
            if not _useful_highlight(stop.highlight) or key in seen:
                continue
            seen.add(key)
        if stop.name or stop.highlight or stop.reference.startswith(("poi:", "cnw:")):
            positions.append(geo.stations[stop.index])
    return sorted(positions)


@dataclass(frozen=True)
class _Spacing:
    first_m: int  # Minimum ride length to reserve a slot for this kind of stop.
    gap_m: int  # Longer gaps qualify for additional service pins.
    separation_m: int  # Keep stops of the same kind at least this far apart.


# A generic water point never satisfies a drinking-water gap.
_GAPS = {
    "water": _Spacing(30_000, 35_000, 18_000),
    "food": _Spacing(40_000, 45_000, 12_000),
    "repair": _Spacing(30_000, 75_000, 35_000),
    "rail": _Spacing(50_000, 95_000, 30_000),
}


def _group(role: str) -> str:
    return "repair" if role == "shop" else role


def _services(detail: Detail, geo: Geometry) -> dict[str, list[float]]:
    services: dict[str, list[float]] = defaultdict(list)
    for stop in detail.stops:
        if 0 < stop.index < len(geo.stations) - 1 and (role := service_role(stop)):
            services[_group(role)].append(geo.stations[stop.index])
    return services


def _room(detail: Detail, geo: Geometry) -> int:
    target = _target(geo.length_m)
    spacing = min(5_000, geo.length_m / (target + 1) / 2)
    covered: list[float] = []
    for pos in _positions(detail, geo, useful_only=True):
        if min(pos, geo.length_m - pos) < spacing:
            continue
        if not covered or pos - covered[-1] >= spacing:
            covered.append(pos)
    # A ride with many scenic Highlights can still have no refill or repair
    # stop. Reserve practical slots until there are actual places or notes.
    practical = sum(
        s.highlight is None and (bool(s.name) or s.reference.startswith(("poi:", "cnw:")))
        for s in detail.stops
        if 0 < s.index < len(geo.stations) - 1
    )
    return max(0, target - len(covered), math.ceil(target / 2) - practical)


def stop_budget(detail: Detail, *, previous_count: int = 0) -> int:
    """Reserve limited extra space for independent service gaps on a full itinerary."""
    geo = Geometry(detail.track)
    services = _services(detail, geo)
    missing = 0
    for group, policy in _GAPS.items():
        bounds = sorted([0.0, *services[group], geo.length_m])
        gaps = sum(max(0, math.ceil((b - a) / policy.gap_m) - 1) for a, b in pairwise(bounds))
        missing += max(gaps, int(not services[group] and geo.length_m >= policy.first_m))
    reserve = min(missing, math.ceil(geo.length_m / 55_000))
    # Previously managed labels compete for the same slots. Revalidating one
    # should not mean losing it to a new service elsewhere on the route.
    return min(MAX_STOPS, max(_room(detail, geo), previous_count + reserve))


def highlight_budget(detail: Detail) -> int:
    """Reserve room for practical services and avoid adding links on every refresh."""
    existing = {
        title_key(s.highlight.name)
        for s in detail.stops
        if s.highlight and _useful_highlight(s.highlight)
    }
    return max(0, math.ceil(_room(detail, Geometry(detail.track)) / 3) - len(existing))


def insertable(detail: Detail) -> set[int]:
    """Unoccupied, unique vertices between existing ordered planner stops."""
    if not detail.timeline_complete or len(detail.track) != 1 or len(detail.stops) < 2:
        return set()
    track = detail.track[0]
    indices = [s.index for s in detail.stops]
    if any(type(i) is not int or not 0 <= i < len(track) for i in indices) or indices != sorted(
        set(indices)
    ):
        return set()
    reserved = (
        set(indices) | set(detail.waypoint_indices) | {i for _, i in detail.highlight_indices}
    )
    for stop in detail.stops:
        if stop.end_index is not None:
            if type(stop.end_index) is not int or not stop.index < stop.end_index <= len(track):
                return set()
            reserved.update(range(stop.index, stop.end_index + 1))
    visits = Counter(track)
    return {
        i for i in range(indices[0] + 1, indices[-1]) if i not in reserved and visits[track[i]] == 1
    }


def _area(point: Point) -> tuple[int, int]:
    # A local, roughly kilometre-scale indicator of commonly ridden areas.
    return math.floor(point[0] * 100), math.floor(point[1] * 100)


class Library:
    """Rank against existing names, shared stretches and this run's proposed stops."""

    def __init__(self, details: list[Detail]):
        self.areas: Counter[tuple[int, int]] = Counter()
        self.names: dict[str, set[int]] = defaultdict(set)
        self.chosen: dict[int, set[str]] = {}
        self.saved: dict[int, dict[int, str]] = {}
        for detail in details:
            self.saved[detail.tour.id] = {
                stop.index: _place_key(stop.name)
                for stop in detail.stops
                if stop.reference.startswith("cnw:")
            }
            for name in _reserved_names(detail):
                self.names[name].add(detail.tour.id)
            self.areas.update({_area(p) for segment in detail.track for p in segment})

    def preference(self, tid: int, point: Point, anchor: Anchor) -> tuple[int, int]:
        name = title_key(anchor.name)
        existing = self.names.get(name, set()) - {tid}
        proposals = {
            other
            for other, keys in self.chosen.items()
            if other != tid and (name in keys or anchor.source in keys)
        }
        return len(existing | proposals), self.areas[_area(point)]

    def remember(self, tid: int, selected: list[Anchor]) -> None:
        self.chosen[tid] = {key for a in selected for key in (title_key(a.name), a.source)}


def eligible(detail: Detail) -> list[Stop]:
    """Fail closed on missing annotations or an ambiguous path index."""
    if not detail.timeline_complete or not detail.stops:
        return []
    counts = Counter(stop.index for stop in detail.stops)
    reserved = set(detail.waypoint_indices) | {i for _, i in detail.highlight_indices}
    points = list(chain.from_iterable(detail.track))
    first = 0
    for segment in detail.track:
        reserved.update((first, first + len(segment) - 1))
        first += len(segment)
    result = []
    for stop in detail.stops:
        i = stop.index
        if (
            type(i) is not int
            or not 0 < i < len(points) - 1
            or counts[i] != 1
            or i in reserved
            or stop.protected
            or stop.reference
            or stop.name
            or stop.description
            or stop.category is not None
            or stop.end_index is not None
            or stop.highlight is not None
        ):
            continue
        try:
            location = maps.point(*stop.location)
        except (ValueError, TypeError):
            continue
        if _distance(location, points[i]) <= 20:
            result.append(stop)
    return result


def _gap(point: sh.Point, shape: BaseGeometry) -> float:
    nearest = nearest_points(point, shape)[1]
    return _distance((point.y, point.x), (nearest.y, nearest.x))


def _role(a: Anchor) -> str:
    return _group(_GROUPS.get(a.category, a.category))


def _generic(category: str, name: str) -> bool:
    # Distinct public water and repair facilities often have no OSM name at
    # all. De-duplicate those by source, physical proximity and route distance.
    return category in {"drinking_water", "bicycle_repair_station"} and (
        maps.FACILITIES[category] == name
    )


def _benefit(a: Anchor, services: dict[str, list[float]], length: float) -> float:
    """How much would this stop shorten its surrounding gap, in metres?"""
    group = _role(a)
    policy = _GAPS.get(group)
    if not policy or length < policy.first_m:
        return 0
    existing = services[group]
    start = max((x for x in existing if x < a.along_m), default=0.0)
    end = min((x for x in existing if x >= a.along_m), default=length)
    if existing and end - start <= policy.gap_m:
        return 0
    # An early refill can be the only one before a long stretch. A pin right
    # before the finish, on the other hand, is seldom helpful.
    gain = min(a.along_m - start, end - a.along_m)
    if not existing and group == "water" and a.along_m >= 2500 and end - a.along_m >= 5000:
        return gain
    return gain if gain >= (10_000 if existing else 5_000) else 0


def _interests(ride: Ride) -> set[str]:
    """Favor a few characteristic sights once practical needs are covered."""
    interests = set()
    if ride.distance_km < 30 or "recovery" in ride.traits:
        interests.update(_LANDMARKS | {"park", "manor", "monument"})
    if "urban" in ride.traits:
        interests.update(("museum", "park", "monument", "fort", "castle", "manor"))
    if "riverside" in ride.traits:
        interests.update(("park", "viewpoint"))
    if "climbing" in ride.traits:
        interests.update(("mountain_pass", "viewpoint"))
    return interests


def _choose(
    options: list[Anchor],
    geo: Geometry,
    detail: Detail,
    library: Library | None,
    limit: int,
    *,
    ride: Ride | None,
) -> list[Anchor]:
    """Favor useful mid-ride stops with different roles and enough riding between them."""
    chosen: list[Anchor] = []
    length = geo.length_m
    track = list(chain.from_iterable(detail.track))
    labeled = _positions(detail, geo)
    previous = library.saved.get(detail.tour.id, {}) if library else {}
    target = _target(length)
    remaining = _room(detail, geo)
    services = _services(detail, geo)
    ride = ride or analyze(detail, geo=geo)
    interests = _interests(ride)
    rough = bool({"gravel", "mixed"} & set(ride.traits))
    # Extra slots are for concrete service needs. Never turn a full itinerary
    # into a string of additional shops simply because water is missing.
    priority = {"water": 0, "repair": 1 if rough else 2, "food": 2 if rough else 1, "rail": 3}
    ideal = length / (target + 1)
    spacing = min(5_000, ideal * 0.4)
    margin = min(5_000, length * 0.15)
    ferries = [
        (geo.stations[start], geo.stations[end])
        for flag, start, end in detail.route_info
        if flag == "FERRY" and 0 <= start <= end < len(geo.stations)
    ]
    options = [
        a
        for a in options
        if all(
            abs(a.along_m - other) >= min(100 if a.category in _RIDE_SERVICES else 500, spacing)
            for other in labeled
        )
        and not (a.category == "attraction" and not a.wikidata and a.offset_m > 20)
    ]
    # Match the closest eligible sample of each feature before ranking it.
    # Otherwise a less accurate nearby marker can win on better spacing alone.
    nearest: dict[str, Anchor] = {}
    for a in sorted(options, key=lambda a: (a.offset_m, a.insert, a.index)):
        nearest.setdefault(a.source, a)
    options = list(nearest.values())
    context = {
        a: library.preference(detail.tour.id, track[a.index], a) if library else (0, 0)
        for a in options
    }

    def saved(a: Anchor) -> bool:
        return previous.get(a.index) == title_key(a.name)

    def retain(a: Anchor) -> bool:
        return (
            saved(a)
            and length >= 10_000
            and (
                a.category in maps.FACILITIES
                or a.category in _LANDMARKS
                or bool(a.wikidata)
                or a.direct
            )
        )

    def crossing(a: Anchor) -> bool:
        return a.category == "ferry_terminal" and any(
            start - 150 <= a.along_m <= end + 150 for start, end in ferries
        )

    def spaced(a: Anchor) -> bool:
        role = _role(a)
        policy = _GAPS.get(role)
        if not policy:
            return True
        return all(abs(a.along_m - other) >= policy.separation_m for other in services[role])

    def clearance(first: Anchor, second: Anchor) -> float:
        # A new service near a retained cultural stop can help a rider without
        # evicting that stop. Still avoid several pins in the same small area.
        if (retain(first) or retain(second)) and (_role(first) in _GAPS or _role(second) in _GAPS):
            return min(1500, spacing)
        return spacing

    def preference(a: Anchor) -> tuple:
        occupied = chain((0.0, length), labeled, (other.along_m for other in chosen))
        separation = min(abs(a.along_m - other) for other in occupied)
        role = _role(a)
        repeated = bool(services[role])
        duplicate, popularity = context[a]
        utility = a.category in maps.FACILITIES
        distinctive = not utility and (a.category in _LANDMARKS or bool(a.wikidata))
        # A shorter urban ride favors distinctive places. On a long ride
        # compare actual gaps within each category before general interest.
        gain = _benefit(a, services, length)
        service_rank = priority[role] + 4 * repeated if gain else 8
        # Give drinking water a small lead over similarly useful choices on
        # the approach to a measured climb.
        climb = role == "water" and any(0 <= c.start_m - a.along_m <= 2000 for c in ride.climbs)
        return (
            not crossing(a),
            not retain(a),
            service_rank,
            -int(gain // 5000),
            not climb,
            min(a.along_m, length - a.along_m) < margin,
            a.category not in interests,
            a.category in {"supermarket", "convenience", "fast_food", "bicycle"},
            separation < ideal * 0.6,
            repeated,
            a.category in _BROAD,
            a.category not in _RIDE_SERVICES,
            utility and maps.FACILITIES[a.category] == a.name,
            -round(gain),
            not saved(a),
            duplicate,
            popularity,
            int(a.offset_m // 10),
            a.insert,
            not a.direct,
            -round(separation),
            not distinctive,
            a.offset_m,
            _CATEGORIES.index(a.category),
            a.index,
            a.source,
        )

    options = [
        a
        for a in options
        if spaced(a)
        and not (
            _generic(a.category, a.name)
            and any(
                service_role(stop) == _role(a) and _distance(track[a.index], stop.location) <= 200
                for stop in detail.stops
            )
        )
    ]
    while options and len(chosen) < min(MAX_STOPS, limit):
        useful = [
            a
            for a in options
            if crossing(a)
            or retain(a)
            or _benefit(a, services, length)
            or (
                len(chosen) < remaining
                and (not chosen or min(a.along_m, length - a.along_m) >= margin)
            )
        ]
        if not useful:
            break
        best = min(useful, key=preference)
        chosen.append(best)
        services[_role(best)].append(best.along_m)
        options = [
            a
            for a in options
            if a.source != best.source
            and (title_key(a.name) != title_key(best.name) or _generic(a.category, a.name))
            and abs(a.along_m - best.along_m) >= clearance(a, best)
            and _distance(track[a.index], track[best.index]) >= min(200, length * 0.03)
            and spaced(a)
            and (_role(a) != _role(best) or abs(a.along_m - best.along_m) >= 12_000)
        ]
    if library:
        library.remember(detail.tour.id, chosen)
    return sorted(chosen, key=lambda a: a.index)


def _reserved_names(detail: Detail) -> set[str]:
    reserved = {_place_key(name) for name in detail.waypoints}
    reserved.update(_place_key(s.name) for s in detail.stops if s.name)
    reserved.update(title_key(s.highlight.name) for s in detail.stops if s.highlight)
    return reserved


_HIGHLIGHT_RADIUS_M = 10


def _single_visit(track: Track, point: Point, *, radius_m: float = _HIGHLIGHT_RADIUS_M) -> bool:
    """Count separate encounters, including a return crossing between sparse samples."""
    visits = 0
    for segment in track:
        inside = _distance(segment[0], point) <= radius_m
        visits += inside
        for a, b in pairwise(segment):
            end_inside = _distance(b, point) <= radius_m
            if not inside and (end_inside or _Line(a, b).nearest(point)[1] <= radius_m**2):
                visits += 1
            if visits > 1:
                return False
            inside = end_inside
    return visits == 1


def _linked_points(details: list[Detail], target: Detail) -> dict[str, Highlight]:
    """Collect only community point references. Never infer one from a personal label."""
    points: dict[str, Highlight] = {}
    rejected: set[str] = set()
    for detail in details:
        if (
            detail.tour.id == target.tour.id
            or detail.tour.sport != target.tour.sport
            or not detail.timeline_complete
        ):
            continue
        track = (
            detail.track[0] if len(detail.track) == 1 else tuple(chain.from_iterable(detail.track))
        )
        counts = Counter(stop.reference for stop in detail.stops)
        for stop in detail.stops:
            ref, item = stop.reference, stop.highlight
            if not item or not re.fullmatch(r"hlp:[1-9][0-9]*", ref):
                continue
            if (
                item.kind != "highlight_point"
                or not _useful_highlight(item)
                or item.point is None
                or maps.label(item.name) != item.name
                or not _safe(item.name)
                or stop.end_index is not None
                or stop.name
                or stop.description
                or stop.category is not None
                or counts[ref] != 1
                or (detail.highlights and ref not in detail.highlights)
                or (detail.highlight_indices and (ref, stop.index) not in detail.highlight_indices)
                or type(stop.index) is not int
                or not 0 <= stop.index < len(track)
                or (ref in points and points[ref] != item)
            ):
                rejected.add(ref)
                continue
            try:
                location = maps.point(*stop.location)
                point = maps.point(*item.point)
            except (TypeError, ValueError):
                rejected.add(ref)
                continue
            if (
                max(_distance(location, point), _distance(track[stop.index], point))
                <= _HIGHLIGHT_RADIUS_M
            ):
                points[ref] = item
            else:
                rejected.add(ref)
    return {ref: item for ref, item in points.items() if ref not in rejected}


def match_highlights(details: list[Detail], target: Detail) -> dict[int, tuple[str, Highlight]]:
    """Reuse a precise, unambiguous linked point on an existing intermediate stop."""
    stops = eligible(target)
    if not stops or target.tour.sport.strip().casefold() in ("", "unknown"):
        return {}
    limit = highlight_budget(target)
    if limit <= 0:
        return {}
    geo = Geometry(target.track)
    occupied = _positions(target, geo)
    spacing = min(5_000, geo.length_m * 0.1)
    names = _reserved_names(target)
    refs = set(target.highlights) | {stop.reference for stop in target.stops}
    refs.update(ref for ref, _ in target.highlight_indices)
    reserved = {ref.split(":")[1] for ref in refs if re.fullmatch(r"hl[ps]?:[0-9]+", ref)}
    track = list(chain.from_iterable(target.track))
    matches = []
    for ref, item in _linked_points(details, target).items():
        if item.point is None:
            continue
        for stop in stops:
            gap = max(
                _distance(stop.location, item.point), _distance(track[stop.index], item.point)
            )
            if gap <= _HIGHLIGHT_RADIUS_M:
                matches.append((gap, stop.index, ref, item))

    # Never disambiguate by choosing a slightly closer alternative.
    by_index = Counter(index for _, index, _, _ in matches)
    by_name = Counter(title_key(item.name) for _, _, _, item in matches)
    result = {}
    for _, index, ref, item in sorted(matches):
        key = title_key(item.name)
        if (
            by_index[index] == 1
            and by_name[key] == 1
            and key not in names
            and ref.split(":")[1] not in reserved
            and item.point is not None
            and sum(
                _distance(stop.location, item.point) <= _HIGHLIGHT_RADIUS_M for stop in target.stops
            )
            == 1
            and _single_visit(target.track, item.point)
            and not warned(target, index)
            and all(abs(geo.stations[index] - other) >= spacing for other in occupied)
        ):
            result[index] = (ref, item)
            occupied.append(geo.stations[index])
            if len(result) == limit:
                break
    return dict(sorted(result.items()))


def match(
    detail: Detail,
    geo: Geometry,
    stops: list[Stop],
    records: list[dict],
    *,
    additional: set[int] | None = None,
    library: Library | None = None,
    limit: int | None = None,
    ride: Ride | None = None,
) -> list[Anchor]:
    """Require independent proximity of the route sample and the actual planner stop."""
    reserved = _reserved_names(detail)
    repeatable = {
        (_place_key(s.name), service_role(s))
        for s in detail.stops
        if s.reference.startswith(("cnw:", "poi:"))
    }
    # Cells can overlap or include separate pieces of one clipped waterway.
    by_shape = {}
    seen = {}
    conflict = set()
    for record in records:
        name = maps.label(record.get("name"))
        qid = record.get("wikidata", "")
        if (
            record.get("category") in _CATEGORIES
            and isinstance(record.get("source"), str)
            and re.fullmatch(r"OSM (node|way|relation)/[1-9]\d*", record["source"])
            and isinstance(record.get("geometry"), str)
            and isinstance(qid, str)
            and name
            and name == record["name"]
            and name.isprintable()
            and "=" not in name
            and _safe(name)
            and (
                title_key(name) not in reserved
                or (
                    _generic(record["category"], name)
                    and (title_key(name), _GROUPS[record["category"]]) in repeatable
                )
            )
        ):
            source = record["source"]
            identity = (name, record["category"], qid)
            if seen.setdefault(source, identity) != identity:
                conflict.add(source)
            by_shape[source, record["geometry"]] = record
    features = [f for f in by_shape.values() if f["source"] not in conflict]
    if not features:
        return []
    shapes = [sh.from_wkb(f["geometry"]) for f in features]
    points = list(chain.from_iterable(detail.track))
    existing = {stop.index: stop.location for stop in stops}
    indices = sorted(i for i in existing.keys() | (additional or set()) if not warned(detail, i))
    if not indices:
        return []
    # Search all eligible vertices in one spatial query. The degree window
    # is intentionally generous; both actual offsets must then pass in metres.
    samples = sh.points([points[i][::-1] for i in indices])
    tree = sh.STRtree(samples)
    extreme = max(abs(points[i][0]) for i in indices)
    radius = min(180.0, 0.0003 / max(1e-8, math.cos(math.radians(extreme))))
    nearby = tree.query(shapes, predicate="dwithin", distance=radius)
    occupied = [geo.stations[s.index] for s in detail.stops if 0 <= s.index < len(points)]
    options = []
    for hit, vertex in zip(*nearby, strict=True):
        shape, feature = shapes[hit], features[hit]
        index = indices[vertex]
        station = geo.stations[index]
        insert = index not in existing
        if insert and (
            feature["category"] in _BROAD
            or any(abs(station - other) < min(120, geo.length_m * 0.02) for other in occupied)
        ):
            continue
        sample = cast(sh.Point, samples[vertex])
        waypoint = sample if insert else sh.Point(*existing[index][::-1])
        direct = bool(shape.covers(sample) and shape.covers(waypoint))
        offset = 0.0 if direct else max(_gap(sample, shape), _gap(waypoint, shape))
        if not offset <= 25:
            continue
        candidate = Anchor(
            index,
            unicodedata.normalize("NFC", feature["name"]),
            feature["category"],
            station,
            offset,
            direct,
            feature["source"],
            insert,
            feature.get("wikidata", ""),
        )
        # Komoot limits the complete custom label, including the proximity prefix.
        if len(candidate.waypoint_name) <= MAX_WAYPOINT_NAME:
            options.append(candidate)
    return _choose(
        options, geo, detail, library, stop_budget(detail) if limit is None else limit, ride=ride
    )
