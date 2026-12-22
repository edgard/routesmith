use super::*;
use crate::maintenance::RestoreStatus;

pub(super) fn label(field: Field) -> &'static str {
    match field {
        Field::Title => "title",
        Field::Description => "description",
        Field::Stops => "stops",
    }
}

pub(super) fn value(route: &Route, field: Field) -> String {
    match field {
        Field::Title => route.title.clone(),
        Field::Description => route.description.clone(),
        Field::Stops => route
            .stops
            .iter()
            .map(|stop| stop.name.as_str())
            .collect::<Vec<_>>()
            .join(" · "),
    }
}

fn restore_candidate(op: &Operation, field: Field, fresh: &[Route], eligible: bool) -> bool {
    if op.state != State::Applied || !op.remaining.contains(&field) {
        return false;
    }
    let Some(expected) = &op.cursor else {
        return false;
    };
    let Some(actual) = current(fresh, &expected.id) else {
        return false;
    };
    if actual == expected {
        return true;
    }
    // A verified checkpoint can be newer than History. Missing data alone
    // must not retire Undo; preview and dispatch still require the full route.
    eligible
        && ((actual.segments.is_empty() && actual.elevation_fingerprint.is_none())
            || (actual.itinerary_unavailable
                && actual.segments == expected.segments
                && actual.elevation_fingerprint == expected.elevation_fingerprint))
        && actual.revision == expected.revision
        && actual.title == expected.title
        && actual.sport == expected.sport
        && actual.place == expected.place
        && actual.visibility == expected.visibility
        && actual.distance == expected.distance
        && actual.ascent == expected.ascent
        && (actual.description == expected.description
            || (actual.itinerary_unavailable && actual.description.is_empty()))
        && (actual.stops == expected.stops
            || (actual.itinerary_unavailable && actual.stops.is_empty()))
}

fn rows(op: &Operation, fresh: Option<&[Route]>, eligible: &BTreeSet<(&str, &str)>) -> Vec<Change> {
    let status = match op.state {
        State::Prepared => "prepared",
        State::Applied => "applied",
        State::Skipped => "skipped",
        State::Pending => "pending",
        State::Unapplied => "failed",
    };
    let base = Change {
        id: op.before.id.clone(),
        title: op.before.title.clone(),
        status: status.into(),
        ..Default::default()
    };
    match &op.intent {
        Intent::Remove { keeper } => vec![Change {
            field: "deletion".into(),
            before: format!("{} ({})", op.before.title, op.before.id),
            after: if op.state == State::Applied {
                format!(
                    "Permanently removed · kept {} ({})",
                    keeper.title, keeper.id
                )
            } else {
                String::new()
            },
            ..base
        }],
        Intent::Edit { desired, .. } => changes(&op.before, desired)
            .into_iter()
            .map(|f| Change {
                field: label(f).into(),
                before: value(&op.before, f),
                after: op
                    .verified
                    .as_ref()
                    .map(|r| value(r, f))
                    .unwrap_or_else(|| {
                        if op.state == State::Prepared {
                            value(desired, f)
                        } else {
                            String::new()
                        }
                    }),
                restorable: {
                    let prior = eligible.contains(&(op.before.id.as_str(), label(f)));
                    match fresh {
                        Some(routes) => restore_candidate(op, f, routes, prior),
                        None => prior && op.state == State::Applied && op.remaining.contains(&f),
                    }
                },
                ..base.clone()
            })
            .collect(),
    }
}

pub(super) fn apply_usage(run: &mut Run, usage: &Run) {
    if matches!(run.source.as_str(), "Full Auto" | "Update" | "Daily")
        && (usage.checked > 0 || !usage.source.is_empty())
    {
        run.checked = usage.checked;
    }
    run.cost = usage.cost;
    run.requests = usage.requests;
    run.gaps.clone_from(&usage.gaps);
    run.input_tokens = usage.input_tokens;
    run.output_tokens = usage.output_tokens;
    run.deferred = usage.deferred;
    run.proposed = usage.proposed;
}

/// Retire summaries and private pre-delete snapshots together. A live
/// restore can reference an older run, so retain its source until resolution.
fn expire(j: &mut Journal, history: &mut Vec<Run>, now: i64) {
    let mut keep = BTreeSet::<String>::new();
    // A private checkpoint can be newer than the derived History projection.
    // Never age out a run still waiting for a read-only reconciliation.
    for r in history.iter().filter(|r| r.status == "unresolved") {
        keep.insert(r.id.clone());
        keep.extend(r.parent.iter().cloned());
    }
    if let Some((id, _)) = j.restore_status() {
        keep.insert(id.into());
    }
    for op in j.ops.values().filter(|op| op.state == State::Pending) {
        keep.insert(op.run.clone());
    }
    for op in j.ops.values() {
        if keep.contains(&op.run)
            && let Intent::Edit {
                inverse_of: Some(source),
                ..
            } = &op.intent
            && let Some(s) = j.ops.get(source)
        {
            keep.insert(s.run.clone());
        }
    }
    let cutoff = now.saturating_sub(YEAR);
    history.retain(|r| r.at >= cutoff || keep.contains(&r.id));
    j.ops
        .retain(|_, op| op.at >= cutoff || keep.contains(&op.run));
    let ids: BTreeSet<_> = history.iter().map(|r| r.id.clone()).collect();
    for run in history {
        if run.parent.as_ref().is_some_and(|id| !ids.contains(id)) {
            run.parent = None;
        }
    }
}

/// Run during a writer-owned completion only. Even a warm analysis run may
/// expire old records, but a normal unchanged run leaves durable state alone.
pub fn retain(
    store: &Store,
    writer: &Writer<'_>,
    account: &str,
    history: &mut Vec<Run>,
    now: i64,
) -> Result<()> {
    let mut journal = Journal::load(store, account)?;
    let prior = journal.ops.len();
    expire(&mut journal, history, now);
    if journal.ops.len() != prior {
        journal.persist(writer)?;
    }
    Ok(())
}

/// Publish only verified observations. Register the History recovery action
/// before a new restore can block the account. For every verified outcome,
/// persist the private journal first so History can be rebuilt by run ID.
pub(super) fn publish(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    j: &mut Journal,
    mut run: Run,
    fresh: Option<&[Route]>,
    skipped: &[Change],
) -> Result<Run> {
    let mut history: Vec<Run> = store.read(&s.account, Record::Summary)?.unwrap_or_default();
    let now = Utc::now().timestamp_millis();
    let ops: Vec<_> = j.ops.values().filter(|op| op.run == run.id).collect();
    let registering = run.parent.is_some()
        && run.status == "unresolved"
        && !history.iter().any(|r| r.id == run.id)
        && !ops.is_empty()
        && ops.iter().all(|op| op.state == State::Prepared);
    let edits: BTreeSet<_> = ops
        .iter()
        .filter(|op| op.state == State::Applied && matches!(op.intent, Intent::Edit { .. }))
        .map(|op| &op.before.id)
        .collect();
    run.updated = edits.len();
    run.deleted = ops
        .iter()
        .filter(|op| op.state == State::Applied && matches!(op.intent, Intent::Remove { .. }))
        .count();
    run.pairs = exact_pairs(fresh.unwrap_or(&s.inventory.routes), &s.organization).len();
    // A restore can skip a field at preview without creating an inverse
    // operation. Preserve its reason across Check status, Resume and End.
    // Prefer current journal outcomes, but retain an explicit skip reason
    // over the empty skipped row for a released inverse on Resume.
    let prior = &run.changes;
    let eligible = prior
        .iter()
        .filter(|row| row.restorable || matches!(row.status.as_str(), "prepared" | "pending"))
        .map(|row| (row.id.as_str(), row.field.as_str()))
        .collect();
    run.changes = ops
        .iter()
        .flat_map(|op| rows(op, fresh, &eligible))
        .chain(skipped.iter().cloned())
        .chain(prior.iter().filter(|row| row.status == "skipped").cloned())
        .collect();
    fn order(row: &Change) -> (&str, &str, bool) {
        (
            &row.id,
            &row.field,
            row.status == "skipped" && row.after.is_empty(),
        )
    }
    run.changes.sort_by(|a, b| order(a).cmp(&order(b)));
    run.changes
        .dedup_by(|a, b| a.id == b.id && a.field == b.field);
    if ops.iter().any(|op| op.state == State::Pending) {
        run.status = "unresolved".into();
    } else if let Some((id, state)) = j.restore_status()
        && id == run.id
        && state != RestoreStatus::Active
    {
        run.status = "paused".into();
    } else if run.status.is_empty() {
        run.status = if ops.iter().any(|op| op.state == State::Unapplied) {
            "failed"
        } else if run.updated + run.deleted == 0 {
            "unchanged"
        } else {
            "completed"
        }
        .into();
    }
    if run.message.is_empty() {
        let applied = run
            .changes
            .iter()
            .filter(|c| c.status == "applied" && c.field != "deletion")
            .count();
        let omitted = run.changes.iter().filter(|c| c.status == "skipped").count();
        run.message = if let Some(parent) = &run.parent {
            let remaining: usize = j.remaining(parent).values().map(BTreeSet::len).sum();
            let selected = run.changes.len();
            let unselected = (remaining + applied).saturating_sub(selected);
            format!(
                "{selected} fields selected · {applied} restored on {} routes · {omitted} skipped · {unselected} unselected · {remaining} remaining",
                run.updated
            )
        } else {
            format!(
                "{} verified fields on {} routes · {} permanent removals · {} skipped",
                applied, run.updated, run.deleted, omitted
            )
        };
    }
    history.retain(|old| old.id != run.id);
    for old in &mut history {
        let source = run.parent.as_ref() == Some(&old.id);
        for row in old
            .changes
            .iter_mut()
            .filter(|row| row.restorable || (source && row.status == "applied"))
        {
            // Downloads can lag the journal after a crash. Without fresh readback
            // (including local End), only verified inverses can retire Undo.
            if source
                && run.changes.iter().any(|result| {
                    result.id == row.id && result.field == row.field && result.status == "applied"
                })
            {
                row.status = "restored".into();
                row.restorable = false;
            } else if let Some(fresh) = fresh
                && (!source || run.status != "unresolved")
            {
                let Some(field) = [Field::Title, Field::Description, Field::Stops]
                    .into_iter()
                    .find(|f| label(*f) == row.field)
                else {
                    row.restorable = false;
                    continue;
                };
                row.restorable = j.ops.values().any(|op| {
                    op.run == old.id
                        && op.before.id == row.id
                        && restore_candidate(op, field, fresh, row.restorable)
                });
            }
        }
    }
    history.insert(0, run.clone());
    expire(j, &mut history, now);
    if registering {
        writer.write(&s.account, Record::Summary, &history)?;
        j.persist(writer)?;
    } else {
        j.persist(writer)?;
        writer.write(&s.account, Record::Summary, &history)?;
    }
    let mut org = s.organization.clone();
    for change in run
        .changes
        .iter()
        .filter(|row| row.field == "deletion" && row.status == "applied")
    {
        org.assignments.remove(&change.id);
    }
    if org != s.organization {
        writer.write(&s.account, Record::Organization, &org)?;
    }
    if let Some(fresh) = fresh
        && fresh != s.inventory.routes
    {
        writer.write(
            &s.account,
            Record::Downloads,
            &Inventory {
                routes: fresh.to_vec(),
                refreshed: Some(now),
            },
        )?;
    }
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_ops_survive_retention_while_resolved_snapshots_and_links_expire() {
        let mut j = Journal::new("42");
        let route = Route {
            id: "7".into(),
            ..Default::default()
        };
        let keeper = Route {
            id: "8".into(),
            ..Default::default()
        };
        let a = j.prepare_removal("42", "expired", &route, &keeper).unwrap();
        let b = j.prepare_removal("42", "pending", &route, &keeper).unwrap();
        j.ops.get_mut(&a).unwrap().state = State::Applied;
        j.ops.get_mut(&b).unwrap().state = State::Pending;
        j.paused_fields.insert("8".into(), "still protected".into());
        let now = Utc::now().timestamp_millis() + YEAR + 1;
        let mut history = vec![
            Run {
                id: "expired".into(),
                ..Default::default()
            },
            Run {
                id: "pending".into(),
                ..Default::default()
            },
            Run {
                id: "new".into(),
                parent: Some("expired".into()),
                at: now,
                ..Default::default()
            },
        ];
        expire(&mut j, &mut history, now);
        assert_eq!(history.len(), 2);
        assert!(history[1].parent.is_none());
        assert_eq!(j.state(&a), None);
        assert_eq!(j.state(&b), Some(State::Pending));
        assert_eq!(j.paused_fields["8"], "still protected");
    }
}
