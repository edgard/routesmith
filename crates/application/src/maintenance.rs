//! Account-scoped operation journal. Nothing in this module contacts a provider
//! or grants permission to mutate a route. The caller supplies complete, freshly
//! verified inventory under the account writer and checks consent separately.
//!
//! A pending checkpoint is durable before dispatch can return. A timeout may
//! outlive a process, so rereading the original route never enables a replay.

use routesmith_adapters::{
    komoot::planner::Planner,
    store::{JournalRows, Store, Writer},
};
use routesmith_domain::{
    Route,
    library::{Assignment, Collection, Organization, fold},
    policy::{Ownership, Title, exact_pairs},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;
const ACCOUNT: &str = "The active Komoot account changed.";
const PAUSED: &str = "Finish or end the paused restore in History first.";
const PENDING: &str = "A previous request still needs verification in History.";
const STALE: &str = "This change no longer matches the approved route.";
const DEPENDENCY: &str = "The description requires a stop. Review both changes together.";
const ARCHIVED: &str = "This route is archived. Review the affected route in History.";
const COLLISION: &str = "Another route still has that name or the required rename is unverified.";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum State {
    Prepared,
    Pending,
    Applied,
    Unapplied,
    Skipped,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Observation {
    NeverSent,
    TimedOut,
    Rejected,
    Readback,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Field {
    Title,
    Description,
    Stops,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestoreStatus {
    Active,
    Stopped,
    Interrupted,
}

pub type Selection = BTreeMap<String, BTreeSet<Field>>;

/// Private evidence of precisely what the rider stood to lose. This is
/// separate from the reversible cursor and can never recreate a removed ID.
#[derive(Serialize, Deserialize, PartialEq)]
struct Losses {
    assignment: Assignment,
    collections: Vec<Collection>,
    checkpoints: Selection,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Intent {
    Edit {
        desired: Route,
        inverse_of: Option<String>,
    },
    Remove {
        keeper: Route,
    },
}

// Record a completed inspection even when no planner could be decoded.
// A missing checkpoint must never count as two matching unavailable plans.
#[derive(Serialize, Deserialize, PartialEq)]
pub(crate) struct Checkpoint {
    pub(crate) metadata: Option<[u8; 32]>,
    pub(crate) planner: Option<Planner>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Operation {
    pub(crate) run: String,
    pub(crate) at: i64,
    pub(crate) before: Route,
    pub(crate) intent: Intent,
    pub(crate) state: State,
    last_observation: Option<Observation>,
    rejection_confirmed: bool,
    pub(crate) verified: Option<Route>,
    pub(crate) before_evidence: Option<Checkpoint>,
    pub(crate) planner_after: Option<Planner>,
    pub(crate) keeper_evidence: Option<Checkpoint>,
    pub(crate) verified_metadata: Option<[u8; 32]>,
    losses: Option<Losses>,
    // The original before/after checkpoints never change. The cursor moves
    // separately after each confirmed selective inverse.
    pub(crate) cursor: Option<Route>,
    pub(crate) cursor_metadata: Option<[u8; 32]>,
    pub(crate) remaining: BTreeSet<Field>,
    #[serde(skip)]
    approved: bool,
}

#[derive(Serialize, Deserialize)]
struct Restore {
    run: String,
    stopped: bool,
    // Explicit, per-session confirmation. A crash always requires History.
    #[serde(skip)]
    approved_archive: Option<BTreeSet<String>>,
}

#[derive(Serialize, Deserialize)]
pub struct Journal {
    account: String,
    pub(crate) ops: JournalRows<Operation>,
    pub(crate) titles: BTreeMap<String, Title>,
    pub(crate) paused_fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) provider: Option<Vec<Route>>,
    restore: Option<Restore>,
}

pub(crate) fn changes(before: &Route, after: &Route) -> BTreeSet<Field> {
    let mut fields = BTreeSet::new();
    if before.title != after.title {
        fields.insert(Field::Title);
    }
    if before.description != after.description {
        fields.insert(Field::Description);
    }
    if before.stops != after.stops {
        fields.insert(Field::Stops);
    }
    fields
}

fn validate_edit(before: &Route, desired: &Route) -> Result<()> {
    let mut expected = before.clone();
    expected.title.clone_from(&desired.title);
    expected.description.clone_from(&desired.description);
    expected.stops.clone_from(&desired.stops);
    if &expected != desired || before == desired {
        return Err(STALE.into());
    }
    check_stop_dependencies(before, desired)
}

fn check_stop_dependencies(before: &Route, desired: &Route) -> Result<()> {
    if before.stops.iter().any(|stop| {
        !stop.name.trim().is_empty()
            && !desired.stops.contains(stop)
            && crate::analysis::mentions_stop(desired, &desired.description, &stop.name)
    }) {
        return Err(DEPENDENCY.into());
    }
    Ok(())
}

pub(crate) fn current<'a>(routes: &'a [Route], id: &str) -> Option<&'a Route> {
    routes.iter().find(|r| r.id == id)
}

fn unambiguous(routes: &[Route]) -> bool {
    let mut ids = BTreeSet::new();
    routes
        .iter()
        .all(|route| !route.id.is_empty() && !route.revision.is_empty() && ids.insert(&route.id))
}

impl Operation {
    fn new(run: &str, before: &Route, intent: Intent) -> Self {
        Self {
            run: run.into(),
            at: chrono::Utc::now().timestamp_millis(),
            before: before.clone(),
            intent,
            state: State::Prepared,
            last_observation: None,
            rejection_confirmed: false,
            verified: None,
            before_evidence: None,
            planner_after: None,
            keeper_evidence: None,
            verified_metadata: None,
            losses: None,
            cursor: None,
            cursor_metadata: None,
            remaining: BTreeSet::new(),
            approved: true,
        }
    }

    fn restore_target(&self, fields: &BTreeSet<Field>, fresh: &[Route]) -> Result<Route> {
        let latest = self.cursor.as_ref().ok_or(STALE)?;
        if self.state != State::Applied
            || self.verified_metadata.is_none()
            || self.cursor_metadata.is_none()
            || fields.is_empty()
            || !fields.is_subset(&self.remaining)
        {
            return Err(STALE.into());
        }
        let actual = current(fresh, &latest.id).ok_or(STALE)?;
        let mut desired = actual.clone();
        for field in fields {
            match field {
                Field::Title => desired.title.clone_from(&self.before.title),
                Field::Description => desired.description.clone_from(&self.before.description),
                Field::Stops => desired.stops.clone_from(&self.before.stops),
            }
        }
        // Check both the currently retained text and the original text that
        // could be restored without its required waypoint.
        validate_edit(actual, &desired)?;
        if fields.contains(&Field::Description) {
            check_stop_dependencies(&self.before, &desired)?;
        }
        if actual != latest {
            return Err(STALE.into());
        }
        Ok(desired)
    }

    fn unchanged(&self, routes: &[Route]) -> bool {
        current(routes, &self.before.id) == Some(&self.before)
            && match &self.intent {
                Intent::Edit { .. } => true,
                Intent::Remove { keeper } => current(routes, &keeper.id) == Some(keeper),
            }
    }

    fn applied(&self, routes: &[Route]) -> bool {
        let actual = current(routes, &self.before.id);
        match &self.intent {
            Intent::Remove { keeper } => {
                actual.is_none() && current(routes, &keeper.id) == Some(keeper)
            }
            Intent::Edit { desired, .. } => actual.is_some_and(|route| {
                let mut expected = desired.clone();
                expected.revision.clone_from(&route.revision);
                !route.revision.is_empty()
                    && route.revision != self.before.revision
                    && &expected == route
            }),
        }
    }
}

impl Journal {
    pub fn new(account: &str) -> Self {
        Self {
            account: account.into(),
            ops: JournalRows::default(),
            titles: BTreeMap::new(),
            paused_fields: BTreeMap::new(),
            provider: None,
            restore: None,
        }
    }

    pub fn load(store: &Store, account: &str) -> Result<Self> {
        if store.read_account()?.as_deref() != Some(account) {
            return Err(ACCOUNT.into());
        }
        let journal = store
            .read_journal(account, |journal: &mut Self| &mut journal.ops)?
            .unwrap_or_else(|| Self::new(account));
        journal.check_account(account)?;
        Ok(journal)
    }

    pub fn persist(&self, writer: &Writer<'_>) -> Result<()> {
        #[derive(Serialize)]
        struct Metadata<'a> {
            account: &'a str,
            titles: &'a BTreeMap<String, Title>,
            paused_fields: &'a BTreeMap<String, String>,
            restore: &'a Option<Restore>,
            #[serde(skip_serializing_if = "Option::is_none")]
            provider: Option<&'a [Route]>,
        }
        let metadata = Metadata {
            account: &self.account,
            titles: &self.titles,
            paused_fields: &self.paused_fields,
            restore: &self.restore,
            provider: self.provider.as_deref(),
        };
        writer.write_journal(&self.account, &metadata, &self.ops)
    }

    fn check_account(&self, account: &str) -> Result<()> {
        if self.account.is_empty() || self.account != account {
            return Err(ACCOUNT.into());
        }
        Ok(())
    }

    fn settled(&self, account: &str) -> Result<()> {
        self.check_account(account)?;
        if self.ops.values().any(|op| op.state == State::Pending) {
            return Err(PENDING.into());
        }
        Ok(())
    }

    pub fn ensure_ready(&self, account: &str) -> Result<()> {
        self.settled(account)?;
        if self.restore.is_some() {
            return Err(PAUSED.into());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn state(&self, id: &str) -> Option<State> {
        self.ops.get(id).map(|op| op.state)
    }

    pub fn restore_status(&self) -> Option<(&str, RestoreStatus)> {
        self.restore.as_ref().map(|plan| {
            let status = if plan.stopped {
                RestoreStatus::Stopped
            } else if plan.approved_archive.is_none() {
                RestoreStatus::Interrupted
            } else {
                RestoreStatus::Active
            };
            (plan.run.as_str(), status)
        })
    }

    /// Historical reversible scope. Actual eligibility still requires comparing
    /// each cursor with fresh provider evidence, including name dependencies.
    pub fn remaining(&self, source: &str) -> Selection {
        self.ops
            .iter()
            .filter(|(_, operation)| operation.run == source && !operation.remaining.is_empty())
            .map(|(id, operation)| (id.clone(), operation.remaining.clone()))
            .collect()
    }

    fn add(&mut self, op: Operation) -> String {
        let id = Uuid::new_v4().to_string();
        self.ops.insert(id.clone(), op);
        id
    }

    pub fn prepare_edit(
        &mut self,
        account: &str,
        run: &str,
        before: &Route,
        desired: &Route,
    ) -> Result<String> {
        self.ensure_ready(account)?;
        validate_edit(before, desired)?;
        Ok(self.add(Operation::new(
            run,
            before,
            Intent::Edit {
                desired: desired.clone(),
                inverse_of: None,
            },
        )))
    }

    pub fn prepare_removal(
        &mut self,
        account: &str,
        run: &str,
        copy: &Route,
        keeper: &Route,
    ) -> Result<String> {
        self.ensure_ready(account)?;
        Ok(self.add(Operation::new(
            run,
            copy,
            Intent::Remove {
                keeper: keeper.clone(),
            },
        )))
    }

    pub(crate) fn bind_losses(&mut self, id: &str, org: &Organization) -> Result<()> {
        let op = self.ops.get(id).ok_or(STALE)?;
        if !matches!(op.intent, Intent::Remove { .. }) {
            return Err(STALE.into());
        }
        let assignment = org
            .assignments
            .get(&op.before.id)
            .cloned()
            .unwrap_or_default();
        let collections = org
            .collections
            .iter()
            .filter(|c| {
                assignment.folder.as_ref() == Some(&c.id) || assignment.tags.contains(&c.id)
            })
            .cloned()
            .collect();
        let checkpoints = self
            .ops
            .iter()
            .filter(|(_, r)| r.before.id == op.before.id && !r.remaining.is_empty())
            .map(|(key, r)| (key.clone(), r.remaining.clone()))
            .collect();
        let losses = Losses {
            assignment,
            collections,
            checkpoints,
        };
        if op
            .losses
            .as_ref()
            .is_some_and(|approved| approved != &losses)
        {
            return Err(
                "The copy's local data or undo history changed. Review the losses again.".into(),
            );
        }
        self.ops.get_mut(id).ok_or(STALE)?.losses = Some(losses);
        Ok(())
    }

    /// Validate exactly one proposed selection without approving it. The
    /// caller may present a dependency error and request a different subset.
    pub fn preview_restore(
        &self,
        account: &str,
        source: &str,
        selected: &Selection,
        fresh: &[Route],
    ) -> Result<BTreeMap<String, Route>> {
        self.ensure_ready(account)?;
        if selected.is_empty() || !unambiguous(fresh) {
            return Err(STALE.into());
        }
        selected
            .iter()
            .map(|(id, fields)| {
                let original = self
                    .ops
                    .get(id)
                    .filter(|op| op.run == source)
                    .ok_or(STALE)?;
                Ok((id.clone(), original.restore_target(fields, fresh)?))
            })
            .collect()
    }

    fn recheck_inverse(&self, op: &Operation, fresh: &[Route]) -> Result<()> {
        let Intent::Edit {
            desired,
            inverse_of: Some(source),
        } = &op.intent
        else {
            return Err(STALE.into());
        };
        let fields = changes(&op.before, desired);
        let original = self.ops.get(source).ok_or(STALE)?;
        if original.restore_target(&fields, fresh)? != *desired {
            return Err(STALE.into());
        }
        Ok(())
    }

    /// Begin only after explicit approval of these source operations and fields.
    /// Prepare all affected routes or none. Preserve the original source run.
    pub fn begin_restore(
        &mut self,
        account: &str,
        source: &str,
        run: &str,
        selected: &Selection,
        approved_archive: BTreeSet<String>,
        fresh: &[Route],
    ) -> Result<Vec<String>> {
        let targets = self.preview_restore(account, source, selected, fresh)?;
        if run.is_empty() || self.ops.values().any(|op| op.run == run) {
            return Err(STALE.into());
        }
        let mut prepared = Vec::new();
        for (id, desired) in targets {
            let latest = self.ops[&id].cursor.as_ref().ok_or(STALE)?;
            prepared.push(Operation::new(
                run,
                latest,
                Intent::Edit {
                    desired,
                    inverse_of: Some(id),
                },
            ));
        }
        self.restore = Some(Restore {
            run: run.into(),
            stopped: false,
            approved_archive: Some(approved_archive),
        });
        Ok(prepared.into_iter().map(|op| self.add(op)).collect())
    }

    pub fn pause(&mut self, account: &str, run: &str) -> Result<()> {
        self.check_account(account)?;
        let restore = self
            .restore
            .as_mut()
            .filter(|r| r.run == run)
            .ok_or(STALE)?;
        restore.approved_archive = None;
        restore.stopped = true;
        Ok(())
    }

    pub fn resume(
        &mut self,
        account: &str,
        run: &str,
        approved: &BTreeSet<String>,
        approved_archive: BTreeSet<String>,
        fresh: &[Route],
    ) -> Result<()> {
        self.settled(account)?;
        self.restore
            .as_ref()
            .filter(|r| r.run == run && r.approved_archive.is_none())
            .ok_or(STALE)?;
        if approved.is_empty() || !unambiguous(fresh) {
            return Err(STALE.into());
        }
        for id in approved {
            let op = self
                .ops
                .get(id)
                .filter(|op| op.run == run && op.state == State::Prepared)
                .ok_or(STALE)?;
            self.recheck_inverse(op, fresh)?;
        }
        for (id, op) in self.prepared_mut(run) {
            if !approved.contains(id) {
                op.state = State::Skipped;
            }
        }
        let restore = self.restore.as_mut().ok_or(STALE)?;
        restore.stopped = false;
        restore.approved_archive = Some(approved_archive);
        Ok(())
    }

    pub fn end_remaining(&mut self, account: &str, run: &str) -> Result<()> {
        self.settled(account)?;
        self.restore
            .as_ref()
            .filter(|r| r.run == run)
            .ok_or(STALE)?;
        for (_, op) in self.prepared_mut(run) {
            op.state = State::Skipped;
        }
        self.restore = None;
        Ok(())
    }

    pub(crate) fn prepared_mut(
        &mut self,
        run: &str,
    ) -> impl Iterator<Item = (&String, &mut Operation)> {
        self.ops
            .matching_mut(move |op| op.run == run && op.state == State::Prepared)
    }

    /// Ask which approved operations can go next without issuing any of them.
    /// Always reevaluate with a fresh inventory after each verified predecessor.
    pub fn preflight(
        &self,
        account: &str,
        id: &str,
        fresh: &[Route],
        org: &Organization,
    ) -> Result<()> {
        self.settled(account)?;
        let op = self
            .ops
            .get(id)
            .filter(|op| op.state == State::Prepared)
            .ok_or(STALE)?;
        let route = &op.before;
        if route.segments.is_empty() || !unambiguous(fresh) {
            return Err(STALE.into());
        }
        let archived = org
            .assignments
            .get(&route.id)
            .is_some_and(|record| record.archived);
        let inverse = matches!(
            op.intent,
            Intent::Edit {
                inverse_of: Some(_),
                ..
            }
        );
        if inverse {
            let approved = self
                .restore
                .as_ref()
                .filter(|r| r.run == op.run)
                .and_then(|r| r.approved_archive.as_ref())
                .ok_or(PAUSED)?;
            if archived && !approved.contains(&route.id) {
                return Err(ARCHIVED.into());
            }
            self.recheck_inverse(op, fresh)?;
        } else {
            if self.restore.is_some() {
                return Err(PAUSED.into());
            }
            if !op.approved || archived {
                return Err(STALE.into());
            }
        }
        if !op.unchanged(fresh) {
            return Err(STALE.into());
        }
        match &op.intent {
            Intent::Remove { keeper } => {
                if !exact_pairs(fresh, org)
                    .iter()
                    .any(|p| p.copy == route.id && p.keeper == keeper.id)
                {
                    return Err(STALE.into());
                }
            }
            Intent::Edit { desired, .. } => {
                validate_edit(route, desired)?;
                if route.title != desired.title && !desired.title.trim().is_empty() {
                    let target = fold(&desired.title);
                    // A predecessor disappearing from the inventory, being
                    // skipped or changing externally does not prove a rename.
                    let blocked = self.ops.values().any(|other| {
                        if other.run != op.run || other.before.id == route.id {
                            return false;
                        }
                        let Intent::Edit { desired: next, .. } = &other.intent else {
                            return false;
                        };
                        next.title != other.before.title
                            && (fold(&next.title) == target
                                || (fold(&other.before.title) == target
                                    && (other.state != State::Applied
                                        || other.verified.as_ref()
                                            != current(fresh, &other.before.id))))
                    });
                    if blocked
                        || fresh
                            .iter()
                            .any(|r| r.id != route.id && fold(&r.title) == target)
                    {
                        return Err(COLLISION.into());
                    }
                }
            }
        }
        Ok(())
    }

    /// Record intent immediately before a single issued request. No operation
    /// can be dispatched twice. This does not substitute for provider preflight.
    pub fn dispatch(
        &mut self,
        writer: &Writer<'_>,
        account: &str,
        id: &str,
        fresh: &[Route],
        org: &Organization,
    ) -> Result<()> {
        self.preflight(account, id, fresh, org)?;
        if matches!(self.ops[id].intent, Intent::Remove { .. }) {
            self.bind_losses(id, org)?;
        }
        self.ops.get_mut(id).ok_or(STALE)?.state = State::Pending;
        self.persist(writer)
    }

    /// Observe never resubmits a request. Persist the returned state before
    /// releasing the writer or allowing dependent work.
    pub(crate) fn observe_with_metadata(
        &mut self,
        account: &str,
        id: &str,
        observation: Observation,
        fresh: &[Route],
        metadata: Option<[u8; 32]>,
    ) -> Result<State> {
        self.check_account(account)?;
        let op = self.ops.get_mut(id).ok_or(STALE)?;
        if op.state != State::Pending {
            if op.state == State::Prepared {
                if observation != Observation::NeverSent {
                    return Err(STALE.into());
                }
                op.state = State::Unapplied;
            }
            return Ok(op.state);
        }
        op.last_observation = Some(observation);
        op.rejection_confirmed |= observation == Observation::Rejected;
        if observation != Observation::NeverSent
            && (!unambiguous(fresh)
                || (matches!(op.intent, Intent::Edit { .. }) && metadata.is_none()))
        {
            return Ok(State::Pending);
        }
        if observation == Observation::NeverSent
            || (op.rejection_confirmed
                && matches!(observation, Observation::Rejected | Observation::Readback)
                && op.unchanged(fresh))
        {
            op.state = State::Unapplied;
        } else if !op.rejection_confirmed
            && observation == Observation::Readback
            && op.applied(fresh)
        {
            op.state = State::Applied;
            if let Intent::Edit {
                desired,
                inverse_of,
            } = &op.intent
            {
                let actual = current(fresh, &op.before.id).ok_or(STALE)?.clone();
                op.verified = Some(actual.clone());
                op.verified_metadata = metadata;
                let fields = changes(&op.before, desired);
                let track = crate::mutations::track_id(&actual);
                if fields.contains(&Field::Title) {
                    self.titles.insert(
                        actual.id.clone(),
                        Title {
                            value: actual.title.clone(),
                            owner: if inverse_of.is_some() {
                                Ownership::Restored
                            } else {
                                Ownership::Managed
                            },
                            track: track.clone(),
                        },
                    );
                }
                if inverse_of.is_some()
                    && (fields.contains(&Field::Description) || fields.contains(&Field::Stops))
                {
                    self.paused_fields.insert(actual.id.clone(), track);
                }
                if let Some(source) = inverse_of {
                    let source = source.clone();
                    let original = self.ops.get_mut(&source).ok_or(STALE)?;
                    original.remaining.retain(|f| !fields.contains(f));
                    original.cursor = Some(actual);
                    original.cursor_metadata = metadata;
                } else {
                    op.cursor = Some(actual);
                    op.cursor_metadata = metadata;
                    op.remaining = fields;
                }
            } else {
                let removed = op.before.id.clone();
                for (_, old) in self.ops.matching_mut(|old| old.before.id == removed) {
                    old.remaining.clear();
                    old.cursor = None;
                    old.cursor_metadata = None;
                }
                self.titles.remove(&removed);
                self.paused_fields.remove(&removed);
            }
        }
        if self.restore.as_ref().is_some_and(|r| {
            r.approved_archive.is_some()
                && !self.ops.values().any(|op| {
                    op.run == r.run && matches!(op.state, State::Pending | State::Prepared)
                })
        }) {
            self.restore = None;
        }
        Ok(self.ops[id].state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use routesmith_adapters::store::Record;
    use routesmith_domain::{Point, Stop};
    use std::slice::from_ref;

    impl Journal {
        // These state-machine tests supply a fixed, already verified digest.
        // Provider evidence checks live in the execution tests.
        fn observe(
            &mut self,
            account: &str,
            id: &str,
            observation: Observation,
            fresh: &[Route],
        ) -> Result<State> {
            self.observe_with_metadata(account, id, observation, fresh, Some([0; 32]))
        }
    }

    const ID: &str = "42";
    fn setup() -> (tempfile::TempDir, Store, Journal) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"), dir.path().join("cache")).unwrap();
        let writer = store.writer().unwrap();
        writer.bootstrap(ID).unwrap();
        writer.set_account(Some(ID)).unwrap();
        drop(writer);
        let journal = Journal::load(&store, ID).unwrap();
        (dir, store, journal)
    }

    fn route(id: &str) -> Route {
        Route {
            id: id.into(),
            title: format!("Route {id}"),
            revision: "1".into(),
            sport: "Hiking".into(),
            visibility: "Private".into(),
            segments: vec![vec![
                Point {
                    lat: 3.,
                    lon: -12.,
                    ele: Some(10.),
                },
                Point {
                    lat: 4.,
                    lon: -11.,
                    ele: None,
                },
                Point {
                    lat: 4.,
                    lon: -10.,
                    ele: Some(20.),
                },
            ]],
            ..Route::default()
        }
    }

    fn changed(before: &Route) -> Route {
        Route {
            title: format!("Walk {}", before.id),
            description: "Pause at the orchard".into(),
            stops: vec![Stop {
                name: "Orchard".into(),
                lat: 4.,
                lon: -11.,
                highlight: None,
            }],
            ..before.clone()
        }
    }

    fn applied_edit(journal: &mut Journal, writer: &Writer<'_>, before: &Route) -> (String, Route) {
        let mut after = changed(before);
        let op = journal.prepare_edit(ID, "batch", before, &after).unwrap();
        journal
            .dispatch(writer, ID, &op, from_ref(before), &Organization::default())
            .unwrap();
        after.revision = "2".into();
        assert_eq!(
            journal
                .observe(ID, &op, Observation::Readback, from_ref(&after))
                .unwrap(),
            State::Applied
        );
        (op, after)
    }

    #[test]
    fn legacy_pending_operation_stays_blocked_after_migration() -> Result<()> {
        let (_dir, store, mut j) = setup();
        let writer = store.writer()?;
        let before = route("7");
        let op = j.prepare_edit(ID, "batch", &before, &changed(&before))?;
        j.ops.get_mut(&op).unwrap().state = State::Pending;
        let legacy = serde_json::to_value(&j).unwrap();
        writer.write(ID, Record::Journal, &legacy)?;
        let loaded = Journal::load(&store, ID)?;
        assert_eq!(loaded.ensure_ready(ID).unwrap_err(), PENDING);
        loaded.persist(&writer)?;
        assert_eq!(store.read(ID, Record::Journal)?, Some(legacy));
        assert_eq!(
            Journal::load(&store, ID)?.ensure_ready(ID).unwrap_err(),
            PENDING
        );
        Ok(())
    }

    #[test]
    fn ambiguous_request_survives_restart_and_a_late_commit_is_credited_once() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let before = route("7");
        let mut after = changed(&before);
        let op = j.prepare_edit(ID, "batch", &before, &after).unwrap();
        j.dispatch(
            &writer,
            ID,
            &op,
            from_ref(&before),
            &Organization::default(),
        )
        .unwrap();
        // Reload the durable state as it stood immediately before network I/O.
        let mut j = Journal::load(&store, ID).unwrap();
        assert_eq!(j.state(&op), Some(State::Pending));
        for observation in [Observation::TimedOut, Observation::Readback] {
            assert_eq!(
                j.observe(ID, &op, observation, from_ref(&before)).unwrap(),
                State::Pending
            );
            assert_eq!(j.ensure_ready(ID).unwrap_err(), PENDING);
            assert!(
                j.dispatch(
                    &writer,
                    ID,
                    &op,
                    from_ref(&before),
                    &Organization::default()
                )
                .is_err()
            );
        }
        after.revision = "2".into();
        let mut drift = after.clone();
        drift.segments[0][0].ele = None;
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, &[drift]).unwrap(),
            State::Pending
        );
        assert!(
            j.observe("8", &op, Observation::Readback, from_ref(&after))
                .is_err()
        );
        for _ in 0..2 {
            assert_eq!(
                j.observe(ID, &op, Observation::Readback, from_ref(&after))
                    .unwrap(),
                State::Applied
            );
            j.persist(&writer).unwrap();
            j = Journal::load(&store, ID).unwrap();
        }
        assert_eq!(j.ops.len(), 1);
        assert_eq!(j.remaining("batch")[&op].len(), 3);
        assert!(j.ensure_ready(ID).is_ok());
    }

    #[test]
    fn rejected_or_proven_unsent_is_distinct_from_timeout() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let before = route("7");
        let op = j
            .prepare_edit(ID, "batch", &before, &changed(&before))
            .unwrap();
        assert_eq!(
            j.observe(ID, &op, Observation::NeverSent, &[]).unwrap(),
            State::Unapplied
        );
        assert!(
            j.dispatch(
                &writer,
                ID,
                &op,
                from_ref(&before),
                &Organization::default()
            )
            .is_err()
        );
        let op = j
            .prepare_edit(ID, "new", &before, &changed(&before))
            .unwrap();
        j.dispatch(
            &writer,
            ID,
            &op,
            from_ref(&before),
            &Organization::default(),
        )
        .unwrap();
        assert_eq!(
            j.observe(ID, &op, Observation::Rejected, &[]).unwrap(),
            State::Pending
        );
        assert_eq!(
            j.observe(ID, &op, Observation::Rejected, from_ref(&before))
                .unwrap(),
            State::Unapplied
        );
        assert!(j.remaining("new").is_empty());
    }

    #[test]
    fn repeated_status_checks_settle_each_kind_once_without_replay() {
        let (_dir, store, _) = setup();
        let writer = store.writer().unwrap();
        let org = Organization::default();
        for kind in ["edit", "restore", "remove"] {
            for committed in [false, true] {
                let mut j = Journal::new(ID);
                let original = route("7");
                let keeper = route("9");
                let mut after = changed(&original);
                let (id, before, applied) = match kind {
                    "edit" => {
                        let op = j.prepare_edit(ID, kind, &original, &after).unwrap();
                        after.revision = "2".into();
                        (op, original, vec![after, keeper.clone()])
                    }
                    "restore" => {
                        let (_, current) = applied_edit(&mut j, &writer, &original);
                        let op = j
                            .begin_restore(
                                ID,
                                "batch",
                                kind,
                                &j.remaining("batch"),
                                BTreeSet::new(),
                                from_ref(&current),
                            )
                            .unwrap()
                            .remove(0);
                        let restored = Route {
                            revision: "3".into(),
                            ..original
                        };
                        (op, current, vec![restored, keeper.clone()])
                    }
                    _ => {
                        let op = j.prepare_removal(ID, kind, &original, &keeper).unwrap();
                        (op, original, vec![keeper.clone()])
                    }
                };
                let unchanged = [before, keeper];
                j.dispatch(&writer, ID, &id, &unchanged, &org).unwrap();
                for event in [
                    Observation::TimedOut,
                    Observation::Readback,
                    Observation::Readback,
                ] {
                    assert_eq!(
                        j.observe(ID, &id, event, &unchanged).unwrap(),
                        State::Pending
                    );
                    j.persist(&writer).unwrap();
                    j = Journal::load(&store, ID).unwrap();
                    assert_eq!(
                        j.dispatch(&writer, ID, &id, &unchanged, &org).unwrap_err(),
                        PENDING
                    );
                    let mut dependent = unchanged[1].clone();
                    dependent.title.clone_from(&unchanged[0].title);
                    assert_eq!(
                        j.prepare_edit(ID, "dependent", &unchanged[1], &dependent)
                            .unwrap_err(),
                        PENDING
                    );
                }
                let (expected, final_read) = if committed {
                    (State::Applied, applied.as_slice())
                } else {
                    // A rejection is inconclusive until the original state,
                    // including the keeper for a removal, is independently seen.
                    assert_eq!(
                        j.observe(ID, &id, Observation::Rejected, &[]).unwrap(),
                        State::Pending
                    );
                    j.persist(&writer).unwrap();
                    j = Journal::load(&store, ID).unwrap();
                    // A different client may make exactly the rejected change.
                    // Even across restarts it cannot grant us credit or undo.
                    let titles = j.titles.clone();
                    let remaining = j.remaining("batch");
                    for _ in 0..2 {
                        assert_eq!(
                            j.observe(ID, &id, Observation::Readback, &applied).unwrap(),
                            State::Pending,
                            "rejected {kind}"
                        );
                        j.persist(&writer).unwrap();
                        j = Journal::load(&store, ID).unwrap();
                        assert_eq!(j.titles, titles);
                        assert_eq!(j.remaining("batch"), remaining);
                        assert!(j.ops[&id].verified.is_none());
                        assert!(j.remaining(kind).is_empty());
                        assert_eq!(j.ensure_ready(ID).unwrap_err(), PENDING);
                    }
                    (State::Unapplied, unchanged.as_slice())
                };
                for _ in 0..2 {
                    assert_eq!(
                        j.observe(ID, &id, Observation::Readback, final_read)
                            .unwrap(),
                        expected
                    );
                    j.persist(&writer).unwrap();
                    j = Journal::load(&store, ID).unwrap();
                }
                assert_eq!(j.ops.values().filter(|op| op.run == kind).count(), 1);
                assert_eq!(j.ops[&id].run, kind);
                assert_eq!(j.state(&id), Some(expected));
                assert!(j.dispatch(&writer, ID, &id, &unchanged, &org).is_err());
                if kind == "restore" {
                    assert_eq!(j.remaining("batch").is_empty(), committed);
                }
            }
        }
    }

    #[test]
    fn removal_needs_verified_absence_and_same_keeper_and_has_no_inverse() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let copy = route("7");
        let mut keeper = route("19");
        let op = j.prepare_removal(ID, "batch", &copy, &keeper).unwrap();
        let pair = [copy, keeper.clone()];
        let mut org = Organization::default();
        org.assignments.entry("19".into()).or_default().archived = true;
        assert!(j.dispatch(&writer, ID, &op, &pair, &org).is_err());
        j.dispatch(&writer, ID, &op, &pair, &Organization::default())
            .unwrap();
        assert_eq!(
            j.observe(ID, &op, Observation::TimedOut, &pair).unwrap(),
            State::Pending
        );
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, &[]).unwrap(),
            State::Pending
        );
        keeper.visibility = "Public".into();
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, &[keeper])
                .unwrap(),
            State::Pending
        );
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, &pair[1..])
                .unwrap(),
            State::Applied
        );
        let selection = Selection::from([(op, BTreeSet::from([Field::Title]))]);
        assert!(
            j.begin_restore(ID, "batch", "undo", &selection, BTreeSet::new(), &pair[1..])
                .is_err()
        );
        assert!(j.remaining("batch").is_empty());
    }

    #[test]
    fn chains_wait_and_cycles_stay_blocked() {
        let routes = [route("1"), route("2"), route("3")];
        let org = Organization::default();
        // A cycle, an occupied name, and a chain ending in a free name.
        for (next, ready) in [("Route 1", false), ("Route 3", false), ("Route 4", true)] {
            let mut j = Journal::new(ID);
            let mut first = routes[0].clone();
            first.title.clone_from(&routes[1].title);
            let mut second = routes[1].clone();
            second.title = next.into();
            let a = j.prepare_edit(ID, "batch", &routes[0], &first).unwrap();
            let b = j.prepare_edit(ID, "batch", &routes[1], &second).unwrap();
            assert_eq!(j.preflight(ID, &a, &routes, &org).unwrap_err(), COLLISION);
            assert_eq!(j.preflight(ID, &b, &routes, &org).is_ok(), ready);
        }
    }

    #[test]
    fn rename_dependencies_require_verified_predecessors_in_each_direction() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let org = Organization::default();
        let mut routes = vec![route("1"), route("2"), route("3")];
        let mut forward = Vec::new();
        for (index, before) in routes.iter().enumerate() {
            let mut desired = before.clone();
            desired.title = format!("Route {}", index + 2);
            forward.push(j.prepare_edit(ID, "batch", before, &desired).unwrap());
        }
        // A selected dependent cannot rename its unselected predecessor. A
        // planned or issued edit alone cannot free the name either.
        assert!(j.dispatch(&writer, ID, &forward[0], &routes, &org).is_err());
        assert!(j.dispatch(&writer, ID, &forward[1], &routes, &org).is_err());
        for index in (0..3).rev() {
            let ready: Vec<_> = forward
                .iter()
                .filter(|id| j.preflight(ID, id, &routes, &org).is_ok())
                .collect();
            assert_eq!(ready, [&forward[index]]);
            j.dispatch(&writer, ID, &forward[index], &routes, &org)
                .unwrap();
            if index > 0 {
                assert!(
                    j.dispatch(&writer, ID, &forward[index - 1], &routes, &org)
                        .is_err()
                );
            }
            routes[index].title = format!("Route {}", index + 2);
            routes[index].revision = "2".into();
            assert_eq!(
                j.observe(ID, &forward[index], Observation::Readback, &routes)
                    .unwrap(),
                State::Applied
            );
        }
        let selected = j.remaining("batch");
        let inverse = j
            .begin_restore(ID, "batch", "undo", &selected, BTreeSet::new(), &routes)
            .unwrap();
        let reversed: Vec<_> = routes
            .iter()
            .map(|r| {
                inverse
                    .iter()
                    .find(|id| j.ops[*id].before.id == r.id)
                    .unwrap()
            })
            .collect();
        assert!(j.dispatch(&writer, ID, reversed[2], &routes, &org).is_err());
        let mut other = route("4");
        other.title = "ROUTE 1".into();
        routes.push(other);
        let mut archive = Organization::default();
        archive.assignments.entry("4".into()).or_default().archived = true;
        assert!(
            j.dispatch(&writer, ID, reversed[0], &routes, &archive)
                .is_err()
        );
        routes.pop();
        for index in 0..3 {
            let ready: Vec<_> = reversed
                .iter()
                .copied()
                .filter(|id| j.preflight(ID, id, &routes, &org).is_ok())
                .collect();
            assert_eq!(ready, [reversed[index]]);
            j.dispatch(&writer, ID, reversed[index], &routes, &org)
                .unwrap();
            routes[index].title = format!("Route {}", index + 1);
            routes[index].revision = "3".into();
            assert_eq!(
                j.observe(ID, reversed[index], Observation::Readback, &routes)
                    .unwrap(),
                State::Applied
            );
        }
        assert!(j.remaining("batch").is_empty());
        assert_eq!(j.ops.len(), 6);
    }

    #[test]
    fn cycles_and_their_dependents_are_never_dispatched() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let routes = [route("7"), route("8"), route("9")];
        let mut ids = Vec::new();
        for (index, borrowed) in [1, 0, 1].iter().enumerate() {
            let mut desired = routes[index].clone();
            desired.title.clone_from(&routes[*borrowed].title);
            ids.push(
                j.prepare_edit(ID, "cycle", &routes[index], &desired)
                    .unwrap(),
            );
        }
        for id in ids {
            assert!(
                j.dispatch(&writer, ID, &id, &routes, &Organization::default())
                    .is_err()
            );
            assert_eq!(j.state(&id), Some(State::Prepared));
        }
        assert_eq!(j.ops.len(), 3);
    }

    #[test]
    fn restore_cycles_and_their_dependents_cannot_use_temporary_names() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let routes = [route("7"), route("8"), route("9")];
        // Model historical checkpoints directly. The forward planner already
        // refuses to manufacture a cycle, but History must defend itself too.
        for (index, borrowed) in [1, 0, 1].iter().enumerate() {
            let actual = &routes[index];
            let before = Route {
                title: routes[*borrowed].title.clone(),
                revision: "0".into(),
                ..actual.clone()
            };
            let mut op = Operation::new(
                "batch",
                &before,
                Intent::Edit {
                    desired: actual.clone(),
                    inverse_of: None,
                },
            );
            op.state = State::Applied;
            op.verified = Some(actual.clone());
            op.verified_metadata = Some([0; 32]);
            op.cursor = Some(actual.clone());
            op.cursor_metadata = Some([0; 32]);
            op.remaining.insert(Field::Title);
            j.add(op);
        }
        let ids = j
            .begin_restore(
                ID,
                "batch",
                "undo",
                &j.remaining("batch"),
                BTreeSet::new(),
                &routes,
            )
            .unwrap();
        for id in ids {
            assert_eq!(
                j.dispatch(&writer, ID, &id, &routes, &Organization::default())
                    .unwrap_err(),
                COLLISION
            );
            assert_eq!(j.state(&id), Some(State::Prepared));
        }
        assert_eq!(j.ops.len(), 6);
        assert_eq!(j.remaining("batch").len(), 3);
    }

    #[test]
    fn a_name_vacated_externally_cannot_substitute_for_an_approved_predecessor() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let org = Organization::default();
        let a = route("7");
        let b = route("8");
        let new_a = Route {
            title: b.title.clone(),
            ..a.clone()
        };
        let new_b = Route {
            title: "Ridge".into(),
            ..b.clone()
        };
        let first = j.prepare_edit(ID, "batch", &b, &new_b).unwrap();
        let second = j.prepare_edit(ID, "batch", &a, &new_a).unwrap();
        j.observe(ID, &first, Observation::NeverSent, &[]).unwrap();
        assert_eq!(
            j.dispatch(&writer, ID, &second, &[a.clone(), new_b.clone()], &org)
                .unwrap_err(),
            COLLISION
        );

        let mut j = Journal::new(ID);
        let mut fresh = [a.clone(), b.clone()];
        for (index, mut next) in [(1, new_b), (0, new_a)] {
            let op = j.prepare_edit(ID, "batch", &fresh[index], &next).unwrap();
            j.dispatch(&writer, ID, &op, &fresh, &org).unwrap();
            next.revision = "2".into();
            fresh[index] = next;
            assert_eq!(
                j.observe(ID, &op, Observation::Readback, &fresh).unwrap(),
                State::Applied
            );
        }
        let ids = j
            .begin_restore(
                ID,
                "batch",
                "undo",
                &j.remaining("batch"),
                BTreeSet::new(),
                &fresh,
            )
            .unwrap();
        let dependent = ids.iter().find(|id| j.ops[*id].before.id == b.id).unwrap();
        j.pause(ID, "undo").unwrap();
        j.resume(
            ID,
            "undo",
            &BTreeSet::from([dependent.clone()]),
            BTreeSet::new(),
            &fresh,
        )
        .unwrap();
        fresh[0].title = "Renamed elsewhere".into();
        assert_eq!(
            j.dispatch(&writer, ID, dependent, &fresh, &org)
                .unwrap_err(),
            COLLISION
        );
        assert_eq!(j.ops.len(), 4);
    }

    #[test]
    fn restoring_only_stops_keeps_measurements_in_either_unit() -> Result<()> {
        let (_dir, store, mut j) = setup();
        let writer = store.writer()?;
        for (id, description) in [
            ("7", "42.0 km with 350 m of ascent."),
            ("8", "26.1 mi with 1148 ft of ascent."),
        ] {
            let mut before = route(id);
            before.distance = 42.;
            before.ascent = 350.;
            let mut after = changed(&before);
            after.stops[0].name = "Ås".into();
            after.description = description.into();
            let op = j.prepare_edit(ID, id, &before, &after)?;
            j.dispatch(
                &writer,
                ID,
                &op,
                from_ref(&before),
                &Organization::default(),
            )?;
            after.revision = "2".into();
            j.observe(ID, &op, Observation::Readback, from_ref(&after))?;
            let selected = Selection::from([(op.clone(), BTreeSet::from([Field::Stops]))]);
            let preview = j.preview_restore(ID, id, &selected, from_ref(&after))?;
            assert_eq!(preview[&op].description, description);
            assert!(preview[&op].stops.is_empty());
        }
        Ok(())
    }

    #[test]
    fn refreshed_stop_dependencies_are_checked_before_preview_dispatch_and_resume() {
        let (_dir, store, _) = setup();
        let writer = store.writer().unwrap();
        let org = Organization::default();
        for field in [Field::Description, Field::Stops] {
            let mut j = Journal::new(ID);
            let before = if field == Field::Description {
                changed(&route("7"))
            } else {
                route("7")
            };
            let mut after = changed(&before);
            after.description = "Flat lanes".into();
            let source = j.prepare_edit(ID, "batch", &before, &after).unwrap();
            j.dispatch(&writer, ID, &source, from_ref(&before), &org)
                .unwrap();
            after.revision = "2".into();
            j.observe(ID, &source, Observation::Readback, from_ref(&after))
                .unwrap();
            let selected = Selection::from([(source, BTreeSet::from([field]))]);
            let mut drift = after.clone();
            if field == Field::Stops {
                drift.description = "Pause at the ORCHARD".into();
            } else {
                drift.stops.clear();
            }
            assert_eq!(
                j.preview_restore(ID, "batch", &selected, from_ref(&drift))
                    .unwrap_err(),
                DEPENDENCY
            );
            let preview = j
                .preview_restore(ID, "batch", &selected, from_ref(&after))
                .unwrap();
            assert_eq!(
                changes(&after, preview.values().next().unwrap()),
                BTreeSet::from([field])
            );
            assert!(j.restore_status().is_none());
            let op = j
                .begin_restore(
                    ID,
                    "batch",
                    "undo",
                    &selected,
                    BTreeSet::new(),
                    from_ref(&after),
                )
                .unwrap()
                .remove(0);
            assert_eq!(
                j.dispatch(&writer, ID, &op, from_ref(&drift), &org)
                    .unwrap_err(),
                DEPENDENCY
            );
            j.pause(ID, "undo").unwrap();
            assert_eq!(
                j.resume(
                    ID,
                    "undo",
                    &BTreeSet::from([op.clone()]),
                    BTreeSet::new(),
                    from_ref(&drift)
                )
                .unwrap_err(),
                DEPENDENCY
            );
            assert_eq!(j.restore_status(), Some(("undo", RestoreStatus::Stopped)));
            assert_eq!(j.state(&op), Some(State::Prepared));
            j.end_remaining(ID, "undo").unwrap();
            assert_eq!(j.state(&op), Some(State::Skipped));
        }
    }

    #[test]
    fn combined_inverse_excludes_permanent_deletion_and_end_releases_only_unissued_edits() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let org = Organization::default();
        let mut before = changed(&route("7"));
        before.description = "Meet at the Mill".into();
        before.stops[0].name = "Mill".into();
        let (source, after) = applied_edit(&mut j, &writer, &before);
        let (other, untouched) = applied_edit(&mut j, &writer, &route("8"));
        let pair = [route("9"), route("10")];
        let deletion = j.prepare_removal(ID, "batch", &pair[0], &pair[1]).unwrap();
        let mut fresh = vec![after.clone(), untouched, pair[1].clone(), pair[0].clone()];
        j.dispatch(&writer, ID, &deletion, &fresh, &org).unwrap();
        fresh.pop();
        assert_eq!(
            j.observe(ID, &deletion, Observation::Readback, &fresh)
                .unwrap(),
            State::Applied
        );
        let selected = j.remaining("batch");
        assert_eq!(selected.len(), 2);
        assert!(!selected.contains_key(&deletion));
        for field in [Field::Description, Field::Stops] {
            let one = Selection::from([(source.clone(), BTreeSet::from([field]))]);
            assert_eq!(
                j.preview_restore(ID, "batch", &one, &fresh).unwrap_err(),
                DEPENDENCY
            );
            assert!(
                j.begin_restore(ID, "batch", "undo", &one, BTreeSet::new(), &fresh)
                    .is_err()
            );
            assert!(j.restore_status().is_none());
        }
        let preview = j.preview_restore(ID, "batch", &selected, &fresh).unwrap();
        assert_eq!(preview[&source].stops, before.stops);
        assert_eq!(preview[&source].description, before.description);
        assert_eq!(j.ops.len(), 3);
        let ids = j
            .begin_restore(ID, "batch", "undo", &selected, BTreeSet::new(), &fresh)
            .unwrap();
        let first = ids
            .iter()
            .find(|id| j.ops[*id].before.id == before.id)
            .unwrap();
        let remaining = ids.iter().find(|id| *id != first).unwrap();
        j.dispatch(&writer, ID, first, &fresh, &org).unwrap();
        fresh[0] = Route {
            revision: "3".into(),
            ..before
        };
        assert_eq!(
            j.observe(ID, first, Observation::Readback, &fresh).unwrap(),
            State::Applied
        );
        j.pause(ID, "undo").unwrap();
        assert_eq!(
            j.dispatch(&writer, ID, remaining, &fresh, &org)
                .unwrap_err(),
            PAUSED
        );
        j.end_remaining(ID, "undo").unwrap();
        j.persist(&writer).unwrap();
        let j = Journal::load(&store, ID).unwrap();
        assert_eq!(j.state(first), Some(State::Applied));
        assert_eq!(j.state(remaining), Some(State::Skipped));
        assert_eq!(j.state(&deletion), Some(State::Applied));
        assert_eq!(j.ops[&source].verified.as_ref(), Some(&after));
        assert_eq!(
            j.remaining("batch"),
            Selection::from([(other.clone(), selected[&other].clone())])
        );
    }

    #[test]
    fn partial_restore_moves_only_the_cursor_and_keeps_source_evidence() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let before = route("7");
        let (source, after) = applied_edit(&mut j, &writer, &before);
        let org = Organization::default();
        let selection = |fields: &[Field]| {
            Selection::from([(source.clone(), fields.iter().copied().collect())])
        };
        let begin = |j: &mut Journal, run: &str, fields: &[Field], actual: &Route| {
            j.begin_restore(
                ID,
                "batch",
                run,
                &selection(fields),
                BTreeSet::new(),
                from_ref(actual),
            )
        };
        assert_eq!(
            begin(&mut j, "undo", &[Field::Stops], &after).unwrap_err(),
            DEPENDENCY
        );
        let op = begin(&mut j, "undo", &[Field::Title], &after)
            .unwrap()
            .remove(0);
        j.dispatch(&writer, ID, &op, from_ref(&after), &org)
            .unwrap();
        let mut partial = after.clone();
        partial.title.clone_from(&before.title);
        partial.revision = "3".into();
        assert_eq!(
            j.observe(ID, &op, Observation::TimedOut, from_ref(&after))
                .unwrap(),
            State::Pending
        );
        assert!(j.end_remaining(ID, "undo").is_err());
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, from_ref(&partial))
                .unwrap(),
            State::Applied
        );
        assert!(begin(&mut j, "again", &[Field::Title], &partial).is_err());
        assert_eq!(
            j.remaining("batch")[&source],
            BTreeSet::from([Field::Description, Field::Stops])
        );
        assert_eq!(j.ops[&source].verified.as_ref(), Some(&after));
        let op = begin(
            &mut j,
            "again",
            &[Field::Description, Field::Stops],
            &partial,
        )
        .unwrap()
        .remove(0);
        assert!(
            j.dispatch(&writer, ID, &op, from_ref(&after), &org)
                .is_err()
        );
        j.dispatch(&writer, ID, &op, from_ref(&partial), &org)
            .unwrap();
        let mut restored = before.clone();
        restored.revision = "4".into();
        assert_eq!(
            j.observe(ID, &op, Observation::Readback, &[restored])
                .unwrap(),
            State::Applied
        );
        assert_eq!(j.ops[&source].before, before);
        assert_eq!(j.ops[&source].verified.as_ref(), Some(&after));
        assert!(j.remaining("batch").is_empty());
    }

    #[test]
    fn interrupted_mixed_restore_cannot_resume_more_than_the_approved_subset() {
        let (_dir, store, mut j) = setup();
        let writer = store.writer().unwrap();
        let mut fresh = Vec::new();
        let mut selected = Selection::new();
        for n in 1..=4 {
            let (id, after) = applied_edit(&mut j, &writer, &route(&n.to_string()));
            selected.insert(id, BTreeSet::from([Field::Title]));
            fresh.push(after);
        }
        let ops = j
            .begin_restore(ID, "batch", "undo", &selected, BTreeSet::new(), &fresh)
            .unwrap();
        j.persist(&writer).unwrap();
        let mut j = Journal::load(&store, ID).unwrap();
        assert_eq!(
            j.restore_status(),
            Some(("undo", RestoreStatus::Interrupted))
        );
        assert_eq!(j.ensure_ready(ID).unwrap_err(), PAUSED);
        assert!(j.prepare_removal(ID, "auto", &fresh[0], &fresh[1]).is_err());
        let mut org = Organization::default();
        let archived = j.ops[&ops[0]].before.id.clone();
        org.assignments
            .entry(archived.clone())
            .or_default()
            .archived = true;
        assert_eq!(
            j.dispatch(&writer, ID, &ops[0], &fresh, &org).unwrap_err(),
            PAUSED
        );
        let subset = BTreeSet::from([ops[0].clone()]);
        assert!(
            j.resume(
                ID,
                "undo",
                &BTreeSet::from(["unknown".into()]),
                BTreeSet::new(),
                &fresh
            )
            .is_err()
        );
        j.resume(ID, "undo", &subset, BTreeSet::new(), &fresh)
            .unwrap();
        assert_eq!(
            j.dispatch(&writer, ID, &ops[0], &fresh, &org).unwrap_err(),
            ARCHIVED
        );
        j.pause(ID, "undo").unwrap();
        assert_eq!(j.restore_status(), Some(("undo", RestoreStatus::Stopped)));
        assert!(
            j.resume(
                ID,
                "undo",
                &BTreeSet::from([ops[1].clone()]),
                BTreeSet::new(),
                &fresh
            )
            .is_err()
        );
        j.resume(
            ID,
            "undo",
            &subset,
            BTreeSet::from([archived.clone()]),
            &fresh,
        )
        .unwrap();
        j.dispatch(&writer, ID, &ops[0], &fresh, &org).unwrap();
        j.pause(ID, "undo").unwrap();
        assert_eq!(j.end_remaining(ID, "undo").unwrap_err(), PENDING);
        j.observe(ID, &ops[0], Observation::Rejected, &fresh)
            .unwrap();
        j.end_remaining(ID, "undo").unwrap();
        assert!(org.assignments[&archived].archived);
        assert!(j.ensure_ready(ID).is_ok());
        assert_eq!(j.remaining("batch").len(), 4);
        assert!(
            ops[1..]
                .iter()
                .all(|id| j.state(id) == Some(State::Skipped))
        );
    }
}
