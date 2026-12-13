"""Plan route-specific additions from verified Komoot and OSM evidence."""

import hashlib
from dataclasses import asdict, replace

from . import annotation_ai, vertices, wikidata
from .ai import AI
from .anchors import Anchor, match_highlights, stop_budget
from .annotation_ai import Annotation, briefing, valid_annotations, valid_briefing
from .claims import NAMED
from .edits import Mark, Proposal
from .enrichment import Enricher
from .highlights import Discovery, Links
from .library import signature
from .maps import FACILITIES
from .models import Detail, Evidence, Stop
from .ownership import matching_marks
from .places import NativePlaces


def _available(detail: Detail, owned: dict) -> tuple[Detail, tuple[Mark, ...]]:
    """Only make exact copies of our own generated custom labels eligible for replacement."""
    matched = matching_marks(owned, signature(detail), detail.stops)
    previous = [
        replace(Mark(**row), insert=False)
        for row in matched.values()
        if row["index"] < len(detail.track[0]) - 1
    ]
    indexes = {m.index for m in previous}
    stops = tuple(Stop(s.index, s.location) if s.index in indexes else s for s in detail.stops)
    names = [s for s in stops if s.name and not s.highlight]
    return replace(
        detail,
        stops=stops,
        waypoints=tuple(s.name for s in names),
        waypoint_indices=tuple(s.index for s in names),
        description="" if detail.description == owned["description"] else detail.description,
    ), tuple(previous)


def _annotations(
    detail: Detail,
    anchors: list[Anchor],
    maps: Enricher,
    ai: AI | None,
    force: bool,
    previous: tuple[Mark, ...],
) -> list[Annotation]:
    if not anchors:
        return []
    if ai is None:
        return annotation_ai.preview(detail, anchors)
    inputs = (detail.tour.id, signature(detail), detail.path_digest, anchors, ai.model)
    key = "waypoint-copy-v4:" + hashlib.sha256(repr(inputs).encode()).hexdigest()
    cached = None if force else maps.cache.get_geo(key)
    if isinstance(cached, list):
        try:
            annotations = [Annotation(**row) for row in cached]
            if valid_annotations(detail, anchors, annotations):
                return annotations
        except (TypeError, ValueError):
            pass
    owned = {m.index: a for m in previous if (a := m.annotation()) is not None}
    annotations = annotation_ai.compose(ai, detail, anchors, previous=owned)
    if not valid_annotations(detail, anchors, annotations):
        raise RuntimeError("Unsupported waypoint text")
    maps.cache.put_geo(key, [asdict(a) for a in annotations])
    return annotations


def _description(
    detail: Detail,
    annotations: list[Annotation],
    anchors: list[Anchor],
    maps: Enricher,
    ai: AI | None,
    force: bool,
    existing: str,
    title_evidence: tuple[Evidence, ...],
) -> str:
    if detail.description:
        return ""

    title_evidence += maps.terrain(detail)

    def valid(text: str) -> bool:
        return valid_briefing(detail, annotations, anchors, text, title_evidence=title_evidence)

    if not force and existing and valid(existing):
        return existing
    inputs = (
        detail.tour.id,
        signature(detail),
        detail.path_digest,
        detail.route_info,
        title_evidence,
        anchors,
        annotations,
        ai.model if ai else None,
    )
    key = "briefing-v4:" + hashlib.sha256(repr(inputs).encode()).hexdigest()
    cached = None if force or not ai else maps.cache.get_geo(key)
    if isinstance(cached, str) and valid(cached):
        return cached
    text = briefing(ai, detail, annotations, anchors, title_evidence=title_evidence)
    if text and not valid(text):
        raise RuntimeError("Unsupported route briefing")
    if text and ai:
        maps.cache.put_geo(key, text)
    return text


def _has_details(text: str, evidence: tuple[Evidence, ...] = ()) -> bool:
    # A single sentence may already integrate a cited title landmark.
    return ". " in text or any(e.kind in NAMED and e.value and e.value in text for e in evidence)


def _pin(anchor: Anchor, note: Annotation) -> Annotation | None:
    """The name and icon already tell the rider what is at this point."""
    if (
        note.description
        or anchor.category in FACILITIES
        or (
            anchor.direct
            and anchor.category
            in {
                "park",
                "castle",
                "fort",
                "museum",
                "viewpoint",
                "monastery",
                "manor",
                "monument",
                "mountain_pass",
            }
        )
    ):
        return note
    return None


def _local_additions(original: Detail, links: Links, additions: set[int]) -> Proposal | None:
    """Use only the original timeline and verified Komoot matches during an outage."""
    description = briefing(None, original, [], [])
    if not _has_details(description):
        description = ""
    if not description and not links:
        return None
    plan = Proposal.create(vertices.project(original, additions), description, [], links)
    marks = tuple(replace(m, insert=m.index in additions) for m in plan.marks)
    return Proposal(description, marks, needs_maps=True)


def propose(
    detail: Detail,
    library: list[Detail],
    maps: Enricher,
    ai: AI | None,
    *,
    force: bool = False,
    rewrite: bool = False,
    discovery: Discovery | None = None,
    native: NativePlaces | None = None,
    title_evidence: tuple[Evidence, ...] = (),
) -> Proposal | None:
    if not (
        detail.timeline_complete
        and detail.path_digest
        and detail.tour.revision
        and detail.tour.sport
        and detail.tour.visibility
    ):
        return None
    owned = maps.cache.state.ownership.last(detail.tour.id)
    if detail.repeated_stop_index:
        # A POI and a planner point can share a track index. Preserve both
        # verbatim and use a description PATCH, never a planner replacement.
        if detail.description and detail.description != owned["description"]:
            return None
        text = _description(
            replace(detail, description=""),
            [],
            [],
            maps,
            ai,
            force,
            "" if rewrite else detail.description,
            title_evidence,
        )
        if _has_details(text, title_evidence) and text != detail.description:
            return Proposal(text, (), previous_description=detail.description)
        return None
    original = detail
    refill = owned["needs_maps"] and owned["signature"] == signature(detail)
    detail, previous = _available(detail, owned)
    budget = stop_budget(detail, previous_count=len(previous))
    # The partial edit already considered Highlights. Repeated map retries must
    # not attach one more community link every time the same route is seen.
    links = {} if refill else match_highlights(library, detail)
    if discovery and not refill:
        links.update(discovery.match(detail, links))
    occupied = {s.index for s in detail.stops}
    additions = set(links) - occupied
    detail = vertices.project(detail, additions)
    # Reserve proposed links before choosing map labels or composing the itinerary.
    projected = replace(
        detail,
        stops=tuple(
            replace(s, reference=links[s.index][0], highlight=links[s.index][1], protected=True)
            if s.index in links
            else s
            for s in detail.stops
        ),
    )
    anchors = []
    if len(links) < budget:
        anchors = maps.anchors(projected, budget - len(links))
        if maps.culture_unavailable and any(m.description for m in previous):
            # Missing optional evidence must never retire a saved cultural note.
            maps.last_error = "Wikidata unavailable"
            return None
        if maps.last_error:
            if refill or previous or (original.description and not detail.description):
                return None
            return _local_additions(original, links, additions)
    new = {a.index for a in anchors if a.insert}
    projected = vertices.project(projected, new)
    detail = vertices.project(detail, new)
    additions.update(new)
    annotations = _annotations(projected, anchors, maps, ai, force, previous)
    description = ""
    # A user may have cleared or rewritten the local briefing while maps were offline.
    if not refill or original.description == owned["description"]:
        existing = "" if rewrite or (refill and anchors) else original.description
        text = _description(
            projected, annotations, anchors, maps, ai, force, existing, title_evidence
        )
        if text != original.description and (not refill or _has_details(text, title_evidence)):
            description = text
    places = {}
    custom = []
    for a, note in zip(anchors, annotations, strict=True):
        # A native card cannot carry an approach cue or a sourced historical note.
        has_cue = "climbs " in note.description or " climb begins " in note.description
        if native and not has_cue and not wikidata.valid_fact(a):
            card = native.resolve(projected, a, maps.anchor_records)
            if card and card.reference not in {p.reference for p in places.values()}:
                places[a.index] = card
                continue
        if pin := _pin(a, note):
            custom.append(pin)
    plan = Proposal.create(detail, description, custom, links, places)
    # Retain reference numbers on stops that are still present. Never borrow a
    # number from a different stop or a manually edited waypoint.
    old = {m.index: m for m in previous}
    used = {s.reference for s in original.stops}
    marks = []
    for m in plan.marks:
        if m.category is not None:
            if m.index in old:
                m = replace(m, reference=old[m.index].reference)
            else:
                n = 1
                while f"cnw:{n}" in used:
                    n += 1
                m = replace(m, reference=f"cnw:{n}")
                used.add(m.reference)
        marks.append(replace(m, insert=m.index in additions))
    changed = tuple(m for m in marks if m not in previous)
    replaced = tuple(m for m in previous if m not in marks)
    if not (description or changed or replaced):
        return None
    return Proposal(description, changed, original.description if description else "", replaced)
