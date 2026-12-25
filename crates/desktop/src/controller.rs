//! The app retains this entity across Library views. GPUI updates stay on the
//! foreground thread. The engine and the index only receive owned Rust data.

mod actions;
mod maps;
mod observer;

pub(crate) use actions::{Confirmation, Intent, disclosure};

use crate::{model::LibraryIndex, tiles::Tiles};
use async_channel::bounded;
use gpui_kit::{BackgroundExecutor, Context, DedicatedExecutor, Task};
use routesmith_application::{Desktop, Preferences, Progress, Scope, Snapshot};
use routesmith_domain::library::Edit;
use std::{rc::Rc, sync::Arc};

type Publication = (Arc<Desktop>, Option<Arc<LibraryIndex>>);

enum Outcome {
    Snapshot,
    Notice(String),
    AiCredential {
        account: String,
        endpoint: String,
        present: bool,
        message: String,
    },
    Bulk(String),
    Export(String, Vec<routesmith_application::export::Outcome>),
    Local(LocalChange),
    Undone(String),
    Session(Option<String>),
    Prepared(Confirmation),
    Run(String),
    UpdateRejected(String),
    Grant,
}

/// A foreground receipt references the reconciled snapshot, never the first History row.
/// Recovery is derived separately from *all* outstanding runs, even after dismissal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunDisposition {
    Clean,
    Unchanged,
    Partial,
    Stopped,
    Failed,
    Recovery,
}

struct RunKey {
    account: String,
    id: String,
}

pub(crate) struct RunResult<'a> {
    pub(crate) run: &'a routesmith_application::Run,
    pub(crate) disposition: RunDisposition,
}

impl<'a> RunResult<'a> {
    fn new(run: &'a routesmith_application::Run) -> Self {
        use RunDisposition::*;
        let disposition = match run.status.as_str() {
            "unresolved" | "paused" => Recovery,
            "stopped" => Stopped,
            "completed" | "unchanged"
                if run.deferred > 0
                    || !run.gaps.is_empty()
                    || run.uncertain_request
                    || run
                        .changes
                        .iter()
                        .any(|c| matches!(c.status.as_str(), "skipped" | "failed")) =>
            {
                Partial
            }
            "unchanged" => Unchanged,
            "completed" => Clean,
            _ => Failed,
        };
        Self { run, disposition }
    }
}

pub(crate) struct ExportReport {
    pub(crate) failed: std::collections::HashSet<String>,
    entries: Vec<routesmith_application::export::Outcome>,
    pub(crate) summary: String,
}

impl ExportReport {
    pub(crate) fn new(results: Vec<routesmith_application::export::Outcome>) -> Self {
        let count = results.len();
        let mut failed = std::collections::HashSet::new();
        for entry in &results {
            if entry.published.is_err() {
                failed.insert(entry.id.clone());
            }
        }
        let summary = format!(
            "{} exported · {} skipped",
            count - failed.len(),
            failed.len()
        );
        Self {
            failed,
            entries: results,
            summary,
        }
    }

    pub(crate) fn details(&self) -> String {
        self.entries
            .iter()
            .map(|entry| format!("Route {} · {entry}", entry.id))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Ordinary local changes (including Archive) intersect selection with fresh matches.
#[derive(Default)]
pub(crate) enum SelectionEffect {
    #[default]
    Reconcile,
    OrganizationReplaced,
    ExportFinished,
}

pub(crate) struct LocalChange {
    pub(crate) first: String,
    pub(crate) bulk_message: Option<String>,
    receipt: Box<routesmith_application::LocalUndo>,
}

enum Failure {
    AccountChanged,
    Command(String),
}

struct Workers {
    commands: DedicatedExecutor,
    controls: DedicatedExecutor,
}

enum Control {
    Validate(String),
    Stop { account: String, job: String },
    Revoke { account: String },
}

impl Workers {
    fn new(background: &BackgroundExecutor) -> Self {
        let executor = background.scheduler_executor();
        Self {
            commands: DedicatedExecutor::new(&executor),
            controls: DedicatedExecutor::new(&executor),
        }
    }

    // Stop and withdrawal must reach the engine while a writer is blocked.
    fn control(&self, desktop: Arc<Desktop>, request: Control) -> Task<Result<(), String>> {
        self.controls.spawn(async move {
            match request {
                Control::Stop { account, job } => desktop.stop(&account, &job),
                Control::Revoke { account } => desktop.revoke(&account),
                Control::Validate(stamp) if desktop.stamp()? != stamp => {
                    Err("The library changed. Refresh to see the latest routes.".into())
                }
                Control::Validate(_) => Ok(()),
            }
        })
    }
}

pub(crate) struct Controller {
    pub(crate) index: Option<Arc<LibraryIndex>>,
    pub(crate) busy: bool,
    pub(crate) notice: Option<String>,
    ai_credential: Option<(String, String, bool)>,
    pub(crate) selection_effect: SelectionEffect,
    pub(crate) export_report: Option<ExportReport>,
    pub(crate) undo: Option<LocalChange>,
    pub(crate) restored_route: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) progress: Option<Progress>,
    pub(crate) pending: Option<Confirmation>,
    pub(crate) choosing: Option<Confirmation>,
    last_run: Option<RunKey>,
    pub(crate) stop_requested: bool,
    pub(crate) revoking: bool,
    withdrawn_revision: Option<u64>,
    pub(crate) tiles: Tiles,
    preparing: Option<u64>,
    awaiting_run: Option<String>,
    external: bool,
    monitor: Option<Task<()>>,
    observation: Option<Task<()>>,
    last_clock: Option<routesmith_application::schedule::Clock>,
    pub(crate) daily_pending: bool,
    pub(crate) cache_bytes: Option<Result<u64, String>>,
    pub(crate) measuring_cache: Option<Task<()>>,
    #[cfg(any(test, feature = "window-check"))]
    sandbox: Option<Arc<Desktop>>,
    picker: Option<Task<()>>,
    desktop: Option<Arc<Desktop>>,
    fixture: Option<&'static str>,
    generation: u64,
    workers: Rc<Workers>,
    completion: Option<Task<()>>,
    #[cfg(any(test, feature = "window-check"))]
    idle: Option<async_channel::Receiver<()>>,
    #[cfg(test)]
    fail_refresh: bool,
}

fn scope(snapshot: &Snapshot) -> Scope {
    Scope {
        account: snapshot.account.clone(),
        version: snapshot.version.clone(),
    }
}

fn read(desktop: &Desktop) -> Result<Snapshot, String> {
    desktop
        .snapshot()?
        .ok_or_else(|| "No account is open.".into())
}

#[cfg(not(any(feature = "preview", test)))]
fn open(_: Option<&str>, _: &dyn Fn(Progress)) -> Result<Arc<Desktop>, String> {
    Desktop::open().map(Arc::new)
}

#[cfg(any(feature = "preview", test))]
fn open(fixture: Option<&str>, progress: &dyn Fn(Progress)) -> Result<Arc<Desktop>, String> {
    let desktop = Arc::new(match fixture {
        Some(name) => Desktop::open_fixture(name)?,
        None => Desktop::open_preview()?,
    });
    desktop.connect(None, String::new(), String::new())?;
    let initial = read(&desktop)?;
    desktop.refresh(&scope(&initial), progress)?;
    Ok(desktop)
}

impl Controller {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self::start(None, cx)
    }

    #[cfg(test)]
    pub(crate) fn for_fixture(name: &'static str, cx: &mut Context<Self>) -> Self {
        Self::start(Some(name), cx)
    }

    fn start(fixture: Option<&'static str>, cx: &mut Context<Self>) -> Self {
        let mut controller = Self {
            index: None,
            busy: false,
            notice: None,
            ai_credential: None,
            selection_effect: SelectionEffect::Reconcile,
            export_report: None,
            undo: None,
            restored_route: None,
            error: None,
            progress: None,
            pending: None,
            choosing: None,
            last_run: None,
            stop_requested: false,
            revoking: false,
            withdrawn_revision: None,
            tiles: Tiles::default(),
            preparing: None,
            awaiting_run: None,
            external: false,
            monitor: None,
            observation: None,
            last_clock: None,
            daily_pending: false,
            cache_bytes: None,
            measuring_cache: None,
            #[cfg(any(test, feature = "window-check"))]
            sandbox: None,
            picker: None,
            desktop: None,
            fixture,
            generation: 0,
            workers: Rc::new(Workers::new(cx.background_executor())),
            completion: None,
            #[cfg(any(test, feature = "window-check"))]
            idle: None,
            #[cfg(test)]
            fail_refresh: false,
        };
        controller.retry(cx);
        controller.monitor(cx);
        controller
    }

    pub(crate) fn record_run(&mut self, id: String) {
        self.last_run = self.snapshot().map(|s| RunKey {
            account: s.account.clone(),
            id,
        });
    }

    pub(crate) fn run_result(&self) -> Option<RunResult<'_>> {
        let snapshot = self.snapshot()?;
        let key = self.last_run.as_ref()?;
        if key.account != snapshot.account {
            return None;
        }
        snapshot
            .history
            .iter()
            .find(|r| r.id == key.id)
            .map(RunResult::new)
    }

    pub(crate) fn snapshot(&self) -> Option<&Arc<Snapshot>> {
        self.index.as_ref().map(|index| &index.snapshot)
    }

    pub(crate) fn needs_record(&self) -> bool {
        self.awaiting_run.is_some()
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        if self.awaiting_run.is_some() {
            self.reload(cx);
        } else if self.desktop.is_some() {
            self.refresh(cx);
        } else {
            let fixture = self.fixture;
            self.submit(cx, move |progress| open(fixture, progress));
        }
    }

    pub(crate) fn connect(&mut self, email: String, password: String, cx: &mut Context<Self>) {
        let Some(desktop) = self.desktop.clone() else {
            return;
        };
        if email.trim().is_empty() || password.is_empty() {
            self.error = Some("Enter your Komoot email and password.".into());
            cx.notify();
            return;
        }
        let previous = self.snapshot().map(|s| scope(s));
        self.command(cx, move |progress| {
            desktop.connect(previous, email, password)?;
            let session = read(&desktop)?;
            let issue = desktop.refresh(&scope(&session), progress).err();
            Ok((desktop, Outcome::Session(issue)))
        });
    }

    pub(crate) fn disconnect(&mut self, cx: &mut Context<Self>) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let current = scope(snapshot);
        self.command(cx, move |_| {
            let issue = desktop.disconnect(&current).err();
            if let Some(message) = &issue
                && desktop.snapshot()?.is_some()
            {
                return Err(message.clone());
            }
            Ok((desktop, Outcome::Session(issue)))
        });
    }

    pub(crate) fn signed_out(&self) -> bool {
        self.desktop.is_some() && self.index.is_none()
    }

    pub(crate) fn organize(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let (first, bulk_message) = match &edit {
            Edit::CreateAndAssign { ids, .. }
            | Edit::Move { ids, .. }
            | Edit::Tag { ids, .. }
            | Edit::Tags { ids, .. }
            | Edit::Archive { ids, .. }
                if !ids.is_empty() =>
            {
                let routes = format!(
                    "{} route{}",
                    ids.len(),
                    if ids.len() == 1 { "" } else { "s" }
                );
                let message = match &edit {
                    Edit::Move { .. }
                    | Edit::CreateAndAssign {
                        kind: routesmith_domain::library::Kind::Folder,
                        ..
                    } => format!("Moved {routes}."),
                    Edit::Archive { value: true, .. } => format!("Archived {routes}."),
                    Edit::Archive { value: false, .. } => {
                        format!("Returned {routes} from Archive.")
                    }
                    Edit::Tags { .. } => format!("Updated tags for {routes}."),
                    Edit::Tag { add: false, .. } => format!("Removed a tag from {routes}."),
                    _ => format!("Tagged {routes}."),
                };
                (ids[0].clone(), Some(message))
            }
            Edit::Favorite { id, value: false } => (id.clone(), None),
            _ => return self.write(cx, move |d, s| d.edit(s, edit)),
        };
        if let (Some(d), Some(s)) = (self.desktop.clone(), self.snapshot()) {
            let scope = scope(s);
            self.command(cx, move |_| {
                let receipt = Box::new(d.edit_with_undo(&scope, edit)?);
                Ok((
                    d,
                    Outcome::Local(LocalChange {
                        first,
                        bulk_message,
                        receipt,
                    }),
                ))
            });
        }
    }

    pub(crate) fn undo_local(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.revoking {
            return;
        }
        let (Some(d), Some(s)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(s);
        let Some(change) = self.undo.take() else {
            return;
        };
        self.command(cx, move |_| {
            d.undo_edit(&scope, *change.receipt)?;
            Ok((d, Outcome::Undone(change.first)))
        });
    }

    pub(crate) fn favorite(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let edit = Edit::Favorite {
            id: id.into(),
            value: !snapshot
                .organization
                .assignments
                .get(id)
                .is_some_and(|a| a.favorite),
        };
        self.organize(edit, cx);
    }

    pub(crate) fn save_preferences(
        &mut self,
        update: impl FnOnce(&mut Preferences),
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let mut preferences = snapshot.preferences.clone();
        update(&mut preferences);
        if preferences != snapshot.preferences {
            self.write(cx, move |desktop, scope| {
                desktop.preferences(scope, preferences)
            });
        }
    }

    pub(crate) fn remember_ai(&mut self, present: bool) {
        self.ai_credential = self
            .snapshot()
            .map(|s| (s.account.clone(), s.preferences.ai.clone(), present));
    }

    pub(crate) fn needs_ai_key(&self) -> bool {
        self.snapshot().is_some_and(|s| {
            self.ai_credential
                .as_ref()
                .is_some_and(|(account, endpoint, present)| {
                    account == &s.account && (!present || endpoint != &s.preferences.ai)
                })
        })
    }

    pub(crate) fn provider(
        &mut self,
        provider: &'static str,
        change: bool,
        key: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let current = scope(snapshot);
        let endpoint = snapshot.preferences.ai.clone();
        self.command(cx, move |_| {
            let name = match provider {
                "komoot" => "Komoot",
                "ai" => "AI",
                _ => "NextGIS",
            };
            let present = match desktop.provider(&current, provider, change, key) {
                Ok(value) => value,
                Err(message) if provider == "ai" => {
                    return Ok((
                        desktop,
                        Outcome::AiCredential {
                            account: current.account,
                            endpoint,
                            present: false,
                            message: format!("AI · {message}"),
                        },
                    ));
                }
                Err(message) => return Err(format!("{name} · {message}")),
            };
            let status = if present { "saved" } else { "not set" };
            let message = format!("{name} credential {status}");
            Ok((
                desktop,
                if provider == "ai" {
                    Outcome::AiCredential {
                        account: current.account,
                        endpoint,
                        present,
                        message,
                    }
                } else {
                    Outcome::Notice(message)
                },
            ))
        });
    }

    pub(crate) fn backup(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(snapshot);
        self.command(cx, move |_| {
            desktop.backup(&scope, &path)?;
            Ok((desktop, Outcome::Notice("Library backup saved.".into())))
        });
    }

    pub(crate) fn measure_cache(&mut self, cx: &mut Context<Self>) {
        let Some(app) = self.desktop.clone() else {
            return;
        };
        let generation = self.generation;
        let read = self
            .workers
            .commands
            .spawn(async move { app.download_bytes() });
        self.measuring_cache = Some(cx.spawn(async move |owner, cx| {
            let result = read.await;
            let _ = owner.update(cx, |v, cx| {
                v.measuring_cache = None;
                if generation == v.generation {
                    v.cache_bytes = Some(result);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(crate) fn write(
        &mut self,
        cx: &mut Context<Self>,
        operation: impl FnOnce(&Desktop, &Scope) -> Result<(), String> + Send + 'static,
    ) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(snapshot);
        self.submit(cx, move |_| {
            operation(&desktop, &scope)?;
            Ok(desktop)
        });
    }

    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let requested = scope(snapshot);
        #[cfg(test)]
        let requested = if std::mem::take(&mut self.fail_refresh) {
            // Exercise a real rejected refresh, with a stale snapshot version.
            Scope {
                version: String::new(),
                ..requested
            }
        } else {
            requested
        };
        let reconcile = self.error.is_some();
        self.submit(cx, move |progress| {
            // A previous write may have succeeded before validation failed.
            // Retry refresh against live state without replaying that write.
            let current = if reconcile {
                let current = read(&desktop)?;
                if current.account != requested.account {
                    // Reconcile the account change without refreshing a different account.
                    return Ok(desktop);
                }
                scope(&current)
            } else {
                requested
            };
            desktop.refresh(&current, progress)?;
            #[cfg(feature = "window-check")]
            crate::library::benchmark::phase("service");
            Ok(desktop)
        });
    }

    #[cfg(test)]
    pub(crate) fn fail_next_refresh(&mut self) {
        self.fail_refresh = true;
    }

    #[cfg(any(test, feature = "window-check"))]
    pub(crate) fn wait_idle(&self) -> impl Future<Output = ()> + use<> {
        let idle = self.idle.clone();
        async move {
            if let Some(idle) = idle {
                let _ = idle.recv().await;
            }
        }
    }

    fn submit(
        &mut self,
        cx: &mut Context<Self>,
        operation: impl FnOnce(&dyn Fn(Progress)) -> Result<Arc<Desktop>, String> + Send + 'static,
    ) {
        self.command(cx, move |progress| {
            operation(progress).map(|desktop| (desktop, Outcome::Snapshot))
        });
    }

    fn command(
        &mut self,
        cx: &mut Context<Self>,
        operation: impl FnOnce(&dyn Fn(Progress)) -> Result<(Arc<Desktop>, Outcome), String>
        + Send
        + 'static,
    ) {
        // Exactly one accepted mutation at a time, with its own completion.
        // Progress occupies one replaceable slot and cannot block the writer.
        if self.busy || self.revoking {
            return;
        }
        self.invalidate();
        self.cache_bytes = None;
        self.measuring_cache = None;
        self.last_run = None;
        self.stop_requested = false;
        self.busy = true;
        self.generation += 1;
        self.notice = None;
        self.selection_effect = SelectionEffect::Reconcile;
        self.undo = None;
        self.restored_route = None;
        self.error = None;
        self.progress = None;
        let generation = self.generation;
        let (events, updates) = bounded(1);
        #[cfg(any(test, feature = "window-check"))]
        let done = {
            let (done, idle) = bounded(1);
            self.idle = Some(idle);
            done
        };
        let index = self.index.clone();
        let command = self.workers.commands.spawn(async move {
            operation(&|event| {
                let _ = events.force_send(event);
            })
        });
        let previous = self
            .desktop
            .clone()
            .zip(self.snapshot().map(|s| s.account.clone()));
        let workers = self.workers.clone();
        self.completion = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = updates.recv().await {
                let _ = this.update(cx, |this, cx| {
                    if this.observe(generation, event) {
                        cx.notify();
                    }
                });
            }
            let mut outcome = Outcome::Snapshot;
            let result = match command.await {
                Err(message) => Err(message),
                Ok((desktop, receipt)) => {
                    outcome = receipt;
                    workers
                        .reconcile(desktop, index, matches!(outcome, Outcome::Prepared(_)))
                        .await
                }
            };
            // A stale scope can mean either a newer version or a lost account.
            // A temporary read error alone is not proof of an account switch.
            let result = match (result, &previous) {
                (Err(message), Some((desktop, account))) => {
                    let (desktop, account) = (desktop.clone(), account.clone());
                    let failure = workers
                        .commands
                        .spawn(async move {
                            match desktop.snapshot() {
                                Ok(None) => Failure::AccountChanged,
                                Ok(Some(s)) if s.account != account => Failure::AccountChanged,
                                _ => Failure::Command(message),
                            }
                        })
                        .await;
                    Err(failure)
                }
                (result, _) => result.map_err(Failure::Command),
            };
            let _ = this.update(cx, |this, cx| {
                if generation == this.generation && matches!(outcome, Outcome::Session(_)) {
                    this.index = None;
                    this.export_report = None;
                    this.ai_credential = None;
                    this.withdrawn_revision = None;
                    this.awaiting_run = None;
                }
                if this.publish(generation, result) {
                    this.reconcile_outcome(outcome, previous.map(|p| p.0));
                    if this.error.is_some() && this.index.is_some() {
                        this.measure_cache(cx);
                    }
                    if this.error.is_none() || this.index.is_none() {
                        this.tiles
                            .reconcile(this.index.as_ref().map(|i| i.snapshot.as_ref()), cx);
                    }
                    cx.notify();
                }
            });
            #[cfg(any(test, feature = "window-check"))]
            drop(done);
        }));
        cx.notify();
    }

    fn observe(&mut self, generation: u64, event: Progress) -> bool {
        if !self.busy
            || generation != self.generation
            || event.sequence == 0
            || self.snapshot().is_some_and(|s| s.account != event.account)
            || self.progress.as_ref().is_some_and(|p| {
                p.account != event.account
                    || p.job != event.job
                    || p.finished
                    || event.sequence <= p.sequence
                    || (event.phase == p.phase && event.completed < p.completed)
            })
        {
            return false;
        }
        self.progress = Some(event);
        true
    }

    fn publish(&mut self, generation: u64, result: Result<Publication, Failure>) -> bool {
        if !self.busy || generation != self.generation {
            return false;
        }
        self.busy = false;
        self.stop_requested = false;
        self.progress = None;
        let result = result.and_then(|(desktop, index)| {
            if self.snapshot().is_some_and(|s| {
                index
                    .as_ref()
                    .is_none_or(|i| s.account != i.snapshot.account)
            }) {
                Err(Failure::AccountChanged)
            } else {
                Ok((desktop, index))
            }
        });
        match result {
            Err(Failure::AccountChanged) => {
                self.export_report = None;
                self.ai_credential = None;
                self.index = None;
                self.desktop = None;
                self.withdrawn_revision = None;
                self.awaiting_run = None;
                #[cfg(any(test, feature = "window-check"))]
                {
                    self.sandbox = None;
                }
                self.error = Some("The account changed. Reopen the library.".into());
            }
            Ok((desktop, index)) => {
                self.desktop = Some(desktop);
                self.index = index;
            }
            Err(Failure::Command(error)) => self.error = Some(error),
        }
        true
    }
}

#[cfg(test)]
mod tests;
