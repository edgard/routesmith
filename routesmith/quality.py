"""Local aggregate coverage of retained tours after the proposed changes."""

from dataclasses import dataclass
from typing import TYPE_CHECKING

from .ai import MIN_SCORE
from .claims import title_key, validate_title
from .families import Families
from .library import REVIEW_THRESHOLD, sport_variants, style_penalty
from .models import Decision, Detail

if TYPE_CHECKING:
    from .edits import Proposal


@dataclass(frozen=True)
class Quality:
    total: int
    families: int
    variants: int
    validated_titles: int
    unique_titles: int
    descriptions: int
    waypoints: int
    highlights: int
    incomplete_timelines: int
    editorial_flags: int = 0


def assess(
    details: list[Detail],
    decisions: dict[int, Decision],
    edits: dict[int, "Proposal"] | None = None,
    *,
    families: Families | None = None,
) -> Quality:
    """Count tours covered, not individual stops. A protected title is not AI-validated."""
    families = families or Families(details)
    siblings = {
        i for group in sport_variants({d.tour.id: d for d in details}, families) for i in group
    }
    edits = edits or {}
    titles = set()
    validated = descriptions = waypoints = highlights = incomplete = flagged = 0
    for detail in details:
        tid = detail.tour.id
        decision = decisions.get(tid)
        title = decision.title if decision else detail.tour.name
        if key := title_key(title):
            titles.add(key)
        if (
            decision
            and not decision.protected
            and MIN_SCORE <= decision.score <= 100
            and validate_title(title, list(decision.evidence))
        ):
            validated += 1
            variants = {e.id for e in decision.evidence if tid in siblings and e.kind == "sport"}
            flagged += style_penalty(decision, families.lengths[tid], variants) >= REVIEW_THRESHOLD
        edit = edits.get(tid)
        descriptions += bool(detail.description.strip() or (edit and edit.description.strip()))
        incomplete += not detail.timeline_complete
        replaced = {m.index for m in edit.previous_marks} if edit else set()
        retained = [s for s in detail.stops if s.index not in replaced]
        waypoints += bool(
            any(s.reference.startswith(("cnw:", "poi:")) and s.name.strip() for s in retained)
            or (edit and len(edit.marks) > edit.links)
        )
        highlights += bool(
            any(
                s.highlight and not s.highlight.flagged and not s.highlight.poor_quality
                for s in retained
            )
            or (edit and edit.links)
        )
    return Quality(
        len(details),
        len(families.groups),
        sum(map(len, families.groups)),
        validated,
        len(titles),
        descriptions,
        waypoints,
        highlights,
        incomplete,
        flagged,
    )
