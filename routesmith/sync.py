"""Plan changes against a complete listing, then verify every remote write."""

from collections import Counter, defaultdict
from collections.abc import Callable
from dataclasses import dataclass, field, replace
from typing import Protocol
from uuid import uuid4

from . import geometry
from .ai import AI
from .claims import title_key
from .curation import Curator
from .annotations import propose
from .edits import Edit, Proposal, WritePort, apply_edit
from .state import Action
from .highlights import Discovery
from .quality import Quality, assess
from .safeguards import archive_deletion, purge_backups
from .library import signature
from .renames import batches
from .cache import Cache
from .enrichment import Enricher
from .models import Decision, Detail, Highlight, Point, Tour, Track
from .places import NativePlaces, PlacePort


class Remote(Protocol):
    def discover(self) -> list[Tour]: ...
    def detail(self, tour_id: int) -> Detail: ...
    def exact_track(self, tour_id: int) -> Track: ...
    def nearby(self, center: Point, sport: str) -> dict[str, Highlight]: ...
    def exists(self, tour_id: int) -> bool: ...
    def rename(self, tour_id: int, title: str) -> bool: ...
    def delete(self, tour_id: int) -> bool: ...


@dataclass
class Report:
    total: int = 0
    selected: int = 0
    renamed: int = 0
    deleted: int = 0
    similar: int = 0
    failed: int = 0
    skipped: int = 0
    run_id: str = ""
    restored: int = 0
    deferred: int = 0
    enriched: int = 0
    descriptions: int = 0
    waypoints: int = 0
    links: int = 0
    places: int = 0
    notes_restored: int = 0
    inserted: int = 0
    retired: int = 0
    quality: Quality | None = None
    recovered_edits: Counter[str] = field(default_factory=Counter)
    map_titles: set[int] = field(default_factory=set)
    map_notes: set[int] = field(default_factory=set)
    map_reason: str = ""

    @property
    def awaiting_maps(self) -> int:
        return len(self.map_titles | self.map_notes)


class Sync:
    def __init__(
        self,
        remote: Remote,
        cache: Cache,
        enricher: Enricher,
        ai: AI,
        log: Callable[[str], None] = print,
        *,
        on_progress: Callable[[str], None] = lambda _: None,
    ):
        self.remote, self.cache = remote, cache
        self.enricher, self.ai, self.log = enricher, ai, log
        self.report = Report()
        self.on_progress = on_progress
        self.problems: list[str] = []
        self.previous: dict[int, Detail] = {}
        self.decisions: dict[int, Decision] = {}
        self.renamed_details: dict[int, Detail] = {}
        self.held: set[int] = set()
        self.recovered_undo: set[int] = set()

    def _error(self, label: str, exc: Exception) -> None:
        self.report.failed += 1
        # The provider adapters translate upstream errors to safe messages.
        reason = str(exc) if isinstance(exc, RuntimeError) else type(exc).__name__
        message = f"Failed {label} · {reason}"
        self.problems.append(message)
        self.log(message)

    @property
    def writer(self) -> WritePort:
        if not isinstance(self.remote, WritePort):
            raise RuntimeError("Komoot metadata updates are unavailable")
        return self.remote

    def _recover_edit(self, record: Action, library: dict[int, Tour]) -> None:
        tid = record.tour_id
        if tid not in library:
            if self.remote.exists(tid):
                raise RuntimeError(f"Unresolved enrichment of {tid}. Check the saved route.")
            self.cache.state.finish(record.seq, "removed")
            return
        try:
            edit = Edit.from_record(record)
            observed = edit.check(self.writer, record.before, record.operation == "unenrich")
        except Exception as exc:
            raise RuntimeError(f"Unresolved enrichment of {tid}. Check the saved route.") from exc
        if observed is not None:
            result, confirmed = observed
            if (
                not library[tid].matches_detail(result.tour)
                or signature(result) != record.signature
            ):
                raise RuntimeError(f"Route {tid} changed during reconciliation")
            confirmed.verified(self.cache, record.seq, result)
            if record.operation == "unenrich":
                self.recovered_undo.add(tid)
            else:
                self.report.recovered_edits[record.run_id] += 1
            self.log(f"Reconciled {record.operation} {tid} · verified")
        else:
            self.cache.state.finish(record.seq, "not applied")
            if record.operation == "enrich":
                self.held.add(tid)
                self.report.deferred += 1
                self.log(f"Defer {tid} · previous metadata edit was not applied")

    def _reconcile(self, library: dict[int, Tour]) -> None:
        # No request was attempted for planned rows. Rebuild the graph from
        # live titles and their durable owners, even after a partial cycle.
        for planned in self.cache.state.planned():
            if planned.operation == "rename":
                self.cache.state.finish(planned.seq, "superseded")
        for record in self.cache.state.pending():
            tid = record.tour_id
            if record.operation in ("enrich", "unenrich"):
                try:
                    self._recover_edit(record, library)
                except Exception as exc:
                    self.held.add(tid)
                    self._error(f"unresolved enrichment of {tid}", exc)
                continue
            # A timeout may have happened after a successful update. Never replay a
            # journal entry. Replan only from the verified current library.
            if tid not in library or record.operation == "delete":
                exists = self.remote.exists(tid)
                if exists != (tid in library):
                    raise RuntimeError(
                        f"Unresolved {record.operation} of {tid}. Refresh the library."
                    )
                applied = not exists and record.keeper in library
                if not exists and not applied:
                    self.log(f"Tour {tid} no longer present. Discarding obsolete operation.")
            else:
                detail = self.remote.detail(tid)
                if not library[tid].matches_detail(detail.tour):
                    raise RuntimeError(f"Unresolved rename of {tid}. Refresh the library.")
                if detail.tour.visibility != record.before.visibility:
                    self.cache.state.finish(record.seq, "visibility conflict")
                    raise RuntimeError(f"Visibility changed while renaming {tid}. Check the tour.")
                if not self.cache.state.preserved(record.seq, detail):
                    self.held.add(tid)
                    self._error(
                        f"rename of {tid}",
                        RuntimeError(
                            "Cannot verify route metadata after rename. Check the saved route."
                        ),
                    )
                    continue
                proposal = record.proposal
                applied = False
                if (
                    proposal
                    and detail.tour.name == proposal.title
                    and signature(detail) == record.signature
                ):
                    self.cache.state.verified(
                        record.seq,
                        detail.tour,
                        record.signature,
                        proposal,
                    )
                    if record.operation == "rollback":
                        self.recovered_undo.add(tid)
                    self.cache.discard(tid)
                    self.cache.put_detail(detail)
                    self.log(f"Reconciled {record.operation} {tid} · verified")
                    continue
                self.cache.put_detail(detail)
            status = "verified" if applied else "superseded"
            if (
                record.operation == "rollback"
                and tid in library
                and library[tid].matches_detail(record.before)
            ):
                status = "planned"
            self.cache.state.finish(record.seq, status)
            self.log(f"Reconciled {record.operation} {tid} · {status}")

    def _details(self, library: dict[int, Tour], force: bool) -> dict[int, Detail]:
        result = {}
        for tid, tour in library.items():
            try:
                cached = None if force else self.cache.get_detail(tour)
                detail = cached or self.remote.detail(tid)
                if not tour.matches_detail(detail.tour):
                    raise RuntimeError("Tour changed during discovery")
                if cached is None:
                    geometry.validate(detail.track)
                    if previous := self.cache.get_detail(tour, previous=True):
                        self.previous[tid] = previous
                    self.cache.put_detail(detail)
                result[tid] = detail
            except Exception as exc:
                self._error(f"analysis of {tid}", exc)
        return result

    def _deletions(self, details: dict[int, Detail], selected: set[int]) -> dict[int, int]:
        """Embedded coordinates have no GPX segment boundaries. Split groups by exact GPX."""
        groups: dict[int, list[int]] = defaultdict(list)
        for tid, keeper in geometry.duplicates(list(details.values())).items():
            groups[keeper].append(tid)
        result = {}
        for highest, members in groups.items():
            if self.held.intersection([highest, *members]) or not selected.intersection(members):
                continue
            try:
                by_gpx: dict[str, int] = {}
                matches = {}
                for tid in sorted([highest, *members], reverse=True):
                    key = geometry.fingerprint(self.remote.exact_track(tid))
                    keeper = by_gpx.setdefault(key, tid)
                    if tid != keeper and tid in selected:
                        matches[tid] = keeper
                    elif tid != highest and tid == keeper:
                        self.log(f"Retain {tid} and {highest} · distinct GPX geometry or segments")
                        self.report.similar += 1
                result.update(matches)
            except Exception as exc:
                self._error(f"GPX verification for group {highest}", exc)
        return result

    def _delete(self, loser: Detail, keeper: Detail) -> None:
        tid, keep = loser.tour.id, keeper.tour.id
        # Both independent representations must still agree. No tolerance,
        # resampling, transitive grouping, or AI output enters this decision.
        export = self.remote.exact_track(tid)
        if tid >= keep or export != self.remote.exact_track(keep):
            raise RuntimeError("GPX changed before deletion")
        fresh = self.remote.detail(tid)
        other = self.remote.detail(keep)
        expected = signature(loser)
        if (
            fresh != loser
            or other != keeper
            or signature(fresh) != expected
            or signature(other) != expected
            or fresh.track != other.track
            or not geometry.matches_export(fresh.track, export)
            or geometry.duplicates([fresh, other]) != {tid: keep}
        ):
            raise RuntimeError("Duplicate no longer matches the retained tour")
        archive_deletion(self.cache, fresh, other, export)
        seq = self.cache.state.begin_delete(fresh.tour, expected, keeper=keep)
        if self.remote.delete(tid) is not True:
            raise RuntimeError("Deletion unconfirmed. Verify on next sync.")
        if self.remote.exists(tid) or not self.remote.exists(keep):
            raise RuntimeError("Deletion readback failed. Verify on next sync.")
        self.cache.state.finish(seq, "verified")

    def _rename(self, detail: Detail, proposal: Decision, seq: int) -> None:
        tid = detail.tour.id
        expected = signature(detail)
        fresh = self.remote.detail(tid)
        if fresh != detail or signature(fresh) != expected:
            raise RuntimeError("Route or title changed before rename")
        self.cache.state.guard_rename(seq, fresh)
        if self.remote.rename(tid, proposal.title) is not True:
            raise RuntimeError("Rename unconfirmed. Verify on next sync.")
        after = self.remote.detail(tid)
        if (
            after.tour.id != tid
            or after.tour.name != proposal.title
            or replace(after.tour, revision=fresh.tour.revision, name=fresh.tour.name) != fresh.tour
            or replace(after, tour=fresh.tour) != fresh
            or signature(after) != expected
        ):
            raise RuntimeError("Rename readback failed. Verify on next sync.")
        self.cache.state.verified(seq, after.tour, expected, proposal)
        self.cache.discard(tid)
        self.cache.put_detail(after)
        self.renamed_details[tid] = after

    def _apply(
        self,
        library: dict[int, Tour],
        details: dict[int, Detail],
        proposals: dict[int, Decision],
        removals: dict[int, int],
        undo: dict[int, int] | None = None,
        *,
        check_inventory: bool = False,
    ) -> Report:
        report = self.report
        if not (removals or proposals or check_inventory):
            return report
        if not self.cache.read_only:
            refreshed = self.remote.discover()
            if len(refreshed) != len(library) or {t.id: t for t in refreshed} != library:
                raise RuntimeError(
                    "Komoot library changed during planning. Retry with a fresh listing."
                )
        active = library.copy()
        for tid, keeper in removals.items():
            try:
                if not self.cache.read_only:
                    self._delete(details[tid], details[keeper])
                report.deleted += 1
                active.pop(tid)
            except Exception as exc:
                self.cache.invalidate(tid, keeper)
                self._error(f"deletion of {tid}", exc)
        groups, deferred = batches(active, proposals)
        report.deferred += len(deferred)
        for i in sorted(deferred):
            self.log(f"Defer {i} · another retained tour still holds this title")
        for group in groups:
            label = "Restore" if undo else "Rename"
            for i in group:
                self.log(f"{label} {i} · {library[i].name} → {proposals[i].title}")
            if self.cache.read_only:
                if undo:
                    report.restored += len(group)
                else:
                    report.renamed += len(group)
                continue
            # Recheck the entire group before the first change in a cycle.
            if len(group) > 1:
                try:
                    if any(self.remote.detail(i) != details[i] for i in group):
                        raise RuntimeError("A tour changed in this rename group")
                except Exception as exc:
                    self.cache.invalidate(*group)
                    self._error("dependent titles", exc)
                    report.deferred += len(group) - 1
                    continue
            seqs = self.cache.state.plan(
                [
                    (
                        details[i].tour,
                        signature(details[i]),
                        proposals[i],
                        undo[i] if undo else None,
                    )
                    for i in group
                ]
            )
            for index, i in enumerate(group):
                try:
                    self._rename(details[i], proposals[i], seqs[i])
                    if undo:
                        report.restored += 1
                    else:
                        report.renamed += 1
                except Exception as exc:
                    self.cache.invalidate(i)
                    self._error(f"rename of {i}", exc)
                    report.deferred += len(group) - index - 1
                    break
        return report

    def _rollback(self, run_id: str, library: dict[int, Tour]) -> Report:
        self.on_progress("Restoring saved changes…")
        batch, _, scope = run_id.partition(":")
        scope = scope or "all"
        if scope not in ("titles", "descriptions", "waypoints", "all"):
            raise ValueError("Expected titles, descriptions or waypoints after the batch ID")
        all_records = self.cache.state.reversible(batch)
        if scope == "titles":
            all_records = [r for r in all_records if r.operation == "rename"]
        elif scope != "all":
            all_records = [
                r
                for r in all_records
                if r.operation == "enrich"
                and (
                    Edit.from_record(r).proposal.description
                    if scope == "descriptions"
                    else Edit.from_record(r).proposal.stop_change
                )
            ]
        if not all_records and not self.cache.state.rollback_intent():
            raise RuntimeError("No outstanding changes for the selected fields")
        remaining = {r.tour_id for r in all_records}
        self.report.selected = len(remaining | self.recovered_undo)
        self.report.skipped += len(self.recovered_undo - remaining)
        edits = [r for r in all_records if r.operation == "enrich"]
        if all_records and not self.cache.read_only:
            self.cache.state.track_rollback(
                all_records[0].run_id + (":" + scope if scope != "all" else "")
            )
        for record in edits:
            tid = record.tour_id
            if tid in self.held:
                continue
            if (
                tid not in library
                or not record.after
                or not record.after.revision
                or not library[tid].matches_detail(record.after)
            ):
                self.report.skipped += 1
                self.log(f"Skip {tid} · missing or edited since enrichment")
                continue
            try:
                current = self.remote.detail(tid)
                if current.tour != record.after or signature(current) != record.signature:
                    raise RuntimeError("Edited since enrichment")
                edit = Edit.from_record(record)
                change = edit.proposal.select(scope)
                self.log(
                    f"Restore {tid} · "
                    + ("previous description and stops" if scope == "all" else scope)
                )
                if not self.cache.read_only:
                    restored = apply_edit(self.writer, self.cache, current, change, record)
                    library[tid] = restored.tour
                self.report.notes_restored += 1
            except Exception as exc:
                self._error(f"enrichment rollback for {tid}", exc)
                # A failed readback must not be followed by a rename on the same batch.
                return self.report
        records = [r for r in all_records if r.operation == "rename"]
        if not records:
            return self.report
        if edits and not self.cache.read_only:
            # verified_edit advances matching rename snapshots to their new revision.
            records = [
                r for r in self.cache.state.reversible(records[0].run_id) if r.operation == "rename"
            ]
        targets = Counter(title_key(r.before.name) for r in records)
        proposals = {}
        details = {}
        undo = {}
        for r in records:
            tid = r.tour_id
            if tid in self.held:
                continue
            if targets[title_key(r.before.name)] > 1:
                self.log(f"Skip {tid} · original title conflicts with another restoration")
                self.report.skipped += 1
                continue
            try:
                if (
                    tid not in library
                    or not r.after
                    or not r.after.revision
                    or not library[tid].matches_detail(r.after)
                ):
                    self.report.skipped += 1
                    self.log(f"Skip {tid} · missing or edited since rename")
                    continue
                detail = self.remote.detail(tid)
                if detail.tour != r.after or signature(detail) != r.signature:
                    self.report.skipped += 1
                    self.log(f"Skip {tid} · tour changed after rename")
                    continue
                proposals[tid] = Decision(
                    r.before.name, f"Restored from {r.run_id}", (), protected=True
                )
                details[tid] = detail
                undo[tid] = r.seq
            except Exception as exc:
                self._error(f"rollback check for {tid}", exc)
        return self._apply(library, details, proposals, {}, undo)

    def _plan_edits(
        self, survivors: dict[int, Detail], targets: set[int], force: bool
    ) -> dict[int, Proposal]:
        result = {}
        library = list(survivors.values())
        discovery = Discovery(self.cache, self.remote.nearby, self.log)
        native = (
            NativePlaces(self.cache, self.remote) if isinstance(self.remote, PlacePort) else None
        )
        self.enricher.prepare_library(library, allow_insert=True)
        for tid in sorted(targets - self.held):
            detail = survivors[tid]
            decision = self.decisions.get(tid)
            retitled = bool(
                decision and not decision.protected and decision.title != detail.tour.name
            )
            if not force and not self.cache.state.ownership.due(
                tid, signature(detail), retitled=retitled
            ):
                continue
            if detail.path_digest and not detail.timeline_complete:
                self.log(f"Skip enrichment {tid} · incomplete or ambiguous timeline")
                continue
            try:
                # Some tours already have enough Highlights to skip the map lookup.
                self.enricher.last_error = ""
                edit = propose(
                    detail,
                    library,
                    self.enricher,
                    self.ai,
                    force=force,
                    rewrite=retitled or self.cache.state.ownership.needs_rewrite(tid),
                    discovery=discovery,
                    native=native,
                    title_evidence=decision.evidence if decision and not decision.protected else (),
                )
                if self.enricher.last_error:
                    self.report.map_notes.add(tid)
                    self.report.map_reason = self.report.map_reason or self.enricher.last_error
                if not edit:
                    if (
                        not self.enricher.last_error
                        and detail.timeline_complete
                        and detail.path_digest
                    ):
                        self.cache.state.ownership.checked(
                            tid, signature(detail), stops=detail.stops
                        )
                    continue
                result[tid] = edit
                self.log(f"Enrich {tid} · {detail.tour.name}")
                if edit.description:
                    self.log(f"  Description · {edit.description}")
                for old in edit.previous_marks:
                    if not any(m.index == old.index for m in edit.marks):
                        self.log(f"  Retire generated label · {old.name}")
                for m in edit.marks:
                    if m.insert:
                        self.log(f"  New stop · saved coordinate {m.index}")
                    if m.place:
                        self.log(f"  Native place · {m.name}")
                    elif m.category is None:
                        self.log(f"  Highlight · {m.name}")
                    else:
                        suffix = f" · {m.description}" if m.description else ""
                        self.log(f"  Waypoint · {m.name}{suffix}")
            except Exception as exc:
                self._error(f"enrichment plan for {tid}", exc)
        return result

    def _apply_edits(
        self, edits: dict[int, Proposal], survivors: dict[int, Detail], renames: dict[int, Decision]
    ) -> None:
        # A full planner save can halt the batch. Finish independent description
        # patches first, keeping the planned order within each group.
        ordered = sorted(edits.items(), key=lambda item: item[1].stop_change)
        for index, (tid, edit) in enumerate(ordered):
            detail = survivors[tid]
            try:
                if not self.cache.read_only:
                    if tid in renames:
                        after = self.renamed_details.get(tid)
                        if after is None:
                            self.report.deferred += 1
                            continue
                        if replace(after, tour=detail.tour) != detail:
                            raise RuntimeError("Route metadata changed during rename")
                        detail = after
                    self.on_progress(f"Saving tour {index + 1} of {len(ordered)}…")
                    apply_edit(self.writer, self.cache, detail, edit)
                if tid in self.decisions and tid not in renames:
                    self.report.skipped -= 1
                self.report.enriched += 1
                self.report.descriptions += bool(edit.description)
                self.report.links += edit.links
                self.report.places += edit.places
                self.report.inserted += sum(m.insert for m in edit.marks)
                self.report.retired += len(
                    {m.index for m in edit.previous_marks} - {m.index for m in edit.marks}
                )
                self.report.waypoints += len(edit.marks) - edit.links - edit.places
            except Exception as exc:
                self.cache.invalidate(tid)
                self._error(f"enrichment of {tid}", exc)
                if any(r.tour_id == tid for r in self.cache.state.pending()):
                    self.report.deferred += len(edits) - index - 1
                    self.log("Stopping metadata edits until the pending write is verified.")
                    return

    def run(
        self, *, force: bool = False, limit: int | None = None, rollback: str | None = None
    ) -> Report:
        self.problems = []
        if rollback is not None and (force or limit is not None):
            raise ValueError("Cannot undo a batch during a limited or forced sync")
        self.previous = {}
        self.decisions = {}
        self.renamed_details = {}
        self.held = set()
        self.recovered_undo = set()
        if limit is not None and limit < 1:
            raise ValueError("Expected a positive limit")
        self.on_progress("Loading planned tours from Komoot…")
        tours = self.remote.discover()
        library = {t.id: t for t in tours}
        if len(library) != len(tours):
            raise RuntimeError("Repeated tour ID in discovery")
        selected = set(list(library)[:limit])
        self.cache.state.run_id = uuid4().hex[:16]
        report = self.report = Report(
            total=len(library), selected=len(selected), run_id=self.cache.state.run_id
        )
        self.on_progress(f"Checking {report.total} planned tour{'s' if report.total != 1 else ''}…")
        purge_backups(self.cache)
        self._reconcile(library)
        selected.difference_update(self.held)
        interrupted = self.cache.state.interrupted_undo()
        intent = self.cache.state.rollback_intent()
        if interrupted or intent:
            original = intent or next(iter(interrupted.values()))
            scoped_last = "last:" + original.partition(":")[2] if ":" in original else "last"
            if force or limit is not None or rollback not in (None, "last", scoped_last, original):
                raise RuntimeError(f"Unfinished rollback. Resume with routesmith undo {original}")
            self.log(f"Rechecking interrupted rollback of {original}")
            result = self._rollback(original, library)
            if not result.failed:
                self.cache.state.track_rollback(None)
                for seq in interrupted:
                    self.cache.state.finish(seq, "superseded")
            return result
        if rollback is not None:
            result = self._rollback(rollback, library)
            if not result.failed:
                self.cache.state.track_rollback(None)
            return result
        details = self._details(library, force)
        names = Counter(title_key(t.name) for t in tours)
        conflicts = sum(n > 1 for n in names.values())
        if conflicts:
            self.log(f"{conflicts} repeated title groups")
            for tour in tours:
                if tour.id in selected and names[title_key(tour.name)] > 1:
                    self.log(f"Repeated title {tour.id} · {tour.name}")

        if len(details) != len(library):
            self.log("Incomplete library analysis. No remote changes will be made.")
            report.skipped = len(selected.intersection(details))
            return report
        self.on_progress("Looking for exact duplicates…")
        for a, b, why in geometry.similar(list(details.values())):
            if a in selected or b in selected:
                report.similar += 1
                self.log(f"Retain {a} and {b} · {why}")
        removals = self._deletions(details, selected)
        for tid, keeper in removals.items():
            self.log(f"Delete {tid} · identical to newer {keeper}")
        survivors = {i: d for i, d in details.items() if i not in removals}
        self.on_progress("Choosing titles…")
        self.enricher.begin_sync()
        curator = Curator(self.cache, self.enricher, self.ai, self.log, self._error)
        self.decisions = curator.choose(
            survivors, self.previous, selected.difference(removals), force
        )
        report.map_titles.update(curator.waiting_for_maps)
        report.map_reason = next(iter(curator.waiting_for_maps.values()), "")
        unresolved = len(selected.difference(removals, self.decisions))
        if unresolved:
            subject = (
                "1 tour keeps its title"
                if unresolved == 1
                else f"{unresolved} tours keep their titles"
            )
            self.log(f"{subject} · the next regular sync will retry naming")
        proposals = {}
        for tid, decision in sorted(self.decisions.items()):
            if decision.title != library[tid].name:
                proposals[tid] = decision
            else:
                key = signature(details[tid])
                if self.cache.state.accepted(tid, key) != decision:
                    self.cache.accept(tid, key, decision)
                elif tid not in curator.waiting_for_maps and self.cache.draft(library[tid], key):
                    self.cache.discard(tid)
                report.skipped += 1
        self.on_progress("Finding useful stops…")
        edits = self._plan_edits(survivors, selected.difference(removals), force)
        report.quality = assess(
            list(survivors.values()), self.decisions, edits, families=curator.families
        )
        if not self.cache.read_only and (proposals or removals or edits):
            self.on_progress("Saving changes in Komoot…")
        self._apply(library, details, proposals, removals, check_inventory=bool(edits))
        self._apply_edits(edits, survivors, proposals)
        return report
