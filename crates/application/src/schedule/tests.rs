use super::*;
use chrono::NaiveDate;
use std::sync::{
    Barrier, Mutex,
    atomic::{AtomicUsize, Ordering},
};

const RIDER: &str = "721";
const OTHER: &str = "290";

#[derive(Default)]
struct State {
    registered: Option<String>,
    unavailable: bool,
    disabled: bool,
    refuse_install: bool,
    refuse_remove: bool,
    ineffective_remove: bool,
    mute_os: bool,
    notifications: Vec<String>,
    replacement: Option<String>,
}

#[derive(Default)]
struct Fake(Mutex<State>);

#[cfg(not(feature = "synthetic"))]
impl crate::Desktop {
    // Keep host registration, clock and notifications isolated. The claim,
    // policy checks and scheduled job use the real application path.
    pub(crate) fn disposable_daily(&self, account: &str, prefs: &Preferences) -> Result<()> {
        let host = Fake::default();
        let store = &self.store;
        set(store, &store.writer()?, account, prefs, true, &host, || {
            time(1, 6)
        })?;
        let revision = store.schedule()?.ok_or(STALE)?.revision;
        trigger(
            store,
            &revision,
            || time(1, 8),
            &host,
            crate::scheduled_auto,
        )?;
        set(
            store,
            &store.writer()?,
            account,
            prefs,
            false,
            &host,
            || time(1, 9),
        )
    }
}

impl Host for Fake {
    fn worker(&self) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().replacement.clone())
    }
    fn inspect(&self, job: Option<&Schedule>) -> Result<Registration> {
        let state = self.0.lock().unwrap();
        if state.unavailable {
            return Err(UNAVAILABLE.into());
        }
        if let Some(current) = state.registered.as_ref() {
            if !job.is_some_and(|j| j.revision == *current) {
                return Err(REPAIR.into());
            }
            if state.disabled {
                return Ok(Registration::Inactive);
            }
            return Ok(Registration::Active);
        }
        Ok(Registration::Missing)
    }
    fn install(&self, job: &Schedule) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.registered.is_some() || state.refuse_install {
            return Err(REPAIR.into());
        }
        state.registered = Some(job.revision.clone());
        Ok(())
    }
    fn remove(&self, job: &Schedule) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.refuse_remove || state.registered.as_ref() != Some(&job.revision) {
            return Err(REPAIR.into());
        }
        if !state.ineffective_remove {
            state.registered = None
        }
        Ok(())
    }
    fn notify(&self, text: &str) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.mute_os {
            return Err(UNAVAILABLE.into());
        }
        state.notifications.push(text.to_string());
        Ok(())
    }
}

fn time(day: u32, hour: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 7, day)
        .unwrap()
        .and_hms_opt(hour, 0, 15)
        .unwrap()
}

fn setup() -> (tempfile::TempDir, Store, Fake) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::at(temp.path().join("Data"), temp.path().join("Cache")).unwrap();
    let host = Fake::default();
    switch(&store, &store.writer().unwrap(), RIDER, &host, || Ok(())).unwrap();
    (temp, store, host)
}

fn register(store: &Store, host: &Fake) -> String {
    set(
        store,
        &store.writer().unwrap(),
        RIDER,
        &Preferences::default(),
        true,
        host,
        || time(1, 6),
    )
    .unwrap();
    store.schedule().unwrap().unwrap().revision
}

fn blocked(store: &Store, host: &Fake, rev: &str, now: NaiveDateTime) {
    assert!(
        trigger(
            store,
            rev,
            || now,
            host,
            |_, _, _, _| panic!("provider reached")
        )
        .is_err()
    );
}

#[test]
fn display_probe_observes_clock_jumps_and_external_removal_without_claiming() -> Result<()> {
    let (_temp, store, host) = setup();
    let revision = register(&store, &host);
    let prefs = Preferences::default();
    let stamp = store.stamp(RIDER)?;
    let sample = Clock {
        millis: time(1, 7).and_utc().timestamp_millis(),
        offset: 0,
    };
    let slot = Some("2026-07-01 08:00");
    assert!(!sample.recheck(Some(sample), slot));
    for offset in [3600, -3600] {
        let shifted = Clock { offset, ..sample };
        assert!(shifted.recheck(Some(sample), slot));
        assert!(sample.recheck(Some(shifted), slot));
    }
    let late = Clock {
        millis: time(1, 9).and_utc().timestamp_millis(),
        ..sample
    };
    assert!(late.recheck(Some(sample), None));
    assert!(late.recheck(Some(late), slot));
    for _ in 0..3 {
        assert_eq!(
            inspect(&store, &prefs, &host, time(1, 9))?.next.as_deref(),
            Some("2026-07-02 08:00")
        );
    }
    host.0.lock().unwrap().registered = None;
    let removed = inspect(&store, &prefs, &host, time(1, 7))?;
    assert!(!removed.enabled && removed.next.is_none());
    assert_eq!(store.stamp(RIDER)?, stamp);
    let writer = store.writer()?;
    assert!(writer.claim_schedule(&revision, &profile(&store, &prefs)?, time(1, 8))?);
    assert!(!writer.claim_schedule(&revision, &profile(&store, &prefs)?, time(1, 8))?);
    assert_eq!(
        store.next_run(time(1, 7))?.unwrap().date(),
        time(2, 8).date()
    );
    Ok(())
}

#[test]
fn change_time_verify_remove_and_keep_grant_independent() {
    let (_temp, store, host) = setup();
    let mut prefs = Preferences::default();
    assert_eq!(
        inspect(&store, &prefs, &host, time(1, 7)).unwrap().state,
        "off"
    );
    let first = register(&store, &host);
    let initial = inspect(&store, &prefs, &host, time(1, 7)).unwrap();
    assert_eq!(initial.next.as_deref(), Some("2026-07-01 08:00"));
    assert_eq!(initial.account.as_deref(), Some(RIDER));
    let grant = store
        .writer()
        .unwrap()
        .grant_if_current(RIDER, store.policy(RIDER).unwrap().revision)
        .unwrap();
    assert_eq!(store.schedule().unwrap().unwrap().revision, first);
    prefs.time = "07:00".into();
    let writer = store.writer().unwrap();
    writer.write(RIDER, Record::Preferences, &prefs).unwrap();
    set(&store, &writer, RIDER, &prefs, true, &host, || time(1, 8)).unwrap();
    drop(writer);
    let switched = inspect(&store, &prefs, &host, time(1, 8)).unwrap();
    assert_eq!(switched.next.as_deref(), Some("2026-07-02 07:00"));
    blocked(&store, &host, &first, time(2, 7));
    let second = switched.revision.unwrap();
    set(
        &store,
        &store.writer().unwrap(),
        RIDER,
        &prefs,
        false,
        &host,
        || time(1, 8),
    )
    .unwrap();
    blocked(&store, &host, &second, time(2, 7));
    assert_eq!(store.policy(RIDER).unwrap(), grant);
    assert!(store.scheduled_result(RIDER).unwrap().is_none());
    assert!(host.0.lock().unwrap().registered.is_none());
}

#[test]
fn clock_is_sampled_after_registration_under_exclusion_and_missed_minute_never_runs() -> Result<()>
{
    let (_temp, store, host) = setup();
    let prefs = Preferences::default();
    set(&store, &store.writer()?, RIDER, &prefs, true, &host, || {
        assert!(host.0.lock().unwrap().registered.is_some());
        assert!(store.writer().is_err());
        time(1, 8)
    })?;
    let job = store.schedule()?.unwrap();
    blocked(&store, &host, &job.revision, time(1, 8));
    let late = trigger(
        &store,
        &job.revision,
        || {
            assert!(store.writer().is_err());
            time(2, 8) + chrono::Duration::minutes(1)
        },
        &host,
        |_, _, _, _| panic!("late dispatch"),
    );
    assert!(late.is_err());
    assert!(store.scheduled_result(RIDER)?.is_none());
    assert_eq!(
        inspect(&store, &prefs, &host, time(2, 9))?.next.as_deref(),
        Some("2026-07-03 08:00")
    );
    Ok(())
}

#[test]
fn failed_install_and_unverified_removal_never_enable_or_adopt_a_job() {
    let (_temp, store, host) = setup();
    let prefs = Preferences::default();
    let change = |enabled| {
        set(
            &store,
            &store.writer().unwrap(),
            RIDER,
            &prefs,
            enabled,
            &host,
            || time(1, 7),
        )
    };
    host.0.lock().unwrap().unavailable = true;
    assert_eq!(
        inspect(&store, &prefs, &host, time(1, 7)).unwrap().state,
        "unavailable"
    );
    assert!(change(true).is_err());
    host.0.lock().unwrap().unavailable = false;
    host.0.lock().unwrap().registered = Some("foreign".into());
    assert!(change(true).is_err());
    assert_eq!(
        host.0.lock().unwrap().registered.take().as_deref(),
        Some("foreign")
    );
    host.0.lock().unwrap().refuse_install = true;
    assert!(change(true).is_err());
    assert_eq!(
        inspect(&store, &prefs, &host, time(1, 7)).unwrap().state,
        "repair"
    );
    host.0.lock().unwrap().refuse_install = false;
    host.0.lock().unwrap().disabled = true;
    assert!(change(true).is_err());
    assert!(!store.schedule().unwrap().unwrap().enabled);
    host.0.lock().unwrap().disabled = false;
    let rev = register(&store, &host);
    host.0.lock().unwrap().ineffective_remove = true;
    assert!(change(false).is_err());
    assert!(
        store
            .writer()
            .unwrap()
            .activate_schedule(&rev, time(1, 7))
            .is_err()
    );
    blocked(&store, &host, &rev, time(1, 8));
    host.0.lock().unwrap().ineffective_remove = false;
    host.0.lock().unwrap().replacement =
        Some(store.data_dir().join("moved-worker").display().to_string());
    change(true).unwrap();
    assert!(inspect(&store, &prefs, &host, time(1, 7)).unwrap().enabled);
    assert_ne!(store.schedule().unwrap().unwrap().revision, rev);
}

#[test]
fn switches_fail_closed_and_returning_account_recovers_only_personal_records() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    let writer = store.writer().unwrap();
    writer
        .grant_if_current(RIDER, store.policy(RIDER).unwrap().revision)
        .unwrap();
    writer
        .write(RIDER, Record::Organization, "private")
        .unwrap();
    writer.write(RIDER, Record::Journal, "unresolved").unwrap();
    switch(&store, &writer, RIDER, &host, || Ok(())).unwrap();
    assert_eq!(store.schedule().unwrap().unwrap().revision, rev);
    host.0.lock().unwrap().refuse_remove = true;
    assert!(
        switch(&store, &writer, OTHER, &host, || panic!(
            "must not save the second session"
        ))
        .is_err()
    );
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    assert!(!store.schedule().unwrap().unwrap().enabled);
    host.0.lock().unwrap().refuse_remove = false;
    assert!(switch(&store, &writer, OTHER, &host, || Err("vault locked".into())).is_err());
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    switch(&store, &writer, OTHER, &host, || Ok(())).unwrap();
    assert!(!store.policy(OTHER).unwrap().enabled);
    assert!(
        store
            .read::<String>(OTHER, Record::Organization)
            .unwrap()
            .is_none()
    );
    switch(&store, &writer, RIDER, &host, || Ok(())).unwrap();
    assert!(!store.policy(RIDER).unwrap().enabled);
    assert!(store.schedule().unwrap().is_none());
    assert_eq!(
        store
            .read::<String>(RIDER, Record::Organization)
            .unwrap()
            .as_deref(),
        Some("private")
    );
    assert_eq!(
        store
            .read::<String>(RIDER, Record::Journal)
            .unwrap()
            .as_deref(),
        Some("unresolved")
    );
    drop(writer);
    blocked(&store, &host, &rev, time(1, 8));
}

#[test]
fn failed_signout_cleanup_is_inaccessible_until_reauthentication() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    let writer = store.writer().unwrap();
    writer
        .grant_if_current(RIDER, store.policy(RIDER).unwrap().revision)
        .unwrap();
    assert!(store.writer().is_err());
    assert!(store.policy(RIDER).unwrap().enabled);
    host.0.lock().unwrap().refuse_remove = true;
    assert!(sign_out(&store, &writer, RIDER, &host, |_| Ok(())).is_err());
    assert!(store.read_account().unwrap().is_none());
    assert!(!store.policy(RIDER).unwrap().enabled);
    assert!(!store.schedule().unwrap().unwrap().enabled);
    host.0.lock().unwrap().refuse_remove = false;
    switch(&store, &writer, RIDER, &host, || Ok(())).unwrap();
    assert!(host.0.lock().unwrap().registered.is_none());
    assert!(!store.policy(RIDER).unwrap().enabled);
    drop(writer);
    blocked(&store, &host, &rev, time(2, 8));
}

#[test]
fn each_signout_failure_is_reported_without_reopening_a_pending_edit() -> Result<()> {
    use crate::maintenance::{Journal, State as OperationState};
    use routesmith_domain::{Point, Route, library::Organization};
    for (registration, vault) in [(true, false), (false, true), (true, true), (false, false)] {
        let (_temp, store, host) = setup();
        let revision = register(&store, &host);
        let writer = store.writer()?;
        let policy = writer.grant_if_current(RIDER, store.policy(RIDER)?.revision)?;
        let route = Route {
            id: "101".into(),
            title: "Original".into(),
            revision: "opened".into(),
            segments: vec![vec![Point::default()]],
            ..Default::default()
        };
        let mut desired = route.clone();
        desired.title = "Proposed".into();
        let mut org = Organization::default();
        org.assignments
            .entry(route.id.clone())
            .or_default()
            .favorite = true;
        writer.write(RIDER, Record::Organization, &org)?;
        writer.write(RIDER, Record::Assessment, "restored-title protection")?;
        writer.write(RIDER, Record::Summary, "private history")?;
        let mut journal = Journal::new(RIDER);
        let id = journal.prepare_edit(RIDER, "run", &route, &desired)?;
        journal.dispatch(&writer, RIDER, &id, &[route], &org)?;
        assert!(sign_out(&store, &writer, OTHER, &host, |_| panic!("wrong account")).is_err());
        assert_eq!(store.policy(RIDER)?, policy);
        assert!(store.schedule()?.unwrap().enabled);
        host.0.lock().unwrap().refuse_remove = registration;
        let mut calls = vec![];
        let result = sign_out(&store, &writer, RIDER, &host, |account| {
            calls.push(account.to_owned());
            assert!(store.read_account()?.is_none());
            assert!(!store.policy(RIDER)?.enabled);
            assert!(!store.schedule()?.is_some_and(|job| job.enabled));
            if vault {
                Err("sensitive underlying vault message".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(calls, [RIDER]);
        assert_eq!(result.is_err(), registration || vault);
        if let Err(message) = result {
            assert_eq!(message.contains("registration"), registration);
            assert_eq!(message.contains("vault"), vault);
            assert!(!message.contains("sensitive"));
            assert!(message.contains("retry"));
        }
        assert!(Journal::load(&store, RIDER).is_err());
        drop(writer);
        blocked(&store, &host, &revision, time(2, 8));
        host.0.lock().unwrap().refuse_remove = false;
        let reopened = Store::at(store.data_dir().into(), store.cache_dir().into())?;
        let writer = reopened.writer()?;
        assert!(
            switch(&reopened, &writer, RIDER, &host, || Err(
                "reauthentication failed".into()
            ))
            .is_err()
        );
        assert!(reopened.read_account()?.is_none());
        assert!(Journal::load(&reopened, RIDER).is_err());
        switch(&reopened, &writer, RIDER, &host, || Ok(()))?;
        assert!(reopened.schedule()?.is_none());
        assert!(!reopened.policy(RIDER)?.enabled);
        assert_eq!(reopened.read(RIDER, Record::Organization)?, Some(org));
        assert_eq!(
            reopened
                .read::<String>(RIDER, Record::Assessment)?
                .as_deref(),
            Some("restored-title protection")
        );
        assert_eq!(
            reopened.read::<String>(RIDER, Record::Summary)?.as_deref(),
            Some("private history")
        );
        let pending = Journal::load(&reopened, RIDER)?;
        assert_eq!(pending.state(&id), Some(OperationState::Pending));
        assert!(pending.ensure_ready(RIDER).is_err());
    }
    Ok(())
}

#[test]
fn provider_edits_suspend_only_after_confirmation_and_require_verified_location_consent()
-> Result<()> {
    for service in ["ai", "nextgis"] {
        let (_temp, store, host) = setup();
        let writer = store.writer()?;
        let prefs = Preferences {
            nextgis: true,
            ..Default::default()
        };
        writer.write(RIDER, Record::Preferences, &prefs)?;
        writer.write(RIDER, Record::Organization, "collection")?;
        writer.write(RIDER, Record::Summary, "history")?;
        let policy = writer.grant_if_current(RIDER, store.policy(RIDER)?.revision)?;
        set(&store, &writer, RIDER, &prefs, true, &host, || time(1, 7))?;
        let original = store.schedule()?.unwrap();
        let change = ProviderChange {
            account: RIDER,
            preferences: &prefs,
            service,
            key: None,
        };
        let blank = ProviderChange {
            key: Some("   "),
            ..change
        };
        blank.commit(&store, &writer, &host, |_, _, _| {
            panic!("blank key is not a request")
        })?;
        assert_eq!(store.schedule()?.as_ref(), Some(&original));
        let other = ProviderChange {
            account: OTHER,
            ..change
        };
        assert!(
            other
                .commit(&store, &writer, &host, |_, _, _| panic!("wrong account"))
                .is_err()
        );
        assert_eq!(store.schedule()?.as_ref(), Some(&original));
        host.0.lock().unwrap().refuse_remove = true;
        assert!(
            change
                .commit(&store, &writer, &host, |_, _, _| panic!(
                    "suspension failed"
                ))
                .is_err()
        );
        assert!(!store.schedule()?.unwrap().enabled);
        host.0.lock().unwrap().refuse_remove = false;
        let current =
            || -> Result<Preferences> { Ok(store.read(RIDER, Record::Preferences)?.unwrap()) };
        let failure = change.commit(&store, &writer, &host, |id, name, key| {
            assert_eq!((id, name, key), (RIDER, service, None));
            assert!(host.0.lock().unwrap().registered.is_none());
            assert_eq!(current()?.nextgis, service != "nextgis");
            Err("unverified".into())
        });
        assert_eq!(failure.unwrap_err(), "unverified");
        let now = current()?;
        assert_eq!(now.nextgis, service != "nextgis");
        let retry = ProviderChange {
            preferences: &now,
            ..change
        };
        retry.commit(&store, &writer, &host, |id, name, key| {
            assert_eq!((id, name, key), (RIDER, service, None));
            Ok(())
        })?;
        assert_eq!(current()?, now);
        let replace = ProviderChange {
            key: Some("fixture"),
            ..retry
        };
        replace.commit(&store, &writer, &host, |id, name, key| {
            assert_eq!((id, name, key), (RIDER, service, Some("fixture")));
            assert_eq!(current()?.nextgis, service != "nextgis");
            Ok(())
        })?;
        assert_eq!(current()?, prefs);
        assert_eq!(store.policy(RIDER)?, policy);
        assert_eq!(
            store
                .read::<String>(RIDER, Record::Organization)?
                .as_deref(),
            Some("collection")
        );
        assert_eq!(
            store.read::<String>(RIDER, Record::Summary)?.as_deref(),
            Some("history")
        );
        assert!(!store.schedule()?.unwrap().enabled);
        drop(writer);
        blocked(&store, &host, &original.revision, time(1, 8));
    }
    Ok(())
}

#[test]
fn stale_profile_moved_worker_and_wrong_trigger_time_never_contact_a_provider() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    blocked(&store, &host, &rev, time(1, 9));
    blocked(&store, &host, "stale", time(2, 8));
    let mut prefs = Preferences {
        ai: "https://other.invalid/v1".into(),
        ..Default::default()
    };
    store
        .writer()
        .unwrap()
        .write(RIDER, Record::Preferences, &prefs)
        .unwrap();
    blocked(&store, &host, &rev, time(2, 8));
    assert_eq!(
        inspect(&store, &prefs, &host, time(2, 7)).unwrap().state,
        "suspended"
    );
    host.0.lock().unwrap().replacement = Some(store.data_dir().join("moved").display().to_string());
    blocked(&store, &host, &rev, time(2, 8));
    let writer = store.writer().unwrap();
    pause(&store, &writer, &host).unwrap();
    set(&store, &writer, RIDER, &prefs, true, &host, || time(2, 7)).unwrap();
    let replacement = store.schedule().unwrap().unwrap();
    prefs.notifications = false;
    prefs.stops = false;
    prefs.titles = false;
    writer.write(RIDER, Record::Preferences, &prefs).unwrap();
    drop(writer);
    blocked(&store, &host, &rev, time(2, 8));
    trigger(
        &store,
        &replacement.revision,
        || time(2, 8),
        &host,
        |_, _, id, saved| {
            assert_eq!(id, RIDER);
            assert_eq!(saved, &prefs);
            Ok(Outcome::default())
        },
    )
    .unwrap();
}

#[test]
fn skipped_fields_and_gaps_share_one_route_but_not_its_pair() {
    let mut run = crate::Run {
        status: "completed".into(),
        ..Default::default()
    };
    for field in ["title", "description"] {
        run.changes.push(crate::mutations::Change {
            id: "41892".into(),
            title: "PRIVATE".into(),
            field: field.into(),
            status: "skipped".into(),
            ..Default::default()
        });
    }
    let skips = Outcome::from_run(&run);
    assert_eq!((skips.attention, skips.pairs), (1, 0));
    run.gaps.insert("41892".into(), vec!["PRIVATE".into()]);
    run.pairs = 1;
    let outcome = Outcome::from_run(&run);
    assert_eq!((outcome.attention, outcome.pairs), (1, 1));
    let message = summary(&Ok(outcome));
    assert!(
        message.contains("2 attention items")
            && !message.contains("PRIVATE")
            && !message.contains("41892")
    );
    let stopped = Outcome::from_run(&crate::Run {
        status: "stopped".into(),
        ..Default::default()
    });
    assert!(stopped.stopped && stopped.attention == 0);
    assert!(summary(&Ok(stopped)).contains("stopped"));
}

#[test]
fn aggregate_only_notifications_and_private_history_survive_mute_and_failure() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    let changed = Outcome {
        checked: 9,
        updated: 1,
        deleted: 2,
        attention: 0,
        ..Default::default()
    };
    let run = |day, answer| trigger(&store, &rev, || time(day, 8), &host, |_, _, _, _| answer);
    run(1, Ok(Outcome::default())).unwrap();
    assert!(host.0.lock().unwrap().notifications.is_empty());
    run(2, Ok(changed)).unwrap();
    assert!(run(3, Err("PRIVATE TOKEN AND TOUR".into())).is_err());
    run(
        4,
        Ok(Outcome {
            attention: 1,
            ..Default::default()
        }),
    )
    .unwrap();
    host.0.lock().unwrap().mute_os = true;
    run(5, Ok(changed)).unwrap();
    host.0.lock().unwrap().mute_os = false;
    let muted = Preferences {
        notifications: false,
        ..Default::default()
    };
    store
        .writer()
        .unwrap()
        .write(RIDER, Record::Preferences, &muted)
        .unwrap();
    run(6, Ok(changed)).unwrap();
    let state = host.0.lock().unwrap();
    assert_eq!(state.notifications.len(), 3);
    assert_eq!(state.notifications[1], FAILED);
    assert_eq!(state.notifications[0], summary(&Ok(changed)));
    let history = store
        .read::<Vec<crate::Run>>(RIDER, Record::Summary)
        .unwrap()
        .unwrap();
    assert_eq!(history.len(), 6);
    assert!(
        history
            .iter()
            .all(|run| run.source == "Daily" && !run.message.contains("PRIVATE"))
    );
    assert_eq!(history[3].status, "failed");
    assert!(
        store
            .scheduled_result(RIDER)
            .unwrap()
            .unwrap()
            .contains("2026-07-06")
    );
}

#[test]
fn competing_triggers_claim_once_across_time_changes_and_process_exit() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    let writer = store.writer().unwrap();
    blocked(&store, &host, &rev, time(1, 8));
    drop(writer);
    let barrier = Barrier::new(2);
    let calls = AtomicUsize::new(0);
    let worker = || {
        barrier.wait();
        trigger(
            &store,
            &rev,
            || time(1, 8),
            &host,
            |_, _, _, _| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(Outcome::default())
            },
        )
        .is_ok()
    };
    std::thread::scope(|scope| {
        let one = scope.spawn(worker);
        let two = scope.spawn(worker);
        assert_ne!(one.join().unwrap(), two.join().unwrap());
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let interrupted = std::panic::catch_unwind(|| {
        let _ = trigger(
            &store,
            &rev,
            || time(2, 8),
            &host,
            |_, _, _, _| panic!("worker stopped"),
        );
    });
    assert!(interrupted.is_err());
    blocked(&store, &host, &rev, time(2, 8));
    blocked(&store, &host, &rev, time(1, 8));
    assert_eq!(
        inspect(&store, &Preferences::default(), &host, time(2, 7))
            .unwrap()
            .next
            .as_deref(),
        Some("2026-07-03 08:00")
    );
}

#[test]
fn a_prior_checks_only_registration_requires_explicit_rebinding() -> Result<()> {
    let (_temp, store, host) = setup();
    let prefs = Preferences::default();
    let previous = serde_json::json!([
        store.data_dir(),
        store.cache_dir(),
        false,
        prefs.ai,
        prefs.model,
        prefs.analyst,
        prefs.overpass,
        prefs.wikidata,
        prefs.agent,
        prefs.geocoder,
        prefs.private_points,
        prefs.nextgis
    ]);
    let writer = store.writer()?;
    let job = writer.prepare_schedule(RIDER, &previous.to_string(), minute(&prefs)?)?;
    host.install(&job)?;
    writer.activate_schedule(&job.revision, time(1, 6))?;
    drop(writer);
    let status = inspect(&store, &prefs, &host, time(1, 7))?;
    assert!(!status.enabled);
    assert_eq!(status.state, "suspended");
    blocked(&store, &host, &job.revision, time(1, 8));

    let current = register(&store, &host);
    assert_ne!(current, job.revision);
    blocked(&store, &host, &job.revision, time(1, 8));
    assert!(inspect(&store, &prefs, &host, time(1, 7))?.enabled);
    assert!(!store.policy(RIDER)?.enabled);
    Ok(())
}

#[test]
fn installer_cleanup_needs_verified_absence_even_without_a_local_binding() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::at(temp.path().join("Data"), temp.path().join("Cache")).unwrap();
    let host = Fake::default();
    cleanup(&store, &host).unwrap();
    host.0.lock().unwrap().unavailable = true;
    assert!(cleanup(&store, &host).is_err());
    host.0.lock().unwrap().unavailable = false;
    host.0.lock().unwrap().registered = Some("orphan".into());
    assert!(cleanup(&store, &host).is_err());
    assert_eq!(host.0.lock().unwrap().registered.as_deref(), Some("orphan"));
    assert!(!store.data_dir().exists());
    assert!(!store.cache_dir().exists());

    let (_temp, store, host) = setup();
    host.0.lock().unwrap().registered = Some("orphan".into());
    let writer = store.writer().unwrap();
    for enabled in [false, true] {
        assert!(
            set(
                &store,
                &writer,
                RIDER,
                &Preferences::default(),
                enabled,
                &host,
                || time(1, 6)
            )
            .is_err()
        );
        assert_eq!(host.0.lock().unwrap().registered.as_deref(), Some("orphan"));
    }
}

#[test]
fn installer_cleanup_never_opens_an_account_or_erases_history() {
    let (_temp, store, host) = setup();
    let rev = register(&store, &host);
    trigger(
        &store,
        &rev,
        || time(1, 8),
        &host,
        |_, _, _, _| Ok(Outcome::default()),
    )
    .unwrap();
    let history = store
        .read::<serde_json::Value>(RIDER, Record::Summary)
        .unwrap();
    let latest = store.scheduled_result(RIDER).unwrap();
    host.0.lock().unwrap().registered = Some("unrelated".into());
    assert!(cleanup(&store, &host).is_err());
    assert_eq!(
        host.0.lock().unwrap().registered.as_deref(),
        Some("unrelated")
    );
    host.0.lock().unwrap().registered = Some(rev.clone());
    cleanup(&store, &host).unwrap();
    cleanup(&store, &host).unwrap();
    blocked(&store, &host, &rev, time(2, 8));
    assert_eq!(
        store
            .read::<serde_json::Value>(RIDER, Record::Summary)
            .unwrap(),
        history
    );
    assert_eq!(store.scheduled_result(RIDER).unwrap(), latest);
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    assert!(store.schedule().unwrap().is_none());
}

#[cfg(feature = "synthetic")]
#[test]
fn desktop_switch_and_rebind_retire_prior_plans_and_progress() -> Result<()> {
    let app = crate::Desktop::open()?;
    let open = || app.snapshot().unwrap().unwrap();
    let scope = || {
        let s = open();
        crate::Scope {
            version: s.version,
            account: s.account,
        }
    };
    app.connect(None, String::new(), String::new())?;
    app.refresh(&scope(), |_| {})?;
    let original = open();
    assert_eq!(original.schedule.state, "off");
    app.schedule(&scope(), true)?;
    let first = open().schedule.revision.unwrap();
    let mut prefs = original.preferences.clone();
    prefs.imperial = true;
    prefs.titles = false;
    app.preferences(&scope(), prefs.clone())?;
    assert_eq!(open().schedule.revision.as_ref(), Some(&first));
    assert!(open().schedule.enabled);
    prefs.ai = "https://another.invalid/v1".into();
    app.preferences(&scope(), prefs.clone())?;
    assert_eq!(open().schedule.state, "suspended");
    app.schedule(&scope(), true)?;
    assert_ne!(open().schedule.revision.as_ref(), Some(&first));
    let next = app.prepare_grant(scope())?;
    app.confirm(&scope(), &next.token, None)?;
    assert!(open().policy.enabled && open().schedule.enabled);
    {
        let before = open();
        let _busy = app.store.writer()?;
        assert!(app.disconnect(&scope()).is_err());
        assert!(
            app.connect(Some(scope()), "alternate".into(), String::new())
                .is_err()
        );
        let after = open();
        assert_eq!(after.account, before.account);
        assert_eq!(after.organization, before.organization);
        assert_eq!(after.preferences, before.preferences);
        assert_eq!(after.policy, before.policy);
        assert_eq!(after.schedule.revision, before.schedule.revision);
        assert!(after.schedule.enabled);
    }
    assert!(
        app.connect(Some(scope()), "invalid".into(), String::new())
            .is_err()
    );
    assert!(open().policy.enabled && open().schedule.enabled);
    let pending = app.prepare_export(scope(), vec![original.inventory.routes[0].id.clone()])?;
    app.connect(Some(scope()), "alternate".into(), String::new())?;
    assert_ne!(open().account, original.account);
    assert!(open().organization.collections.is_empty());
    assert!(!open().policy.enabled && !open().schedule.enabled);
    assert!(app.progress()?.is_none());
    assert!(app.confirm(&scope(), &pending.token, None).is_err());
    app.connect(Some(scope()), String::new(), String::new())?;
    assert_eq!(open().preferences, prefs);
    assert_eq!(open().organization, original.organization);
    assert!(!open().policy.enabled && !open().schedule.enabled);
    app.schedule(&scope(), true)?;
    app.disconnect(&scope())?;
    assert!(app.snapshot()?.is_none());
    app.connect(None, String::new(), String::new())?;
    assert!(!open().policy.enabled && !open().schedule.enabled);
    Ok(())
}

#[cfg(feature = "synthetic")]
#[test]
fn scheduled_operation_runs_the_shared_pipeline_with_current_archives_and_categories() -> Result<()>
{
    let app = crate::Desktop::open()?;
    let open = || app.snapshot().unwrap().unwrap();
    let scope = || {
        let s = open();
        crate::Scope {
            version: s.version,
            account: s.account,
        }
    };
    app.connect(None, String::new(), String::new())?;
    app.refresh(&scope(), |_| {})?;
    let first = open();
    let store = Store::at(first.data.into(), first.cache.into())?;
    let os = host();
    set(
        &store,
        &store.writer()?,
        &first.account,
        &first.preferences,
        true,
        &os,
        || time(1, 7),
    )?;
    app.edit(
        &scope(),
        routesmith_domain::library::Edit::Archive {
            ids: vec!["999".into()],
            value: true,
        },
    )?;
    app.preferences(
        &scope(),
        Preferences {
            titles: false,
            descriptions: false,
            stops: false,
            ..first.preferences
        },
    )?;
    let before = open();
    let revision = before.schedule.revision.unwrap();
    trigger(&store, &revision, || time(1, 8), &os, crate::scheduled_auto)?;
    let after = open();
    assert_eq!(after.history.len(), 1);
    let run = &after.history[0];
    assert_eq!(run.source, "Daily");
    assert_eq!((run.checked, run.archived, run.pairs), (8, 3, 1));
    assert_eq!((run.requests, run.updated, run.deleted), (0, 0, 0));
    assert_eq!(after.inventory.routes, before.inventory.routes);
    assert!(after.schedule.latest.is_some());
    blocked(&store, &Fake::default(), &revision, time(1, 8));
    Ok(())
}

// Spawn the test executable so the scheduler has no handle to the foreground
// service, in-memory approvals or its current job. Only this test reads these
// fixture variables. The installed worker always uses the OS user profile.
#[cfg(feature = "synthetic")]
#[test]
fn daily_reopens_an_isolated_account_in_a_fresh_process() -> Result<()> {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        process::Stdio,
    };
    const REVISION: &str = "ROUTESMITH_TEST_DAILY_REVISION";
    if let Ok(revision) = std::env::var(REVISION) {
        // Keep the exact registered path spelling including macOS /var aliases.
        let current = std::path::PathBuf::from(std::env::var_os("ROUTESMITH_TEST_HOME").unwrap());
        let store = Store::at(current.join("Data"), current.join("Cache"))?;
        let due = || time(2, 8);
        assert!(trigger(&store, "stale", due, &host(), crate::scheduled_auto).is_err());
        trigger(
            &store,
            &revision,
            due,
            &host(),
            |store, writer, account, prefs| {
                println!("CLAIMED");
                std::io::stdout().flush().unwrap();
                let mut gate = [0];
                std::io::stdin().read_exact(&mut gate).unwrap();
                assert_eq!(gate, [1]);
                crate::scheduled_auto(store, writer, account, prefs)
            },
        )?;
        assert!(trigger(&store, &revision, due, &host(), crate::scheduled_auto).is_err());
        return Ok(());
    }

    let app = crate::Desktop::open()?;
    let state = || app.snapshot().unwrap().unwrap();
    app.connect(None, String::new(), String::new())?;
    let rider = state();
    app.refresh(
        &crate::Scope {
            version: rider.version,
            account: rider.account,
        },
        |_| {},
    )?;
    let first = state();
    let store = Store::at(first.data.into(), first.cache.into())?;
    set(
        &store,
        &store.writer()?,
        &first.account,
        &first.preferences,
        true,
        &host(),
        || time(1, 7),
    )?;
    let job = store.schedule()?.unwrap();
    let name = std::thread::current().name().unwrap().to_string();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .env("ROUTESMITH_TEST_HOME", store.data_dir().parent().unwrap())
        .args(["--exact", &name, "--nocapture"])
        .env(REVISION, &job.revision)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    assert!(
        output
            .by_ref()
            .lines()
            .any(|line| line.unwrap().ends_with("CLAIMED"))
    );
    let result = (|| -> Result<()> {
        let desktop = app.reopen();
        let current = desktop.snapshot()?.unwrap();
        assert_eq!(current.organization, first.organization);
        assert_eq!(current.inventory.routes, first.inventory.routes);
        let scope = crate::Scope {
            version: current.version,
            account: current.account,
        };
        assert!(desktop.disconnect(&scope).is_err());
        assert!(desktop.refresh(&scope, |_| {}).is_err());
        desktop.revoke(&scope.account)?;
        drop(desktop);
        assert!(child.try_wait().unwrap().is_none());
        child.stdin.take().unwrap().write_all(&[1]).unwrap();
        Ok(())
    })();
    drop(child.stdin.take());
    let mut rest = String::new();
    output.read_to_string(&mut rest).unwrap();
    let status = child.wait().unwrap();
    result?;
    assert!(status.success(), "{rest}");
    let reopened = state();
    assert_eq!(reopened.history.len(), 1);
    let run = &reopened.history[0];
    assert_eq!(run.source, "Daily");
    assert_eq!(run.status, "completed");
    assert!(run.updated > 0);
    assert_eq!((run.pairs, run.deleted, reopened.pairs.len()), (1, 0, 1));
    assert!(!reopened.policy.enabled);
    assert_eq!(reopened.account, first.account);
    Ok(())
}
