//! Reviewed one-use operations and account-bound Full Auto plans.
use crate::{
    Inventory, Preferences, Run, Snapshot,
    maintenance::{Field, Intent, Journal, Operation, Selection, State, changes, current},
};
use chrono::Utc;
use routesmith_adapters::store::{Record, Store, Writer};
use routesmith_domain::{
    Route,
    library::Organization,
    policy::{Pair, Title, exact_pairs},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

mod execution;
mod history;
mod provider;
mod restore;
#[cfg(feature = "synthetic")]
pub use execution::execute;
pub(crate) use execution::execute_reporting;
pub use execution::{execute_with_events, resolve};
pub use history::retain;
pub use restore::{prepare_restore, prepare_resume};

type Result<T> = std::result::Result<T, String>;
const STALE: &str =
    "Route, policy or evidence changed. Review the current library and confirm again.";
const EMPTY: &str = "Choose at least one eligible change.";
const YEAR: i64 = 365 * 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub title: String,
    pub field: String,
    pub before: String,
    pub after: String,
    pub status: String,
    pub restorable: bool,
}

pub fn track_id(route: &Route) -> String {
    let mut hash = digest_io::IoWrapper(Sha256::new());
    serde_json::to_writer(&mut hash, &(&route.sport, &route.segments)).expect("route track");
    hex::encode(hash.0.finalize())
}

#[cfg(feature = "synthetic")]
pub fn ownership(store: &Store, account: &str, route: &Route) -> Result<(Option<Title>, bool)> {
    Ok(ownership_index(store, account)?.get(route))
}

pub struct OwnershipIndex {
    titles: BTreeMap<String, Title>,
    paused_fields: BTreeMap<String, String>,
    evidence: BTreeMap<String, Vec<FieldEvidence>>,
    pub(crate) pending: BTreeSet<String>,
}

struct FieldEvidence {
    verified: Route,
    description: bool,
    stops: bool,
}

pub fn ownership_index(store: &Store, account: &str) -> Result<OwnershipIndex> {
    let j = Journal::load(store, account)?;
    let mut evidence = BTreeMap::<String, Vec<FieldEvidence>>::new();
    let mut pending = BTreeSet::new();
    for op in j.ops.into_values() {
        if op.state == State::Pending {
            pending.insert(op.before.id);
            continue;
        }
        if op.state != State::Applied || !matches!(op.intent, Intent::Edit { .. }) {
            continue;
        }
        let Some(verified) = op.verified else {
            continue;
        };
        let description = op.before.description != verified.description;
        let stops = op.before.stops != verified.stops;
        if description || stops {
            evidence
                .entry(verified.id.clone())
                .or_default()
                .push(FieldEvidence {
                    verified,
                    description,
                    stops,
                });
        }
    }
    Ok(OwnershipIndex {
        titles: j.titles,
        paused_fields: j.paused_fields,
        evidence,
        pending,
    })
}

impl OwnershipIndex {
    /// Only fields this operation changed at this exact readback revision.
    /// Matching a suggestion or a newer selective-restore cursor is insufficient.
    pub fn verified_fields(&self, route: &Route) -> (bool, bool) {
        self.evidence
            .get(&route.id)
            .and_then(|rows| rows.iter().find(|row| row.verified == *route))
            .map_or((false, false), |row| (row.description, row.stops))
    }

    pub fn get(&self, route: &Route) -> (Option<Title>, bool) {
        let track = track_id(route);
        (
            self.titles
                .get(&route.id)
                .filter(|title| title.track == track)
                .cloned(),
            self.paused_fields.get(&route.id) == Some(&track),
        )
    }
}

#[cfg(feature = "synthetic")]
pub fn fixture(store: &Store, account: &str) -> Result<Vec<Route>> {
    #[cfg(test)]
    if account == crate::synthetic::ID
        && let Some(provider) = crate::recovery::Provider::open(store)
    {
        return provider.readback();
    }
    Ok(Journal::load(store, account)?.provider.unwrap_or_else(|| {
        if account == crate::synthetic::ID {
            crate::synthetic::inventory()
        } else {
            Vec::new()
        }
    }))
}

/// Never serialized, cloned, or supplied by the renderer. The desktop stores
/// this behind its single-use token until confirmation or cancellation.
pub struct Plan {
    binding: [u8; 32],
    journal: Journal,
    run: Run,
    ids: Vec<String>,
    automatic: bool,
    revision: u64,
    skipped: Vec<Change>,
}

fn binding(s: &Snapshot, j: &Journal) -> Result<[u8; 32]> {
    let mut hash = digest_io::IoWrapper(Sha256::new());
    serde_json::to_writer(
        &mut hash,
        &(
            &s.account,
            &s.version,
            &s.inventory,
            &s.organization,
            &s.preferences,
            &s.pairs,
            &s.suggestions,
            &s.analyzed,
            s.policy,
            j,
        ),
    )
    .map_err(|_| STALE)?;
    Ok(hash.0.finalize().into())
}

fn archived(org: &Organization, id: &str) -> bool {
    org.assignments.get(id).is_some_and(|a| a.archived)
}

fn ensure_fresh(store: &Store, s: &Snapshot) -> Result<Journal> {
    if s.inventory.refreshed.is_none() {
        return Err("Refresh the complete library before continuing.".into());
    }
    let j = Journal::load(store, &s.account)?;
    let inventory: Inventory = store.read(&s.account, Record::Downloads)?.ok_or(STALE)?;
    if inventory.routes != s.inventory.routes
        || inventory.refreshed != s.inventory.refreshed
        || store
            .read::<Organization>(&s.account, Record::Organization)?
            .unwrap_or_default()
            != s.organization
        || store
            .read::<Preferences>(&s.account, Record::Preferences)?
            .unwrap_or_default()
            != s.preferences
        || s.pairs != exact_pairs(&inventory.routes, &s.organization)
    {
        return Err(STALE.into());
    }
    Ok(j)
}

pub(crate) fn require_resolved(s: &Snapshot) -> Result<()> {
    if s.history.iter().any(|r| r.status == "unresolved") {
        return Err(
            "Check the previous run's status in History before making another change.".into(),
        );
    }
    Ok(())
}

fn begin(store: &Store, s: &Snapshot, source: &str) -> Result<Plan> {
    require_resolved(s)?;
    let j = ensure_fresh(store, s)?;
    let automatic = matches!(source, "Full Auto" | "Update" | "Daily");
    let archived = s
        .inventory
        .routes
        .iter()
        .filter(|r| archived(&s.organization, &r.id))
        .count();
    let run = Run {
        id: Uuid::new_v4().to_string(),
        at: Utc::now().timestamp_millis(),
        source: source.into(),
        checked: if automatic {
            s.inventory.routes.len() - archived
        } else {
            0
        },
        archived,
        pairs: s.pairs.len(),
        ..Run::default()
    };
    Ok(Plan {
        binding: binding(s, &j)?,
        journal: j,
        run,
        ids: vec![],
        automatic,
        revision: s.policy.revision,
        skipped: vec![],
    })
}

fn loss_summary(s: &Snapshot, j: &Journal, copy: &Route, keeper: &Route) -> String {
    let mut losses = vec![format!(
        "Permanently delete {} ({}, {}) for account {}?\nKeep {} ({}, {}).\nThis cannot be undone. No information is transferred.\nLink lost: https://www.komoot.com/tour/{}",
        copy.title,
        copy.id,
        copy.visibility,
        s.account,
        keeper.title,
        keeper.id,
        keeper.visibility,
        copy.id
    )];
    if !copy.description.is_empty() {
        losses.push(format!("Note lost: {}", copy.description));
    }
    for stop in &copy.stops {
        losses.push(format!(
            "Stop lost: {} ({}, {})",
            stop.name, stop.lat, stop.lon
        ));
    }
    if let Some(a) = s.organization.assignments.get(&copy.id) {
        if a.favorite {
            losses.push("Favorite removed.".into());
        }
        for collection in &s.organization.collections {
            if a.folder.as_ref() == Some(&collection.id) || a.tags.contains(&collection.id) {
                losses.push(format!(
                    "{:?} removed: {}",
                    collection.kind, collection.name
                ));
            }
        }
    }
    for op in j
        .ops
        .values()
        .filter(|op| op.before.id == copy.id && !op.remaining.is_empty())
    {
        losses.push(format!(
            "Undo lost for {} from run {}.",
            op.remaining
                .iter()
                .map(|f| history::label(*f))
                .collect::<Vec<_>>()
                .join(", "),
            op.run
        ));
    }
    if s.policy.enabled {
        losses.push("Deferring keeps this pair in review. An authorized daily sync can still delete it. Turn off automatic deletion to withdraw permission.".into());
    }
    losses.join("\n")
}

/// Desired routes are resolved from reviewed fields by Rust. No unselected
/// candidate is added here, including when a freshly scanned group is larger.
pub fn prepare(
    store: &Store,
    s: &Snapshot,
    source: &str,
    desired: Vec<Route>,
    removals: Vec<Pair>,
) -> Result<(Plan, String)> {
    match source {
        "Review" if !desired.is_empty() && removals.is_empty() => {}
        "Duplicates" if desired.is_empty() && removals.len() == 1 => {}
        #[cfg(any(test, feature = "synthetic"))]
        "Full Auto" | "Daily" => {}
        _ => return Err(STALE.into()),
    }
    prepare_plan(begin(store, s, source)?, s, None, desired, removals, true)
}

/// Bind every operation to the existing automatic launch before preparing
/// any journal entries. A later error must refer to this same History row.
pub(crate) fn prepare_automatic(
    store: &Store,
    s: &Snapshot,
    usage: &Run,
    request: Option<&crate::RouteUpdate>,
    desired: Vec<Route>,
    removals: Vec<Pair>,
) -> Result<Plan> {
    let mut plan = begin(store, s, &usage.source)?;
    if !plan.automatic
        || usage.id.is_empty()
        || (usage.source == "Update") != request.is_some()
        || request.is_some_and(|u| {
            !u.automatic || !removals.is_empty() || desired.iter().any(|r| !u.ids.contains(&r.id))
        })
    {
        return Err(STALE.into());
    }
    plan.run.id.clone_from(&usage.id);
    plan.run.at = usage.at;
    prepare_plan(plan, s, request, desired, removals, false).map(|(plan, _)| plan)
}

pub(crate) fn prepare_review(store: &Store, s: &Snapshot, desired: Vec<Route>) -> Result<Plan> {
    prepare_plan(begin(store, s, "Review")?, s, None, desired, vec![], false).map(|(plan, _)| plan)
}

fn prepare_plan(
    mut plan: Plan,
    s: &Snapshot,
    request: Option<&crate::RouteUpdate>,
    desired: Vec<Route>,
    removals: Vec<Pair>,
    describe: bool,
) -> Result<(Plan, String)> {
    plan.journal.ensure_ready(&s.account)?;
    if plan.automatic && !removals.is_empty() && !s.policy.enabled {
        return Err(STALE.into());
    }
    let mut routes = BTreeSet::new();
    let mut message = Vec::new();
    for pair in removals {
        if !s.pairs.contains(&pair) || !routes.insert(pair.copy.clone()) {
            return Err(STALE.into());
        }
        let copy = current(&s.inventory.routes, &pair.copy).ok_or(STALE)?;
        let keeper = current(&s.inventory.routes, &pair.keeper).ok_or(STALE)?;
        if !plan.automatic {
            message.push(loss_summary(s, &plan.journal, copy, keeper));
        }
        let removal = plan
            .journal
            .prepare_removal(&s.account, &plan.run.id, copy, keeper)?;
        plan.journal.bind_losses(&removal, &s.organization)?;
        plan.ids.push(removal);
    }
    let p = &s.preferences;
    let allowed = request.map_or([p.titles, p.descriptions, p.stops], |u| u.fields);
    let index: std::collections::HashMap<_, _> =
        s.inventory.routes.iter().map(|r| (&r.id, r)).collect();
    for after in desired {
        let before = *index.get(&after.id).ok_or(STALE)?;
        if !routes.insert(after.id.clone()) || archived(&s.organization, &after.id) {
            return Err(STALE.into());
        }
        let selected = changes(before, &after);
        if selected.contains(&Field::Title)
            && (after.title.trim().is_empty()
                || after.title.chars().count() > 50
                || after.title.chars().any(char::is_control))
            || selected.contains(&Field::Description)
                && (after.description.chars().count() > 250
                    || after.description.chars().any(char::is_control))
            || plan.automatic
                && (selected.contains(&Field::Title) && !allowed[0]
                    || selected.contains(&Field::Description) && !allowed[1]
                    || selected.contains(&Field::Stops) && !allowed[2])
        {
            return Err(STALE.into());
        }
        let id = plan
            .journal
            .prepare_edit(&s.account, &plan.run.id, before, &after)?;
        if describe && !plan.automatic {
            message.push(format!("{} ({})", before.title, before.id));
            for f in selected {
                message.push(format!(
                    "{}: {} → {}",
                    history::label(f),
                    history::value(before, f),
                    history::value(&after, f)
                ));
            }
        }
        plan.ids.push(id);
    }
    if !plan.automatic {
        if plan.ids.is_empty() {
            return Err(EMPTY.into());
        }
        plan.run.checked = routes.len();
    }
    Ok((plan, message.join("\n")))
}
