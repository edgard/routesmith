//! Signed-in daily operation. A registration only carries an opaque revision.
//! The worker reloads its account, destinations and policy from private storage.
use crate::{Preferences, Snapshot};
use chrono::{Local, NaiveDateTime, NaiveTime, Timelike};
use routesmith_adapters::{
    komoot::Session,
    store::{Record, Schedule, Store, Writer},
    vault,
};
use serde::Serialize;
#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, String>;
const UNAVAILABLE: &str = "The user scheduling service or installed worker is unavailable. Check your installation or select routes and choose Update.";
const REPAIR: &str = "Could not verify the installed schedule. Repair or remove the registration in Update preferences.";
const SUSPENDED: &str = "Daily sync is paused. Review the current account and service destinations before enabling it again.";
const STALE: &str =
    "Registration changed. Reopen Update preferences and review the current binding.";

/// Local clock sample for the idle observer; no OS registration queries or date claims.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clock {
    pub millis: i64,
    pub offset: i32,
}

impl Clock {
    pub fn now() -> Self {
        let t = Local::now();
        Self {
            millis: t.timestamp_millis(),
            offset: t.offset().local_minus_utc(),
        }
    }

    pub fn recheck(self, previous: Option<Self>, next: Option<&str>) -> bool {
        if previous.is_some_and(|p| {
            p.offset != self.offset || !(0..=3000).contains(&self.millis.saturating_sub(p.millis))
        }) {
            return true;
        }
        next.and_then(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok())
            .is_some_and(|t| {
                t.and_utc().timestamp_millis()
                    <= self.millis.saturating_add(i64::from(self.offset) * 1000)
            })
    }
}

#[derive(Clone, Debug, Serialize, Default, PartialEq, Eq)]
pub struct Status {
    pub enabled: bool,
    pub available: bool,
    pub state: String,
    pub account: Option<String>,
    pub time: Option<String>,
    pub next: Option<String>,
    pub message: String,
    pub latest: Option<String>,
    pub revision: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub checked: usize,
    pub updated: usize,
    pub deleted: usize,
    pub attention: usize,
    pub pairs: usize,
    pub stopped: bool,
}

impl Outcome {
    pub(crate) fn from_run(run: &crate::Run) -> Self {
        let routes: std::collections::BTreeSet<_> = run
            .gaps
            .keys()
            .chain(
                run.changes
                    .iter()
                    .filter(|c| c.status == "skipped")
                    .map(|c| &c.id),
            )
            .collect();
        Self {
            checked: run.checked,
            updated: run.updated,
            deleted: run.deleted,
            attention: routes.len(),
            pairs: run.pairs,
            stopped: run.status == "stopped",
        }
    }
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Registration {
    Missing,
    Active,
    #[cfg(any(test, not(feature = "synthetic")))]
    Inactive,
}

trait Host {
    fn worker(&self) -> Result<Option<String>> {
        Ok(None)
    }
    fn inspect(&self, job: Option<&Schedule>) -> Result<Registration>;
    fn install(&self, job: &Schedule) -> Result<()>;
    fn remove(&self, job: &Schedule) -> Result<()>;
    fn notify(&self, message: &str) -> Result<()>;
}

#[cfg(feature = "synthetic")]
struct Offline(std::cell::Cell<bool>);
#[cfg(feature = "synthetic")]
impl Host for Offline {
    fn inspect(&self, job: Option<&Schedule>) -> Result<Registration> {
        Ok(if job.is_some_and(|job| job.enabled) || self.0.get() {
            Registration::Active
        } else {
            Registration::Missing
        })
    }
    fn install(&self, _: &Schedule) -> Result<()> {
        self.0.set(true);
        Ok(())
    }
    fn remove(&self, _: &Schedule) -> Result<()> {
        self.0.set(false);
        Ok(())
    }
    fn notify(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(not(feature = "synthetic"))]
mod native;
fn host() -> impl Host {
    #[cfg(feature = "synthetic")]
    {
        Offline(Default::default())
    }
    #[cfg(not(feature = "synthetic"))]
    {
        native::Native
    }
}

fn minute(prefs: &Preferences) -> Result<u16> {
    NaiveTime::parse_from_str(&prefs.time, "%H:%M")
        .map(|t| (t.num_seconds_from_midnight() / 60) as u16)
        .map_err(|_| "Enter a valid local schedule time.".into())
}

fn profile(store: &Store, prefs: &Preferences) -> Result<String> {
    serde_json::to_string(&(
        store.data_dir(),
        store.cache_dir(),
        &prefs.ai,
        &prefs.model,
        &prefs.analyst,
        &prefs.overpass,
        &prefs.wikidata,
        &prefs.agent,
        &prefs.geocoder,
        prefs.private_points,
        prefs.nextgis,
    ))
    .map_err(|_| STALE.into())
}

pub fn status(store: &Store, prefs: &Preferences) -> Result<Status> {
    inspect(store, prefs, &host(), Local::now().naive_local())
}

fn inspect(
    store: &Store,
    prefs: &Preferences,
    host: &impl Host,
    now: NaiveDateTime,
) -> Result<Status> {
    let active = store.read_account()?;
    let binding = store.schedule()?;
    let mut result = Status {
        account: binding.as_ref().map(|s| s.account.clone()),
        revision: binding.as_ref().map(|s| s.revision.clone()),
        time: binding
            .as_ref()
            .map(|s| format!("{:02}:{:02}", s.minute / 60, s.minute % 60)),
        latest: active
            .as_deref()
            .map(|id| store.scheduled_result(id))
            .transpose()?
            .flatten(),
        ..Default::default()
    };
    let actual = host.inspect(binding.as_ref());
    let path = host.worker();
    result.available = actual.is_ok() && path.is_ok();
    let (state, message) = match (binding, actual) {
        (None, Ok(Registration::Missing)) if result.available => ("off", "Daily sync is off."),
        (None, Ok(Registration::Missing)) => ("unavailable", UNAVAILABLE),
        (None, Err(_)) => ("unavailable", UNAVAILABLE),
        (Some(job), Ok(Registration::Missing)) if !job.enabled && !job.prepared => {
            ("suspended", SUSPENDED)
        }
        (Some(job), Ok(Registration::Active))
            if job.enabled && result.available && path.as_ref().is_ok_and(|p| *p == job.worker) =>
        {
            if store.matches_schedule(&job.revision, &profile(store, prefs)?)?
                && minute(prefs)? == job.minute
            {
                result.enabled = true;
                result.next = store
                    .next_run(now)?
                    .map(|t| t.format("%Y-%m-%d %H:%M").to_string());
                ("on", "Daily sync is registered for this signed-in user.")
            } else {
                ("suspended", SUSPENDED)
            }
        }
        _ => ("repair", REPAIR),
    };
    result.state = state.into();
    result.message = message.into();
    Ok(result)
}

fn pause(store: &Store, writer: &Writer<'_>, host: &impl Host) -> Result<()> {
    let Some(job) = store.schedule()? else {
        return Ok(());
    };
    writer.suspend_schedule()?;
    if host.inspect(Some(&job))? != Registration::Missing {
        host.remove(&job)?;
        if host.inspect(None)? != Registration::Missing {
            return Err(REPAIR.into());
        }
    }
    Ok(())
}

pub fn suspend(store: &Store, writer: &Writer<'_>) -> Result<()> {
    pause(store, writer, &host())
}

/// Private installer hook. Never create an account or start the job, and
/// never remove an item based only on the name in the OS scheduler.
pub fn unregister() -> Result<()> {
    if cfg!(feature = "synthetic") {
        return Err(UNAVAILABLE.into());
    }
    cleanup(&Store::desktop()?, &host())
}

fn cleanup(store: &Store, host: &impl Host) -> Result<()> {
    if store.schedule()?.is_none() {
        // A missing catalog is not proof of OS task removal. Never create
        // local state or delete a task we cannot match to an owned revision.
        if host.inspect(None)? != Registration::Missing || store.schedule()?.is_some() {
            return Err(REPAIR.into());
        }
        return Ok(());
    }
    let writer = store.writer()?;
    pause(store, &writer, host)?;
    writer.retire_schedule()
}

pub fn preferences(
    store: &Store,
    writer: &Writer<'_>,
    before: &Preferences,
    after: &Preferences,
) -> Result<()> {
    if before.time != after.time || profile(store, before)? != profile(store, after)? {
        suspend(store, writer)?;
    }
    Ok(())
}

pub(crate) fn change_provider(
    store: &Store,
    writer: &Writer<'_>,
    snapshot: &Snapshot,
    service: &str,
    endpoint: &str,
    key: Option<&str>,
) -> Result<()> {
    let change = ProviderChange {
        account: &snapshot.account,
        preferences: &snapshot.preferences,
        service,
        key,
    };
    change.commit(store, writer, &host(), |id, name, key| match key {
        Some(secret) => vault::save_provider_key(id, name, endpoint, secret),
        None => vault::remove_provider_key(id, name, endpoint),
    })
}

struct ProviderChange<'a> {
    account: &'a str,
    preferences: &'a Preferences,
    service: &'a str,
    key: Option<&'a str>,
}

impl ProviderChange<'_> {
    fn commit(
        &self,
        store: &Store,
        writer: &Writer<'_>,
        host: &impl Host,
        edit: impl FnOnce(&str, &str, Option<&str>) -> Result<()>,
    ) -> Result<()> {
        if self.key.is_some_and(|key| key.trim().is_empty()) {
            return Ok(());
        }
        if !matches!(self.service, "ai" | "nextgis")
            || store.read_account()?.as_deref() != Some(self.account)
        {
            return Err(STALE.into());
        }
        pause(store, writer, host)?;
        // A NextGIS key is itself a destination. Retire the previous sharing
        // permission before changing it, even when readback may later fail.
        let nextgis = self.service == "nextgis";
        let mut prefs = self.preferences.clone();
        if nextgis && prefs.nextgis {
            prefs.nextgis = false;
            writer.write(self.account, Record::Preferences, &prefs)?;
        }
        edit(self.account, self.service, self.key)?;
        if nextgis && self.key.is_some() {
            prefs.nextgis = true;
            writer.write(self.account, Record::Preferences, &prefs)?;
        }
        Ok(())
    }
}

pub fn configure(store: &Store, writer: &Writer<'_>, s: &Snapshot, enabled: bool) -> Result<()> {
    set(
        store,
        writer,
        &s.account,
        &s.preferences,
        enabled,
        &host(),
        || Local::now().naive_local(),
    )
}

fn set(
    store: &Store,
    writer: &Writer<'_>,
    id: &str,
    prefs: &Preferences,
    enabled: bool,
    host: &impl Host,
    clock: impl FnOnce() -> NaiveDateTime,
) -> Result<()> {
    if store.read_account()?.as_deref() != Some(id) {
        return Err(STALE.into());
    }
    prefs.validate()?;
    pause(store, writer, host)?;
    if host.inspect(None)? != Registration::Missing {
        return Err(REPAIR.into());
    }
    if !enabled {
        return writer.retire_schedule();
    }
    let path = host.worker()?;
    let mut job = writer.prepare_schedule(id, &profile(store, prefs)?, minute(prefs)?)?;
    if let Some(path) = path {
        writer.bind_worker(&job.revision, &path)?;
        job.worker = Some(path);
    }
    host.install(&job)?;
    if host.inspect(Some(&job))? != Registration::Active {
        return Err(REPAIR.into());
    }
    writer.activate_schedule(&job.revision, clock())
}

pub fn connect(store: &Store, writer: &Writer<'_>, session: &Session) -> Result<()> {
    switch(store, writer, &session.account, &host(), || {
        vault::save_session(session)
    })
}

fn switch(
    store: &Store,
    writer: &Writer<'_>,
    id: &str,
    host: &impl Host,
    save: impl FnOnce() -> Result<()>,
) -> Result<()> {
    writer.bootstrap(id)?;
    if store.read_account()?.as_deref() != Some(id) {
        pause(store, writer, host)?
    }
    save()?;
    writer.set_account(Some(id))
}

pub fn disconnect(store: &Store, writer: &Writer<'_>, id: &str) -> Result<()> {
    sign_out(store, writer, id, &host(), |account| {
        if cfg!(feature = "synthetic") {
            return Ok(());
        }
        vault::remove_session(account)
    })
}

fn sign_out(
    store: &Store,
    writer: &Writer<'_>,
    id: &str,
    host: &impl Host,
    erase_session: impl FnOnce(&str) -> Result<()>,
) -> Result<()> {
    // Hide the library and revoke both opt-ins atomically before either OS
    // operation. A failed cleanup must never reactivate a stored session.
    writer.begin_disconnect(id)?;
    let registration = pause(store, writer, host).and_then(|_| writer.retire_schedule());
    // Still try to remove this account's credential if OS cleanup failed.
    // Never pass through provider errors, paths or keychain item names.
    let incomplete = match (registration, erase_session(id)) {
        (Ok(()), Ok(())) => return Ok(()),
        (Err(_), Ok(())) => "daily registration removal",
        (Ok(()), Err(_)) => "Komoot session removal from the vault",
        (Err(_), Err(_)) => "daily registration removal or Komoot session removal from the vault",
    };
    Err(format!(
        "Signed out locally. Could not verify {incomplete}. Sign in to this account again to retry cleanup."
    ))
}

const FAILED: &str =
    "Scheduled update needs attention. Check the vault, sign-in and History before retrying.";

fn summary(result: &Result<Outcome>) -> String {
    match result {
        Ok(Outcome {
            checked,
            updated,
            deleted,
            attention,
            pairs,
            stopped,
        }) => format!(
            "Scheduled update{} · {checked} checked · {updated} updated · {deleted} deleted · {} attention items ({attention} routes, {pairs} pairs)",
            if *stopped { " stopped" } else { "" },
            attention + pairs
        ),
        Err(_) => FAILED.to_string(),
    }
}

fn trigger(
    store: &Store,
    revision: &str,
    clock: impl FnOnce() -> NaiveDateTime,
    host: &impl Host,
    run: impl FnOnce(&Store, &Writer<'_>, &str, &Preferences) -> Result<Outcome>,
) -> Result<()> {
    // Unknown invocations must not bootstrap a new catalog or touch the vault.
    let Some(job) = store
        .schedule()?
        .filter(|s| s.revision == revision && s.enabled)
    else {
        return Err(STALE.into());
    };
    let writer = store.writer()?;
    let account = &job.account;
    if store.read_account()?.as_ref() != Some(account) || store.schedule()?.as_ref() != Some(&job) {
        return Err(STALE.into());
    }
    let prefs: Preferences = store
        .read(account, Record::Preferences)?
        .unwrap_or_default();
    prefs.validate()?;
    if minute(&prefs)? != job.minute
        || host.worker()? != job.worker
        || host.inspect(Some(&job))? != Registration::Active
    {
        return Err(STALE.into());
    }
    // A slow scheduler query or clock adjustment can cross the due minute.
    // Check the wall clock under the writer lock immediately before claiming.
    let now = clock();
    if !writer.claim_schedule(revision, &profile(store, &prefs)?, now)? {
        return Err(STALE.into());
    }
    let stamp = now.format("%Y-%m-%d %H:%M");
    writer.scheduled_result(
        account,
        &format!("{stamp} · Started. Check History if interrupted."),
    )?;
    let history = || -> Result<Vec<crate::Run>> {
        Ok(store.read(account, Record::Summary)?.unwrap_or_default())
    };
    let before = history()?.first().map(|r| r.id.clone());
    let result = run(store, &writer, account, &prefs);
    let message = summary(&result);
    // A locked vault or interrupted recovery may fail before the shared
    // pipeline can produce its richer, per-field run. Keep an audit entry.
    let mut runs = history()?;
    if runs.first().map(|r| &r.id) == before.as_ref()
        && crate::usage::load(store, account)?.is_none()
    {
        let outcome = result.as_ref().copied().unwrap_or_default();
        runs.insert(
            0,
            crate::Run {
                id: uuid::Uuid::new_v4().to_string(),
                at: chrono::Utc::now().timestamp_millis(),
                source: "Daily".into(),
                status: if result.is_err() {
                    "failed"
                } else if outcome.stopped {
                    "stopped"
                } else {
                    "completed"
                }
                .into(),
                checked: outcome.checked,
                updated: outcome.updated,
                deleted: outcome.deleted,
                deferred: outcome.attention,
                pairs: outcome.pairs,
                message: message.clone(),
                ..Default::default()
            },
        );
        writer.write(account, Record::Summary, &runs)?;
    }
    writer.scheduled_result(account, &format!("{stamp} · {message}"))?;
    if prefs.notifications
        && !matches!(
            &result,
            Ok(Outcome {
                updated: 0,
                deleted: 0,
                attention: 0,
                pairs: 0,
                stopped: false,
                ..
            })
        )
    {
        // A missing notification service never changes the run outcome.
        let _ = host.notify(&message);
    }
    result.map(|_| ()).map_err(|_| FAILED.into())
}

/// Private worker entry. No CLI overrides or interactive plans are accepted.
pub fn scheduled_check(revision: &str) -> Result<()> {
    if !uuid::Uuid::parse_str(revision).is_ok_and(|id| id.to_string() == revision) {
        return Err(STALE.into());
    }
    if cfg!(feature = "synthetic") {
        return Err(UNAVAILABLE.into());
    }
    let store = Store::desktop()?;
    trigger(
        &store,
        revision,
        || Local::now().naive_local(),
        &host(),
        |store, writer, account, prefs| {
            vault::unattended()?;
            crate::scheduled_auto(store, writer, account, prefs)
        },
    )
}
