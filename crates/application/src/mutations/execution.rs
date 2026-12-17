use super::*;
use crate::maintenance::{KeeperEvidence, Observation};
use provider::{Dispatcher, Readback};
use routesmith_adapters::komoot::transport::{Receipt, Request};

#[derive(PartialEq)]
enum Check {
    Preflight,
    Dispatch,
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
    // Group preflight can see more planner metadata than the inventory.
    // Never replace that evidence on a reused provider revision.
    if (check == Check::Dispatch || op.planner_before.is_some())
        && op.planner_before != before.planner
    {
        return Err(STALE.into());
    }
    let mut keeper_evidence = None;
    let request = match &op.intent {
        Intent::Edit {
            desired,
            inverse_of,
        } => {
            if inverse_of.is_none() {
                provider.recheck_highlights(&op.before, desired)?;
            }
            let original = inverse_of
                .as_ref()
                .and_then(|source| j.ops.get(source))
                .and_then(|op| op.planner_before.as_ref());
            match provider {
                #[cfg(feature = "synthetic")]
                Readback::Offline(_) => Request::fixture_edit(account, &before, desired, original)?,
                Readback::Connected(_) => Request::edit(account, &before, desired, original)?,
            }
        }
        Intent::Remove { keeper } => {
            let retained = provider.inspect(keeper)?;
            let request = Request::remove(account, &before, &retained)?;
            keeper_evidence = Some(KeeperEvidence {
                planner: retained.planner,
            });
            if check == Check::Dispatch && op.keeper_evidence != keeper_evidence {
                return Err(STALE.into());
            }
            request
        }
    };
    if check == Check::Preflight {
        let op = j.ops.get_mut(id).ok_or(STALE)?;
        op.planner_before = before.planner;
        op.planner_after = request.expected_planner().cloned();
        op.keeper_evidence = keeper_evidence;
    }
    Ok(request)
}

// A group may include several removals sharing a keeper, followed by a
// separately authorized edit of that keeper. Require a single starting state
// for it across the whole group before the first irreversible request.
fn check_group(j: &Journal, ids: &[String]) -> Result<()> {
    let mut planners = BTreeMap::new();
    for id in ids {
        let op = j.ops.get(id).ok_or(STALE)?;
        let mut check = |route, planner| {
            if planners
                .insert(route, planner)
                .is_some_and(|prior| prior != planner)
            {
                return Err(STALE.to_owned());
            }
            Ok(())
        };
        check(&op.before.id, &op.planner_before)?;
        if let Intent::Remove { keeper } = &op.intent {
            check(
                &keeper.id,
                &op.keeper_evidence.as_ref().ok_or(STALE)?.planner,
            )?;
        }
    }
    Ok(())
}

fn verify(provider: &Readback, op: &Operation, observed: &[Route]) -> Result<()> {
    match &op.intent {
        Intent::Edit { .. } => {
            let actual = current(observed, &op.before.id).ok_or(STALE)?;
            let checked = provider.inspect(actual)?;
            if let Some(expected) = if actual == &op.before {
                &op.planner_before
            } else {
                &op.planner_after
            } {
                expected.verify(
                    checked.planner.as_ref().ok_or(STALE)?,
                    actual,
                    &checked.export,
                )?;
            }
        }
        Intent::Remove { keeper } => {
            let evidence = op.keeper_evidence.as_ref().ok_or(STALE)?;
            if current(observed, &keeper.id) != Some(keeper)
                || provider.inspect(keeper)?.planner != evidence.planner
            {
                return Err(STALE.into());
            }
            if let Some(copy) = current(observed, &op.before.id)
                && (copy != &op.before || provider.inspect(copy)?.planner != op.planner_before)
            {
                return Err(STALE.into());
            }
        }
    }
    Ok(())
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
    mut plan: Plan,
    canceled: impl Fn() -> bool,
    progress: impl Fn(&str, usize, usize),
    usage: &Run,
) -> Result<Run> {
    let live = ensure_fresh(store, s)?;
    if binding(s, &live)? != plan.binding {
        return Err(STALE.into());
    }
    let mut dispatcher = Dispatcher::open(store, s)?;
    let mut verified = dispatcher.reader().routes(&s.inventory.routes, &[])?;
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
        request(
            dispatcher.reader(),
            &mut plan.journal,
            &s.account,
            id,
            Check::Preflight,
        )?;
    }
    check_group(&plan.journal, &plan.ids)?;
    let mut pending = std::mem::take(&mut plan.ids);
    let total = pending.len();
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
    progress("Preflight", 0, total);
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
            total,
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
        let issue = || prepared.and_then(|request| dispatcher.submit(request));
        let ticket = if deletion && plan.automatic {
            match writer.with_permission(&s.account, plan.revision, issue) {
                Ok(ticket) => ticket,
                Err(reason) => {
                    plan.journal
                        .observe(&s.account, &id, Observation::NeverSent, &[])?;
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
        let ticket = match ticket {
            Ok(ticket) => ticket,
            Err(reason) => {
                // Construction failed or the worker rejected handoff before
                // it accepted the request. Later failures use readback.
                plan.journal
                    .observe(&s.account, &id, Observation::NeverSent, &[])?;
                plan.journal.persist(writer)?;
                reasons.push(reason);
                continue;
            }
        };
        dispatcher.checkpoint(&mut plan.journal, writer)?;
        if deletion {
            progress("Removal sent", confirmed, total);
        }
        let receipt = ticket.wait();
        // Cancellation after handoff never skips verification. A failed
        // readback leaves the actual result unknown and the old cache intact.
        let op = &plan.journal.ops[&id];
        let readback: Vec<_> = affected(op).collect();
        let observed = dispatcher
            .reader()
            .routes(&verified, &readback)
            .and_then(|rows| {
                verify(dispatcher.reader(), op, &rows)?;
                Ok(rows)
            });
        let event = match (&observed, receipt) {
            (_, Receipt::Rejected) => Observation::Rejected,
            (Err(_), _) | (_, Receipt::Uncertain) => Observation::TimedOut,
            _ => Observation::Readback,
        };
        let status =
            plan.journal
                .observe(&s.account, &id, event, observed.as_deref().unwrap_or(&[]))?;
        if status == State::Applied {
            progress("Committing checkpoint", confirmed, total);
        }
        plan.journal.persist(writer)?;
        if status == State::Pending {
            if plan.run.parent.is_some() {
                plan.journal.pause(&s.account, &plan.run.id)?;
            }
            reasons.push("Check status in History before making further changes.".into());
            break;
        }
        let observed = observed?;
        if status == State::Unapplied {
            reasons.push("Komoot rejected a change. Independent readback verified that the original route was kept.".into());
        }
        let stable = same_remainder(&verified, &observed, &plan.journal.ops[&id].before.id);
        if status == State::Applied {
            confirmed += 1;
            verified = observed;
            progress("Verification", confirmed, total);
            if deletion {
                progress("Removal verified", confirmed, total);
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
            if verify(&provider, &j.ops[&id], &observed).is_ok() {
                j.observe(&s.account, &id, Observation::Readback, &observed)?;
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
                assert!(verify(&drift, &j.ops[&id], &routes).is_err());
                if route == keeper {
                    assert!(verify(&drift, &j.ops[&id], &routes[1..]).is_err());
                }
            }
        }
        request(&original, &mut j, ID, &id, Check::Dispatch)?;
        verify(&original, &j.ops[&id], &routes)?;
        verify(&reader(&routes[1..], &[]), &j.ops[&id], &routes[1..])?;
        Ok(())
    }

    #[test]
    fn removal_distinguishes_unavailable_planners_from_missing_checkpoints() -> Result<()> {
        let routes = pair();
        let [copy, keeper] = &routes;
        let missing = reader(&routes, &[(&copy.id, None), (&keeper.id, None)]);
        let mut j = Journal::new(ID);
        let id = j.prepare_removal(ID, "batch", copy, keeper)?;
        assert!(request(&missing, &mut j, ID, &id, Check::Dispatch).is_err());
        assert!(verify(&missing, &j.ops[&id], &routes[1..]).is_err());
        request(&missing, &mut j, ID, &id, Check::Preflight)?;
        request(&missing, &mut j, ID, &id, Check::Dispatch)?;
        let j: Journal = serde_json::from_slice(&serde_json::to_vec(&j).unwrap()).unwrap();
        verify(&missing, &j.ops[&id], &routes)?;
        verify(&missing, &j.ops[&id], &routes[1..])?;
        assert!(verify(&reader(&routes, &[]), &j.ops[&id], &routes[1..]).is_err());
        Ok(())
    }

    #[test]
    fn shared_keeper_requires_one_planner_across_all_removals_and_edits() -> Result<()> {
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
        let drift = reader(&routes, &[(&keeper.id, Some(changed))]);
        for conflict in [None, Some(0), Some(1), Some(2)] {
            let mut j = Journal::new(ID);
            let ids = [
                j.prepare_removal(ID, "batch", copy, keeper)?,
                j.prepare_removal(ID, "batch", extra, keeper)?,
                j.prepare_edit(ID, "batch", keeper, &edited)?,
            ];
            for (i, id) in ids.iter().enumerate() {
                let provider = if conflict == Some(i) {
                    &drift
                } else {
                    &original
                };
                request(provider, &mut j, ID, id, Check::Preflight)?;
            }
            assert_eq!(check_group(&j, &ids).is_ok(), conflict.is_none());
        }
        Ok(())
    }
}
