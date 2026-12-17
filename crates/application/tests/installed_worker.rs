//! Opt-in release check in an isolated Linux test session. The executable
//! must be staged beside the packaged worker in a fresh disposable profile.
//! Never point this check at an existing desktop account.
#![cfg(all(target_os = "linux", not(feature = "synthetic")))]

use chrono::Local;
use routesmith_adapters::{
    store::{Record, Store},
    vault,
};
use routesmith_application::{Desktop, Preferences, Run, Scope, Snapshot, schedule};
use std::{
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

const RIDER: &str = "9223372036854000001";

fn scope(snapshot: &Snapshot) -> Scope {
    Scope {
        account: snapshot.account.clone(),
        version: snapshot.version.clone(),
    }
}

struct RemoveRegistration;

impl Drop for RemoveRegistration {
    fn drop(&mut self) {
        // Best effort on panic. The success path also checks the worker's
        // removal and verifies that the registry and OS agree.
        let _ = schedule::unregister();
    }
}

#[test]
#[ignore = "requires a disposable user, installed worker, real systemd session and locked fixture vault"]
fn unattended_locked_vault_records_failure_and_retires_the_timer() -> Result<(), String> {
    assert_eq!(
        std::env::var("ROUTESMITH_DISPOSABLE_TIMER_TEST").as_deref(),
        Ok("locked-fixture")
    );
    let store = Store::desktop()?;
    assert!(!store.data_dir().try_exists().unwrap());
    assert!(!store.cache_dir().try_exists().unwrap());
    let worker = std::env::current_exe()
        .unwrap()
        .with_file_name("routesmith-worker");
    assert!(worker.is_file());
    vault::unattended()?;
    assert!(matches!(vault::load_session(RIDER), Err(msg) if msg.contains("Unlock")));
    let prefs = Preferences {
        titles: false,
        descriptions: false,
        stops: false,
        notifications: false,
        time: (Local::now() + chrono::Duration::seconds(80))
            .format("%H:%M")
            .to_string(),
        ..Preferences::default()
    };
    let initial = schedule::status(&store, &prefs)?;
    assert!(initial.available && initial.state == "off", "{initial:?}");
    {
        let writer = store.writer()?;
        writer.bootstrap(RIDER)?;
        writer.set_account(Some(RIDER))?;
        writer.write(RIDER, Record::Preferences, &prefs)?;
    }
    let _cleanup = RemoveRegistration;
    let app = Desktop::open()?;
    let before = app.snapshot()?.unwrap();
    app.schedule(&scope(&before), true)?;
    let status = app.snapshot()?.unwrap().schedule;
    assert!(status.enabled && status.next.is_some(), "{status:?}");
    let revision = status.revision.unwrap();
    println!(
        "Waiting for the registered timer at {}",
        status.next.unwrap()
    );
    drop(app);
    let deadline = Instant::now() + Duration::from_secs(110);
    while !store
        .scheduled_result(RIDER)?
        .is_some_and(|v| v.contains("needs attention"))
    {
        assert!(Instant::now() < deadline, "Timer did not report a failure");
        sleep(Duration::from_secs(1));
    }
    let history = || store.read::<Vec<Run>>(RIDER, Record::Summary);
    let runs = history()?.unwrap();
    assert_eq!(runs.len(), 1);
    let result = &runs[0];
    assert_eq!(result.source, "Daily");
    assert_eq!(result.status, "failed");
    assert_eq!((result.updated, result.deleted), (0, 0));
    // History is written before the process exits. Give systemd a moment
    // to reap it and publish the exact status of this attempt.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = Command::new("systemctl")
            .args([
                "--user",
                "show",
                "routesmith-desktop.service",
                "--property=Result,ExecMainStatus,ActiveState",
            ])
            .output()
            .unwrap();
        let properties = String::from_utf8(state.stdout).unwrap();
        assert!(state.status.success());
        if properties.lines().any(|v| v == "ActiveState=failed") {
            assert!(properties.lines().any(|v| v == "Result=exit-code"));
            assert!(properties.lines().any(|v| v == "ExecMainStatus=1"));
            break;
        }
        assert!(Instant::now() < deadline, "{properties}");
        sleep(Duration::from_millis(100));
    }
    for arg in [&revision, "--unregister", &revision] {
        let status = Command::new(&worker).arg(arg).status().unwrap();
        assert_eq!(status.success(), arg == "--unregister");
    }
    assert!(store.schedule()?.is_none());
    assert_eq!(schedule::status(&store, &prefs)?.state, "off");
    let retained = history()?.unwrap();
    assert_eq!(retained.len(), 1);
    assert_eq!(retained[0].id, result.id);
    println!("Confirmed OS failure, one durable Daily result, removal and stale-trigger refusal");
    Ok(())
}
