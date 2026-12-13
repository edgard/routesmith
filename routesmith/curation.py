"""Generate candidates only after profiling all routes. Reserve accepted titles first."""

import hashlib
from collections import Counter
from collections.abc import Callable
from dataclasses import replace

from .ai import AI, MIN_SCORE, NamingError, usable_place
from .claims import NAMED, title_key, validate_title
from .cache import Cache
from .enrichment import Enricher, MapUnavailable
from .families import Families
from .library import (
    REVIEW_THRESHOLD,
    SPORT_TITLE_POLICY,
    TITLE_POLICY,
    Collection,
    assign,
    minor_edit,
    signature,
    sport_variants,
    sport_title,
    style_penalty,
)
from .models import Decision, Detail, Evidence
from .places import SERVICE_CATEGORIES


def title_facts(detail: Detail, facts: list[Evidence]) -> list[Evidence]:
    """Keep useful stops on the map without promoting them to destinations."""
    services = {
        title_key(stop.name)
        for stop in detail.stops
        if stop.reference.startswith("poi:") and stop.category in SERVICE_CATEGORIES
    }
    return [
        e
        for e in facts
        if e.kind not in NAMED
        or (
            usable_place(e)
            and (e.kind not in {"waypoint", "highlight"} or title_key(e.value) not in services)
        )
    ]


def _refresh_citations(old: Decision, facts: list[Evidence]) -> Decision | None:
    """Every citation still needs to describe the same entity after a minor edit."""
    citations = []
    for item in old.evidence:
        match = next(
            (
                e
                for e in facts
                if e.kind == item.kind
                and e.value == item.value
                and e.category == item.category
                and e.feature_id == item.feature_id
            ),
            None,
        )
        if not match:
            return None
        citations.append(match)
    if not validate_title(old.title, citations):
        return None
    return replace(old, evidence=tuple(citations))


def _valid(d: Decision) -> bool:
    return d.protected or (
        MIN_SCORE <= d.score <= 100 and validate_title(d.title, list(d.evidence))
    )


def _review_due(
    detail: Detail, decision: Decision, length: float, *, sibling: bool, matched: bool
) -> bool:
    if sibling:
        # Preserve pairs already sharing a reviewed sport-specific stem.
        return decision.title_policy < SPORT_TITLE_POLICY and (
            not matched or decision.title != sport_title(list(decision.evidence))
        )
    # A sport-specific name can become unnecessary if its counterpart disappears.
    # Once reviewed as a solo ride it remains stable even if the old title wins.
    if decision.title_policy >= TITLE_POLICY and decision.title_policy != SPORT_TITLE_POLICY:
        return False
    return style_penalty(decision, length, set()) >= REVIEW_THRESHOLD or len(
        title_facts(detail, list(decision.evidence))
    ) < len(decision.evidence)


class Curator:
    def __init__(
        self,
        cache: Cache,
        enricher: Enricher,
        ai: AI,
        log: Callable[[str], None],
        error: Callable[[str, Exception], None],
    ):
        self.cache, self.enricher, self.ai = cache, enricher, ai
        self.log, self.error = log, error
        self.families: Families | None = None
        self.waiting_for_maps: dict[int, str] = {}

    def choose(
        self,
        details: dict[int, Detail],
        previous: dict[int, Detail],
        selected: set[int],
        force: bool,
    ) -> dict[int, Decision]:
        self.families = Families(list(details.values()))
        self.waiting_for_maps.clear()
        keys = {i: signature(d) for i, d in details.items()}
        groups = sport_variants(details, self.families)
        siblings = {i for group in groups for i in group}
        matched = {
            i
            for group in groups
            if len({details[j].tour.name.rpartition(" — ")[0] for j in group}) == 1
            for i in group
        }
        fixed: dict[int, Decision] = {}
        upgrades: dict[int, Decision] = {}
        minor = {}
        for i in sorted(details, reverse=True):
            owner = self.cache.state.owner(i)
            if owner is None or owner[2] or (i in selected and force):
                continue
            key, decision, _ = owner
            if not _valid(decision):
                continue
            if (
                i in selected
                and not decision.protected
                and _review_due(
                    details[i],
                    decision,
                    self.families.lengths[i],
                    sibling=i in siblings,
                    matched=i in matched,
                )
            ):
                if key == keys[i] and decision.title == details[i].tour.name:
                    upgrades[i] = decision
                continue
            if key == keys[i]:
                fixed[i] = decision
            elif (
                i in selected
                and not decision.protected
                and i in previous
                and signature(previous[i]) == key
                and minor_edit(previous[i], details[i])
            ):
                minor[i] = decision

        # A tour can reappear after its title was assigned to another route.
        # Keep restored titles, then the current holder, then the newest ID.
        def priority(i: int) -> tuple[bool, bool, int]:
            held = title_key(details[i].tour.name) == title_key(fixed[i].title)
            return fixed[i].protected, held, i

        reserved = set()
        for i in sorted(fixed, key=priority, reverse=True):
            name = title_key(fixed[i].title)
            if name in reserved and not fixed[i].protected:
                del fixed[i]
            reserved.add(name)

        # A first sync reassesses all selected titles. Warm runs need neither
        # enrichment nor model credentials when all owners are already known.
        needed = selected - fixed.keys()
        if not needed:
            return {i: fixed[i] for i in selected}
        pending = sorted(needed, reverse=True)
        current = {i: d.tour.name for i, d in details.items()}
        occupied = Counter(title_key(t) for t in current.values())
        # An optional editorial pass may retain an approved, unchanged owner
        # on provider failure. Never resurrect a collision or a service label.
        upgrades = {
            i: d
            for i, d in upgrades.items()
            if occupied[title_key(d.title)] == 1
            and title_key(d.title) not in reserved
            and len(title_facts(details[i], list(d.evidence))) == len(d.evidence)
        }

        def retry(i: int) -> None:
            if i not in upgrades:
                self.cache.retry_title(i)

        profiles: dict[int, list[Evidence]] = {}
        failures = set()
        if any(
            i not in minor
            and i not in upgrades
            and (force or not self.cache.draft(details[i].tour, keys[i]))
            for i in pending
        ):
            self.ai.check_config()
        for i in sorted(details, reverse=True):
            detail = details[i]
            # Provider changes and edited stops invalidate a profile even when
            # the ordered track still qualifies for stable title ownership.
            inputs = (
                "public-places-v3",
                keys[i],
                detail.stops,
                detail.timeline_complete,
                detail.waypoints,
                detail.waypoint_indices,
                detail.highlights,
                detail.highlight_indices,
                detail.tour.visibility,
                detail.surface_shares,
                detail.way_type_shares,
                detail.difficulty,
                detail.ascent_m,
                detail.descent_m,
                self.enricher.overpass,
                self.enricher.reverse,
            )
            profile_key = hashlib.sha256(repr(inputs).encode()).hexdigest()
            evidence = None if force and i in needed else self.cache.profile(i, profile_key)
            if evidence:
                evidence = title_facts(detail, evidence)
            if evidence is not None and not any(map(usable_place, evidence)):
                evidence = None
            if evidence is None and i in needed:
                try:
                    self.log(f"Analyze {i} · {detail.tour.name}")
                    evidence = title_facts(detail, self.enricher.build(detail))
                    if i in upgrades and self.enricher.last_error:
                        # Do not let a temporary loss of place evidence displace
                        # a supported name with a lower-quality local fallback.
                        raise MapUnavailable(self.enricher.last_error)
                    if not any(map(usable_place, evidence)):
                        if self.enricher.last_error:
                            raise MapUnavailable(self.enricher.last_error)
                        raise NamingError("No verifiable place or landmark")
                    if self.enricher.last_error:
                        self.log(f"Limited map coverage for {i} · {self.enricher.last_error}")
                    else:
                        self.cache.put_profile(i, profile_key, evidence)
                except MapUnavailable as exc:
                    # Preserve staged candidates until we can recheck their citations.
                    self.waiting_for_maps[i] = str(exc)
                    failures.add(i)
                except Exception as exc:
                    self.error(f"profile for {i}", exc)
                    retry(i)
                    failures.add(i)
            profiles[i] = (
                evidence
                if evidence is not None
                else title_facts(detail, self.enricher.local(detail))
            )
            if i in minor and evidence is not None:
                refreshed = _refresh_citations(minor[i], evidence)
                if refreshed and title_key(refreshed.title) not in reserved:
                    fixed[i] = refreshed
                    reserved.add(title_key(refreshed.title))

        # Existing names stay occupied unless the same owner is keeping them.
        # This protects unselected tours and titles whose generation fails.
        collection = Collection(details, profiles, fixed, self.families)
        options = {}
        for i in pending:
            if i in fixed or i in failures:
                continue
            taken = set(occupied)
            if occupied[title_key(current[i])] == 1:
                taken.discard(title_key(current[i]))
            taken.update(reserved)
            try:
                draft = None if force else self.cache.draft(details[i].tour, keys[i])
                candidates = [
                    refreshed
                    for d in draft or ()
                    if _valid(d)
                    and not d.protected
                    and title_key(d.title) not in taken
                    and (refreshed := _refresh_citations(d, profiles[i])) is not None
                ]
                if not candidates:
                    peers, context = collection.context(i)
                    candidates = self.ai.candidates(
                        profiles[i], peers, taken, current=current[i], context=context
                    )
                    candidates = [
                        d
                        for d in candidates
                        if _valid(d) and not d.protected and title_key(d.title) not in taken
                    ]
                    if not candidates:
                        raise NamingError("No sufficiently supported, unique title")
                    self.cache.stage(details[i].tour, keys[i], candidates)
                options[i] = candidates
            except Exception as exc:
                retry(i)
                self.error(f"title for {i}", exc)
        variants = {i: set(collection.variant_ids(i)) for i in options}
        winners = {
            i: replace(d, title_policy=SPORT_TITLE_POLICY if i in siblings else TITLE_POLICY)
            for i, d in assign(options, fixed, current, variants, collection).items()
        }
        for i in options.keys() - winners.keys():
            retry(i)
            self.error(f"title for {i}", NamingError("No distinct candidate after library review"))
        for i, approved in upgrades.items():
            if title_key(approved.title) not in reserved:
                winners.setdefault(i, approved)
        winners.update({i: d for i, d in fixed.items() if i in selected})
        return winners
