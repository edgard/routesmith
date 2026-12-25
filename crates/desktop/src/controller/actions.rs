use super::{Controller, Outcome, Workers, scope};
use gpui_kit::Context;
use routesmith_application::{Desktop, Progress, Scope, Snapshot};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    Batch(std::collections::BTreeSet<String>),
    Edit {
        id: String,
        fields: Vec<String>,
        alternate: bool,
    },
    Remove {
        copy: String,
        keeper: String,
    },
    Restore {
        run: String,
        ids: Vec<String>,
        fields: Vec<String>,
    },
    Replace(std::path::PathBuf),
    ChooseFolder(Vec<String>),
    Export(Vec<String>, std::path::PathBuf),
    Grant,
}

#[derive(Clone)]
pub(crate) struct Confirmation {
    pub(crate) id: u64,
    pub(crate) intent: Intent,
    pub(crate) account: String,
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) name_conflict: bool,
    export_names: Vec<String>,
    version: String,
    token: String,
}

impl Confirmation {
    fn prepare(
        id: u64,
        intent: Intent,
        desktop: &Desktop,
        snapshot: &Snapshot,
    ) -> Result<Self, String> {
        let request = scope(snapshot);
        let name_conflict = false;
        let (title, preview) = match &intent {
            Intent::Edit {
                id,
                fields,
                alternate,
            } => (
                "Save changes?",
                desktop.prepare_edit(request, id, fields.clone(), *alternate)?,
            ),
            Intent::Restore { run, ids, fields } => (
                "Restore changes?",
                desktop.prepare_restore(
                    request,
                    run,
                    ids.clone(),
                    fields.clone(),
                    snapshot
                        .history
                        .iter()
                        .any(|r| &r.id == run && r.status == "paused"),
                )?,
            ),
            Intent::Remove { copy, keeper } => (
                "Delete the older copy?",
                desktop.prepare_removal(request, copy.clone(), keeper.clone())?,
            ),
            Intent::Grant => ("Allow automatic deletion?", desktop.prepare_grant(request)?),
            Intent::Replace(path) => (
                "Replace organization?",
                desktop.prepare_replace(request, path)?,
            ),
            Intent::ChooseFolder(ids) => (
                "Preview GPX files",
                desktop.prepare_export(request, ids.clone())?,
            ),
            Intent::Batch(..) => return Err("Review the current edits again.".into()),
            Intent::Export(..) => return Err("Preview the GPX files again.".into()),
        };
        Ok(Self {
            id,
            intent,
            title: preview.title.unwrap_or_else(|| title.into()),
            message: preview.message,
            export_names: preview.export_names,
            name_conflict,
            token: preview.token,
            account: snapshot.account.clone(),
            version: snapshot.version.clone(),
        })
    }

    fn execute(self, desktop: &Desktop, progress: &dyn Fn(Progress)) -> Result<Outcome, String> {
        let scope = Scope {
            account: self.account,
            version: self.version,
        };
        if let Intent::Export(_, path) = &self.intent {
            let results = desktop.confirm_export(&scope, &self.token, path)?;
            return Ok(Outcome::Export(scope.account, results));
        }
        let response = desktop.confirm_with_progress(&scope, &self.token, None, progress)?;
        if matches!(self.intent, Intent::Replace(_)) {
            return Ok(Outcome::Bulk(response));
        }
        if self.intent == Intent::Grant {
            Ok(Outcome::Grant)
        } else {
            Ok(Outcome::Run(response))
        }
    }
}

pub(crate) fn disclosure(
    snapshot: &Snapshot,
    fields: [bool; 3],
    manual: bool,
    count: usize,
) -> String {
    let p = &snapshot.preferences;
    let mut text = String::new();
    if snapshot.synthetic {
        text.push_str(" Offline sample. No provider charges.");
        return text;
    }
    if fields[0] {
        text.push_str(&format!(" AI requests to {} ({}) can incur charges. Sport, distance, ascent and place names can reveal where you ride.",p.ai,p.ai_models()));
        if [true, false].into_iter().any(|analyst| {
            let (input, output) = p.ai_rates(analyst);
            input.is_none() || output.is_none()
        }) {
            text.push_str(" Missing rates can make the total estimate unavailable. Set prices in Connections → AI → Advanced → Analyst and pricing.");
        }
        if p.may_geocode(manual, count, false) {
            text.push_str(&format!(
                " Eligible precise coordinates may go to {}. Private points {}.",
                p.geocoder,
                if p.may_geocode(manual, count, true) {
                    "may be included"
                } else {
                    "excluded"
                }
            ));
        }
    }
    if fields[0] || fields[2] {
        text.push_str(&format!(
            " Approximate route areas go to {}. Public IDs go to {}.",
            p.overpass, p.wikidata
        ));
        if p.nextgis {
            text.push_str(" NextGIS can receive approximate route areas as a fallback.");
        }
    }
    text
}

impl Workers {
    fn cancel(&self, desktop: Arc<Desktop>, confirmation: Confirmation) {
        self.controls
            .spawn(async move { desktop.cancel(&confirmation.token) })
            .detach();
    }
}

impl Controller {
    pub(crate) fn preparing(&self, id: u64) -> bool {
        self.preparing == Some(id)
    }

    pub(crate) fn prepare(&mut self, intent: Intent, cx: &mut Context<Self>) -> Option<u64> {
        if self.busy || self.revoking || self.awaiting_run.is_some() {
            return None;
        }
        let desktop = self.desktop.clone()?;
        let snapshot = self.snapshot()?.clone();
        let frozen = if let Intent::Export(ids, _) = &intent {
            Some(self.choosing.take_if(|p| {
                matches!(&p.intent,Intent::ChooseFolder(original) if original==ids)
                    && p.account == snapshot.account
                    && p.version == snapshot.version
            })?)
        } else {
            None
        };
        // Both stages belong to the same dialog. The command generation still
        // advances independently and rejects stale worker publications.
        let id = frozen.as_ref().map_or(self.generation + 1, |p| p.id);
        self.command(cx, move |_| {
            let preview = if let (Some(mut plan), Intent::Export(_, folder)) = (frozen, &intent) {
                plan.name_conflict = plan
                    .export_names
                    .iter()
                    .any(|name| folder.join(name).try_exists().unwrap_or(true));
                plan.title = if plan.name_conflict {
                    "A file already has this name"
                } else {
                    "Export GPX?"
                }
                .into();
                plan.id = id;
                plan.intent = intent;
                plan
            } else {
                Confirmation::prepare(id, intent, &desktop, &snapshot)?
            };
            Ok((desktop, Outcome::Prepared(preview)))
        });
        self.preparing = Some(id);
        Some(id)
    }

    pub(crate) fn choose_folder(&mut self, id: u64) -> bool {
        if self.busy || self.revoking || self.choosing.is_some() {
            return false;
        }
        self.choosing = self
            .pending
            .take_if(|p| p.id == id && matches!(p.intent, Intent::ChooseFolder(_)));
        self.choosing.is_some()
    }

    pub(crate) fn abandon_folder(&mut self, id: u64) {
        if let Some(plan) = self.choosing.take_if(|p| p.id == id)
            && let Some(app) = self.desktop.clone()
        {
            self.workers.cancel(app, plan);
        }
    }

    pub(crate) fn confirm(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.busy || self.revoking {
            return;
        }
        let Some(desktop) = self.desktop.clone() else {
            return;
        };
        let Some(plan) = self.pending.take_if(|p| p.id == id) else {
            return;
        };
        if self
            .snapshot()
            .is_none_or(|s| s.account != plan.account || s.version != plan.version)
        {
            self.workers.cancel(desktop, plan);
            self.error =
                Some("The library changed. Review the current routes and confirm again.".into());
            cx.notify();
            return;
        }
        self.command(cx, move |progress| {
            let outcome = plan.execute(&desktop, progress)?;
            Ok((desktop, outcome))
        });
    }

    pub(crate) fn cancel(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.preparing(id)
            || self.pending.as_ref().is_some_and(|p| p.id == id)
            || self.choosing.as_ref().is_some_and(|p| p.id == id)
        {
            self.invalidate();
            cx.notify();
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.preparing = None;
        if let Some(plan) = self.choosing.take()
            && let Some(app) = self.desktop.clone()
        {
            self.workers.cancel(app, plan);
        }
        if let (Some(pending), Some(desktop)) = (self.pending.take(), self.desktop.clone()) {
            self.workers.cancel(desktop, pending);
        }
    }

    pub(crate) fn review_source(&self) -> Option<Arc<Desktop>> {
        if self.busy
            || self.revoking
            || self.awaiting_run.is_some()
            || self.pending.is_some()
            || self.choosing.is_some()
        {
            return None;
        }
        self.desktop.clone()
    }

    pub(crate) fn save_review(
        &mut self,
        snapshot: &Arc<Snapshot>,
        plan: routesmith_application::ReviewPlan,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(desktop) = self.review_source() else {
            return false;
        };
        if !self.snapshot().is_some_and(|s| Arc::ptr_eq(s, snapshot)) || plan.summary().edits == 0 {
            return false;
        }
        let request = scope(snapshot);
        self.command(cx, move |progress| {
            let preview = desktop.publish_review(plan)?;
            let id = desktop.confirm_with_progress(&request, &preview.token, None, progress)?;
            Ok((desktop, Outcome::Run(id)))
        });
        true
    }

    pub(crate) fn update_routes(
        &mut self,
        request: routesmith_application::RouteUpdate,
        cx: &mut Context<Self>,
    ) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(snapshot);
        self.command(cx, move |progress| {
            // Reconcile even a rejected scope so the next decision sees current data.
            let outcome = match desktop.update_routes(&scope, &request, progress) {
                Ok(run) => Outcome::Run(run.id),
                Err(message) => Outcome::UpdateRejected(message),
            };
            Ok((desktop, outcome))
        });
    }

    #[cfg(any(test, feature = "window-check"))]
    pub(crate) fn analyze(&mut self, cx: &mut Context<Self>) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(snapshot);
        self.command(cx, move |progress| {
            let run = desktop.analyze(&scope, progress)?;
            Ok((desktop, Outcome::Run(run.id)))
        });
    }

    pub(crate) fn resolve(&mut self, run: &str, end: bool, cx: &mut Context<Self>) {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let scope = scope(snapshot);
        let run = run.to_owned();
        self.command(cx, move |_| {
            let checked = desktop.resolve(&scope, &run, end)?;
            if checked.id != run {
                return Err("The status belongs to a different run. Reopen History.".into());
            }
            Ok((desktop, Outcome::Run(checked.id)))
        });
    }

    pub(super) fn reconcile_outcome(&mut self, outcome: Outcome, previous: Option<Arc<Desktop>>) {
        let preparing = self.preparing.take();
        match outcome {
            Outcome::Local(change) if self.error.is_none() => {
                self.undo = Some(change);
            }
            Outcome::Undone(id) if self.error.is_none() => {
                self.notice = Some("Local change undone.".into());
                self.restored_route = Some(id);
            }
            Outcome::Export(account, results)
                if self.error.is_none()
                    && self.snapshot().is_some_and(|s| s.account == account) =>
            {
                let report = super::ExportReport::new(results);
                self.notice = Some(report.summary.clone());
                self.selection_effect = super::SelectionEffect::ExportFinished;
                self.export_report = Some(report);
            }
            Outcome::Bulk(message) if self.error.is_none() => {
                self.notice = Some(message);
                self.selection_effect = super::SelectionEffect::OrganizationReplaced;
            }
            Outcome::Credentials(report) if self.error.is_none() => {
                if let Some(s) = self.snapshot().cloned() {
                    self.credentials.accept(&s, report);
                }
            }
            Outcome::Credential {
                account,
                endpoint,
                service,
                access,
            } if self.error.is_none() => {
                if let Some(s) = self
                    .snapshot()
                    .cloned()
                    .filter(|s| s.account == account && s.preferences.ai == endpoint)
                {
                    self.credentials.set(&s, service, access.clone());
                    let name = match service {
                        "komoot" => "Komoot",
                        "ai" => "AI",
                        _ => "NextGIS",
                    };
                    match access {
                        Ok(present) => {
                            self.notice = Some(format!(
                                "{name} credential {}",
                                if present { "saved" } else { "not set" }
                            ))
                        }
                        Err(message) => self.error = Some(format!("{name} · {message}")),
                    }
                }
            }
            Outcome::Notice(message) if self.error.is_none() => self.notice = Some(message),
            Outcome::Session(issue) if self.error.is_none() => self.error = issue,
            Outcome::Prepared(plan) => {
                if self.error.is_none() && preparing == Some(plan.id) {
                    self.pending = Some(plan);
                } else if let Some(desktop) = previous {
                    self.workers.cancel(desktop, plan);
                }
            }
            Outcome::UpdateRejected(message) if self.error.is_none() => self.error = Some(message),
            Outcome::Run(id) if self.desktop.is_some() => self.awaiting_run = Some(id),
            Outcome::Grant
                if self.error.is_none() && !self.snapshot().is_some_and(|s| s.policy.enabled) =>
            {
                self.error = Some("The deletion permission was not confirmed.".into());
            }
            _ => {}
        }
        if self.error.is_none()
            && let Some(id) = &self.awaiting_run
        {
            if self
                .snapshot()
                .is_some_and(|s| s.history.iter().any(|r| &r.id == id))
            {
                self.record_run(id.clone());
                self.awaiting_run = None;
            } else {
                self.error = Some(
                    "The run has not appeared in History. Check status before continuing.".into(),
                );
            }
        }
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(desktop) = self.desktop.clone() {
            self.submit(cx, move |_| Ok(desktop));
        }
    }

    #[cfg(any(test, feature = "window-check"))]
    pub(crate) fn reopen(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.revoking {
            return;
        }
        let Some(desktop) = self.desktop.clone() else {
            return;
        };
        self.export_report = None;
        self.credentials = Default::default();
        self.sandbox.get_or_insert_with(|| desktop.clone());
        self.submit(cx, move |_| Ok(Arc::new(desktop.reopen())));
    }
}
