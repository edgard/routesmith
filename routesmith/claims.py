"""Resolve each geographic claim to a feature before sending it for review."""

import re
import unicodedata
from dataclasses import dataclass

from .models import Evidence

NAMED = {"place", "natural", "landmark", "waypoint", "highlight"}
RELATIONS = {"from", "to", "via", "near", "along", "past"}
# No spatial prepositions or geographical types in the free vocabulary.
WORDS = frozenset(
    "a an and the of with for or trail route escape ramble journey jaunt tour traverse "
    "stretch passage path exploring discovery day way roads sweep turn detour link "
    "wander wandering wanderings outing excursion meander meanders adventure".split()
)
FEATURES = {
    "river": {"river"},
    "lake": {"lake"},
    "canal": {"canal"},
    "forest": {"forest", "woodland", "woods"},
    "wood": {"forest", "woodland", "woods"},
    "valley": {"valley"},
    "ridge": {"ridge", "ridgeline"},
    "peak": {"peak", "summit"},
    "cliff": {"cliff"},
    "mountain_pass": {"pass"},
    "saddle": {"saddle"},
    "viewpoint": {"viewpoint"},
    "castle": {"castle"},
    "fort": {"fort"},
    "waterfall": {"waterfall", "falls"},
    "monastery": {"monastery"},
    "bridge": {"bridge"},
    "park": {"park"},
    "island": {"island"},
}
_ALONG = {"river": {"riverside", "banks"}, "lake": {"lakeside", "shore"}}
_TYPES = "|".join(sorted(set().union(*FEATURES.values(), *_ALONG.values())))
_PREFIX = re.compile(
    rf"\b(?:(?P<relation>{'|'.join(sorted(RELATIONS))}) +)?(?:the +)?"
    rf"(?:(?P<descriptor>{_TYPES}) +(?:of +)?)?$",
    re.IGNORECASE,
)
_SUFFIX = re.compile(rf"^(?:['’]s)? +(?P<descriptor>{_TYPES})\b", re.IGNORECASE)
_PUNCTUATION = " .,'’&–—-()/"
_NATIVE_QUOTES = '"“”„«»'
_SERVICE = re.compile(
    r"\b(bistro|café|cafe|pizzeria|restaurant|restauracja|sklep|supermarket|"
    r"convenience store|public toilet|public water fountain|bicycle repair station|"
    r"bike shop|auto myjnia|shortcut|skrót)\b",
    re.IGNORECASE,
)
_VULGAR = re.compile(r"\b(?:skurwysyn|kurwa|chuj|fuck|shit)\b", re.IGNORECASE)
_ROUTE_SUFFIX = re.compile(
    r"(?:^| )(?:(?:road bike|touring|paved|gravel|mtb) )?(?:loop|ride|circuit|spin)$",
    re.IGNORECASE,
)


def naming_feature(e: Evidence) -> bool:
    """Keep anonymous map descriptions and service businesses out of route names."""
    if e.kind not in NAMED or _VULGAR.search(e.value):
        return False
    if e.kind in {"waypoint", "highlight"} and _SERVICE.search(e.value):
        return False
    if e.kind == "highlight" and e.value.casefold().startswith(("view of ", "bike path ")):
        return False
    if e.kind in {"waypoint", "highlight", "landmark"} and e.value.islower():
        return False
    return e.value.casefold() not in {
        "viewpoint",
        "shelter",
        "ruins",
        "wiata",
        "punkt widokowy",
        "zniszczony dom",
    }


def canonical_suffix(title: str, evidence: tuple[Evidence, ...]) -> str:
    """Capitalize only an English route suffix outside the cited proper names."""
    names = [unicodedata.normalize("NFC", e.value) for e in evidence if e.kind in NAMED]
    last = max((title.rfind(name) + len(name) for name in names), default=0)
    match = _ROUTE_SUFFIX.search(title, last)
    if not match:
        return title
    return title[: match.start()] + match[0].title().replace("Mtb", "MTB")


def title_key(title: str) -> str:
    """Compare names independent of punctuation, whitespace, case and accents."""
    normalized = unicodedata.normalize("NFKD", title.casefold().replace("ł", "l"))
    return "".join(ch for ch in normalized if ch.isalnum())


def descriptors(item: Evidence) -> set[str]:
    result = FEATURES.get(item.category, set())
    if "along" in item.relations:
        result = result | _ALONG.get(item.category, set())
    return result


def route_terms(item: Evidence) -> set[str]:
    if item.kind == "climb":
        return {"climb", "ascent", "uphill"}
    if item.kind == "sport":
        sport = item.value.removeprefix("e_")
        if sport in {
            "mtb",
            "mtb_easy",
            "mtb_advanced",
            "racebike",
            "touringbicycle",
            "downhillbike",
            "citybike",
            "cycling",
        }:
            specific = {
                "racebike": {"road bike"},
                "touringbicycle": {"touring"},
                "mtb": {"mtb"},
                "mtb_easy": {"mtb"},
                "mtb_advanced": {"mtb"},
            }
            return {"ride", "spin"} | specific.get(sport, set())
        if sport in {"jogging", "running"}:
            return {"run"}
        if sport == "hike":
            return {"hike", "walk", "stroll"}
    if item.kind == "shape" and item.value == "loop":
        return {"loop", "circle", "circuit", "round"}
    if item.kind == "shape" and item.value == "out and back":
        return {"out and back", "return"}
    if item.kind == "direction" and item.value in {"clockwise", "counterclockwise"}:
        return {item.value}
    if item.kind == "terrain" and item.value in {
        "forested",
        "mountainous",
        "urban",
        "rural",
        "gravel",
        "paved",
    }:
        return {item.value}
    return set()


@dataclass(frozen=True)
class Claim:
    evidence_id: str
    relation: str
    descriptor: str


@dataclass(frozen=True)
class Grounding:
    claims: tuple[Claim, ...]
    evidence: tuple[Evidence, ...]


def ground_title(title: str, cited: list[Evidence]) -> Grounding | None:
    """Parse names first, then attach adjacent qualifiers to that same entity.

    Extra citations never unlock free-standing words. If two features share a
    name, a *single* occurrence must prove both the relation and descriptor.
    """
    if not 1 <= len(title) <= 50 or title != " ".join(title.split()):
        return None
    if any(not (ch.isalnum() or ch in _PUNCTUATION + _NATIVE_QUOTES) for ch in title):
        return None
    names: dict[str, list[Evidence]] = {}
    terms: dict[str, Evidence] = {}
    for item in cited:
        if item.kind in NAMED and item.value.strip():
            names.setdefault(unicodedata.normalize("NFC", item.value), []).append(item)
        for word in sorted(route_terms(item)):
            terms.setdefault(word, item)
    if not names:
        return None
    # Longest exact match wins (e.g. "Nowa Huta" before "Huta").
    alternatives = "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))
    anchors = list(re.finditer(rf"(?<!\w)(?:{alternatives})(?!\w)", title))
    if not anchors:
        return None
    claims: list[Claim] = []
    used: dict[str, Evidence] = {}
    rest = []
    cursor = 0
    for i, match in enumerate(anchors):
        stop = anchors[i + 1].start() if i + 1 < len(anchors) else len(title)
        left = title[cursor : match.start()]
        right = title[match.end() : stop]
        before = _PREFIX.search(left)
        after = _SUFFIX.match(right)
        relation = ((before and before["relation"]) or "").casefold()
        if claims and not left.strip():
            # Two unrelated labels cannot be concatenated to invent a feature.
            return None
        separator = left[: before.start()] if before else left
        if claims and not relation and separator.strip().casefold() in {"and", "&", "or", ","}:
            # A conjunction inherits its preposition ("via X and Y").
            relation = claims[-1].relation
        prefix = (before and before["descriptor"]) or ""
        if prefix and after:
            return None
        descriptor = (prefix or (after and after["descriptor"]) or "").casefold()
        proof = next(
            (
                e
                for e in names[match[0]]
                if (not relation or relation in e.relations)
                and (not descriptor or descriptor in descriptors(e))
            ),
            None,
        )
        if proof is None:
            return None
        claims.append(Claim(proof.id, relation, descriptor))
        used[proof.id] = proof
        rest.append(separator)
        cursor = match.end() + (after.end() if after else 0)
    rest.append(title[cursor:])
    for part in rest:
        # A map label can contain quotes. They must be part of an exact name.
        if any(ch in _NATIVE_QUOTES for ch in part):
            return None
        words = re.sub(r"['’]s\b", "", part.casefold())
        for word in re.findall(r"\b(?:out[ -]and[ -]back|road[ -]bike)\b|[^\W_]+", words):
            word = word.replace("-", " ")
            if word in WORDS:
                continue
            if word not in terms:
                return None
            proof = terms[word]
            used[proof.id] = proof
    return Grounding(tuple(claims), tuple(used.values()))


def validate_title(title: str, cited: list[Evidence]) -> bool:
    return ground_title(title, cited) is not None
