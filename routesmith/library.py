"""Non-destructive comparisons for choosing titles across the whole library."""

import math
import re
from bisect import insort
from collections import Counter, defaultdict
from itertools import combinations, groupby

import shapely

from .claims import (
    NAMED,
    RELATIONS,
    canonical_suffix,
    naming_feature,
    route_terms,
    title_key,
    validate_title,
)
from .families import Families
from .geometry import Geometry, _distance, fingerprint
from .models import Decision, Detail, Evidence, Point
from .rider import analyze

_MIN_PAIR_SPAN_M = 200
# Reserve the next revision for reviewing a newly discovered sport variant.
TITLE_POLICY = 6
SPORT_TITLE_POLICY = TITLE_POLICY + 1
# One minor style issue can break a tie for a new title. A saved title
# warrants another paid review only for a clear problem or several small ones.
REVIEW_THRESHOLD = 18


def signature(detail: Detail) -> str:
    return f"{detail.tour.sport}:{fingerprint(detail.track)}"


def minor_edit(before: Detail, after: Detail) -> bool:
    """Compare both directed tracks. This must never enter duplicate detection."""
    if before.tour.sport != after.tour.sport or len(before.track) != len(after.track):
        return False
    a, b = Geometry(before.track), Geometry(after.track)
    if abs(a.length_m - b.length_m) > a.length_m * 0.02 or a.shape != b.shape:
        return False
    if a.facts(())["direction"] != b.facts(())["direction"]:
        return False
    lat, lon = a.start
    scale = math.cos(math.radians(lat)) * 111195

    def xy(p: Point) -> tuple[float, float]:
        return math.remainder(p[1] - lon, 360) * scale, (p[0] - lat) * 111195

    def covered(source: Geometry, target: Geometry) -> bool:
        lines = shapely.MultiLineString([[xy(p) for p in s] for s in target.track])
        samples = shapely.points([xy(p) for p in source.sample(25)])
        return float(shapely.dwithin(lines, samples, 30).mean()) >= 0.98

    # A reversed figure-eight can share the same bounding direction and linework.
    one, two = a.sample(a.length_m / 40), b.sample(b.length_m / 40)

    def separation(points: list[Point]) -> float:
        return sum(math.dist(xy(x), xy(y)) for x, y in zip(one, points))

    return separation(two) <= separation(two[::-1]) and covered(a, b) and covered(b, a)


def _named(items: list[Evidence] | tuple[Evidence, ...]) -> set[str]:
    return {title_key(e.value) for e in items if e.kind in NAMED}


def pattern(decision: Decision) -> str:
    """Compare constructions independently of punctuation, casing and native labels."""
    value = decision.title
    for e in sorted(decision.evidence, key=lambda e: -len(e.value)):
        if e.kind in NAMED:
            value = value.replace(e.value, " {} ")
    return " ".join(re.findall(r"\w+", value.replace("{}", "place").casefold()))


def _catalogue_label(place: Evidence) -> bool:
    """Names that overwhelm a phone display or read as inventory numbers."""
    return len(place.value) >= 32 or bool(
        re.search(r"\b[A-Z]{1,4}-\d+\b", place.value) and not re.search(r'["“„«]', place.value)
    )


def style_penalty(decision: Decision, length: float, variants: set[str]) -> int:
    """Prefer a destination over a route instruction. Never parse words inside names."""
    words = pattern(decision).split()
    links = [word for word in words if word in RELATIONS]
    points = 0
    if len(links) != len(set(links)):
        points += 30
    elif len(links) > 1 and links != ["from", "to"]:
        points += 12
    elif (
        len(words) >= 2
        and words[0] in {"ride", "loop", "spin", "circuit"}
        and words[1] in {"near", "past", "via"}
    ):
        points += REVIEW_THRESHOLD
    elif "past" in words or (words and words[0] in {"near", "via"}):
        points += 12
    elif words[:2] == ["climb", "near"] and len(decision.title) >= 30:
        # A long "climb near <landmark>" often hides a simpler place name.
        points += 18
    if "clockwise" in words or "counterclockwise" in words:
        if not any(e.kind == "direction" and e.id in variants for e in decision.evidence):
            points += 18
    # Avoid redundant translations such as “Przełęcz Zapusta saddle”.
    if {"river", "canal", "saddle", "woods", "jaunt", "sweep", "passage"} & set(words):
        points += 12
    if canonical_suffix(decision.title, decision.evidence) != decision.title:
        points += 12
    if len(decision.title) >= 46:
        points += 18 if len(decision.title) >= 49 else 12
    if {"touring", "mtb", "road"} & set(words) and not any(
        e.kind == "sport" and e.id in variants for e in decision.evidence
    ):
        # A compact MTB label can still identify a distinctive off-road ride.
        points += 13 if "mtb" in words else REVIEW_THRESHOLD + 6
    if (
        "paved" in words
        and {"circuit", "loop", "ride"} & set(words)
        and not any(e.kind == "terrain" and e.id in variants for e in decision.evidence)
    ):
        points += REVIEW_THRESHOLD
    places = [e for e in decision.evidence if e.kind in NAMED]
    if len(places) == 1 and _catalogue_label(places[0]):
        points += REVIEW_THRESHOLD
    if any(not naming_feature(e) for e in places):
        points += 30
    stations = [e.along_m for e in places if e.along_m is not None]
    if not stations or len(stations) != len(places) or not length:
        return points
    if max(stations) < (0.25 if length >= 75000 else 0.2) * length:
        points += 18
    if len(stations) > 1 and max(stations) - min(stations) < length * 0.05:
        points += 18 if max(stations) - min(stations) < length * 0.02 else 12
    if len(places) == 1 and places[0].category in {"neighbourhood", "suburb", "hamlet"}:
        points += 6
    return points


def sport_variants(details: dict[int, Detail], families: Families) -> list[tuple[int, ...]]:
    """Only share a title stem when the whole ride is nearly identical in both directions."""
    return [
        group
        for group in families.groups
        if len({details[i].tour.sport for i in group}) == len(group)
        and all(
            min(families.coverage(i, j), families.coverage(j, i)) >= 0.98
            for i, j in combinations(group, 2)
        )
    ]


def sport_title(evidence: list[Evidence]) -> str:
    """Compose the same geographic name with a different supported sport suffix."""
    names = [e.value for e in evidence if e.kind in NAMED]
    words = set().union(*(route_terms(e) for e in evidence))
    for label in ("Road Bike", "Touring", "MTB", "Hike", "Run"):
        if label.lower() in words and names:
            shape = " Loop" if "loop" in words else ""
            return f"{' & '.join(names)} — {label}{shape}"
    return ""


class Collection:
    """Build the same comparison context regardless of Komoot listing order."""

    def __init__(
        self,
        details: dict[int, Detail],
        profiles: dict[int, list[Evidence]],
        owners: dict[int, Decision],
        families: Families | None = None,
    ):
        self.details = details
        self.profiles = profiles
        self.names = {i: _named(p) for i, p in profiles.items()}
        self.visits: dict[str, set[int]] = defaultdict(set)
        for i, names in self.names.items():
            for name in names:
                self.visits[name].add(i)
        self.titles = {
            i: d
            for i, d in owners.items()
            if not d.protected and validate_title(d.title, profiles.get(i, []))
        }
        for i, d in details.items():
            facts = profiles.get(i, [])
            if i not in owners and validate_title(d.tour.name, facts):
                self.titles[i] = Decision(d.tour.name, "", tuple(facts))
        self.templates = Counter(pattern(d) for d in self.titles.values())

        self.families = families or Families(list(details.values()))
        self.sport_titles: dict[int, list[Evidence]] = {}
        self.sport_siblings: set[int] = set()
        for group in sport_variants(details, self.families):
            # Sport can distinguish overlapping tracks even without a common
            # interior place suitable for composing a paired title.
            self.sport_siblings.update(group)
            self.sport_titles.update(self._shared_stem(group))

    def _shared_stem(self, group: tuple[int, ...]) -> dict[int, list[Evidence]]:
        """Find a common interior landmark and optionally a nearby settlement."""
        features: dict[int, dict[tuple[str, str, str], Evidence]] = {}
        for i in group:
            length = self.families.lengths[i]
            row = {}
            for e in self.profiles[i]:
                if (
                    e.kind in NAMED
                    and e.offset_m is not None
                    and e.offset_m <= 50
                    and e.along_m is not None
                    and 0.2 * length <= e.along_m <= 0.8 * length
                    and validate_title(e.value, [e])
                ):
                    key = (e.value, e.category, e.feature_id)
                    prev = row.get(key)
                    if prev is None or abs(e.along_m - length / 2) < abs(
                        (prev.along_m or 0) - length / 2
                    ):
                        row[key] = e
            features[i] = row
        shared = set.intersection(*(set(row) for row in features.values()))
        if not shared:
            return {}

        def rank(key: tuple[str, str, str]) -> tuple:
            primary = features[group[0]][key]
            distance = max(
                abs((features[i][key].along_m or 0) / self.families.lengths[i] - 0.5) for i in group
            )
            return primary.kind == "place", distance, key

        first = min(shared, key=rank)
        settlements = [
            key
            for key in shared
            if key[0] != first[0]
            and features[group[0]][key].kind == "place"
            and all(
                abs((features[i][key].along_m or 0) - (features[i][first].along_m or 0))
                >= 0.1 * self.families.lengths[i]
                for i in group
            )
        ]
        keys = [first]
        if settlements and features[group[0]][first].kind != "place":
            keys.append(min(settlements, key=rank))
        while keys:
            result = {
                i: [features[i][key] for key in keys]
                + [e for e in self.profiles[i] if e.kind in {"sport", "shape"}]
                for i in group
            }
            titles = {i: sport_title(row) for i, row in result.items()}
            if len(set(titles.values())) == len(group) and all(
                validate_title(titles[i], result[i]) for i in group
            ):
                return result
            keys.pop()
        return {}

    def variant_ids(self, tid: int) -> list[str]:
        """Prefer distinctive visits and provable contrasts within the same family."""
        peers = self.families.peers[tid]
        if not peers:
            return []
        result = []
        for fact in self.profiles[tid]:
            if fact.kind in NAMED:
                if (
                    fact.along_m is None
                    or not 0 <= fact.along_m <= self.families.lengths[tid]
                    or (fact.offset_m is not None and fact.offset_m > 100)
                    or peers.intersection(self.visits[title_key(fact.value)])
                ):
                    continue
                station = self.families.station(tid, fact.along_m)
                if all(station not in self.families.hits[tid][peer] for peer in peers):
                    result.append(fact.id)
            elif route_terms(fact):
                if fact.kind == "sport" and tid not in self.sport_siblings:
                    # A shared approach or even a different route through the same
                    # valley is a reason to find a different destination instead.
                    continue
                # Require comparable evidence for each sibling. Missing data
                # is never evidence that a sibling lacks the same feature.
                alternatives = [[e for e in self.profiles[i] if e.kind == fact.kind] for i in peers]
                shared_words = set().union(
                    *(route_terms(e) for other in alternatives for e in other)
                )
                if all(alternatives) and route_terms(fact) - shared_words:
                    result.append(fact.id)
        return result

    def _endpoints(self, tid: int) -> list[str]:
        """A familiar place can distinguish a reversed journey by its endpoint role."""
        peers = self.families.peers[tid]
        result = []
        for fact in self.profiles[tid]:
            roles = {"from", "to"}.intersection(fact.relations)
            if not peers or fact.kind not in NAMED or len(roles) != 1:
                continue
            name = title_key(fact.value)
            opposite = {"from", "to"} - roles
            if all(
                {
                    role
                    for e in self.profiles[i]
                    if e.kind in NAMED and title_key(e.value) == name
                    for role in e.relations
                    if role in {"from", "to"}
                }
                == opposite
                for i in peers
            ):
                result.append(fact.id)
        return result

    def _pairs(self, tid: int, facts: list[Evidence]) -> list[list[str]]:
        """Find combinations unique to this profile, even when both names are shared."""

        def rank(e: Evidence) -> tuple[int, float, str]:
            direct = bool({"from", "to", "via", "along"}.intersection(e.relations))
            strength = 2 if direct else int("past" in e.relations)
            return -strength, e.offset_m if e.offset_m is not None else math.inf, e.id

        # A repeated river crossing or a return through town counts just once.
        anchors: dict[str, tuple[int, Evidence]] = {}
        for e in sorted(facts, key=rank):
            if e.along_m is None or not 0 <= e.along_m <= self.families.lengths[tid]:
                continue
            name = title_key(e.value)
            if name and name not in anchors and validate_title(e.value, [e]):
                anchors[name] = (self.families.station(tid, e.along_m), e)

        samples = self.families.samples[tid]
        stations = sorted((i, name, e) for name, (i, e) in anchors.items())
        options = []
        for (i, left, a), (j, right, b) in combinations(stations, 2):
            if len(f"{a.value} and {b.value}") > 50 or (
                a.feature_id and a.feature_id == b.feature_id
            ):
                continue
            # Separate places on the map, including on loops and out-and-backs.
            span = _distance(samples[i], samples[j])
            if span < _MIN_PAIR_SPAN_M or len(self.visits[left] & self.visits[right]) != 1:
                continue
            ra, da, _ = rank(a)
            rb, db, _ = rank(b)
            insort(options, (ra + rb, da + db, -span, a.id, b.id))
            if len(options) > 5:
                options.pop()
        return [[a, b] for *_, a, b in options]

    def context(self, tid: int) -> tuple[list[str], dict]:
        family = self.families.peers[tid]
        hits = self.families.hits[tid]
        overlap = Counter({i: len(stations) for i, stations in hits.items()})
        n = len(self.families.samples[tid])
        covered = set().union(*hits.values())
        distinct = [k not in covered for k in range(n)]
        step = self.families.steps[tid]
        shared = {i: len(names & self.names[tid]) for i, names in self.names.items() if i != tid}
        order = sorted(shared, key=lambda i: (i not in family, -overlap[i], -shared[i], i))
        peers = [self.titles[i].title for i in order if i in self.titles]
        ranges = []
        for unique, group in groupby(range(n), key=distinct.__getitem__):
            if unique:
                positions = list(group)
                start = positions[0] * step
                end = min((positions[-1] + 1) * step, self.families.lengths[tid])
                if end - start >= 250:
                    ranges.append([round(start / 1000, 1), round(end / 1000, 1)])
        facts = [e for e in self.profiles[tid] if e.kind in NAMED]
        ride = analyze(self.details[tid], evidence=self.profiles[tid])
        # A long river may appear at several stations. Recommend its strongest
        # encounter once, leaving room for other distinctive names.
        defining: dict[str, str] = {}
        length = self.families.lengths[tid]

        def suits_ride(e: Evidence) -> bool:
            if "riverside" in ride.traits and "along" in e.relations:
                return e.category in {"river", "canal", "lake"}
            if "climbing" in ride.traits and e.category in {
                "peak",
                "ridge",
                "mountain_pass",
                "saddle",
                "viewpoint",
            }:
                return True
            if "urban" in ride.traits and e.category in {
                "castle",
                "fort",
                "museum",
                "bridge",
                "square",
                "attraction",
            }:
                return True
            return "to" in e.relations and not ride.loop

        for e in sorted(
            facts,
            key=lambda e: (
                _catalogue_label(e),
                e.offset_m is None or e.offset_m > 100,
                not suits_ride(e),
                e.category in {"suburb", "neighbourhood", "quarter", "hamlet", "park"},
                (e.offset_m or 0) > 25,
                abs((e.along_m or 0) - length / 2),
                e.id,
            ),
        ):
            if e.along_m is not None and e.along_m >= 0.25 * length and len(e.value) <= 35:
                defining.setdefault(title_key(e.value), e.id)
        related = [i for i in order if overlap[i] / n >= 0.15 or shared[i] >= 2]
        best = max(overlap.values(), default=0)
        closest = [i for i in related if overlap[i] == best and best / n >= 0.8]
        traits = []
        contrasts = []
        for fact in self.profiles[tid]:
            if fact.kind not in {"terrain", "shape", "direction", "difficulty", "sport"}:
                continue
            comparisons = {
                i: {e.value for e in self.profiles[i] if e.kind == fact.kind} for i in related
            }
            known = [values for values in comparisons.values() if values]
            if known and all(fact.value not in values for values in known):
                traits.append(fact.id)
            # Only claim a contrast when all equally close peers have known, different values.
            if closest and all(
                comparisons[i] and fact.value not in comparisons[i] for i in closest
            ):
                contrasts.append(fact.id)
        return peers, {
            "ride_character": list(ride.traits),
            "defining_ids": list(defining.values())[:6],
            "rare_ids": [e.id for e in facts if len(self.visits[title_key(e.value)]) == 1],
            "shared_ids": [e.id for e in facts if len(self.visits[title_key(e.value)]) > 1],
            "distinctive_pairs": self._pairs(tid, facts),
            "contrast_ids": contrasts,
            "family_size": len(family) + 1,
            "sport_variant_ids": [e.id for e in self.sport_titles.get(tid, ())],
            "variant_ids": self.variant_ids(tid),
            "endpoint_ids": self._endpoints(tid),
            "distinctive_ids": traits
            + [
                e.id
                for e in facts
                if e.along_m is not None and distinct[self.families.station(tid, e.along_m)]
            ],
            "distinctive_km": sorted(ranges, key=lambda pair: pair[0] - pair[1])[:6],
            "overlap_percent": round(100 * best / n),
            "peer_count": len(related),
            "repeated_templates": sorted(t for t, c in self.templates.items() if c >= 3)[:6],
        }


def _matching(weights: dict[int, dict[str, int]]) -> dict[int, str]:
    """Maximum-weight unique assignment via shortest augmenting paths (Hungarian)."""
    # Each row has a private zero-value dummy column so infeasible rows can defer.
    occupied: dict[str, int] = {}
    row_cost: Counter[int] = Counter()
    col_cost: Counter[str] = Counter()
    for tid in sorted(weights, reverse=True):
        occupied[""] = tid
        column = ""
        via: dict[str, str] = {}
        best: dict[str, int] = {}
        visited = set()
        while column in occupied:
            visited.add(column)
            i = occupied[column]
            for key, score in {**weights[i], f"#{i}": 0}.items():
                cost = -score - row_cost[i] - col_cost[key]
                if key not in visited and (key not in best or cost < best[key]):
                    via[key] = column
                    best[key] = cost
            nxt = min(best, key=lambda k: (best[k], k))
            delta = best[nxt]
            for key in visited:
                row_cost[occupied[key]] += delta
                col_cost[key] -= delta
            for key in best:
                best[key] -= delta
            column = nxt
            del best[column]
        while column:
            occupied[column] = occupied[via[column]]
            column = via[column]
    return {i: key for key, i in occupied.items() if key and not key.startswith("#")}


def _destination_penalty(candidate: Decision, length: float) -> int:
    """A minor sight off the path or a lone crossing seldom defines the whole ride."""
    names = [e for e in candidate.evidence if e.kind in NAMED]
    if len(names) != 1:
        return 0
    place = names[0]
    if set(place.relations) & {"along", "via", "to"}:
        return 0
    if place.category in {"peak", "cliff", "park", "attraction"} and (place.offset_m or 0) > 40:
        return 18
    if place.category in {"river", "canal"} and "along" not in place.relations:
        return 10
    if length and (place.along_m or 0) > length * 0.8:
        return 8
    return 0


def assign(
    options: dict[int, list[Decision]],
    fixed: dict[int, Decision],
    current: dict[int, str],
    variants: dict[int, set[str]] | None = None,
    collection: Collection | None = None,
) -> dict[int, Decision]:
    """Favor strong incumbents. Vary wording and landmarks when close alternatives exist."""
    choices = {i: {title_key(d.title): d for d in reversed(ds)} for i, ds in options.items()}
    templates = Counter(pattern(d) for d in fixed.values() if not d.protected)
    landmarks = Counter(a for d in fixed.values() for a in _named(d.evidence))
    leaders = [ds[0] for ds in options.values() if ds]
    common = Counter(pattern(d) for d in leaders)
    frequent = Counter(a for d in leaders for a in _named(d.evidence))
    weights = {}
    for i, choices_for_tour in choices.items():
        scores = {}
        family_title = sport_title(collection.sport_titles.get(i, [])) if collection else ""
        length = collection.families.lengths[i] if collection else 0
        specific = variants.get(i, set()) if variants else set()
        for rank, (k, d) in enumerate(reversed(choices_for_tour.items())):
            t = pattern(d)
            repeated = templates[t] + common[t]
            penalty = min(9, max(0, repeated - 2) * 2) if t != "place" else 0
            style = style_penalty(d, length, specific)
            penalty += style + _destination_penalty(d, length)
            anchors = _named(d.evidence)
            if anchors:
                penalty += min(7, max(0, min(landmarks[a] + frequent[a] for a in anchors) - 2))
            keep = 0
            if current[i] == d.title and not family_title:
                # Require a material improvement before replacing a reviewed name.
                keep = 7 if penalty >= REVIEW_THRESHOLD else 25 if not penalty else 0
            bonus = 8 if any(e.id in specific for e in d.evidence) else 0
            # Short, concrete destinations can beat formulaic alternatives
            # without an arbitrary sport or shape appended for variety.
            if not style and anchors and len(d.title) <= 30:
                bonus += 4
            if family_title and d.title == family_title:
                # The curator has independently verified this exact variant.
                bonus += 40
            scores[k] = (1000 + d.score + keep + bonus - penalty) * 10 - rank
        weights[i] = scores
    return {i: choices[i][k] for i, k in _matching(weights).items()}
