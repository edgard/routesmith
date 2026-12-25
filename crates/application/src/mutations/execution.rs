use super::*;
use crate::maintenance::{Checkpoint, Observation};
use provider::{Dispatcher, Readback};
use routesmith_adapters::komoot::transport::{Receipt, Request};

#[derive(PartialEq)]
enum Check {
    Preflight,
    Dispatch,
}

fn checkpoint(evidence: &Option<Checkpoint>) -> Result<&Checkpoint> {
    evidence
        .as_ref()
        .filter(|e| e.metadata.is_some())
        .ok_or_else(|| STALE.into())
}

// An inverse refers to the source operation's latest verified cursor, not
// necessarily its first successful save. Recheck the link after a crash too.
fn inverse_source<'a>(
    j: &'a Journal,
    source: &str,
    before: &Route,
    metadata: Option<[u8; 32]>,
) -> Result<&'a Checkpoint> {
    let source = j.ops.get(source).ok_or(STALE)?;
    if source.verified_metadata.is_none()
        || source.cursor.as_ref() != Some(before)
        || metadata.is_none()
        || source.cursor_metadata != metadata
    {
        return Err(STALE.into());
    }
    checkpoint(&source.before_evidence)
}

fn request(
    provider: &Readback,
    j: &mut Journal,
    account: &str,
    id: &str,
    check: Check,
) -> Result<Request> {
    let op = j.ops.get(id).ok_or(STALE)?;
    let before = provider.inspect(&op.before)?;
    let metadata = before.metadata()?;
    // Bind dispatch and any resumed preflight to the full inspection, even
    // when the planner was unavailable and the provider reuses a revision.
    let recheck = check == Check::Dispatch || op.before_evidence.is_some();
    if recheck {
        let evidence = checkpoint(&op.before_evidence)?;
        if evidence.metadata != Some(metadata) || evidence.planner != before.planner {
            return Err(STALE.into());
        }
    }
    let mut keeper_evidence = None;
    let request = match &op.intent {
        Intent::Edit {
            desired,
            inverse_of,
        } => {
            let original = if let Some(source) = inverse_of {
                inverse_source(j, source, &op.before, Some(metadata))?
                    .planner
                    .as_ref()
            } else {
                provider.recheck_highlights(&op.before, desired)?;
                None
            };
            match provider {
                #[cfg(feature = "synthetic")]
                Readback::Offline(_) => Request::fixture_edit(account, &before, desired, original)?,
                Readback::Connected(_) => Request::edit(account, &before, desired, original)?,
            }
        }
        Intent::Remove { keeper } => {
            let retained = provider.inspect(keeper)?;
            let request = Request::remove(account, &before, &retained)?;
            keeper_evidence = Some(Checkpoint {
                metadata: Some(retained.metadata()?),
                planner: retained.planner,
            });
            if recheck && op.keeper_evidence != keeper_evidence {
                return Err(STALE.into());
            }
            request
        }
    };
    if check == Check::Preflight {
        let op = j.ops.get_mut(id).ok_or(STALE)?;
        op.before_evidence = Some(Checkpoint {
            metadata: Some(metadata),
            planner: before.planner,
        });
        op.planner_after = request.expected_planner().cloned();
        op.keeper_evidence = keeper_evidence;
    }
    Ok(request)
}

// A group may include several removals sharing a keeper, followed by a
// separately authorized edit of that keeper. Require a single starting state
// for it across the whole group before the first irreversible request.
fn check_group(j: &Journal, ids: &[String]) -> Result<()> {
    let mut checkpoints = BTreeMap::new();
    for id in ids {
        let op = j.ops.get(id).ok_or(STALE)?;
        let mut check = |route, evidence| {
            if checkpoints
                .insert(route, evidence)
                .is_some_and(|prior| prior != evidence)
            {
                return Err(STALE.to_owned());
            }
            Ok(())
        };
        check(&op.before.id, checkpoint(&op.before_evidence)?)?;
        if let Intent::Remove { keeper } = &op.intent {
            check(&keeper.id, checkpoint(&op.keeper_evidence)?)?;
        }
    }
    Ok(())
}

fn verify(
    provider: &Readback,
    j: &Journal,
    id: &str,
    observed: &[Route],
) -> Result<Option<[u8; 32]>> {
    let op = j.ops.get(id).ok_or(STALE)?;
    let before = checkpoint(&op.before_evidence)?;
    match &op.intent {
        Intent::Edit {
            desired,
            inverse_of,
        } => {
            if let Some(source) = inverse_of {
                inverse_source(j, source, &op.before, before.metadata)?;
            }
            let actual = current(observed, &op.before.id).ok_or(STALE)?;
            let checked = provider.inspect(actual)?;
            let digest = checked.metadata()?;
            // Only a verified stop replacement may change the document.
            // Persist its actual readback as the next restore baseline.
            let replacing = actual != &op.before && desired.stops != op.before.stops;
            if !replacing && Some(digest) != before.metadata {
                return Err(STALE.into());
            }
            if let Some(expected) = if replacing {
                &op.planner_after
            } else {
                &before.planner
            } {
                expected.verify(
                    checked.planner.as_ref().ok_or(STALE)?,
                    actual,
                    &checked.export,
                )?;
            } else if replacing || checked.planner.is_some() {
                return Err(STALE.into());
            }
            Ok(Some(digest))
        }
        Intent::Remove { keeper } => {
            let evidence = checkpoint(&op.keeper_evidence)?;
            let retained = provider.inspect(keeper)?;
            if current(observed, &keeper.id) != Some(keeper)
                || retained.planner != evidence.planner
                || Some(retained.metadata()?) != evidence.metadata
            {
                return Err(STALE.into());
            }
            if let Some(copy) = current(observed, &op.before.id) {
                let inspected = provider.inspect(copy)?;
                if copy != &op.before
                    || inspected.planner != before.planner
                    || Some(inspected.metadata()?) != before.metadata
                {
                    return Err(STALE.into());
                }
            }
            Ok(None)
        }
    }
}

fn affected(op: &Operation) -> impl Iterator<Item = &str> {
    let keeper = match &op.intent {
        Intent::Remove { keeper } => Some(keeper.id.as_str()),
        Intent::Edit { .. } => None,
    };
    std::iter::once(op.before.id.as_str()).chain(keeper)
}

fn same_remainder(before: &[Route], after: &[Route], id: &str) -> bool {
    before
        .iter()
        .filter(|r| r.id != id)
        .eq(after.iter().filter(|r| r.id != id))
}

fn stop(plan: &mut Plan, s: &Snapshot, remaining: &[String]) -> Result<()> {
    if plan.run.parent.is_some() {
        plan.journal.pause(&s.account, &plan.run.id)?;
        plan.run.status = "paused".into();
    } else {
        for id in remaining {
            let op = plan.journal.ops.get_mut(id).ok_or(STALE)?;
            if op.state == State::Prepared {
                op.state = State::Skipped;
            }
        }
        plan.run.status = "stopped".into();
    }
    Ok(())
}

#[cfg(feature = "synthetic")]
pub fn execute(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    plan: Plan,
    canceled: impl Fn() -> bool,
    progress: impl Fn(usize, usize),
    usage: &Run,
) -> Result<Run> {
    execute_with_events(
        store,
        writer,
        s,
        plan,
        canceled,
        |phase, done, total| {
            if matches!(phase, "Preflight" | "Verification") {
                progress(done, total)
            }
        },
        usage,
    )
}

pub fn execute_with_events(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    plan: Plan,
    canceled: impl Fn() -> bool,
    progress: impl Fn(&str, usize, usize),
    usage: &Run,
) -> Result<Run> {
    execute_reporting(
        store,
        writer,
        s,
        plan,
        canceled,
        |phase, done, total, _| progress(phase, done, total),
        usage,
    )
}

pub(crate) fn execute_reporting(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    mut plan: Plan,
    canceled: impl Fn() -> bool,
    send: impl Fn(&str, usize, usize, Option<crate::ReviewProgress>),
    usage: &Run,
) -> Result<Run> {
    let live = ensure_fresh(store, s)?;
    if binding(s, &live)? != plan.binding {
        return Err(STALE.into());
    }
    let total = plan.ids.len();
    let mut counts = (plan.run.source == "Review").then(|| crate::ReviewProgress {
        waiting: total,
        ..Default::default()
    });
    let progress = |phase: &str, done: usize, counts: &Option<crate::ReviewProgress>| {
        send(phase, done, total, counts.clone())
    };
    progress("Checking inventory", 0, &counts);
    let mut dispatcher = Dispatcher::open(store, s)?;
    let mut interrupted = canceled();
    let mut verified = if interrupted {
        s.inventory.routes.clone()
    } else {
        dispatcher.reader().routes(&s.inventory.routes, &[])?
    };
    if verified != s.inventory.routes {
        return Err(STALE.into());
    }
    if !plan.automatic && store.policy(&s.account)? != s.policy {
        return Err(STALE.into());
    }
    if plan.run.parent.is_none() {
        history::apply_usage(&mut plan.run, usage);
    }
    // Validate the entire candidate set before even the first deletion. A
    // missing provider or an invalid split cannot cause a partial launch.
    for id in &plan.ids {
        if interrupted || canceled() {
            interrupted = true;
            break;
        }
        request(
            dispatcher.reader(),
            &mut plan.journal,
            &s.account,
            id,
            Check::Preflight,
        )?;
    }
    if interrupted || canceled() {
        let pending = std::mem::take(&mut plan.ids);
        stop(&mut plan, s, &pending)?;
        plan.run.message = "Stopped before dispatch. No changes were sent.".into();
        return history::publish(
            store,
            writer,
            s,
            &mut plan.journal,
            plan.run,
            &verified,
            &plan.skipped,
        );
    }
    check_group(&plan.journal, &plan.ids)?;
    let mut pending = std::mem::take(&mut plan.ids);
    let mut confirmed = 0;
    let mut reasons = vec![];
    let mut opening = plan.run.clone();
    // On interruption the private checkpoint can be newer than History.
    // Always offer read-only reconciliation before Resume or End. Only a
    // verified pause can advertise the approved, still-unissued remainder.
    opening.status = "unresolved".into();
    history::publish(
        store,
        writer,
        s,
        &mut plan.journal,
        opening,
        &verified,
        &plan.skipped,
    )?;
    progress("Preflight", 0, &counts);
    while !pending.is_empty() {
        if canceled() {
            stop(&mut plan, s, &pending)?;
            break;
        }
        let fresh = dispatcher.reader().routes(&verified, &[])?;
        if fresh != verified || store.read_account()?.as_ref() != Some(&s.account) {
            stop(&mut plan, s, &pending)?;
            reasons.push(STALE.to_owned());
            break;
        }
        let Some(index) = pending.iter().position(|id| {
            plan.journal
                .preflight(&s.account, id, &fresh, &s.organization)
                .is_ok()
        }) else {
            if let Some(c) = &mut counts {
                c.skipped += pending.len();
                c.waiting -= pending.len();
            }
            for id in pending.drain(..) {
                let reason = plan
                    .journal
                    .preflight(&s.account, &id, &fresh, &s.organization)
                    .unwrap_err();
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
                plan.journal.ops.get_mut(&id).ok_or(STALE)?.state = State::Skipped;
            }
            if counts.is_some() {
                progress("Blocked changes", confirmed, &counts);
            }
            if plan.run.parent.is_some() {
                plan.journal.end_remaining(&s.account, &plan.run.id)?;
            }
            break;
        };
        let id = pending.remove(index);
        let deletion = matches!(plan.journal.ops[&id].intent, Intent::Remove { .. });
        progress(
            if deletion {
                "Checking both tracks"
            } else {
                "Saving"
            },
            confirmed,
            &counts,
        );
        let req = request(
            dispatcher.reader(),
            &mut plan.journal,
            &s.account,
            &id,
            Check::Dispatch,
        )?;
        let prepared = dispatcher.stage(req);
        if canceled() {
            pending.insert(index, id);
            stop(&mut plan, s, &pending)?;
            break;
        }
        // The journal now contains the complete immutable before/after
        // evidence (including both tours for a deletion) before handoff.
        plan.journal
            .dispatch(writer, &s.account, &id, &fresh, &s.organization)?;
        // A stop can arrive while the journal is syncing to disk or the
        // deletion grant is being checked. Check again at the actual handoff.
        let issue =
            || (!canceled()).then(|| prepared.and_then(|request| dispatcher.submit(request)));
        let ticket = if deletion && plan.automatic {
            match writer.with_permission(&s.account, plan.revision, issue) {
                Ok(ticket) => ticket,
                Err(reason) => {
                    plan.journal.observe_with_metadata(
                        &s.account,
                        &id,
                        Observation::NeverSent,
                        &[],
                        None,
                    )?;
                    if store.policy(&s.account)? == s.policy {
                        // A storage failure is not equivalent to withdrawal.
                        // Withhold all other dispatch until evidence is safe.
                        plan.journal.persist(writer)?;
                        return Err(reason);
                    }
                    plan.journal.ops.get_mut(&id).ok_or(STALE)?.state = State::Skipped;
                    plan.journal.persist(writer)?;
                    reasons.push(reason);
                    continue;
                }
            }
        } else {
            issue()
        };
        let Some(ticket) = ticket else {
            // The staged request was dropped without polling the sender.
            // Only this unsent case can return to the resumable restore set.
            plan.journal.ops.get_mut(&id).ok_or(STALE)?.state = State::Prepared;
            pending.insert(index, id);
            stop(&mut plan, s, &pending)?;
            plan.journal.persist(writer)?;
            break;
        };
        let ticket = match ticket {
            Ok(ticket) => ticket,
            Err(reason) => {
                // Construction failed or the worker rejected handoff before
                // it accepted the request. Later failures use readback.
                plan.journal.observe_with_metadata(
                    &s.account,
                    &id,
                    Observation::NeverSent,
                    &[],
                    None,
                )?;
                plan.journal.persist(writer)?;
                if let Some(c) = &mut counts {
                    c.failed += 1;
                    c.waiting -= 1;
                    progress("Submission failed", confirmed, &counts);
                }
                reasons.push(reason);
                continue;
            }
        };
        if let Some(c) = &mut counts {
            c.in_flight = 1;
            c.waiting -= 1;
        }
        dispatcher.checkpoint(&mut plan.journal, writer)?;
        if deletion {
            progress("Removal sent", confirmed, &counts);
        }
        let receipt = ticket.wait();
        if receipt == Receipt::Rejected {
            // Readback can fail or be interrupted. Remember the rejection
            // first so later external edits cannot be credited to this run.
            plan.journal.observe_with_metadata(
                &s.account,
                &id,
                Observation::Rejected,
                &[],
                None,
            )?;
            plan.journal.persist(writer)?;
        }
        // Cancellation after handoff never skips verification. A failed
        // readback leaves the actual result unknown and the old cache intact.
        let op = &plan.journal.ops[&id];
        if counts.is_some() {
            progress("Checking saved route", confirmed, &counts);
        }
        let readback: Vec<_> = affected(op).collect();
        let observed = dispatcher
            .reader()
            .routes(&verified, &readback)
            .and_then(|rows| {
                verify(dispatcher.reader(), &plan.journal, &id, &rows).map(|digest| (rows, digest))
            });
        let event = match (&observed, receipt) {
            (_, Receipt::Rejected) => Observation::Rejected,
            (Err(_), _) | (_, Receipt::Uncertain) => Observation::TimedOut,
            _ => Observation::Readback,
        };
        let (rows, digest) = observed
            .as_ref()
            .map(|(rows, digest)| (rows.as_slice(), *digest))
            .unwrap_or_default();
        let status = plan
            .journal
            .observe_with_metadata(&s.account, &id, event, rows, digest)?;
        if status == State::Applied {
            progress("Committing checkpoint", confirmed, &counts);
        }
        plan.journal.persist(writer)?;
        if let Some(c) = &mut counts {
            c.in_flight = 0;
            match status {
                State::Applied => c.verified += 1,
                State::Pending => c.unresolved += 1,
                State::Unapplied => c.failed += 1,
                State::Skipped => c.skipped += 1,
                State::Prepared => return Err(STALE.into()),
            }
            if status != State::Applied {
                progress("Needs attention", confirmed, &counts);
            }
        }
        if status == State::Pending {
            if plan.run.parent.is_some() {
                plan.journal.pause(&s.account, &plan.run.id)?;
            }
            reasons.push("Check status in History before making further changes.".into());
            break;
        }
        let (observed, _) = observed?;
        if status == State::Unapplied {
            reasons.push("Komoot rejected a change. Independent readback verified that the original route was kept.".into());
        }
        let stable = same_remainder(&verified, &observed, &plan.journal.ops[&id].before.id);
        if status == State::Applied {
            confirmed += 1;
            verified = observed;
            progress("Verification", confirmed, &counts);
            if deletion {
                progress("Removal verified", confirmed, &counts);
            }
        }
        if !stable && !pending.is_empty() {
            stop(&mut plan, s, &pending)?;
            reasons.push(STALE.into());
            break;
        }
    }
    if plan.automatic && s.policy.enabled && store.policy(&s.account)?.revision != plan.revision {
        reasons.push(
            "Automatic deletion permission changed. Already sent removals were checked separately."
                .into(),
        );
    }
    if !reasons.is_empty() {
        plan.run.message = reasons.join(" ");
    }
    history::publish(
        store,
        writer,
        s,
        &mut plan.journal,
        plan.run,
        &verified,
        &plan.skipped,
    )
}

/// Readback never dispatches, including during interruption recovery.
pub fn resolve(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    run: &str,
    end: bool,
) -> Result<Run> {
    let mut j = ensure_fresh(store, s)?;
    let mut summary = s
        .history
        .iter()
        .find(|r| r.id == run)
        .cloned()
        .ok_or(STALE)?;
    let mut fresh = s.inventory.routes.clone();
    if !j.ops.values().any(|op| op.run == run) {
        // A newly approved restore registers its recovery action first.
        // Only this exact pre-dispatch state can lack operation records.
        // Require the original private checkpoints to still account for
        // every prepared field. Unexplained missing evidence stays blocked.
        let parent = summary.parent.as_deref().ok_or(STALE)?;
        if end
            || summary.status != "unresolved"
            || summary.source != "Restore"
            || j.restore_status().is_some()
            || !summary.changes.iter().any(|c| c.status == "prepared")
            || !summary.changes.iter().all(|c| {
                c.status == "skipped"
                    || (c.status == "prepared"
                        && j.ops.values().any(|op| {
                            op.run == parent
                                && op.state == State::Applied
                                && op.before.id == c.id
                                && op.remaining.iter().any(|f| history::label(*f) == c.field)
                        }))
            })
        {
            return Err(STALE.into());
        }
        let mut skipped = std::mem::take(&mut summary.changes);
        for row in skipped.iter_mut().filter(|row| row.status == "prepared") {
            row.status = "skipped".into();
            row.after.clear();
        }
        summary.status = "stopped".into();
        summary.message = "Restore interrupted before dispatch. No changes were sent. Review the original run to start a new restore.".into();
        return history::publish(store, writer, s, &mut j, summary, &fresh, &skipped);
    }
    let already_ended = end
        && summary.status == "paused"
        && summary.parent.is_some()
        && j.restore_status().is_none()
        && j.ops
            .values()
            .filter(|op| op.run == run)
            .all(|op| !matches!(op.state, State::Pending | State::Prepared));
    summary.message.clear();
    summary.status.clear();
    if end {
        // End may have committed the release before the paused projection
        // was replaced. A repeated End then only repairs the summary.
        if !already_ended {
            j.end_remaining(&s.account, run)?;
        }
        summary.status = "stopped".into();
    } else {
        let provider = Readback::open(store, s)?;
        let affected_ids: Vec<_> = j
            .ops
            .values()
            .filter(|op| op.run == run)
            .flat_map(affected)
            .collect();
        let observed = provider.routes(&fresh, &affected_ids)?;
        let pending: Vec<_> = j
            .ops
            .iter()
            .filter(|(_, op)| op.run == run && op.state == State::Pending)
            .map(|(id, _)| id.clone())
            .collect();
        for id in pending {
            if let Ok(digest) = verify(&provider, &j, &id, &observed) {
                j.observe_with_metadata(&s.account, &id, Observation::Readback, &observed, digest)?;
            }
        }
        // A crash after the private checkpoint and before the summary/cache
        // write needs no replay either. Rebuild projections from the durable
        // operation and the freshly observed inventory.
        if !j
            .ops
            .values()
            .any(|op| op.run == run && op.state == State::Pending)
        {
            fresh = observed;
            // Restart discards the original session's approvals. Once the
            // final issued inverse is reconciled, no approval or work remains
            // to resume. Never release a still-prepared inverse this way.
            if j.restore_status().is_some_and(|(id, _)| id == run)
                && !j
                    .ops
                    .values()
                    .any(|op| op.run == run && op.state == State::Prepared)
            {
                j.end_remaining(&s.account, run)?;
            }
        }
        // A terminated forward run never resumes unsent work. Paused restore
        // intentions stay available only through explicit History approval.
        if summary.parent.is_none() {
            for op in j
                .ops
                .values_mut()
                .filter(|op| op.run == run && op.state == State::Prepared)
            {
                op.state = State::Skipped;
            }
        }
    }
    history::publish(store, writer, s, &mut j, summary, &fresh, &[])
}

#[cfg(all(test, feature = "synthetic"))]
mod tests {
    use super::*;
    use crate::synthetic::{ID, inventory};
    use provider::Sandbox;
    use routesmith_adapters::komoot::planner::{Moment, Planner};
    use std::slice::from_ref;

    fn pair() -> [Route; 2] {
        let routes = inventory();
        let pair = exact_pairs(&routes, &Organization::default()).remove(0);
        [pair.copy, pair.keeper].map(|id| current(&routes, &id).unwrap().clone())
    }

    fn reader(routes: &[Route], overrides: &[(&str, Option<Planner>)]) -> Readback {
        let mut provider = Sandbox::new(routes.to_vec());
        for (id, planner) in overrides {
            provider
                .planner_overrides
                .insert((*id).into(), planner.clone());
        }
        Readback::Offline(provider)
    }

    fn drift(mut reader: Readback, route: &Route) -> Readback {
        let Readback::Offline(sandbox) = &mut reader else {
            unreachable!()
        };
        sandbox.changed_duration = Some(route.id.clone());
        reader
    }

    fn store() -> Result<(tempfile::TempDir, Store)> {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"), dir.path().join("cache"))?;
        let writer = store.writer()?;
        writer.bootstrap(ID)?;
        writer.set_account(Some(ID))?;
        drop(writer);
        Ok((dir, store))
    }

    #[test]
    fn text_recovery_requires_complete_metadata_even_without_a_planner() -> Result<()> {
        let (_dir, store) = store()?;
        let writer = store.writer()?;
        let mut j = Journal::new(ID);
        let [before, _] = pair();
        let mut after = before.clone();
        after.title.push('!');
        let id = j.prepare_edit(ID, "batch", &before, &after)?;
        let no_plan = |route: &Route| reader(from_ref(route), &[(&route.id, None)]);
        let original = no_plan(&before);
        request(&original, &mut j, ID, &id, Check::Preflight)?;
        let changed = drift(no_plan(&before), &before);
        for check in [Check::Preflight, Check::Dispatch] {
            assert!(request(&changed, &mut j, ID, &id, check).is_err());
        }
        request(&original, &mut j, ID, &id, Check::Dispatch)?;
        j.dispatch(
            &writer,
            ID,
            &id,
            from_ref(&before),
            &Organization::default(),
        )?;
        after.revision = "2".into();

        let mut j = Journal::load(&store, ID)?;
        let saved = no_plan(&after);
        for route in [&before, &after] {
            let changed = drift(no_plan(route), route);
            assert!(verify(&changed, &j, &id, from_ref(route)).is_err());
        }
        assert_eq!(j.state(&id), Some(State::Pending));
        assert_eq!(j.ops[&id].cursor_metadata, None);
        let mut incomplete = serde_json::to_value(&j).unwrap();
        incomplete["ops"][&id]["before_evidence"]
            .as_object_mut()
            .unwrap()
            .remove("metadata");
        let incomplete: Journal = serde_json::from_value(incomplete).unwrap();
        assert!(verify(&saved, &incomplete, &id, from_ref(&after)).is_err());

        let digest = verify(&saved, &j, &id, from_ref(&after))?;
        let state =
            j.observe_with_metadata(ID, &id, Observation::Readback, from_ref(&after), digest)?;
        assert_eq!(state, State::Applied);
        assert_eq!(
            j.ops[&id].cursor_metadata,
            Some(original.inspect(&before)?.metadata()?)
        );
        Ok(())
    }

    #[test]
    fn partial_restores_follow_only_the_latest_verified_metadata_across_restart() -> Result<()> {
        let (_dir, store) = store()?;
        let writer = store.writer()?;
        let mut j = Journal::new(ID);
        let [mut route, _] = pair();
        let mut desired = route.clone();
        route.stops.clear();
        desired.title.push('!');
        desired.description = "Riverside loop".into();
        let source = j.prepare_edit(ID, "batch", &route, &desired)?;
        let mut saved = None;
        for (index, field) in [
            None,
            Some(Field::Stops),
            Some(Field::Title),
            Some(Field::Description),
        ]
        .into_iter()
        .enumerate()
        {
            let rows = from_ref(&route);
            let original = reader(rows, &[]);
            let id = if let Some(field) = field {
                let id = j
                    .begin_restore(
                        ID,
                        "batch",
                        &format!("undo-{index}"),
                        &BTreeMap::from([(source.clone(), BTreeSet::from([field]))]),
                        BTreeSet::new(),
                        rows,
                    )?
                    .remove(0);
                let changed = drift(reader(rows, &[]), &route);
                assert!(request(&changed, &mut j, ID, &id, Check::Preflight).is_err());
                id
            } else {
                source.clone()
            };
            request(&original, &mut j, ID, &id, Check::Preflight)?;
            request(&original, &mut j, ID, &id, Check::Dispatch)?;
            j.dispatch(&writer, ID, &id, rows, &Organization::default())?;
            // Even stop requests must preserve metadata on a rejected save.
            assert!(verify(&drift(reader(rows, &[]), &route), &j, &id, rows).is_err());
            let Intent::Edit { desired, .. } = &j.ops[&id].intent else {
                unreachable!()
            };
            route = desired.clone();
            route.revision = (index + 2).to_string();
            let rows = from_ref(&route);
            let digest = verify(&reader(rows, &[]), &j, &id, rows)?;
            if index == 0 {
                saved = digest;
            } else {
                assert_ne!(saved, digest);
                assert_eq!(
                    j.ops[&source].cursor_metadata,
                    checkpoint(&j.ops[&id].before_evidence)?.metadata
                );
                let mut interrupted = Journal::load(&store, ID)?;
                interrupted.ops.get_mut(&source).unwrap().cursor_metadata = None;
                assert!(verify(&reader(rows, &[]), &interrupted, &id, rows).is_err());
            }
            assert_eq!(
                j.observe_with_metadata(ID, &id, Observation::Readback, rows, digest)?,
                State::Applied
            );
            j.persist(&writer)?;
            j = Journal::load(&store, ID)?;
            assert_eq!(j.ops[&source].verified_metadata, saved);
            assert_eq!(j.ops[&source].cursor_metadata, digest);
        }
        assert!(j.remaining("batch").is_empty());
        Ok(())
    }

    #[test]
    fn removal_rechecks_both_planners_at_dispatch_and_on_readback() -> Result<()> {
        let routes = pair();
        let [copy, keeper] = &routes;
        let original = reader(&routes, &[]);
        let mut j = Journal::new(ID);
        let id = j.prepare_removal(ID, "batch", copy, keeper)?;
        request(&original, &mut j, ID, &id, Check::Preflight)?;
        for route in &routes {
            let mut changed = original.inspect(route)?.planner.unwrap();
            changed.legs[0].kind = "OffGrid".into();
            for planner in [Some(changed), None] {
                let drift = reader(&routes, &[(&route.id, planner)]);
                assert!(request(&drift, &mut j, ID, &id, Check::Dispatch).is_err());
                // A rejection cannot be classified as unchanged if either
                // surviving planner differs from the original checkpoint.
                assert!(verify(&drift, &j, &id, &routes).is_err());
                if route == keeper {
                    assert!(verify(&drift, &j, &id, &routes[1..]).is_err());
                }
            }
        }
        request(&original, &mut j, ID, &id, Check::Dispatch)?;
        verify(&original, &j, &id, &routes)?;
        verify(&reader(&routes[1..], &[]), &j, &id, &routes[1..])?;
        Ok(())
    }

    #[test]
    fn removal_distinguishes_unavailable_planners_from_missing_checkpoints() -> Result<()> {
        let routes = pair();
        let [copy, keeper] = &routes;
        let no_plan = || reader(&routes, &[(&copy.id, None), (&keeper.id, None)]);
        let missing = no_plan();
        let mut j = Journal::new(ID);
        let id = j.prepare_removal(ID, "batch", copy, keeper)?;
        assert!(request(&missing, &mut j, ID, &id, Check::Dispatch).is_err());
        assert!(verify(&missing, &j, &id, &routes[1..]).is_err());
        request(&missing, &mut j, ID, &id, Check::Preflight)?;
        for route in &routes {
            let changed = drift(no_plan(), route);
            assert!(request(&changed, &mut j, ID, &id, Check::Dispatch).is_err());
            assert!(verify(&changed, &j, &id, &routes).is_err());
            if route == keeper {
                assert!(verify(&changed, &j, &id, &routes[1..]).is_err());
            }
        }
        request(&missing, &mut j, ID, &id, Check::Dispatch)?;
        let j: Journal = serde_json::from_slice(&serde_json::to_vec(&j).unwrap()).unwrap();
        verify(&missing, &j, &id, &routes)?;
        verify(&missing, &j, &id, &routes[1..])?;
        assert!(verify(&reader(&routes, &[]), &j, &id, &routes[1..]).is_err());
        for key in ["before_evidence", "keeper_evidence"] {
            let mut record = serde_json::to_value(&j).unwrap();
            record["ops"][&id][key]
                .as_object_mut()
                .unwrap()
                .remove("metadata");
            let incomplete: Journal = serde_json::from_value(record).unwrap();
            assert!(check_group(&incomplete, from_ref(&id)).is_err());
            assert!(verify(&missing, &incomplete, &id, &routes[1..]).is_err());
        }
        Ok(())
    }

    #[test]
    fn shared_keeper_requires_one_checkpoint_across_all_removals_and_edits() -> Result<()> {
        let [copy, keeper] = pair();
        let mut extra = copy.clone();
        extra.id = "10".into();
        let mut edited = keeper.clone();
        edited.title.push('!');
        let routes = [copy, extra, keeper];
        let original = reader(&routes, &[]);
        let [copy, extra, keeper] = &routes;
        let mut changed = original.inspect(keeper)?.planner.unwrap();
        changed.timeline[0][1] = Moment::Seconds(1);
        let planner = reader(&routes, &[(&keeper.id, Some(changed))]);
        let metadata = drift(reader(&routes, &[]), keeper);
        for conflict in [None, Some(0), Some(1), Some(2)] {
            for drift in [&planner, &metadata] {
                let mut j = Journal::new(ID);
                let ids = [
                    j.prepare_removal(ID, "batch", copy, keeper)?,
                    j.prepare_removal(ID, "batch", extra, keeper)?,
                    j.prepare_edit(ID, "batch", keeper, &edited)?,
                ];
                for (i, id) in ids.iter().enumerate() {
                    let provider = if conflict == Some(i) {
                        drift
                    } else {
                        &original
                    };
                    request(provider, &mut j, ID, id, Check::Preflight)?;
                }
                assert_eq!(check_group(&j, &ids).is_ok(), conflict.is_none());
            }
        }
        Ok(())
    }
}
