use crate::{
    Inventory, Preferences, Preview, Progress, Run, Scope, Snapshot, analysis, backup, export,
    mutations, schedule,
};
use chrono::Utc;
#[cfg(not(feature = "synthetic"))]
use routesmith_adapters::komoot;
use routesmith_adapters::{
    store::{Record, Store, Writer},
    vault,
};
use routesmith_domain::{
    Route,
    library::{Edit, Organization},
    policy::exact_pairs,
};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Mutex};
use uuid::Uuid;
mod jobs;
mod review;
use jobs::Job;
#[cfg(feature = "synthetic")]
pub use jobs::scheduled_auto;
#[cfg(not(feature = "synthetic"))]
pub(crate) use jobs::scheduled_auto;
pub use review::{ReviewChoice, ReviewPlan, ReviewSummary};

type Result<T> = std::result::Result<T, String>;
const STALE: &str = "The active account or library has changed. Reopen this view and try again.";
pub const UPDATE_CHANGED: &str = "Selected routes changed on Komoot. The library has been refreshed. Review the current selection before continuing.";
const NO_CACHE: &str = "Refresh the complete library first.";
const NEXTGIS: &str = "https://api.nextgis.com";
/// Local vault access only. A readable key need not be valid at the provider.
#[derive(Clone)]
pub struct CredentialReport {
    pub account: String,
    pub endpoint: String,
    pub komoot: Result<bool>,
    pub ai: Result<bool>,
    pub nextgis: Result<bool>,
}

impl CredentialReport {
    fn collect(
        account: &str,
        endpoint: &str,
        check: impl Fn(&str, &str, &str) -> Result<bool>,
    ) -> Self {
        Self {
            account: account.into(),
            endpoint: endpoint.into(),
            komoot: check(account, "komoot", ""),
            ai: check(account, "ai", endpoint),
            nextgis: check(account, "nextgis", NEXTGIS),
        }
    }
}

#[test]
fn access_checks_continue_after_denial_and_bind_the_ai_destination() {
    let ai = "https://example.org/v1";
    let report = CredentialReport::collect("42", ai, |account, service, endpoint| {
        assert_eq!(account, "42");
        match (service, endpoint) {
            ("komoot", "") => Err("locked".into()),
            ("ai", destination) if destination == ai => Ok(true),
            ("nextgis", NEXTGIS) => Ok(false),
            _ => panic!("wrong credential slot"),
        }
    });
    assert_eq!(report.komoot, Err("locked".into()));
    assert_eq!(report.ai, Ok(true));
    assert_eq!(report.nextgis, Ok(false));
}

fn random() -> String {
    Uuid::new_v4().to_string()
}

enum Intent {
    Replace(Organization),
    Export(export::Batch),
    Grant,
    Mutation(Box<mutations::Plan>),
}
struct Plan {
    scope: Scope,
    token: String,
    intent: Intent,
}

/// A single in-memory receipt for a local organization edit.
pub struct LocalUndo {
    account: String,
    before: Organization,
    after: Organization,
}

pub struct Desktop {
    pub(crate) store: Store,
    canceled: Mutex<Option<String>>,
    pub(crate) picker: Mutex<Option<(Scope, String)>>,
    pending: Mutex<Option<Plan>>,
    review_session: Uuid,
    current: Mutex<Option<Progress>>,
    #[cfg(feature = "synthetic")]
    _sandbox: Option<tempfile::TempDir>,
}

impl Desktop {
    pub fn open() -> Result<Self> {
        #[cfg(feature = "synthetic")]
        let _sandbox = tempfile::tempdir().map_err(|_| "Cannot create isolated test storage.")?;
        #[cfg(feature = "synthetic")]
        let store = Store::at(_sandbox.path().join("Data"), _sandbox.path().join("Cache"))?;
        #[cfg(not(feature = "synthetic"))]
        let store = Store::desktop()?;
        Ok(Self {
            store,
            canceled: Mutex::default(),
            picker: Mutex::default(),
            review_session: Uuid::new_v4(),
            pending: Mutex::default(),
            current: Mutex::default(),
            #[cfg(feature = "synthetic")]
            _sandbox: Some(_sandbox),
        })
    }
    #[cfg(feature = "synthetic")]
    pub fn reopen(&self) -> Self {
        Self {
            store: self.store.clone(),
            review_session: Uuid::new_v4(),
            pending: Mutex::default(),
            current: Mutex::default(),
            canceled: Mutex::default(),
            picker: Mutex::default(),
            _sandbox: None,
        }
    }

    /// Advisory read only. A writer may have reserved the profile without
    /// publishing progress, so a missing progress row alone is insufficient.
    pub fn daily_changed(&self, snapshot: &Snapshot) -> Result<Option<bool>> {
        if self.store.writing()? {
            return Ok(None);
        }
        if self.store.read_account()?.as_ref() != Some(&snapshot.account) {
            return Ok(Some(true));
        }
        let current = schedule::status(&self.store, &snapshot.preferences)?;
        if self.store.writing()? {
            return Ok(None);
        }
        Ok(Some(
            current != snapshot.schedule || self.stamp()? != snapshot.stamp,
        ))
    }

    pub fn stamp(&self) -> Result<String> {
        match self.store.read_account()? {
            Some(account) => self.store.stamp(&account),
            None => Ok(String::new()),
        }
    }
    pub fn snapshot(&self) -> Result<Option<Snapshot>> {
        let Some(account) = self.store.read_account()? else {
            return Ok(None);
        };
        let stamp = self.store.stamp(&account)?;
        let org: Organization = self
            .store
            .read(&account, Record::Organization)?
            .unwrap_or_default();
        org.validate()?;
        let preferences: Preferences = self
            .store
            .read(&account, Record::Preferences)?
            .unwrap_or_default();
        preferences.validate()?;
        let inventory: Inventory = self
            .store
            .read(&account, Record::Downloads)?
            .unwrap_or_default();
        let pairs = exact_pairs(&inventory.routes, &org);
        let policy = self.store.policy(&account)?;
        let history = crate::usage::history(&self.store, &account)?;
        let schedule = schedule::status(&self.store, &preferences)?;
        let (suggestions, analyzed, evidence_boundary) = analysis::current(
            &self.store,
            &account,
            &inventory,
            &preferences,
            &org,
            Utc::now().timestamp_millis(),
        )?;
        let mut hash = digest_io::IoWrapper(Sha256::new());
        serde_json::to_writer(
            &mut hash,
            &(
                &account,
                &inventory,
                &preferences,
                &org,
                policy,
                &suggestions,
                &analyzed,
                &schedule.revision,
                schedule.enabled,
                &history,
            ),
        )
        .map_err(|_| "Invalid library data.")?;
        let version = hex::encode(hash.0.finalize());
        if self.store.read_account()?.as_ref() != Some(&account) {
            return Err(STALE.into());
        }
        Ok(Some(Snapshot {
            stamp,
            account,
            schedule,
            suggestions,
            analyzed,
            evidence_boundary,
            inventory,
            organization: org,
            preferences,
            pairs,
            policy,
            history,
            version,
            data: self.store.data_dir().display().to_string(),
            cache: self.store.cache_dir().display().to_string(),
            bytes: self.store.download_bytes()?,
            synthetic: cfg!(feature = "synthetic"),
        }))
    }

    pub(crate) fn checked(&self, scope: &Scope) -> Result<Snapshot> {
        self.snapshot()?
            .filter(|s| s.account == scope.account && s.version == scope.version)
            .ok_or_else(|| STALE.into())
    }
    fn exclusive(&self, scope: &Scope) -> Result<(Writer<'_>, Snapshot)> {
        let lock = self.store.writer()?;
        let s = self.checked(scope)?;
        Ok((lock, s))
    }
    pub fn progress(&self) -> Result<Option<Progress>> {
        let Some(id) = self.store.read_account()? else {
            return Ok(None);
        };
        if let Some(live) = self.store.job_progress::<Progress>(&id)? {
            return Ok(Some(live));
        }
        Ok(self
            .current
            .lock()
            .unwrap()
            .clone()
            .filter(|p| p.account == id))
    }
    fn publish(&self, p: &Progress, send: &impl Fn(Progress)) {
        // Events are advisory. A failed observer must not interrupt a readback
        // or replace the durable recovery journal as the source of truth.
        let _ = self.store.publish_progress(&p.account, p);
        *self.current.lock().unwrap() = Some(p.clone());
        send(p.clone());
    }
    pub fn connect(&self, previous: Option<Scope>, email: String, password: String) -> Result<()> {
        let writer = self.store.writer()?;
        match previous {
            Some(ref scope) => {
                self.checked(scope)?;
            }
            None if self.store.read_account()?.is_some() => return Err(STALE.into()),
            None => (),
        }
        #[cfg(feature = "synthetic")]
        {
            drop(password);
            let id = match email.as_str() {
                "alternate" => "990002",
                "invalid" => return Err("Sample connection refused.".into()),
                _ => crate::synthetic::ID,
            };
            if self.store.read_account()?.is_some_and(|who| who != id) {
                schedule::suspend(&self.store, &writer)?;
            }
            writer.bootstrap(id)?;
            if self
                .store
                .read::<Organization>(id, Record::Organization)?
                .is_none()
            {
                let initial = if id == crate::synthetic::ID {
                    crate::synthetic::organization()
                } else {
                    Organization::default()
                };
                writer.write(id, Record::Organization, &initial)?;
            }
            writer.set_account(Some(id))?;
        }
        #[cfg(not(feature = "synthetic"))]
        {
            let session = komoot::login(&email, &password)?;
            drop(password);
            schedule::connect(&self.store, &writer, &session)?;
        }
        *self.pending.lock().unwrap() = None;
        *self.current.lock().unwrap() = None;
        *self.picker.lock().unwrap() = None;
        *self.canceled.lock().unwrap() = None;
        Ok(())
    }

    pub fn disconnect(&self, scope: &Scope) -> Result<()> {
        let (writer, _) = self.exclusive(scope)?;
        let suspension = schedule::disconnect(&self.store, &writer, &scope.account);
        if suspension.is_err() && self.store.read_account()?.is_some() {
            return suspension;
        }
        *self.pending.lock().unwrap() = None;
        *self.current.lock().unwrap() = None;
        *self.picker.lock().unwrap() = None;
        *self.canceled.lock().unwrap() = None;
        suspension
    }

    pub fn refresh(&self, scope: &Scope, send: impl Fn(Progress)) -> Result<()> {
        let (writer, s) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        let mut p = Progress {
            job: random(),
            account: s.account.clone(),
            sequence: 1,
            completed: 0,
            total: 0,
            finished: false,
            failed: false,
            phase: "Discovery".into(),
            verified: 0,
            review: None,
        };
        self.publish(&p, &send);
        let result = (|| {
            #[cfg(feature = "synthetic")]
            let routes = mutations::fixture(&self.store, &s.account)?;
            #[cfg(not(feature = "synthetic"))]
            let routes = komoot::refresh_cached(
                &vault::load_session(&s.account)?,
                &s.inventory.routes,
                &self.store,
                &p.job.clone(),
                |done, total| {
                    p.sequence += 1;
                    p.completed = done;
                    p.total = total;
                    self.publish(&p, &send)
                },
            )?;
            if self.is_stopped(&p.job) {
                return Err("Refresh stopped. The previous library was kept.".into());
            }
            let at = Utc::now().timestamp_millis();
            p.total = routes.len();
            p.completed = routes.len();
            writer.write(
                &s.account,
                Record::Downloads,
                &Inventory {
                    routes,
                    refreshed: Some(at),
                },
            )?;
            analysis::observe(&self.store, &writer, &s.account)?;
            Ok(())
        })();
        p.sequence += 1;
        p.finished = true;
        if result.is_err() && self.is_stopped(&p.job) {
            p.phase = "Stopped".into();
        } else {
            p.failed = result.is_err();
        }
        self.publish(&p, &send);
        result
    }

    pub fn edit(&self, scope: &Scope, edit: Edit) -> Result<()> {
        self.edit_with_undo(scope, edit).map(drop)
    }
    pub fn edit_with_undo(&self, scope: &Scope, edit: Edit) -> Result<LocalUndo> {
        let (writer, s) = self.exclusive(scope)?;
        let updated = s.organization.edited(edit, &s.inventory.routes, random())?;
        *self.pending.lock().unwrap() = None;
        writer.write(&s.account, Record::Organization, &updated)?;
        Ok(LocalUndo {
            account: s.account,
            before: s.organization,
            after: updated,
        })
    }
    pub fn undo_edit(&self, scope: &Scope, receipt: LocalUndo) -> Result<()> {
        let (writer, s) = self.exclusive(scope)?;
        if s.account != receipt.account || s.organization != receipt.after {
            return Err(STALE.into());
        }
        *self.pending.lock().unwrap() = None;
        writer.write(&s.account, Record::Organization, &receipt.before)
    }
    pub fn preferences(&self, scope: &Scope, prefs: Preferences) -> Result<()> {
        prefs.validate()?;
        let (writer, s) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        if prefs.private_points && prefs.geocoder != s.preferences.geocoder {
            return Err("Save the new destination before consenting to private points.".into());
        }
        if prefs.nextgis != s.preferences.nextgis && prefs.nextgis {
            return Err("Confirm NextGIS location sharing in Connections.".into());
        }
        if prefs.map_path != s.preferences.map_path && !prefs.map_path.is_empty() {
            if self.picker.lock().unwrap().take() != Some((scope.clone(), prefs.map_path.clone())) {
                return Err("Choose a local map file first.".into());
            }
            crate::maps::validate(Path::new(&prefs.map_path))?;
        }
        schedule::preferences(&self.store, &writer, &s.preferences, &prefs)?;
        writer.write(&s.account, Record::Preferences, &prefs)
    }
    pub fn download_bytes(&self) -> Result<u64> {
        self.store.download_bytes()
    }

    #[cfg(any(test, feature = "synthetic"))]
    pub fn clear(&self, scope: &Scope) -> Result<()> {
        self.clear_reviewed(scope, self.download_bytes()?)
    }

    pub fn clear_reviewed(&self, scope: &Scope, bytes: u64) -> Result<()> {
        let started = std::time::Instant::now();
        let (writer, _) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        writer.clear_reviewed(bytes, started)
    }
    pub fn revoke(&self, account: &str) -> Result<()> {
        if self.store.read_account()?.as_deref() != Some(account) {
            return Err(STALE.into());
        }
        self.store.revoke(account)?;
        Ok(())
    }
    /// Check independently so one denied item never hides the other results.
    /// Only a deliberate Settings action can request interactive access.
    pub fn credentials(&self, scope: &Scope, interactive: bool) -> Result<CredentialReport> {
        if cfg!(feature = "synthetic") {
            return Err("The offline account never accesses credentials.".into());
        }
        if interactive {
            let _writer = self.store.writer()?;
            let s = self.checked(scope)?;
            return Ok(CredentialReport::collect(
                &s.account,
                &s.preferences.ai,
                vault::check_credential,
            ));
        }
        // A quiet probe only depends on the active account and saved endpoint.
        // Don't load every track again or fail because a favorite changed.
        let account = &scope.account;
        if self.store.read_account()?.as_ref() != Some(account) {
            return Err(STALE.into());
        }
        let preferences: Preferences = self
            .store
            .read(account, Record::Preferences)?
            .unwrap_or_default();
        preferences.validate()?;
        if self.store.read_account()?.as_ref() != Some(account) {
            return Err(STALE.into());
        }
        Ok(CredentialReport::collect(
            account,
            &preferences.ai,
            vault::credential_access,
        ))
    }

    pub fn provider(
        &self,
        scope: &Scope,
        service: &str,
        change: bool,
        key: Option<String>,
    ) -> Result<bool> {
        if cfg!(feature = "synthetic") {
            return Err("The offline account never accesses credentials.".into());
        }
        let (writer, s) = self.exclusive(scope)?;
        let endpoint = match service {
            "komoot" if !change && key.is_none() => "",
            "ai" => &s.preferences.ai,
            "nextgis" => NEXTGIS,
            _ => return Err("Unknown provider.".into()),
        };
        if change && !key.as_ref().is_some_and(|v| v.trim().is_empty()) {
            #[cfg(not(feature = "synthetic"))]
            if service == "nextgis"
                && let Some(link) = &key
            {
                analysis::fallback_url(link)?;
            }
            *self.pending.lock().unwrap() = None;
            schedule::change_provider(&self.store, &writer, &s, service, endpoint, key.as_deref())?;
        }
        vault::check_credential(&s.account, service, endpoint)
    }
    fn preview(&self, scope: Scope, intent: Intent, message: String) -> Preview {
        let token = random();
        *self.pending.lock().unwrap() = Some(Plan {
            scope,
            token: token.clone(),
            intent,
        });
        Preview {
            token,
            export_names: Vec::new(),
            title: None,
            message,
        }
    }
    pub fn prepare_grant(&self, scope: Scope) -> Result<Preview> {
        let s = self.checked(&scope)?;
        if s.policy.enabled {
            return Err(STALE.into());
        }
        Ok(self.preview(scope,Intent::Grant,format!("Allow daily sync for Komoot account {} to permanently delete exact older copies and keep the highest ID. Manual Update never deletes routes. You may lose shared links, notes, stops, tags and undo history. This does not start a run. You can withdraw permission at any time.",s.account)))
    }
    pub fn backup(&self, scope: &Scope, path: &Path) -> Result<()> {
        let (_writer, s) = self.exclusive(scope)?;
        if s.inventory.refreshed.is_none() {
            return Err(NO_CACHE.into());
        }
        backup::save(&s.account, &s.organization, &s.inventory.routes, path)
    }
    pub fn prepare_replace(&self, scope: Scope, path: &Path) -> Result<Preview> {
        let (_writer, s) = self.exclusive(&scope)?;
        if s.inventory.refreshed.is_none() {
            return Err(NO_CACHE.into());
        }
        let (org, message) =
            backup::preview(&s.account, &s.organization, &s.inventory.routes, path)?;
        Ok(self.preview(scope, Intent::Replace(org), message))
    }
    pub fn prepare_export(&self, scope: Scope, ids: Vec<String>) -> Result<Preview> {
        let s = self.checked(&scope)?;
        let (batch, names, message) =
            export::Batch::prepare(s.inventory.routes, ids, s.preferences.imperial).ok_or(STALE)?;
        let mut preview = self.preview(scope, Intent::Export(batch), message);
        preview.export_names = names;
        Ok(preview)
    }
    pub fn cancel(&self, token: &str) {
        self.pending.lock().unwrap().take_if(|p| p.token == token);
    }
    #[cfg(feature = "synthetic")]
    pub fn confirm(
        &self,
        scope: &Scope,
        token: &str,
        destination: Option<&Path>,
    ) -> Result<String> {
        self.confirm_with_progress(scope, token, destination, |_| {})
    }
    pub fn confirm_with_progress(
        &self,
        scope: &Scope,
        token: &str,
        destination: Option<&Path>,
        send: impl Fn(Progress),
    ) -> Result<String> {
        if let Some(path) = destination {
            return Ok(self
                .confirm_export(scope, token, path)?
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"));
        }
        let plan = self.take_plan(scope, token)?;
        let (writer, s) = self.exclusive(scope)?;
        match plan.intent {
            Intent::Mutation(plan) => {
                let job = Job::new(self, &s.account, &send);
                let result = job.dispatch(&writer, &s, *plan, &Run::default());
                job.finish(
                    result.as_ref().is_err()
                        || result
                            .as_ref()
                            .is_ok_and(|r| matches!(r.status.as_str(), "failed" | "unresolved")),
                );
                result.map(|r| r.id)
            }
            Intent::Grant => {
                writer.grant_if_current(&s.account, s.policy.revision)?;
                Ok("Automatic deletion permission saved.".into())
            }
            Intent::Replace(org) => {
                writer.write(&s.account, Record::Organization, &org)?;
                let archived = org.assignments.values().filter(|a| a.archived).count();
                Ok(format!(
                    "Restored {} collections · {} active routes · {} archived.",
                    org.collections.len(),
                    s.inventory.routes.len() - archived,
                    archived
                ))
            }
            Intent::Export(_) => Err(STALE.into()),
        }
    }

    fn take_plan(&self, scope: &Scope, token: &str) -> Result<Plan> {
        self.pending
            .lock()
            .unwrap()
            .take_if(|p| p.token == token)
            .filter(|p| p.scope == *scope)
            .ok_or_else(|| STALE.into())
    }

    pub fn confirm_export(
        &self,
        scope: &Scope,
        token: &str,
        path: &Path,
    ) -> Result<Vec<export::Outcome>> {
        let Intent::Export(batch) = self.take_plan(scope, token)?.intent else {
            return Err(STALE.into());
        };
        let (_writer, s) = self.exclusive(scope)?;
        let session = if cfg!(feature = "synthetic") {
            None
        } else {
            Some(vault::load_session(&s.account)?)
        };
        export::write(batch, path, session.as_ref())
    }
}
