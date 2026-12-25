//! One job lifecycle and policy for interactive and timer launches.
use super::*;
use crate::{RouteUpdate, maintenance::Journal};
use routesmith_domain::policy::Pair;
use std::cell::RefCell;

#[cfg(all(test, not(feature = "synthetic")))]
mod disposable;

pub(super) struct Job<'a> {
    app: &'a Desktop,
    send: &'a dyn Fn(Progress),
    state: RefCell<Progress>,
    id: String,
}
impl<'a> Job<'a> {
    pub(super) fn new(app: &'a Desktop, account: &str, send: &'a impl Fn(Progress)) -> Self {
        let id = random();
        let job = Self {
            app,
            send,
            id: id.clone(),
            state: RefCell::new(Progress {
                account: account.to_string(),
                job: id,
                sequence: 0,
                completed: 0,
                total: 0,
                finished: false,
                failed: false,
                verified: 0,
                review: None,
                phase: String::new(),
            }),
        };
        job.update("Preflight", 0, 0);
        job
    }
    fn update(&self, phase: &str, done: usize, total: usize) {
        let mut p = self.state.borrow_mut();
        p.sequence += 1;
        p.phase = phase.into();
        p.completed = done;
        p.total = total;
        if phase == "Verification" {
            p.verified = done;
        }
        self.app.publish(&p, &self.send)
    }
    pub(super) fn finish(&self, failed: bool) {
        let mut p = self.state.borrow_mut();
        p.finished = true;
        p.failed = failed;
        p.sequence += 1;
        p.phase = if failed {
            "Needs attention"
        } else if self.stopped() {
            "Stopped"
        } else {
            "Complete"
        }
        .into();
        self.app.publish(&p, &self.send)
    }
    fn stopped(&self) -> bool {
        self.app.is_stopped(&self.id)
    }
    pub(super) fn dispatch(
        &self,
        writer: &Writer<'_>,
        s: &Snapshot,
        plan: mutations::Plan,
        usage: &Run,
    ) -> Result<Run> {
        self.update("Saving", 0, 0);
        let run = mutations::execute_reporting(
            &self.app.store,
            writer,
            s,
            plan,
            || self.stopped(),
            |phase, done, total, counts| {
                self.state.borrow_mut().review = counts;
                self.update(phase, done, total);
            },
            usage,
        )?;
        analysis::observe(&self.app.store, writer, &s.account)?;
        Ok(run)
    }
}

pub fn scheduled_auto(
    store: &Store,
    writer: &Writer<'_>,
    account: &str,
    prefs: &Preferences,
) -> Result<schedule::Outcome> {
    let app = Desktop {
        review_session: uuid::Uuid::new_v4(),
        store: store.clone(),
        pending: Mutex::default(),
        current: Mutex::default(),
        canceled: Mutex::default(),
        picker: Mutex::default(),
        #[cfg(feature = "synthetic")]
        _sandbox: None,
    };
    let s = app.snapshot()?.ok_or(STALE)?;
    if s.account != account || s.preferences != *prefs {
        return Err(STALE.into());
    }
    let run = app.run(writer, s, "Daily", None, |_| {})?;
    // Interactive callers need the saved run even on failure. The scheduler
    // also needs a failure exit status so it never reports that run as a success.
    if matches!(run.status.as_str(), "failed" | "unresolved") {
        return Err("Daily sync needs attention. Check History.".into());
    }
    Ok(schedule::Outcome::from_run(&run))
}

impl Desktop {
    pub fn stop(&self, account: &str, job: &str) -> Result<()> {
        let guard = self.current.lock().unwrap();
        if !guard
            .as_ref()
            .is_some_and(|p| p.job == job && p.account == account && !p.finished)
        {
            drop(guard);
            return self.store.stop_job(account, job);
        }
        if guard
            .as_ref()
            .is_some_and(|p| matches!(p.phase.as_str(), "Preflight" | "Discovery"))
        {
            self.store.stop_job(account, job)?;
        }
        *self.canceled.lock().unwrap() = Some(job.to_owned());
        Ok(())
    }
    pub(super) fn is_stopped(&self, id: &str) -> bool {
        if self.canceled.lock().unwrap().as_deref() == Some(id) {
            return true;
        }
        let current = self.current.lock().unwrap();
        current
            .as_ref()
            .is_some_and(|p| p.job == id && self.store.stopped(&p.account, id))
    }
    pub fn schedule(&self, scope: &Scope, enabled: bool) -> Result<()> {
        let (writer, s) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        schedule::configure(&self.store, &writer, &s, enabled)
    }
    pub fn prepare_edit(
        &self,
        scope: Scope,
        id: &str,
        fields: Vec<String>,
        alternate: bool,
    ) -> Result<Preview> {
        let s = self.checked(&scope)?;
        let route = analysis::selected(&s, id, &fields, alternate)?;
        let (plan, message) = mutations::prepare(&self.store, &s, "Review", vec![route], vec![])?;
        Ok(self.preview(scope, Intent::Mutation(Box::new(plan)), message))
    }
    pub fn prepare_removal(&self, scope: Scope, copy: String, keeper: String) -> Result<Preview> {
        let s = self.checked(&scope)?;
        let pair = Pair { copy, keeper };
        if !s.pairs.contains(&pair) {
            return Err(STALE.into());
        }
        let (plan, message) =
            mutations::prepare(&self.store, &s, "Duplicates", vec![], vec![pair])?;
        Ok(self.preview(scope, Intent::Mutation(Box::new(plan)), message))
    }
    pub fn prepare_restore(
        &self,
        scope: Scope,
        run: &str,
        ids: Vec<String>,
        fields: Vec<String>,
        resume: bool,
    ) -> Result<Preview> {
        let s = self.checked(&scope)?;
        let prepare = if resume {
            mutations::prepare_resume
        } else {
            mutations::prepare_restore
        };
        let (plan, summary) = prepare(&self.store, &s, run, ids, fields)?;
        let mut preview = self.preview(scope, Intent::Mutation(Box::new(plan)), summary.details);
        preview.title = Some(summary.title);
        Ok(preview)
    }
    pub fn resolve(&self, scope: &Scope, run: &str, end: bool) -> Result<Run> {
        let (writer, s) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        let r = mutations::resolve(&self.store, &writer, &s, run, end)?;
        analysis::observe(&self.store, &writer, &s.account)?;
        Ok(r)
    }
    #[cfg(any(test, feature = "synthetic"))]
    pub fn analyze(&self, scope: &Scope, send: impl Fn(Progress)) -> Result<Run> {
        let (writer, s) = self.exclusive(scope)?;
        self.run(&writer, s, "Analysis", None, send)
    }
    #[cfg(any(test, feature = "synthetic"))]
    pub fn auto(&self, scope: &Scope, send: impl Fn(Progress)) -> Result<Run> {
        let (writer, s) = self.exclusive(scope)?;
        self.run(&writer, s, "Full Auto", None, send)
    }
    pub fn update_routes(
        &self,
        scope: &Scope,
        request: &RouteUpdate,
        send: impl Fn(Progress),
    ) -> Result<Run> {
        let (writer, s) = self.exclusive(scope)?;
        if request.ids.is_empty() || s.inventory.refreshed.is_none() {
            return Err("Select active routes from a refreshed library.".into());
        }
        let active = s
            .inventory
            .routes
            .iter()
            .filter(|r| {
                request.ids.contains(&r.id)
                    && !s
                        .organization
                        .assignments
                        .get(&r.id)
                        .is_some_and(|a| a.archived)
            })
            .count();
        if active != request.ids.len()
            || (request.all_active
                && s.inventory.routes.iter().any(|r| {
                    !request.ids.contains(&r.id)
                        && !s
                            .organization
                            .assignments
                            .get(&r.id)
                            .is_some_and(|a| a.archived)
                }))
        {
            return Err(STALE.into());
        }
        let source = if request.automatic {
            "Update"
        } else {
            "Analysis"
        };
        self.run(&writer, s, source, Some(request), send)
    }
    fn run(
        &self,
        writer: &Writer<'_>,
        s: Snapshot,
        source: &str,
        request: Option<&RouteUpdate>,
        send: impl Fn(Progress),
    ) -> Result<Run> {
        *self.pending.lock().unwrap() = None;
        crate::usage::reconcile(&self.store, writer, &s.account)?;
        let job = Job::new(self, &s.account, &send);
        let mut usage = Run {
            id: job.id.clone(),
            source: source.into(),
            at: Utc::now().timestamp_millis(),
            status: "completed".into(),
            cost: Some(0.),
            ..Default::default()
        };
        let _lease = match writer.job_lease(&s.account, &job.id) {
            Ok(lease) => lease,
            Err(e) => {
                job.finish(true);
                return Err(e);
            }
        };
        let result = job.perform(writer, &s, &mut usage, request);
        let result = match result {
            Ok(Some(committed)) => Ok(committed),
            // Do not replace an uncommitted response with in-memory totals.
            Err(e) if e == crate::usage::RECORDING => Err(e),
            outcome => {
                if let Err(message) = outcome {
                    usage.message = message;
                    usage.status = "failed".into();
                }
                if job.stopped() {
                    usage.status = "stopped".into();
                }
                save_summary(&self.store, writer, &s.account, usage)
            }
        };
        let result = result.and_then(|run| {
            if crate::usage::load(&self.store, &s.account)?.is_some() {
                crate::usage::retire(writer, &s.account)?;
            }
            Ok(run)
        });
        job.finish(
            result.as_ref().is_err()
                || result
                    .as_ref()
                    .is_ok_and(|r| matches!(r.status.as_str(), "failed" | "unresolved")),
        );
        result
    }
}

fn save_summary(store: &Store, writer: &Writer<'_>, account: &str, run: Run) -> Result<Run> {
    let mut history: Vec<Run> = store.read(account, Record::Summary)?.unwrap_or_default();
    if let Some(saved) = history.iter_mut().find(|h| h.id == run.id) {
        // Dispatch published the opening or verified batch before a later
        // error. The private journal can be newer. Keep all recovery rows,
        // counts and usage, and do not touch the journal or expire anything.
        if saved.status == "unresolved" {
            saved.message = format!(
                "{} Check status in History before making further changes.",
                run.message
            );
        } else {
            saved.status = "failed".into();
            saved.message = format!(
                "{} Local records could not be fully updated. Refresh the library. {}",
                saved.message, run.message
            );
        }
        let saved = saved.clone();
        writer.write(account, Record::Summary, &history)?;
        return Ok(saved);
    }
    history.insert(0, run.clone());
    mutations::retain(store, writer, account, &mut history, run.at)?;
    writer.write(account, Record::Summary, &history)?;
    Ok(run)
}
impl Job<'_> {
    fn perform(
        &self,
        writer: &Writer<'_>,
        launch: &Snapshot,
        usage: &mut Run,
        request: Option<&RouteUpdate>,
    ) -> Result<Option<Run>> {
        let store = &self.app.store;
        let prefs = &launch.preferences;
        let auto = usage.source != "Analysis";
        let editing = request.map_or(
            !auto || prefs.titles || prefs.descriptions || prefs.stops,
            |u| u.fields.contains(&true),
        );
        let removing = launch.policy.enabled
            && (usage.source == "Daily"
                || cfg!(any(test, feature = "synthetic")) && usage.source == "Full Auto");
        if auto {
            // A crash can leave a verified operation with an unresolved run.
            // Wait for explicit readback before replacing the cached inventory.
            mutations::require_resolved(launch)?;
            Journal::load(store, &launch.account)?.ensure_ready(&launch.account)?;
        }
        if self.stopped() {
            return Ok(None);
        }
        self.update("Discovery", 0, 0);
        #[cfg(feature = "synthetic")]
        let routes = mutations::fixture(store, &launch.account)?;
        #[cfg(all(test, not(feature = "synthetic")))]
        let routes = disposable::discover(launch, &usage.source)?;
        #[cfg(not(any(test, feature = "synthetic")))]
        let routes = komoot::refresh_cached(
            &vault::load_session(&launch.account)?,
            &launch.inventory.routes,
            store,
            &self.id,
            |done, total| self.update("Discovery", done, total),
        )?;
        if self.stopped() {
            return Ok(None);
        }
        let changed = request.is_some_and(|update| {
            // Validate the full selected set before fetching any paid evidence.
            let selected = |r: &&Route| {
                update.ids.contains(&r.id)
                    || (update.all_active
                        && !launch
                            .organization
                            .assignments
                            .get(&r.id)
                            .is_some_and(|a| a.archived))
            };
            let mut before = launch
                .inventory
                .routes
                .iter()
                .filter(selected)
                .map(|r| (&r.id, r))
                .collect::<std::collections::BTreeMap<_, _>>();
            let changed = routes.iter().filter(selected).any(|fresh| {
                let Some(cached) = before.remove(&fresh.id) else {
                    return true;
                };
                // Older downloads lack elevation evidence. Compare every other field on repair.
                if cached.elevation_fingerprint.is_none() && fresh.elevation_fingerprint.is_some() {
                    let mut repaired = cached.clone();
                    repaired.elevation_fingerprint = fresh.elevation_fingerprint;
                    repaired != *fresh
                } else {
                    cached != fresh
                }
            });
            changed || !before.is_empty()
        });
        if auto || routes != launch.inventory.routes || launch.inventory.refreshed.is_none() {
            writer.write(
                &launch.account,
                Record::Downloads,
                &Inventory {
                    routes,
                    refreshed: Some(usage.at),
                },
            )?;
        }
        let pending = analysis::observe(store, writer, &launch.account)?;
        // Keep the discovery result, but never transfer approval to a changed route.
        if changed {
            return Err(UPDATE_CHANGED.into());
        }
        let fresh = self.app.snapshot()?.ok_or(STALE)?;
        if fresh.account != launch.account || fresh.preferences != *prefs {
            return Err(STALE.into());
        }
        if let Some(update) = request {
            let active = fresh
                .inventory
                .routes
                .iter()
                .filter(|r| {
                    !fresh
                        .organization
                        .assignments
                        .get(&r.id)
                        .is_some_and(|a| a.archived)
                })
                .map(|r| &r.id)
                .collect::<std::collections::BTreeSet<_>>();
            if fresh.inventory.refreshed.is_none()
                || (update.all_active && active.len() != update.ids.len())
                || !update.ids.iter().all(|id| active.contains(id))
            {
                return Err(UPDATE_CHANGED.into());
            }
        }
        let active = fresh
            .inventory
            .routes
            .iter()
            .filter(|r| {
                !fresh
                    .organization
                    .assignments
                    .get(&r.id)
                    .is_some_and(|a| a.archived)
            })
            .count();
        usage.archived = fresh.inventory.routes.len() - active;
        usage.pairs = fresh.pairs.len();
        let mut changes = vec![];
        let active = request.map_or(active, |u| u.ids.len());
        if editing {
            self.update("Analysis", 0, active);
            changes = analysis::evaluate(
                store,
                writer,
                &fresh,
                &pending,
                request,
                usage,
                || self.stopped(),
                |done| self.update("Analysis", done, active),
            )?;
        } else {
            usage.checked = active;
        }
        if !auto || self.stopped() {
            return Ok(None);
        }
        let rechecked = self.app.snapshot()?.ok_or(STALE)?;
        let removals = if removing && rechecked.policy == launch.policy {
            rechecked
                .pairs
                .iter()
                .filter(|p| usage.source == "Daily" || displayed_pair(launch, &rechecked, p))
                .cloned()
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        changes.retain(|r| !removals.iter().any(|pair| pair.copy == r.id));
        if changes.is_empty() && removals.is_empty() {
            usage.status = "unchanged".into();
            return Ok(None);
        }
        let plan =
            mutations::prepare_automatic(store, &rechecked, usage, request, changes, removals)?;
        self.dispatch(writer, &rechecked, plan, usage).map(Some)
    }
}
fn displayed_pair(launch: &Snapshot, fresh: &Snapshot, pair: &Pair) -> bool {
    launch.pairs.contains(pair)
        && [&pair.keeper, &pair.copy].into_iter().all(|id| {
            let original = launch.inventory.routes.iter().find(|r| &r.id == id);
            original.is_some() && original == fresh.inventory.routes.iter().find(|r| &r.id == id)
        })
}
