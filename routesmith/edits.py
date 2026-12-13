"""In-place Komoot metadata changes. Only original track vertices may become stops."""

from __future__ import annotations

import hashlib
import json
import re
from copy import deepcopy
from dataclasses import asdict, dataclass, replace
from typing import Protocol, runtime_checkable

from . import geometry, vertices
from .anchors import MAX_STOPS, MAX_WAYPOINT_NAME, eligible
from .annotation_ai import Annotation
from .cache import Cache
from .komoot import KomootRejectedEdit, KomootTransportError
from .library import signature
from .models import Detail, Highlight, Place, Stop, Tour, Track
from .ownership import matching_marks
from .places import PlacePort, fits
from .state import Action

# Komoot custom waypoint category IDs. Unknown categories must not be guessed.
_ICONS = {"Bridge": 21, "Info": 27, "Park": 32, "Viewpoint": 34, "Attraction": 36}


@runtime_checkable
class WritePort(Protocol):
    def metadata(self, tour_id: int) -> tuple[Detail, dict]: ...
    def save_metadata(self, tour_id: int, payload: dict) -> None: ...
    def exact_track(self, tour_id: int) -> Track: ...
    def highlight(self, ref: str) -> Highlight: ...


@dataclass(frozen=True)
class Mark:
    index: int
    reference: str
    name: str
    description: str = ""
    category: int | None = None
    insert: bool = False
    place: Place | None = None

    def annotation(self) -> Annotation | None:
        for label, code in _ICONS.items():
            if self.category == code:
                return Annotation(self.index, self.name, self.description, label)
        return None

    def fields(self) -> dict:
        if self.place is not None:
            if (
                self.reference != self.place.reference
                or self.category is not None
                or self.name != self.place.name
                or self.description
                or not re.fullmatch(r"poi:[a-zA-Z0-9_-]{1,48}", self.reference)
            ):
                raise ValueError("Invalid native place")
            return {"reference": self.reference, "referenceKey": "poi"}
        if self.category is None:
            if not re.fullmatch(r"hlp:[1-9]\d*", self.reference):
                raise ValueError("Invalid Highlight link")
            return {"reference": self.reference, "referenceKey": "hlp"}
        if (
            self.category not in _ICONS.values()
            or not re.fullmatch(r"cnw:[1-9]\d*", self.reference)
            or not isinstance(self.description, str)
            or not self.name
            or len(self.name) > MAX_WAYPOINT_NAME
        ):
            raise ValueError("Invalid custom waypoint")
        return {
            "reference": self.reference,
            "referenceKey": "cnw",
            "name": self.name,
            **({"description": self.description} if self.description else {}),
            "category": self.category,
        }


@dataclass(frozen=True)
class Proposal:
    description: str
    marks: tuple[Mark, ...]
    previous_description: str = ""
    previous_marks: tuple[Mark, ...] = ()
    needs_maps: bool = False

    @classmethod
    def load(cls, p: dict) -> Proposal:
        def mark(row: dict) -> Mark:
            if type(row["insert"]) is not bool:
                raise ValueError("Invalid stop insertion flag")
            if place := row.get("place"):
                row = {**row, "place": Place(**{**place, "point": tuple(place["point"])})}
            result = Mark(**row)
            result.fields()
            return result

        if not isinstance(p, dict):
            raise ValueError("Invalid metadata proposal")
        needs_maps = p.get("needs_maps", False)
        if type(needs_maps) is not bool:
            raise ValueError("Invalid map coverage flag")
        return cls(
            p["description"],
            tuple(mark(m) for m in p["marks"]),
            p["previous_description"],
            tuple(mark(m) for m in p["previous_marks"]),
            needs_maps,
        )

    @property
    def stop_change(self) -> bool:
        return bool(self.marks or self.previous_marks)

    def select(self, fields: str) -> Proposal:
        if fields == "descriptions":
            return replace(self, marks=(), previous_marks=())
        if fields == "waypoints":
            return replace(self, description="", previous_description="")
        if fields != "all":
            raise ValueError("Invalid metadata fields")
        return self

    @classmethod
    def create(
        cls,
        detail: Detail,
        description: str,
        annotations: list[Annotation],
        links: dict[int, tuple[str, Highlight]],
        places: dict[int, Place] | None = None,
    ) -> Proposal:
        used = {s.reference for s in detail.stops}
        marks = [Mark(i, ref, item.name) for i, (ref, item) in links.items()]
        marks.extend(
            Mark(i, card.reference, card.name, place=card) for i, card in (places or {}).items()
        )
        n = 0
        for a in annotations:
            n += 1
            while f"cnw:{n}" in used:
                n += 1
            marks.append(Mark(a.index, f"cnw:{n}", a.name, a.description, _ICONS[a.category]))
        if (
            not detail.timeline_complete
            or not detail.path_digest
            or (description and detail.description)
            or len(marks) > MAX_STOPS
            or len({m.index for m in marks}) != len(marks)
            or not {m.index for m in marks} <= {s.index for s in eligible(detail)}
            or len({m.reference for m in marks} - used) != len(marks)
        ):
            raise ValueError("Cannot edit protected route metadata")
        return cls(description, tuple(sorted(marks, key=lambda x: x.index)))

    @property
    def links(self) -> int:
        return sum(m.reference.startswith("hlp:") for m in self.marks)

    @property
    def places(self) -> int:
        return sum(m.place is not None for m in self.marks)

    def update(self, body: dict, undo: bool) -> dict:
        updated = deepcopy(body)
        if self.description:
            before, after = self.previous_description, self.description
            if (updated.get("description") or "") != (after if undo else before):
                raise RuntimeError("Route description changed")
            updated["description"] = before if undo else after
        remove, add = (
            (self.marks, self.previous_marks) if undo else (self.previous_marks, self.marks)
        )
        for m in remove:
            (row,) = [p for p in updated["path"] if p["index"] == m.index]
            fields = m.fields()
            if {k: v for k, v in row.items() if k not in ("index", "location")} != fields:
                raise RuntimeError("Waypoint changed")
            for key in fields:
                del row[key]
            if m.insert:
                if not undo:
                    raise RuntimeError("Only rollback can remove a planner stop")
                vertices.join(updated, m.index)
        for m in add:
            if m.insert:
                vertices.split(updated, m.index)
            (row,) = [p for p in updated["path"] if p["index"] == m.index]
            if set(row) != {"index", "location"}:
                raise RuntimeError("Waypoint changed")
            row.update(m.fields())
        return updated


def _digest(body: dict) -> str:
    # HAL URLs can change. Compare all actual returned data, including elevation,
    # surface intervals, directions, segments and complete, ordered stop rows.
    def stripped(obj: dict) -> dict:
        return {k: v for k, v in obj.items() if k != "_links"}

    normalized = {**body, "description": body.get("description") or ""}
    data = json.loads(json.dumps(normalized, allow_nan=False), object_hook=stripped)
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def _edit_digest(body: dict) -> str:
    # Verify the title separately so a title-only undo can advance the revision.
    return _digest({**body, "name": ""})


def _planner_digest(body: dict) -> str:
    """Predict the full PUT response when Komoot converts milliseconds through seconds."""
    rows = body["_embedded"]["coordinates"]["items"]
    previous = 0
    converted = []
    for row in rows:
        t = row.get("t")
        if type(t) is not int or not previous <= t < 2**53 or (not converted and t != 0):
            return ""
        # Integer millisecond durations can lose one millisecond when the
        # planner serializes them. Accept only the exact predicted document.
        saved = int(t / 1000 * 1000)
        if saved not in (t, t - 1):
            return ""
        converted.append({**row, "t": saved})
        previous = t
    if converted == rows:
        return ""
    embedded = body["_embedded"]
    coordinates = {**embedded["coordinates"], "items": converted}
    return _edit_digest({**body, "_embedded": {**embedded, "coordinates": coordinates}})


def _untouched(detail: Detail, proposal: Proposal) -> str:
    """Compare protected timeline metadata without storing private notes in history."""
    edited = {m.index for m in (*proposal.marks, *proposal.previous_marks)}
    return _digest({"stops": [asdict(s) for s in detail.stops if s.index not in edited]})


def _check_preservation(detail: Detail, body: dict) -> None:
    for s, row in zip(detail.stops, body["path"], strict=True):
        if s.reference.startswith(("hlp:", "hls:", "hl:", "poi:")):
            continue
        if (
            s.name != (row.get("name") or "")
            or s.description != (row.get("description") or "")
            or s.category != row.get("category")
        ):
            raise RuntimeError("Cannot preserve waypoint data held only in the timeline")


@dataclass(frozen=True)
class Edit:
    proposal: Proposal
    before: str
    after: str
    gpx: str
    untouched: str
    remaining: dict | None = None
    planner_digest: str = ""

    def verified(self, cache: Cache, seq: int, after: Detail) -> None:
        residual = None
        if self.remaining:
            residual = dict(self.remaining)
            residual["untouched"] = _untouched(after, Proposal.load(residual["proposal"]))
        cache.state.verified_edit(
            seq, after.tour, residual, checkpoint=asdict(self), stops=after.stops
        )
        cache.put_detail(after)

    @classmethod
    def from_record(cls, action: Action) -> Edit:
        data = action.extra
        if not data:
            raise RuntimeError("Missing metadata checkpoint")
        try:
            return cls(
                Proposal.load(data["proposal"]),
                data["before"],
                data["after"],
                data["gpx"],
                data["untouched"],
                data["remaining"],
                data.get("planner_digest", ""),
            )
        except (KeyError, TypeError, ValueError) as exc:
            raise RuntimeError("Invalid metadata checkpoint") from exc

    def check(self, remote: WritePort, tour: Tour, undo: bool) -> tuple[Detail, Edit] | None:
        """Resolve uncertain responses by reading both representations, never replaying."""
        detail, body = remote.metadata(tour.id)
        actual = _edit_digest(body)
        if (
            replace(detail.tour, revision=tour.revision) != tour
            or body["name"] != tour.name
            or not detail.timeline_complete
            or geometry.fingerprint(remote.exact_track(tour.id)) != self.gpx
        ):
            raise RuntimeError("Route or GPX changed during enrichment")
        if _untouched(detail, self.proposal) != self.untouched:
            raise RuntimeError("Protected timeline entries changed")
        if actual == (self.after if undo else self.before) and detail.tour == tour:
            return None
        expected = self.before if undo else self.after
        if actual != expected and not (self.proposal.stop_change and actual == self.planner_digest):
            raise RuntimeError("Unexpected route change. Check the saved route in Komoot.")
        removed, added = (
            (self.proposal.marks, self.proposal.previous_marks)
            if undo
            else (self.proposal.previous_marks, self.proposal.marks)
        )
        available = {s.index for s in eligible(detail)}
        for mark in removed:
            if mark.insert and any(s.index == mark.index for s in detail.stops):
                raise RuntimeError("Inserted stop still present after rollback")
            if (
                not mark.insert
                and mark.index not in available
                and all(m.index != mark.index for m in added)
            ):
                raise RuntimeError("Removed waypoint still present in the timeline")
        for mark in added:
            (stop,) = [s for s in detail.stops if s.index == mark.index]
            if mark.place is not None:
                if (
                    stop.reference != mark.reference
                    or stop.name != mark.place.name
                    or stop.category != mark.place.category
                    or stop.poi_location != mark.place.point
                    or not fits(detail, stop, mark.place)
                ):
                    raise RuntimeError("Komoot did not confirm the intended native place")
                continue
            if (
                stop.reference != mark.reference
                or (mark.category is None and not _matches(mark, stop, detail, stop.highlight))
                or (
                    mark.category is not None
                    and (stop.name, stop.description, stop.category)
                    != (mark.name, mark.description, mark.category)
                )
            ):
                raise RuntimeError("Komoot did not confirm the expected timeline entry")
        # Pin future undo to the exact saved representation, even on recovery.
        confirmed = replace(self, planner_digest="")
        if actual != expected:
            if not undo:
                before = _edit_digest(self.proposal.update(body, True))
                confirmed = replace(confirmed, before=before, after=actual)
            elif self.remaining:
                rest = Proposal.load(self.remaining["proposal"])
                remaining = {
                    **self.remaining,
                    "before": _edit_digest(rest.update(body, True)),
                    "after": actual,
                }
                confirmed = replace(confirmed, remaining=remaining)
        return detail, confirmed


def _matches(mark: Mark, stop: Stop, detail: Detail, item: Highlight | None) -> bool:
    return (
        item is not None
        and item.name == mark.name
        and item.kind == "highlight_point"
        and item.point is not None
        and not item.flagged
        and not item.poor_quality
        and len(detail.track) == 1
        and geometry._distance(stop.location, item.point) <= 10
        and geometry._distance(detail.track[0][mark.index], item.point) <= 10
    )


def _verify_links(remote: WritePort, detail: Detail, proposal: Proposal) -> None:
    for m in proposal.marks:
        if m.category is not None:
            continue
        (stop,) = [s for s in detail.stops if s.index == m.index]
        if m.place is not None:
            m.fields()
            if (
                not isinstance(remote, PlacePort)
                or remote.place(m.reference) != m.place
                or not fits(detail, stop, m.place)
            ):
                raise RuntimeError("Native place moved or changed")
            continue
        item = remote.highlight(m.reference)
        if not _matches(m, stop, detail, item):
            raise RuntimeError("Highlight moved or changed")


def apply_edit(
    remote: WritePort,
    cache: Cache,
    detail: Detail,
    proposal: Proposal,
    original: Action | None = None,
) -> Detail:
    if cache.read_only:
        raise RuntimeError("Preview cannot edit Komoot")
    if proposal.stop_change and detail.repeated_stop_index:
        raise RuntimeError("Cannot change stops on a route with repeated planner indices")
    undo = original is not None
    tid = detail.tour.id
    fresh, body = remote.metadata(tid)
    if (
        fresh != detail
        or not fresh.timeline_complete
        or not fresh.tour.revision
        or not fresh.path_digest
        or not (proposal.description or proposal.stop_change)
    ):
        raise RuntimeError("Route changed or incomplete before enrichment")
    if not undo:
        projected = vertices.project(fresh, {m.index for m in proposal.marks if m.insert})
        editable = {s.index for s in eligible(projected)}
        if proposal.previous_marks or proposal.previous_description:
            owned = cache.state.ownership.last(tid)
            if (
                proposal.previous_description
                and proposal.previous_description != owned["description"]
            ):
                raise RuntimeError("Cannot replace an unowned route description")
            matched = matching_marks(owned, signature(fresh), fresh.stops)
            for mark in proposal.previous_marks:
                row = matched.get(mark.reference)
                if not row or mark != replace(Mark(**row), insert=False):
                    raise RuntimeError("Cannot replace an unowned waypoint")
                editable.add(mark.index)
        if not {m.index for m in proposal.marks} <= editable:
            raise RuntimeError("Protected waypoint")
        _verify_links(remote, projected, proposal)
    if proposal.stop_change:
        _check_preservation(fresh, body)
    untouched = _untouched(fresh, proposal)
    updated = proposal.update(body, undo)
    export = remote.exact_track(tid)
    if not geometry.matches_export(fresh.track, export):
        raise RuntimeError("GPX coordinates disagree with the saved route")
    gpx = geometry.fingerprint(export)
    source, target = _edit_digest(body), _edit_digest(updated)
    if original:
        base = Edit.from_record(original)
        full = base.proposal
        if (
            original.after != fresh.tour
            or signature(fresh) != original.signature
            or base.gpx != gpx
            or source != base.after
            or _untouched(fresh, full) != base.untouched
            or _edit_digest(full.update(body, True)) != base.before
        ):
            raise RuntimeError("Tour changed since enrichment")
        residual = None
        if full != proposal:
            if proposal not in (full.select("waypoints"), full.select("descriptions")):
                raise RuntimeError("Unexpected rollback selection")
            rest = full.select("descriptions" if proposal.stop_change else "waypoints")
            residual = asdict(replace(base, proposal=rest, after=target, remaining=None))
        edit = replace(
            base,
            proposal=proposal,
            untouched=untouched,
            before=target,
            after=source,
            remaining=residual,
        )
    else:
        edit = Edit(proposal, source, target, gpx, untouched)
    if proposal.stop_change:
        edit = replace(edit, planner_digest=_planner_digest(updated))
    # Komoot accepts stale If-Match tags. Check a fresh revision and the full
    # document immediately before the single send, even after GPX verification.
    last, raw = remote.metadata(tid)
    if last != fresh or _digest(raw) != _digest(body):
        raise RuntimeError("Route changed during enrichment checks")
    payload = updated if proposal.stop_change else {"description": updated["description"]}
    seq = cache.state.begin_edit(
        fresh.tour, signature(fresh), asdict(edit), original.seq if original else None
    )
    save_error = None
    try:
        remote.save_metadata(tid, payload)
    except (KomootTransportError, KomootRejectedEdit) as exc:
        # A missing or negative response still needs a full readback.
        save_error = exc
    result = edit.check(remote, fresh.tour, undo)
    if not result:
        if isinstance(save_error, KomootRejectedEdit):
            # Only an explicit rejection AND an exact match to the original
            # document, revision, timeline and GPX are conclusive.
            cache.state.finish(seq, "not applied")
        if save_error:
            raise save_error
        raise RuntimeError("Komoot did not confirm the edit")
    after, confirmed = result
    confirmed.verified(cache, seq, after)
    return after
