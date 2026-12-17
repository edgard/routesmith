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
use jobs::Job;
pub use jobs::scheduled_auto;

type Result<T> = std::result::Result<T, String>;
const STALE: &str = "The active account or library has changed. Reopen this view and try again.";
const NO_CACHE: &str = "Refresh the complete library first.";
const NEXTGIS: &str = "https://api.nextgis.com";
fn random() -> String {
    Uuid::new_v4().to_string()
}

enum Intent {
    Replace(Organization),
    Export(Vec<Route>),
    Grant,
    Mutation(Box<mutations::Plan>),
}
struct Plan {
    scope: Scope,
    token: String,
    intent: Intent,
}

pub struct Desktop {
    pub(crate) store: Store,
    canceled: Mutex<Option<String>>,
    pub(crate) picker: Mutex<Option<(Scope, String)>>,
    pending: Mutex<Option<Plan>>,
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
            pending: Mutex::default(),
            current: Mutex::default(),
            canceled: Mutex::default(),
            picker: Mutex::default(),
            _sandbox: None,
        }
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
        let history: Vec<Run> = self
            .store
            .read(&account, Record::Summary)?
            .unwrap_or_default();
        let schedule = schedule::status(&self.store, &preferences)?;
        let (suggestions, analyzed) =
            analysis::current(&self.store, &account, &inventory, &preferences, &org)?;
        let mut hash = Sha256::new();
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
        let version = format!("{:x}", hash.finalize());
        if self.store.read_account()?.as_ref() != Some(&account) {
            return Err(STALE.into());
        }
        Ok(Some(Snapshot {
            stamp,
            account,
            schedule,
            suggestions,
            analyzed,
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
            connected: !cfg!(feature = "synthetic")
                && routesmith_adapters::komoot::transport::CONNECTED_ACCEPTED,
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

    pub fn refresh(&self, scope: &Scope, checks_only: bool, send: impl Fn(Progress)) -> Result<()> {
        let (writer, s) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        if checks_only {
            crate::maintenance::Journal::load(&self.store, &s.account)?.ensure_ready(&s.account)?;
        }
        if checks_only
            && (s.policy.enabled
                || s.preferences.titles
                || s.preferences.descriptions
                || s.preferences.stops)
        {
            return Err(
                "This build supports checks only. Turn off edits and automatic deletion first."
                    .into(),
            );
        }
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
        };
        self.publish(&p, &send);
        let result = (|| {
            #[cfg(feature = "synthetic")]
            let routes = mutations::fixture(&self.store, &s.account)?;
            #[cfg(not(feature = "synthetic"))]
            let routes = komoot::refresh_cached(
                &vault::load_session(&s.account)?,
                &s.inventory.routes,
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
            if checks_only {
                let refreshed = self.snapshot()?.ok_or(STALE)?;
                record_check(&self.store, &writer, refreshed, at, "Full Auto")?;
            }
            Ok(())
        })();
        p.sequence += 1;
        p.finished = true;
        p.failed = result.is_err();
        self.publish(&p, &send);
        result
    }

    pub fn edit(&self, scope: &Scope, edit: Edit) -> Result<()> {
        let (writer, s) = self.exclusive(scope)?;
        let updated = s.organization.edited(edit, &s.inventory.routes, random())?;
        *self.pending.lock().unwrap() = None;
        writer.write(&s.account, Record::Organization, &updated)
    }
    pub fn preferences(&self, scope: &Scope, prefs: Preferences) -> Result<()> {
        prefs.validate()?;
        let (writer, s) = self.exclusive(scope)?;
        schedule::verify_policy(
            s.schedule.enabled,
            s.synthetic || s.connected,
            &prefs,
            s.policy.enabled,
        )?;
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
    pub fn clear(&self, scope: &Scope) -> Result<()> {
        let (writer, _) = self.exclusive(scope)?;
        *self.pending.lock().unwrap() = None;
        writer.clear_downloads()
    }
    pub fn revoke(&self, account: &str) -> Result<()> {
        if self.store.read_account()?.as_deref() != Some(account) {
            return Err(STALE.into());
        }
        self.store.revoke(account)?;
        Ok(())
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
        vault::has_provider_key(&s.account, service, endpoint)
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
            title: None,
            message,
        }
    }
    pub fn prepare_grant(&self, scope: Scope) -> Result<Preview> {
        let s = self.checked(&scope)?;
        if s.policy.enabled {
            return Err(STALE.into());
        }
        schedule::verify_policy(
            s.schedule.enabled,
            s.synthetic || s.connected,
            &s.preferences,
            true,
        )?;
        Ok(self.preview(scope,Intent::Grant,format!("Allow Full Auto for Komoot account {} to permanently delete exact older copies, including during daily runs. You may lose shared links, notes, stops, tags and undo history. This does not start a run. You can withdraw permission at any time.",s.account)))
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
        let routes: Vec<_> = s
            .inventory
            .routes
            .into_iter()
            .filter(|r| ids.contains(&r.id))
            .collect();
        if routes.len() != ids.len() || routes.is_empty() {
            return Err(STALE.into());
        }
        let total: f64 = routes.iter().map(|r| r.distance).sum();
        let distance = if s.preferences.imperial {
            format!("{:.1} mi", total / 1.609344)
        } else {
            format!("{total:.1} km")
        };
        let message = format!(
            "{} routes · {distance}\n\n{}\n\nFiles are verified before export. Existing files are kept.",
            routes.len(),
            export::preview(&routes).join("\n")
        );
        Ok(self.preview(scope, Intent::Export(routes), message))
    }
    pub fn cancel(&self, token: &str) {
        self.pending.lock().unwrap().take_if(|p| p.token == token);
    }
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
        let plan = self
            .pending
            .lock()
            .unwrap()
            .take_if(|p| p.token == token)
            .filter(|p| p.scope == *scope)
            .ok_or(STALE)?;
        let (writer, s) = self.exclusive(scope)?;
        if destination.is_some() != matches!(plan.intent, Intent::Export(_)) {
            return Err(STALE.into());
        }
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
            Intent::Export(routes) => {
                let path = destination.ok_or("Choose a destination first.")?;
                let session = if cfg!(feature = "synthetic") {
                    None
                } else {
                    Some(vault::load_session(&s.account)?)
                };
                Ok(export::write(&routes, path, session.as_ref())?.join("\n"))
            }
        }
    }
}

fn record_check(
    store: &Store,
    writer: &Writer<'_>,
    s: Snapshot,
    at: i64,
    source: &str,
) -> Result<()> {
    let mut history = s.history;
    let archived = s
        .inventory
        .routes
        .iter()
        .filter(|r| {
            s.organization
                .assignments
                .get(&r.id)
                .is_some_and(|a| a.archived)
        })
        .count();
    history.insert(
        0,
        Run {
            id: random(),
            at,
            source: source.into(),
            checked: s.inventory.routes.len() - archived,
            archived,
            pairs: s.pairs.len(),
            status: "unchanged".into(),
            cost: Some(0.),
            ..Run::default()
        },
    );
    mutations::retain(store, writer, &s.account, &mut history, at)?;
    writer.write(&s.account, Record::Summary, &history)
}
