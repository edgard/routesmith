use super::{Controller, Outcome, Workers, scope};
use gpui_kit::Context;
use routesmith_application::{Desktop, Progress, Scope, Snapshot};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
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
        let mut name_conflict = false;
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
            Intent::Export(ids, folder) => {
                let plan = desktop.prepare_export(request, ids.clone())?;
                // This check only informs the decision. The writer still uses persist_noclobber.
                let ids: std::collections::HashSet<_> = ids.iter().collect();
                let titles = snapshot
                    .inventory
                    .routes
                    .iter()
                    .filter(|r| ids.contains(&r.id))
                    .map(|r| routesmith_domain::Route {
                        title: r.title.clone(),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>();
                name_conflict = routesmith_application::export::preview(&titles)
                    .iter()
                    .any(|name| folder.join(name).exists());
                (
                    if name_conflict {
                        "A file already has this name"
                    } else {
                        "Export GPX?"
                    },
                    plan,
                )
            }
        };
        Ok(Self {
            id,
            intent,
            title: preview.title.unwrap_or_else(|| title.into()),
            message: preview.message,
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
        let destination = match &self.intent {
            Intent::Export(_, path) => Some(path.as_path()),
            _ => None,
        };
        let response = desktop.confirm_with_progress(&scope, &self.token, destination, progress)?;
        if matches!(self.intent, Intent::Replace(_) | Intent::Export(..)) {
            return Ok(Outcome::Bulk(response));
        }
        if self.intent == Intent::Grant {
            Ok(Outcome::Grant)
        } else {
            Ok(Outcome::Run(response))
        }
    }
}

pub(crate) fn disclosure(snapshot: &Snapshot, fields: [bool; 3]) -> String {
    let p = &snapshot.preferences;
    let mut text = String::new();
    if snapshot.synthetic {
        text.push_str(" Offline sample. No provider charges.");
        return text;
    }
    if fields[0] {
        text.push_str(&format!(" AI requests to {} ({}) can incur charges. Sport, distance, ascent and place names can reveal where you ride.",p.ai,p.model));
        if !p.geocoder.is_empty() {
            text.push_str(&format!(
                " Coordinates go to {}. Private points {}.",
                p.geocoder,
                if p.private_points {
                    "included"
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
        let id = self.generation + 1;
        self.command(cx, move |_| {
            let preview = Confirmation::prepare(id, intent, &desktop, &snapshot)?;
            Ok((desktop, Outcome::Prepared(preview)))
        });
        self.preparing = Some(id);
        Some(id)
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
        if self.preparing(id) || self.pending.as_ref().is_some_and(|p| p.id == id) {
            self.invalidate();
            cx.notify();
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.preparing = None;
        if let (Some(pending), Some(desktop)) = (self.pending.take(), self.desktop.clone()) {
            self.workers.cancel(desktop, pending);
        }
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
                self.bulk_complete = change.bulk_message.is_some();
                self.undo = Some(change);
            }
            Outcome::Undone(id) if self.error.is_none() => {
                self.notice = Some("Local change undone.".into());
                self.restored_route = Some(id);
            }
            Outcome::Bulk(message) if self.error.is_none() => {
                self.notice = Some(message);
                self.bulk_complete = true;
            }
            Outcome::Notice(message) if self.error.is_none() => self.notice = Some(message),
            Outcome::Session(result) if self.error.is_none() => {
                self.error = result.as_ref().err().cloned();
                self.session_result = Some(result);
            }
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
                self.last_run = self.awaiting_run.take();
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
        self.sandbox.get_or_insert_with(|| desktop.clone());
        self.submit(cx, move |_| Ok(Arc::new(desktop.reopen())));
    }
}
