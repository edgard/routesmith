//! Reopen an existing desktop profile without touching a real user directory,
//! credential store, provider, or operating system scheduler.
#![cfg(feature = "synthetic")]

use routesmith_adapters::store::Store;
use routesmith_application::{Desktop, Scope, Snapshot};
use routesmith_domain::library::{Edit, Kind};

fn scope(snapshot: &Snapshot) -> Scope {
    Scope {
        account: snapshot.account.clone(),
        version: snapshot.version.clone(),
    }
}

#[test]
fn desktop_reopen_preserves_the_profile_and_one_registration_without_replaying_work()
-> Result<(), Box<dyn std::error::Error>> {
    // Keep the disposable directory alive, but drop the first session and its
    // in-memory approvals before opening another instance on the same files.
    let sandbox = Desktop::open()?;
    let first = sandbox.reopen();
    first.connect(None, String::new(), String::new())?;
    let state = || first.snapshot().unwrap().unwrap();
    let fresh = state();
    assert!(fresh.synthetic && !fresh.schedule.enabled && !fresh.policy.enabled);
    first.refresh(&scope(&fresh), |_| {})?;
    let mut prefs = state().preferences;
    prefs.time = "09:25".into();
    prefs.view = "grid".into();
    prefs.stops = false;
    first.preferences(&scope(&state()), prefs)?;
    first.edit(
        &scope(&state()),
        Edit::Create {
            name: "Touring".into(),
            kind: Kind::Folder,
            query: None,
        },
    )?;
    let organized = state();
    let folder = organized
        .organization
        .collections
        .iter()
        .find(|c| c.name == "Touring")
        .unwrap();
    first.edit(
        &scope(&organized),
        Edit::Move {
            ids: vec!["1000".into()],
            folder: Some(folder.id.clone()),
        },
    )?;
    first.analyze(&scope(&state()), |_| {})?;
    let reviewed = scope(&state());
    let edit = first.prepare_edit(reviewed.clone(), "1000", vec!["title".into()], false)?;
    let saved = first.confirm(&reviewed, &edit.token, None)?;
    first.schedule(&scope(&state()), true)?;
    let scheduled = state();
    assert!(scheduled.schedule.enabled && !scheduled.policy.enabled);
    let grant = first.prepare_grant(scope(&scheduled))?;
    first.confirm(&scope(&scheduled), &grant.token, None)?;
    let before = state();
    assert!(before.policy.enabled && before.schedule.enabled);
    assert_eq!(before.history.len(), 2);
    assert_eq!(before.history[0].id, saved);
    let pending = first.prepare_removal(scope(&before), "994".into(), "1000".into())?;
    let registration = Store::at(before.data.clone().into(), before.cache.clone().into())?
        .schedule()?
        .unwrap();
    assert_eq!(registration.account, before.account);
    assert_eq!(registration.minute, 9 * 60 + 25);
    assert!(registration.enabled);
    drop(first);

    #[cfg(target_os = "macos")]
    if std::env::var_os("ROUTESMITH_TEST_NATIVE_REOPEN").is_some() {
        use std::{fs, path::Path, process::Command};
        let home = Path::new(&before.data).parent().unwrap().join("roundtrip");
        let data = home.join("Library/Application Support/Routesmith Desktop");
        let cache = home.join("Library/Caches/Routesmith Desktop");
        fs::create_dir_all(data.parent().unwrap())?;
        fs::create_dir_all(cache.parent().unwrap())?;
        fs::File::create_new(home.join("disposable"))?;
        fs::rename(&before.data, &data)?;
        fs::rename(&before.cache, &cache)?;
        let result = Command::new("python3")
            .arg("-B")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../prototypes/gpui/bench/candidate.py"
            ))
            .arg("--roundtrip")
            .arg(&home)
            .status();
        fs::rename(data, &before.data)?;
        fs::rename(cache, &before.cache)?;
        assert!(result?.success());
    }

    for _ in 0..2 {
        let next = sandbox.reopen();
        let after = next.snapshot()?.unwrap();
        assert_eq!(after.account, before.account);
        assert_eq!(after.version, before.version);
        assert_eq!(after.organization, before.organization);
        assert_eq!(after.preferences, before.preferences);
        assert_eq!(after.inventory.routes, before.inventory.routes);
        assert_eq!(
            serde_json::to_value(&after.history)?,
            serde_json::to_value(&before.history)?
        );
        assert_eq!(after.policy, before.policy);
        assert!(after.schedule.enabled && after.schedule.latest.is_none());
        assert_eq!(
            after.schedule.revision.as_ref(),
            Some(&registration.revision)
        );
        let store = Store::at(after.data.clone().into(), after.cache.clone().into())?;
        assert_eq!(store.schedule()?.as_ref(), Some(&registration));
        assert!(next.confirm(&scope(&after), &pending.token, None).is_err());
        assert!(next.progress()?.is_none());
    }
    // A verified edit still has its protected undo checkpoint.
    let last = sandbox.reopen();
    let undo = last.prepare_restore(
        scope(&before),
        &saved,
        vec!["1000".into()],
        vec!["title".into()],
        false,
    )?;
    last.cancel(&undo.token);
    assert_eq!(last.snapshot()?.unwrap().version, before.version);
    Ok(())
}
