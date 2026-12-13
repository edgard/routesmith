"""Short, independently reviewed route briefings with a closed set of claims."""

import re
from collections.abc import Iterator
from dataclasses import dataclass, replace
from itertools import combinations

from .ai import AI, NamingError, _check_json, _object
from .anchors import Anchor, warned
from .geometry import Geometry, _distance
from .models import Detail, Place
from .places import NATIVE_CATEGORIES, fits
from .rider import Ride
from .wikidata import valid_fact

_SERVICES = {
    "drinking_water": "A drinking water point",
    "water_point": "A water point",
    "cafe": "A café",
    "restaurant": "A restaurant",
    "fast_food": "A fast food outlet",
    "bakery": "A bakery",
    "supermarket": "A supermarket",
    "convenience": "A convenience store",
    "bicycle_repair_station": "A bicycle repair station",
    "bicycle": "A bike shop",
    "bicycle_rental": "A bike rental point",
    "station": "A station",
    "halt": "A rail stop",
    "ferry_terminal": "A ferry terminal",
    "shelter": "A shelter",
    "toilets": "A toilet",
}
_LANDMARKS = {
    "bridge": "A bridge",
    "castle": "A castle",
    "monastery": "A monastery",
    "fort": "A fort",
    "museum": "A museum",
    "viewpoint": "A viewpoint",
    "attraction": "An attraction",
    "manor": "A manor",
    "ruins": "A ruin",
    "monument": "A monument",
    "park": "A park",
    "nature_reserve": "A nature reserve",
    "mountain_pass": "A mountain pass",
    "lake": "A lake",
    "river": "A river",
    "canal": "A canal",
    "wood": "A woodland",
    "forest": "A forest",
}
_ROUGH = {
    "cobblestone": "cobblestones",
    "cobbles": "cobblestones",
    "cobblestones": "cobblestones",
    "paving_stones": "paving stones",
    "fine_gravel": "fine gravel",
    "gravel": "gravel",
    "loose_gravel": "loose gravel",
    "unpaved": "an unpaved section",
    "ground": "a natural surface",
    "dirt": "dirt",
    "sand": "sand",
    "mud": "mud",
    "rock": "rock",
    "grass": "grass",
}


def waypoint_context(anchor: Anchor) -> str:
    """Keep useful notes independent of the icon and the waypoint label."""
    if anchor.category in {"drinking_water", "water_point"}:
        return "Water quality and availability are unconfirmed."
    if not valid_fact(anchor):
        return ""
    if anchor.fact.startswith("Part of "):
        subject = {"ruins": "These ruins are", "attraction": "This site is"}.get(
            anchor.category, f"This {anchor.category} is"
        )
        return f"{subject} part of {anchor.fact.removeprefix('Part of ')}"
    if anchor.fact.startswith("Architectural style · ") and anchor.fact.endswith(" architecture."):
        return f"An example of {anchor.fact.removeprefix('Architectural style · ')}"
    return anchor.fact


def waypoint_fact(anchor: Anchor) -> str:
    """A standalone sentence for the tour briefing, which has no label or icon."""
    if service := _SERVICES.get(anchor.category):
        note = f"{service} is mapped nearby."
    elif feature := _LANDMARKS.get(anchor.category):
        where = "here" if anchor.direct else "nearby"
        note = f"{feature} is mapped {where}."
    else:
        return ""
    return f"{note} {waypoint_context(anchor)}".rstrip()


@dataclass(frozen=True)
class _Line:
    topic: str
    text: str
    evidence: str
    along_m: float = -1
    priority: int = 1
    end_m: float = -1
    compact: str = ""
    title: bool = False
    continuation: str = ""
    opening: str = ""


def _warning(lines: list[_Line]) -> str:
    """Keep warnings tied to the planned route without predicting live conditions."""
    kinds = {line.evidence for line in lines}
    if kinds == {"OFF_GRID"}:
        action = "Check the routing around"
    elif kinds <= {"BICYCLE_DISMOUNT", "STEPS"}:
        action = "Allow for"
    elif kinds <= {"BICYCLE_DISMOUNT", "OFF_GRID", "STEPS"}:
        action = "Plan for"
    elif "UNSUITABLE" in kinds or "MISPLACED_WAYPOINT_CHECK" in kinds:
        action = "Komoot marks"
    else:
        action = "The plan includes"
    return f"{action} {' and '.join(line.text for line in lines)}."


@dataclass(frozen=True)
class Brief:
    leads: tuple[str, ...]
    route: str
    details: list[_Line]
    flags: tuple[_Line, ...] = ()
    traits: tuple[str, ...] = ()

    def _render(self, lead: int, choices: tuple[int, ...], *, reviewed: bool = False) -> str:
        if not 0 <= lead < len(self.leads) or len(choices) > 3 or (not choices and not reviewed):
            return ""
        if any(not 0 <= i < len(self.details) for i in choices):
            return ""
        lines = [self.details[i] for i in choices]
        topics = {line.topic for line in lines}
        if len(topics) != len(lines):
            return ""
        if not reviewed:
            if any(line.title for line in self.details):
                if not any(line.title for line in lines):
                    return ""
                if any(line.priority >= 8 and line.topic not in topics for line in self.details):
                    return ""
            elif max(line.priority for line in lines) < max(line.priority for line in self.details):
                return ""
        # A landmark may introduce the ride only while that same claim is
        # selected. A reviewer veto must remove it from the opening as well.
        opening = next((line for line in lines if line.opening), None) if lead == 0 else None
        if opening:
            lines.remove(opening)
        # A long interval can contain the next event. In that case express its
        # length at the start instead of jumping to the end and back.
        events = lines.copy()
        if not opening:
            events.extend(self.flags)
        for i, line in enumerate(lines):
            if line.continuation and any(
                line.along_m <= other.along_m < line.end_m and other is not line for other in events
            ):
                # Preserve both title anchors when another event falls between
                # them. The shorter one-place option is available separately.
                events[i] = replace(line, text=line.compact, end_m=-1)
                events.append(_Line("place", line.continuation, line.evidence, line.end_m))
        ordered = sorted(events, key=lambda line: (line.along_m, -line.end_m, line.topic))
        parts = [opening.opening if opening else self.leads[lead]]
        shorter: dict[int, str] = {}
        pending: list[_Line] = []
        for i, line in enumerate(ordered):
            overlap = i + 1 < len(ordered) and line.end_m > ordered[i + 1].along_m
            if line.topic == "flag":
                pending.append(line)
                if i + 1 == len(ordered) or ordered[i + 1].topic != "flag":
                    parts.append(_warning(pending))
                    pending.clear()
            else:
                if overlap and not line.compact:
                    return ""
                if not overlap and line.compact and line.topic in {"climb", "section"}:
                    shorter[len(parts)] = line.compact
                parts.append(line.compact if overlap else line.text)
        if opening and self.flags:
            parts.append(_warning(sorted(self.flags, key=lambda flag: flag.along_m)))
        if any(flag.evidence == "FERRY" for flag in self.flags):
            parts.append("Check the crossing before riding.")
        text = " ".join(parts)
        if len(text) > 250 and opening and shorter:
            text = " ".join(shorter.get(i, part) for i, part in enumerate(parts))
        return text if len(text) <= 250 else ""

    def _local(self) -> str:
        # Essential Komoot flags are fixed, including during provider outages.
        best = self._render(0, (), reviewed=True)
        score = (False, 0, False, 0)
        for size in (1, 2, 3):
            for choices in combinations(range(len(self.details)), size):
                # Prefer a complete, readable introduction to an extra minor
                # statistic, but never trade away a climb or unpaved total.
                lines = [self.details[i] for i in choices]
                named = any(line.title for line in lines)
                required = sum(line.priority >= 8 for line in lines)
                opening = any(line.opening for line in lines)
                value = sum(line.priority for line in lines)
                for lead in range(len(self.leads)):
                    rank = (named, required, opening and lead == 0, value)
                    if rank <= score:
                        break
                    if draft := self._render(lead, choices, reviewed=True):
                        score, best = rank, draft
                        break
        return best

    def accepts(self, text: str) -> bool:
        if not text or len(text) > 250:
            return False
        return any(
            self._render(lead, choices, reviewed=True) == text
            for lead, start in enumerate(self.leads)
            if text.startswith(start)
            or (
                lead == 0
                and any(line.opening and text.startswith(line.opening) for line in self.details)
            )
            for size in (0, 1, 2, 3)
            for choices in combinations(range(len(self.details)), size)
        )

    def _review_location(self, ai: AI, choices: tuple[int, ...], approved: tuple[int, ...]) -> str:
        """A rejected compound opening can still have a precise, independently verifiable stop."""
        if not any(self.details[i].title for i in choices) or any(
            self.details[i].title for i in approved
        ):
            return ""
        for i, line in enumerate(self.details):
            if not line.title or i in choices or not line.text.startswith("At km "):
                continue
            draft = self._render(1, (*approved, i), reviewed=True)
            if not draft:
                continue
            try:
                answer = ai._ask(
                    "briefing_review",
                    "Check only the new location sentence against the measured nearby place. "
                    "Accept a rounded distance and proximity only. Reject any unsupported "
                    "destination, access, terrain or timing inference.",
                    {
                        "route": self.route,
                        "claims": {"location": {"text": line.text, "evidence": line.evidence}},
                    },
                    _object(location={"type": "boolean"}),
                )
            except NamingError:
                return ""
            return draft if answer.get("location") is True else ""
        return ""

    def compose(self, ai: AI | None) -> str:
        if not self.details or ai is None or ai._failures >= 3:
            return self._local()
        schema = _object(
            lead={"type": "integer", "enum": list(range(len(self.leads)))},
            details={
                "type": "array",
                "items": {"type": "integer", "enum": list(range(len(self.details)))},
                "minItems": 1,
                "maxItems": 3,
            },
        )
        try:
            answer = ai._ask(
                "briefing",
                "Edit a short ride recommendation. Pick one lead and one to three details "
                "by zero-based index. Lead 0 with a listed landmark replaces both sentences "
                "with its integrated opening. Prefer that unless a timed cue is more helpful. "
                "Pick one title option when present, ideally both names in route order. "
                "Include a sustained climb and substantial unpaved share when given. For "
                "long rides consider resupply and for shorter ones give a landmark context. "
                "Omit generic stats and minor services. Warnings are included automatically. "
                "Keep the whole text within 250 characters. Never assume access.",
                {
                    "leads": self.leads,
                    "ride_character": self.traits,
                    "integrated_openings": {
                        str(i): line.opening for i, line in enumerate(self.details) if line.opening
                    },
                    "flags": [line.text for line in self.flags],
                    "details": [line.text for line in self.details],
                    "title_landmark_options": [
                        i for i, line in enumerate(self.details) if line.title
                    ],
                },
                schema,
            )
            if not _check_json(answer, schema):
                return self._local()
            draft = self._render(answer["lead"], tuple(answer["details"]))
            if not draft:
                return self._local()
            choices = tuple(answer["details"])
            claims = {}
            for n, i in enumerate(choices):
                line = self.details[i]
                claims[f"detail_{n}"] = {
                    "text": line.opening if answer["lead"] == 0 and line.opening else line.text,
                    "evidence": line.evidence,
                }
            review_schema = _object(**{key: {"type": "boolean"} for key in claims})
            review = ai._ask(
                "briefing_review",
                "Check each detail independently. True only for a useful and factually "
                "supported sentence. Reject the individual unsupported detail, never a "
                "neighbouring detail. All surfaces and intervals come directly from Komoot. "
                "Distances are along the saved route, in metres in interval evidence and rounded "
                "to the nearest 0.1 km for display. One kilometre is 1000 m. Places are "
                "verified nearby. Ride character comes from the measured profile. "
                "Proximity never proves access, water quality or opening hours.",
                {
                    "draft": draft,
                    "route": self.route,
                    "ride_character": self.traits,
                    "claims": claims,
                },
                review_schema,
            )
            if _check_json(review, review_schema):
                approved = tuple(i for n, i in enumerate(choices) if review[f"detail_{n}"])
                if alternative := self._review_location(ai, choices, approved):
                    return alternative
                lead = answer["lead"] if approved else 0
                if (
                    lead == 0
                    and any(
                        self.details[i].topic in {"section", "surface"} and i not in approved
                        for i in choices
                    )
                    and any(self.details[i].opening for i in approved)
                ):
                    # A material veto also excludes any terrain adjective in the opening.
                    lead = 1
                return self._render(lead, approved, reviewed=True)
        except NamingError:
            pass
        return self._local()


def _flags(detail: Detail, geo: Geometry) -> tuple[_Line, ...]:
    """Keep ride-defining flags in every draft. Report saved flags, never live conditions."""
    if len(detail.track) != 1:
        return ()
    labels = {
        "FERRY": ("a ferry", "ferries"),
        "RESTRICTED": ("a restricted section", "restricted sections"),
        "UNSUITABLE": ("an unsuitable section", "unsuitable sections"),
        "OFF_GRID": ("an off-grid section", "off-grid sections"),
        "MISPLACED_WAYPOINT_CHECK": ("a waypoint to check", "waypoints to check"),
        "BICYCLE_DISMOUNT": ("a dismount section", "dismount sections"),
        "STEPS": ("steps", "sets of steps"),
    }
    spans: dict[str, set[tuple[int, int]]] = {}
    for kind, i, j in detail.route_info:
        if kind not in labels or type(i) is not int or type(j) is not int:
            continue
        if not 0 <= i < j < len(geo.stations):
            continue
        length = geo.stations[j] - geo.stations[i]
        if length <= 0:
            continue
        spans.setdefault(kind, set()).add((i, j))
    if spans.get("FERRY") and spans["FERRY"] == spans.get("RESTRICTED"):
        labels["FERRY"] = ("a restricted ferry", "restricted ferries")
        del spans["RESTRICTED"]
    lines = []
    for kind, (one, many) in labels.items():
        if segments := spans.get(kind):
            longest, position = max(
                (geo.stations[b] - geo.stations[a], geo.stations[a]) for a, b in segments
            )
            # Use significance only to decide whether to mention a category.
            # The count must cover *all* the mapped sections of that kind.
            if kind == "STEPS" and longest < 20:
                continue
            if kind == "BICYCLE_DISMOUNT" and longest < 300:
                continue
            highlight = kind == "BICYCLE_DISMOUNT" or (kind == "OFF_GRID" and longest >= 500)
            start = position if highlight else geo.stations[min(segments)[0]]
            km = f"km {start / 1000:.1f}" if start >= 50 else "the start"
            n = len(segments)
            if highlight:
                length_text = f"{longest:.0f} m" if longest < 1000 else f"{longest / 1000:.1f} km"
                if n == 1:
                    section = "dismount" if kind == "BICYCLE_DISMOUNT" else "off-grid"
                    text = f"a {length_text} {section} section near {km}"
                else:
                    text = f"{n} {many} (longest {length_text} from {km})"
            elif n > 1:
                text = f"{n} {many} (first at {km})"
            else:
                text = f"{one} near {km}"
            lines.append(_Line("flag", text, kind, start))
            if len(lines) == 2:
                break
    return tuple(lines)


def _surface_line(detail: Detail, geo: Geometry) -> _Line | None:
    """Measure indexed intervals directly. Never bridge a gap or use summary percentages for km."""
    if len(detail.track) != 1:
        return None
    previous = 0
    sections = []
    for kind, i, j in detail.surface_intervals:
        if type(i) is not int or type(j) is not int or not previous <= i < j < len(geo.stations):
            return None
        previous = j
        start, end = geo.stations[i], geo.stations[j]
        minimum = 1000 if kind == "paving_stones" else 250
        if kind in _ROUGH and end - start >= minimum:
            sections.append((kind != "paving_stones", end - start, start, end, kind))
    if not sections:
        return None
    rough, span, start, end, kind = max(sections)
    text = f"Expect {_ROUGH[kind]} from km {start / 1000:.1f} to km {end / 1000:.1f}."
    length = f"{span / 1000:.1f} km" if span >= 1000 else f"{span:.0f} m"
    material = {"unpaved": "unpaved track", "ground": "natural surface"}.get(kind, _ROUGH[kind])
    compact = f"Expect {length} of {material} from km {start / 1000:.1f}."
    priority = 6 if rough and span >= 1000 else 3 if rough else 1
    return _Line(
        "section",
        text,
        f"{kind} from {start:.0f} m to {end:.0f} m along the track",
        start,
        priority,
        end,
        compact,
    )


def _opening(ride: Ride, distance: str, shape: str, length: float, sites: dict[float, str]) -> str:
    """Offer a rider-oriented introduction using verified nearby places in ride order."""
    gain = ride.ascent_m
    if not sites or gain is None:
        return ""
    names = [name.removeprefix("Near ") for _, name in sorted(sites.items())]
    place = " and ".join(names)
    total = f"{distance} {shape}"
    short = f"{total} (+{gain:.0f} m)"
    # Temporal cues use the actual projection along the ride, never the order
    # of names in the title or the position of a town on the map.
    start, end = min(sites) / length, max(sites) / length
    if ride.primary == "endurance":
        if "climbing" in ride.traits:
            return (
                f"Save energy for {gain:.0f} m of climbing over {distance}, passing near {place}."
            )
        if "mixed" in ride.traits:
            return f"This {distance} ride (+{gain:.0f} m) passes near {place}."
        return f"Settle in for {distance} and {gain:.0f} m of climbing, passing close to {place}."
    if ride.primary == "recovery":
        return f"For a short spin, try this {short} that passes near {place}."
    if ride.primary == "climbing":
        when = " in the second half" if start > 0.5 else " in the first half" if end < 0.5 else ""
        return f"This {short} takes you near {place}{when}."
    if ride.primary == "gravel":
        return f"Plan for gravel on this {short} passing near {place}."
    if ride.primary == "riverside":
        return f"Part of this {short} follows a waterway. You also pass near {place}."
    if ride.primary == "urban":
        return f"This {short} includes city riding and takes you near {place}."
    if len(names) == 1 and abs(start - 0.5) <= 0.04:
        return f"{place} is close to the halfway point of this {short}."
    if start <= 0.2 and end >= 0.6:
        return f"On this {short}, you pass near {names[0]} early and {names[1]} in the second half."
    if len(names) == 2 and 0.35 <= start < 0.5 < end <= 0.65:
        return f"This {short} passes near {names[0]} just before halfway and {names[1]} just after."
    if end <= 0.25:
        return f"You pass near {place} early in this {total} with {gain:.0f} m of climbing."
    if start >= 0.75:
        return f"The final quarter of this {short} takes you near {place}."
    if end < 0.5 and len(names) == 2:
        return f"The first half of this {short} brings you close to {place}."
    if ride.primary == "mixed" and (ride.paved_pct or 0) >= 10:
        return f"Mix paved and unpaved riding on this {short} that passes near {place}."
    if ride.primary == "road":
        if ride.distance_km < 25:
            return (
                f"For a short spin on mostly paved surfaces, try this {short} passing near {place}."
            )
        if (ride.climbing_m_per_km or 0) < 3:
            return f"Pass near {place} with just {gain:.0f} m of climbing over {distance}."
        return f"A mostly paved {short} takes you close to {place}."
    if len(names) == 2:
        return f"Pass close to {place} on this {total} with {gain:.0f} m of climbing."
    when = "first" if start < 0.5 else "second"
    return (
        f"Ride {distance} with {gain:.0f} m of climbing, passing near {place} in the {when} half."
    )


def _surface_summary(surface: str) -> _Line:
    total = re.search(r"\b([\d.]+)% unpaved", surface)
    if total and "compacted" in surface:
        return _Line(
            "surface",
            f"Komoot lists {surface}",
            surface,
            priority=9 if float(total[1]) >= 10 else 4,
        )
    if total and float(total[1]) >= 10:
        return _Line("surface", f"{total[1]}% of the route is unpaved.", surface, priority=9)
    asphalt = re.match(r"^([\d.]+)% asphalt, [\d.]+% paved\.$", surface)
    if asphalt:
        share = float(asphalt[1])
        if share >= 90:
            text = f"The ride is {asphalt[1]}% asphalt."
        elif share >= 75:
            text = f"Asphalt covers {asphalt[1]}% of the route."
        else:
            text = f"Asphalt accounts for {asphalt[1]}% of the distance."
    elif surface.startswith("Surfaces"):
        text = surface
    else:
        text = f"Komoot reports {surface}"
    return _Line("surface", text, surface)


def _native_services(detail: Detail, geo: Geometry) -> Iterator[Anchor]:
    """Rebuild service evidence after a new stop becomes a protected Komoot card."""
    for stop in detail.stops:
        if (
            stop.poi_location is None
            or type(stop.index) is not int
            or type(stop.category) is not int
            or not re.fullmatch(r"poi:[a-zA-Z0-9_-]{1,48}", stop.reference)
            or stop.highlight
            or stop.end_index is not None
            or warned(detail, stop.index)
        ):
            continue
        kinds = [kind for kind, codes in NATIVE_CATEGORIES.items() if stop.category in codes]
        # Café and restaurant share card codes. Never infer one from a label.
        if len(kinds) != 1 or kinds[0] not in _SERVICES:
            continue
        kind = kinds[0]
        # Only the confirmed category and distance can reach the briefing or AI.
        card = Place(stop.reference, "", stop.poi_location, stop.category)
        if not fits(detail, stop, card):
            continue
        offset = _distance(detail.track[0][stop.index], card.point)
        yield Anchor(
            stop.index,
            _SERVICES[kind].removeprefix("A "),
            kind,
            geo.stations[stop.index],
            offset,
            offset == 0,
            "Komoot",
        )


def build_brief(
    detail: Detail,
    geo: Geometry,
    ride: Ride,
    distance: str,
    surface: str,
    places: dict[float, str],
    anchors: list[Anchor],
    *,
    title_places: set[str],
) -> Brief:
    shape = {"loop": "loop", "out and back": "out-and-back route"}.get(
        ride.shape, "point-to-point route"
    )
    gain = ride.ascent_m
    ascent = f" with {gain:.0f} m of ascent" if gain is not None else ""
    route = f"{distance} {shape}{ascent}."
    second = (
        f"This {distance} {shape} gains {gain:.0f} m."
        if gain is not None
        else f"The {shape} covers {distance}."
    )
    leads = (second, route)
    lines: list[_Line] = []
    title_sites = {m: name for m, name in places.items() if name in title_places}
    if title_sites and gain is not None:
        leads += (f"{distance} · {gain:.0f} m ascent.",)
    names = [
        f"{name.removeprefix('Near ')} at km {m / 1000:.1f}" for m, name in sorted(places.items())
    ]
    if names:
        pair = " and ".join(names)
        start, end = min(places), max(places)
        priority = 22 if len(title_sites) == 2 else 20 if title_sites else 5
        location = f"The route passes near {pair}."
        compact = f"The route passes near {names[0]}."
        continuation = ""
        opening = ""
        if title_sites:
            compact = f"You ride near {names[0]}." if start in title_sites else ""
            location = f"You ride close to {pair}."
            if len(title_sites) == len(places):
                opening = _opening(ride, distance, shape, geo.length_m, title_sites)
            if len(title_sites) == 2:
                continuation = f"Further on, you pass near {names[1]}."
        lines.append(
            _Line(
                "place",
                location,
                f"Mapped nearby: {pair}",
                start,
                priority,
                end,
                compact,
                bool(title_sites),
                continuation,
                opening,
            )
        )
    if section := _surface_line(detail, geo):
        lines.append(section)
    if ride.climbs:
        rise = ride.climbs[0]
        start = "the start" if not rise.start_m else f"km {rise.start_m / 1000:.1f}"
        text = f"The climb from {start} to km {rise.end_m / 1000:.1f} averages {rise.grade:.1%}."
        if title_sites:
            where = "from the start" if not rise.start_m else f"at {start}"
            text = f"The main climb begins {where} and gains {rise.gain_m:.0f} m at an average of {rise.grade:.1%}."
        lines.append(
            _Line(
                "climb",
                text,
                ("Largest sustained elevation gain on this track: " if title_sites else "")
                + rise.describe(),
                rise.start_m,
                10 if title_sites else 5,
                rise.end_m,
                f"From {start}, climb {rise.gain_m:.0f} m at {rise.grade:.1%} on average.",
            )
        )
    for a in (*anchors, *_native_services(detail, geo)):
        fact = waypoint_fact(a)
        if not fact:
            continue
        km = f"km {a.along_m / 1000:.1f}"
        if a.category in _SERVICES:
            if title_sites and a.category in {"supermarket", "convenience", "fast_food"}:
                # The pin already identifies this shop. Use the limited space for
                # ride-defining terrain, a major climb or a notable crossing.
                continue
            text = fact.replace("nearby.", f"near {km}.")
        elif places.get(a.along_m) == a.name and valid_fact(a):
            text = f"At {km} you ride near {a.name}. {waypoint_context(a)}"
        else:
            continue
        topic = "service" if a.category in _SERVICES else "place"
        title = topic == "place" and a.along_m in title_sites
        score = 21 if title else 6 if topic == "place" else 2
        lines.append(
            _Line(topic, text, f"Near {a.name} at {km}. {fact}", a.along_m, score, title=title)
        )
    if surface:
        lines.append(_surface_summary(surface))
    for m, name in title_sites.items():
        # A standalone title anchor still fits with a climb, a substantial
        # unpaved share or a pair of route flags.
        km = f"km {m / 1000:.1f}"
        lines.append(
            _Line(
                "place",
                f"At {km} you pass near {name}.",
                f"Mapped nearby: {name} at {km}",
                m,
                19 if len(title_sites) == 2 else 20,
                title=True,
                opening=_opening(ride, distance, shape, geo.length_m, {m: name}),
            )
        )
    return Brief(leads, route, lines, _flags(detail, geo), ride.traits)
