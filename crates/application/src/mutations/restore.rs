use super::*;

fn fields(requested: Vec<String>) -> Result<BTreeSet<Field>> {
    requested
        .iter()
        .map(|name| match name.as_str() {
            "title" => Ok(Field::Title),
            "description" => Ok(Field::Description),
            "stops" => Ok(Field::Stops),
            _ => Err("Select only titles, descriptions or stops from this run.".into()),
        })
        .collect()
}

pub struct RestoreSummary {
    pub title: String,
    pub details: String,
}

fn preview(
    s: &Snapshot,
    plan: &Plan,
    unselected: usize,
    permanent: usize,
    resume: bool,
) -> RestoreSummary {
    let mut count = 0;
    let mut touched = BTreeSet::new();
    let mut details = vec![];
    for id in &plan.ids {
        let op = &plan.journal.ops[id];
        let Intent::Edit { desired, .. } = &op.intent else {
            continue;
        };
        let selected = changes(&op.before, desired);
        count += selected.len();
        touched.insert(&op.before.id);
        let note = if archived(&s.organization, &op.before.id) {
            " · archived, will remain archived"
        } else {
            ""
        };
        details.push(format!("{} ({}){}", op.before.title, op.before.id, note));
        for field in selected {
            details.push(format!(
                "{}: {} → {}",
                history::label(field),
                history::value(&op.before, field),
                history::value(desired, field)
            ));
        }
    }
    for row in &plan.skipped {
        details.push(format!(
            "Skipped {} ({}) · {} · {}",
            row.title, row.id, row.field, row.after
        ));
    }
    let field = if count == 1 { "field" } else { "fields" };
    let total = touched.len();
    let route = if total == 1 { "route" } else { "routes" };
    let action = if resume {
        "Resume restoring"
    } else {
        "Restore"
    };
    RestoreSummary {
        title: format!("{action} {count} {field} on {total} {route}?"),
        details: format!(
            "Run {} · Account {}\n{} skipped · {unselected} unselected · {permanent} permanent removals excluded. No AI requests.\n\n{}",
            plan.run.parent.as_deref().unwrap_or_default(),
            s.account,
            plan.skipped.len(),
            details.join("\n")
        ),
    }
}

pub fn prepare_restore(
    store: &Store,
    s: &Snapshot,
    run: &str,
    ids: Vec<String>,
    requested: Vec<String>,
) -> Result<(Plan, RestoreSummary)> {
    let mut plan = begin(store, s, "Restore")?;
    let source = s.history.iter().find(|r| r.id == run).ok_or(STALE)?;
    let fields = fields(requested)?;
    if fields.is_empty() {
        return Err(EMPTY.into());
    }
    let fresh = &s.inventory.routes;
    let mut selected = Selection::new();
    let mut archive = BTreeSet::new();
    let mut unselected = 0;
    let mut touched = BTreeSet::new();
    let mut last_error = None;
    for (id, available) in plan.journal.remaining(run) {
        let op = &plan.journal.ops[&id];
        let picked: BTreeSet<_> = if ids.is_empty() || ids.contains(&op.before.id) {
            fields.intersection(&available).copied().collect()
        } else {
            BTreeSet::new()
        };
        unselected += available.len() - picked.len();
        if picked.is_empty() {
            continue;
        }
        let one = Selection::from([(id.clone(), picked.clone())]);
        if let Err(err) = plan.journal.preview_restore(&s.account, run, &one, fresh) {
            for f in picked {
                plan.skipped.push(Change {
                    id: op.before.id.clone(),
                    title: op.before.title.clone(),
                    field: history::label(f).into(),
                    status: "skipped".into(),
                    after: err.clone(),
                    ..Default::default()
                });
            }
            last_error = Some(err);
            continue;
        }
        let route_id = op.before.id.clone();
        if archived(&s.organization, &route_id) {
            archive.insert(route_id.clone());
        }
        touched.insert(route_id);
        selected.insert(id, picked);
    }
    if selected.is_empty() {
        return Err(last_error.unwrap_or_else(|| EMPTY.into()));
    }
    plan.run.parent = Some(run.into());
    plan.run.checked = touched.len();
    plan.ids =
        plan.journal
            .begin_restore(&s.account, run, &plan.run.id, &selected, archive, fresh)?;
    let message = preview(s, &plan, unselected, source.deleted, false);
    Ok((plan, message))
}

pub fn prepare_resume(
    store: &Store,
    s: &Snapshot,
    run: &str,
    ids: Vec<String>,
    requested: Vec<String>,
) -> Result<(Plan, RestoreSummary)> {
    let mut plan = begin(store, s, "Restore")?;
    let fields = fields(requested)?;
    if ids.is_empty() || fields.is_empty() {
        return Err(EMPTY.into());
    }
    let mut archive = BTreeSet::new();
    let mut unselected = 0;
    plan.run = s
        .history
        .iter()
        .find(|r| r.id == run && r.parent.is_some() && r.status == "paused")
        .cloned()
        .ok_or(STALE)?;
    plan.run.status.clear();
    plan.run.message.clear();
    // Keep earlier preview refusals visible without authorizing them.
    plan.skipped.extend(
        plan.run
            .changes
            .iter()
            .filter(|row| row.status == "skipped" && !row.after.is_empty())
            .cloned(),
    );
    let mut approved = BTreeSet::new();
    let mut stale = false;
    for (op_id, op) in &mut plan.journal.ops {
        if op.run != run || op.state != State::Prepared {
            continue;
        }
        let Intent::Edit {
            desired,
            inverse_of: Some(_),
        } = &mut op.intent
        else {
            return Err(STALE.into());
        };
        let prior = changes(&op.before, desired);
        // Only narrow the private, unissued inverse. The source checkpoints
        // remain available for a separate, explicitly reviewed restore.
        let included = ids.contains(&op.before.id);
        if !included || !fields.contains(&Field::Title) {
            desired.title.clone_from(&op.before.title);
        }
        if !included || !fields.contains(&Field::Description) {
            desired.description.clone_from(&op.before.description);
        }
        if !included || !fields.contains(&Field::Stops) {
            desired.stops.clone_from(&op.before.stops);
        }
        let narrowed = changes(&op.before, desired);
        unselected += prior.len() - narrowed.len();
        if narrowed.is_empty() {
            continue;
        }
        // A changed checkpoint invalidates every selected field on that tour.
        // Never rebase an inverse onto a rider's edit. Journal::resume still
        // validates the exact remaining operations and their dependencies.
        if current(&s.inventory.routes, &op.before.id) != Some(&op.before) {
            stale = true;
            for field in narrowed {
                plan.skipped.push(Change {
                    id: op.before.id.clone(),
                    title: op.before.title.clone(),
                    field: history::label(field).into(),
                    before: history::value(&op.before, field),
                    after: CHANGED_TOUR.into(),
                    status: "skipped".into(),
                    ..Default::default()
                });
            }
            continue;
        }
        if archived(&s.organization, &op.before.id) {
            archive.insert(op.before.id.clone());
        }
        approved.insert(op_id.clone());
    }
    if approved.is_empty() {
        return Err(if stale { CHANGED_TOUR } else { EMPTY }.into());
    }
    plan.journal
        .resume(&s.account, run, &approved, archive, &s.inventory.routes)?;
    plan.ids = approved.into_iter().collect();
    let message = preview(s, &plan, unselected, 0, true);
    Ok((plan, message))
}

const CHANGED_TOUR: &str =
    "The route changed or is no longer available. Review its current details.";
