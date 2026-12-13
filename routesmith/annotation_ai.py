"""Compose route and waypoint descriptions from verified places and measurements."""

import math
import re
from dataclasses import dataclass

from . import maps
from .ai import AI, NamingError, _check_json, _object, _safe, usable_place
from .anchors import MAX_WAYPOINT_NAME, Anchor, eligible
from .briefing import Brief, build_brief, waypoint_context, waypoint_fact
from .claims import naming_feature, title_key
from .geometry import Climb, Geometry
from .models import Detail, Evidence
from .places import SERVICE_CATEGORIES
from .rider import analyze


@dataclass(frozen=True)
class Annotation:
    index: int
    name: str
    description: str
    category: str


# A nearby river or lake is never evidence of a drinking water supply.
_ICONS = {
    "park": "Park",
    "bridge": "Bridge",
    "viewpoint": "Viewpoint",
    "attraction": "Attraction",
    "castle": "Attraction",
    "fort": "Attraction",
    "manor": "Attraction",
    "monastery": "Attraction",
    "monument": "Attraction",
    "museum": "Attraction",
    "ruins": "Attraction",
}
_SURFACES = frozenset(
    "asphalt paved paving_stones concrete gravel fine_gravel compacted ground cobblestone "
    "cobbles cobblestones grass sand dirt earth mud unpaved wood rock natural stone "
    "loose_gravel natural_surface unsealed".split()
)


def _place(name: str) -> bool:
    return (
        _safe(name)
        and maps.label(name) == name
        and len(name) <= 50
        and not re.search(r"\b(?:private|secret|home|address|password)\b", name, re.I)
        and not re.search(r"[\[\]{}|\\*]", name)
    )


def _distance(m: float) -> str:
    if m < 1000:
        return f"{max(1, round(m))} m"
    return f"{m / 1000:.1f} km"


def _paving(detail: Detail, geo: Geometry, total: float) -> list[tuple[str, float]]:
    """Komoot's broad cobbles bucket can include mostly paving stones.

    Only split a reconciled total. Never fill gaps between indexed spans.
    """
    if len(detail.track) != 1:
        return []
    amounts = {"paving_stones": 0.0, "cobblestone": 0.0}
    previous = 0
    coverage = 0.0
    for kind, a, b in detail.surface_intervals:
        if type(a) is not int or type(b) is not int or not previous <= a < b < len(geo.stations):
            return []
        share = (geo.stations[b] - geo.stations[a]) / geo.length_m
        if kind in amounts:
            amounts[kind] += share
        if kind != "unknown":
            coverage += share
        previous = b
    unknown = dict(detail.surface_shares).get("unknown", 0.0)
    if not math.isclose(coverage + unknown, 1, abs_tol=0.0005) or not math.isclose(
        sum(amounts.values()), total, abs_tol=0.0005
    ):
        return []
    return list(amounts.items())


def _surface(detail: Detail, geo: Geometry) -> str:
    shares = list(detail.surface_shares)
    if shares:
        if sum(f for _, f in shares) <= 1.01 and all(0 <= f <= 1 for _, f in shares):
            amounts = dict(shares)
            if len(amounts) != len(shares):
                return ""
            if amounts.get("unpaved", 0) >= 0.05 and amounts.get("compacted", 0) >= 0.05:
                # The planner reports these separately, even on mixed terrain.
                return (
                    f"{amounts['unpaved']:.1%} unpaved and {amounts['compacted']:.1%} compacted."
                ).replace(".0%", "%")
            if "cobbles" in amounts:
                total = amounts.pop("cobbles")
                if not {"paving_stones", "cobblestone"} & amounts.keys():
                    amounts.update(_paving(detail, geo, total))
                if (
                    total >= 0.1
                    and amounts.get("unpaved", 0) < 0.1
                    and all(amounts.get(k, 0) >= 0.001 for k in ("paving_stones", "cobblestone"))
                ):
                    return (
                        f"{amounts['paving_stones']:.1%} paving stones, "
                        f"{amounts['cobblestone']:.1%} cobblestone."
                    ).replace(".0%", "%")
            # A large minority of unpaved track matters more than a second
            # category of paving. Keep the aggregate separate from any one interval.
            shares = sorted(
                amounts.items(),
                key=lambda pair: (pair[0] == "unpaved" and pair[1] >= 0.1, pair[1]),
                reverse=True,
            )
            parts = [
                f"{f:.1%} {kind.replace('_', ' ')}".replace(".0%", "%")
                for kind, f in shares
                if kind in _SURFACES and f >= 0.001
            ]
            if parts:
                return ", ".join(parts[:2]) + "."
    else:
        labels = [s.replace("_", " ") for s in detail.surfaces if s in _SURFACES and s != "cobbles"]
        if labels:
            return "Surfaces include " + " and ".join(labels[:2]) + "."
    return ""


def _places(
    detail: Detail, anchors: list[Anchor], geo: Geometry, title_evidence: tuple[Evidence, ...]
) -> dict[float, str]:
    # Use the map name, never a formatted waypoint label or user-entered title.
    places = [(2, a.along_m, a.name) for a in anchors if a.category not in maps.FACILITIES]
    for e in title_evidence:
        if (
            e.along_m is not None
            and e.offset_m is not None
            and 0 <= e.offset_m <= (250 if e.category in {"city", "town", "village"} else 100)
            and usable_place(e)
        ):
            places.append((-1, e.along_m, e.value))
    for stop in detail.stops:
        i = stop.index
        if type(i) is not int or not 0 < i < len(geo.stations) - 1:
            continue
        if item := stop.highlight:
            if item.poor_quality or item.flagged or item.point is None:
                continue
            if item.kind == "highlight_segment":
                end = stop.end_index
                if end is None or not i < end <= len(geo.stations):
                    continue
                along, offset = geo.project(item.point)
                last = geo.stations[min(end, len(geo.stations) - 1)]
                if offset <= 100 and geo.stations[i] <= along <= last:
                    places.append((0, along, item.name))
            elif (
                item.kind == "highlight_point"
                and geo.at_stop(i, item.point)
                and geo.at_stop(i, stop.location)
            ):
                places.append((0, geo.stations[i], item.name))
        elif (
            stop.reference.startswith("poi:")
            and stop.category not in SERVICE_CATEGORIES
            and geo.at_stop(i, stop.location)
            and (stop.poi_location is None or geo.at_stop(i, stop.poi_location))
        ):
            # A user-created point may have a personal label such as an address.
            places.append((1, geo.stations[i], stop.name))

    chosen: dict[float, str] = {}
    seen = set()
    # Match the title first. Prefer distinctive landmarks farther into the ride
    # over early Highlights, business names and unedited community commentary.
    for rank, along, name in sorted(places, key=lambda x: (x[0], abs(x[1] - geo.length_m / 2))):
        # A vetted destination at the very last sample is useful on a one-way ride.
        if not (0 < along < geo.length_m or (rank < 0 and along == geo.length_m)) or not _place(
            name
        ):
            continue
        if rank in (0, 1) and not naming_feature(Evidence("", "highlight", name, "Komoot")):
            continue
        if re.search(r"[:!?]", name) or (
            rank >= 0
            and re.search(
                r"\b(?:myjnia|car wash|tankstelle|autowäsche|bistro|burger|kebab|"
                r"pizzeria|zapiekanki|supermarket|restaurant|parking)\b",
                name,
                re.I,
            )
        ):
            continue
        name = name.removesuffix(".").rstrip()
        if not name or name.casefold() in {"viewpoint", "bridge", "park", "shelter"}:
            continue
        key = title_key(name.casefold().removeprefix("near "))
        if key in seen or any(abs(along - x) < min(250, geo.length_m * 0.05) for x in chosen):
            continue
        seen.add(key)
        chosen[along] = name
        if len(chosen) == 2:
            break
    # Preserve rank until the briefing can choose between a pair and a single
    # name. An intervening climb must not push the title landmark out of view.
    return chosen


def _brief(
    detail: Detail,
    annotations: list[Annotation],
    anchors: list[Anchor],
    title_evidence: tuple[Evidence, ...],
) -> Brief | None:
    if detail.description or not detail.timeline_complete:
        return None
    if not valid_annotations(detail, anchors, annotations):
        return None
    geo = Geometry(detail.track)
    ride = analyze(detail, geo=geo, evidence=title_evidence)
    return build_brief(
        detail,
        geo,
        ride,
        _distance(ride.distance_km * 1000).replace(".0 km", " km"),
        _surface(detail, geo),
        _places(detail, anchors, geo, title_evidence),
        anchors,
        title_places={e.value for e in title_evidence if usable_place(e)},
    )


def briefing(
    ai: AI | None,
    detail: Detail,
    annotations: list[Annotation],
    anchors: list[Anchor],
    *,
    title_evidence: tuple[Evidence, ...] = (),
) -> str:
    """Write from trusted facts, falling back to a local draft on model failure."""
    brief = _brief(detail, annotations, anchors, title_evidence)
    return brief.compose(ai) if brief else ""


def valid_briefing(
    detail: Detail,
    annotations: list[Annotation],
    anchors: list[Anchor],
    text: str,
    *,
    title_evidence: tuple[Evidence, ...] = (),
) -> bool:
    """A cached briefing must still be producible from the current route alone."""
    brief = _brief(detail, annotations, anchors, title_evidence)
    return bool(brief and isinstance(text, str) and brief.accepts(text))


def _phrases(anchor: Anchor, following: Anchor | None, climbs: list[Climb]) -> tuple[str, ...]:
    # Navigation already shows distance to the next pin. Only cue the rider
    # ahead of an actual climb, at the last stop before it begins.
    if not waypoint_fact(anchor):
        raise NamingError("Missing supported waypoint category")
    fact = waypoint_context(anchor)
    if service := maps.FACILITIES.get(anchor.category):
        if " · " not in anchor.waypoint_name and title_key(anchor.name) != title_key(service):
            # The full map name fits but even a short role prefix would overflow.
            fact = f"{service}. {fact}".rstrip()
    for climb in climbs:
        gap = climb.start_m - anchor.along_m
        if 0 <= gap <= 1000 and (following is None or climb.start_m < following.along_m):
            ahead = "From here" if gap == 0 else f"In about {_distance(gap)}"
            span = _distance(climb.end_m - climb.start_m)
            return (
                f"{fact} {ahead}, the route climbs {climb.gain_m:.0f} m over {span}.".lstrip(),
                f"{fact} {ahead}, a {span} climb begins with an average grade of {climb.grade:.1%}.".lstrip(),
            )
    return (fact,)


@dataclass(frozen=True)
class _Choices:
    index: int
    name: str
    categories: tuple[str, ...]
    phrases: tuple[str, ...]

    def select(self, category: str, phrase: int) -> Annotation:
        if category not in self.categories or not 0 <= phrase < len(self.phrases):
            raise NamingError("Invalid waypoint category or description choice")
        return Annotation(self.index, self.name, self.phrases[phrase], category)

    def accepts(self, note: Annotation) -> bool:
        return (
            type(note.index) is int
            and note.index == self.index
            and note.name == self.name
            and note.category in self.categories
            and note.description in self.phrases
        )


def _choices(detail: Detail, anchors: list[Anchor]) -> list[_Choices]:
    if not anchors:
        return []
    allowed = {stop.index for stop in eligible(detail)}
    geo = Geometry(detail.track)
    climbs = sorted(analyze(detail, geo=geo).climbs, key=lambda c: c.start_m)
    ordered = sorted(anchors, key=lambda a: a.index)
    choices = []
    previous = 0.0
    for i, a in enumerate(ordered):
        name = a.waypoint_name
        if (
            not _place(a.name)
            or len(name) > MAX_WAYPOINT_NAME
            or type(a.index) is not int
            or a.index not in allowed
            or not previous < a.along_m < geo.length_m
            or not math.isclose(geo.stations[a.index], a.along_m, abs_tol=0.01)
            or not 0 <= a.offset_m <= 25
            or (a.direct and a.offset_m != 0)
        ):
            raise NamingError("Invalid waypoint evidence for this route")
        previous = a.along_m
        icon = _ICONS.get(a.category) if a.direct else None
        categories = (icon, "Info") if icon else ("Info",)
        following = ordered[i + 1] if i + 1 < len(ordered) else None
        phrases = _phrases(a, following, climbs)
        choices.append(_Choices(a.index, name, categories, phrases))
    return choices


def preview(detail: Detail, anchors: list[Anchor]) -> list[Annotation]:
    """Return a fully local alternative for previews or when AI is unavailable."""
    return [c.select(c.categories[0], 0) for c in _choices(detail, anchors)]


def valid_annotations(detail: Detail, anchors: list[Anchor], annotations: list[Annotation]) -> bool:
    """Revalidate cached choices against fresh map evidence and track measurements."""
    try:
        choices = _choices(detail, anchors)
    except (NamingError, ValueError):
        return False
    return len(choices) == len(annotations) and all(
        c.accepts(a) for a, c in zip(annotations, choices)
    )


def compose(
    ai: AI,
    detail: Detail,
    anchors: list[Anchor],
    *,
    previous: dict[int, Annotation] | None = None,
) -> list[Annotation]:
    """Reuse valid annotations and batch unresolved choices. Only local phrases reach Komoot."""
    ordered = _choices(detail, anchors)
    kept = {
        c.index: note
        for c in ordered
        if previous and (note := previous.get(c.index)) is not None and c.accepts(note)
    }
    remaining = [c for c in ordered if c.index not in kept]
    choices = {f"w{i}": c for i, c in enumerate(remaining, 1)}
    if all(len(c.categories) == len(c.phrases) == 1 for c in choices.values()):
        kept.update({c.index: c.select(c.categories[0], 0) for c in choices.values()})
        return [kept[c.index] for c in ordered]
    if ai._failures >= 3:
        raise NamingError("AI provider unavailable. Retry on the next sync.")
    schema = _object(
        **{
            key: _object(
                category={"type": "string", "enum": list(c.categories)},
                phrase={"type": "integer", "enum": list(range(len(c.phrases)))},
            )
            for key, c in choices.items()
        }
    )
    result = ai._ask(
        "waypoints",
        "Select the most useful short description for each waypoint in travel order. "
        "Describe the current place and any immediate climb. Use the specific map "
        "category when appropriate. Near a feature does not imply access or a crossing. "
        "Return the exact category and zero-based phrase index for each waypoint.",
        {
            key: {"name": c.name, "categories": c.categories, "phrases": c.phrases}
            for key, c in choices.items()
        },
        schema,
    )
    # JSON-compatible providers may ignore strict output and enum constraints.
    if not _check_json(result, schema):
        raise NamingError("Invalid waypoint choices")
    for k, c in choices.items():
        kept[c.index] = c.select(result[k]["category"], result[k]["phrase"])
    return [kept[c.index] for c in ordered]
