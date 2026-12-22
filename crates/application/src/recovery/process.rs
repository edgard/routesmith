//! A parent retains the disposable directory. Every actor below is a fresh
//! invocation of this test binary. exit() does not unwind the Rust stack.
use super::*;
use routesmith_domain::policy::Ownership;
use std::{env, process::Command};

const BEFORE: i32 = 81;
pub(super) const ACCEPTED: i32 = 82;
const VERIFIED: i32 = 83;
const CHILD: &str = "ROUTESMITH_RECOVERY_TEST_CHILD";

fn launch(provider: &Provider, action: &str, code: i32) -> Test {
    let nonce = uuid::Uuid::new_v4().to_string();
    fs::write(provider.0.join("child"), &nonce)?;
    let result = Command::new(env::current_exe()?)
        .args([
            "--exact",
            "recovery::process::interrupted_batch",
            "--nocapture",
        ])
        .current_dir(provider.0.parent().unwrap())
        .env(CHILD, format!("{action}:{nonce}"))
        .output()?;
    assert_eq!(
        result.status.code(),
        Some(code),
        "{action}: {} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!provider.0.join("child").exists(), "Child did not run");
    Ok(())
}

fn child(instruction: &str) -> Test {
    let (action, nonce) = instruction.split_once(':').unwrap();
    let dir = env::current_dir()?;
    // No application entry point accepts a storage path. This libtest child
    // must find the parent's one-time challenge in the disposable directory.
    let marker = dir.join("test-provider/child");
    assert_eq!(fs::read_to_string(&marker)?, nonce);
    fs::remove_file(marker)?;
    let mut app = Desktop::open()?.reopen();
    app.store = Store::at(dir.join("Data"), dir.join("Cache"))?;
    let s = snapshot(&app);
    assert_eq!(s.account, ID);
    assert!(app.progress()?.is_none());
    if action == "restore" {
        let restore = app.prepare_restore(
            scope(&s),
            &s.history[0].id,
            vec!["1000".into()],
            vec!["title".into()],
            false,
        )?;
        app.confirm(&scope(&s), &restore.token, None)?;
        panic!("Missed restore acceptance");
    }
    if action == "check-restore" {
        for _ in 0..2 {
            let checked = app.resolve(&scope(&snapshot(&app)), &s.history[0].id, false)?;
            assert_eq!(checked.id, s.history[0].id);
            assert_eq!(checked.parent.as_ref(), Some(&s.history[1].id));
            assert_eq!((checked.status.as_str(), checked.updated), ("completed", 1));
            assert_eq!(checked.changes.len(), 1);
            assert_eq!(checked.changes[0].field, "title");
        }
        return Ok(());
    }
    if matches!(action, "before" | "accepted" | "verified") {
        assert!(s.history.is_empty());
        app.auto(&scope(&s), |event| {
            // Exclude the earlier job notification with total zero. At this
            // barrier the opening History and the five Prepared ops exist.
            if action == "before" && event.phase == "Saving" && event.total == 5 {
                std::process::exit(BEFORE);
            }
            // The independent provider exits an "accepted" child from inside
            // submit, before the dispatcher can return or persist a receipt.
            if action == "verified" && event.phase == "Verification" && event.completed == 1 {
                std::process::exit(VERIFIED);
            }
        })?;
        panic!("Missed {action} checkpoint");
    }
    assert_eq!(s.history.len(), 1);
    let run = &s.history[0].id;
    match action {
        "unavailable" => {
            for _ in 0..2 {
                let error = app.resolve(&scope(&s), run, false).unwrap_err();
                assert!(error.contains("unavailable readback"));
                assert_eq!(snapshot(&app).version, s.version);
            }
        }
        "unresolved" => check_status(&app, run, "unresolved", 0),
        "unchanged" => check_status(&app, run, "unchanged", 0),
        "completed" => check_status(&app, run, "completed", 1),
        _ => panic!("Unknown recovery test action"),
    }
    let final_state = snapshot(&app);
    if matches!(action, "unavailable" | "unresolved") {
        assert_eq!(final_state.history[0].status, "unresolved");
        assert_eq!(final_state.inventory.routes, s.inventory.routes);
        let blocked = app.prepare_removal(scope(&final_state), "994".into(), "1000".into());
        assert!(blocked.err().unwrap().contains("Check the previous run"));
        assert!(Journal::load(&app.store, ID)?.ensure_ready(ID).is_err());
    }
    Ok(())
}

#[test]
fn interrupted_batch() -> Test {
    if let Ok(instruction) = env::var(CHILD) {
        return child(&instruction);
    }
    for (phase, code, stored) in [
        ("before", BEFORE, State::Prepared),
        ("accepted", ACCEPTED, State::Pending),
        ("verified", VERIFIED, State::Applied),
    ] {
        let (owner, provider) = setup();
        configure(&owner, true);
        let initial = snapshot(&owner).inventory.routes;
        if phase == "accepted" {
            File::create(provider.0.join("interrupt"))?;
        }
        launch(&provider, phase, code)?;
        installed_reopen(&owner, phase)?;
        let run = assert_opening(&owner, stored);
        let expected = if phase == "before" {
            ""
        } else {
            "PATCH 1000\n"
        };
        assert_eq!(provider.requests(), expected);
        assert_eq!(snapshot(&owner).inventory.routes, initial);
        let mut observed = provider.readback()?;
        if phase == "accepted" {
            fs::remove_file(provider.0.join("interrupt"))?;
            // No local provider checkpoint was written after the accepted send.
            assert!(Journal::load(&owner.store, ID)?.provider.is_none());
            assert_ne!(observed[0].description, initial[0].description);
            let offline = provider.0.join("unavailable");
            File::create(&offline)?;
            launch(&provider, "unavailable", 0)?;
            fs::remove_file(offline)?;
            // An unchanged readback cannot prove a failed dispatch.
            let delayed = provider.0.join("delayed");
            fs::write(&delayed, serde_json::to_vec(&initial)?)?;
            launch(&provider, "unresolved", 0)?;
            assert_eq!(provider.requests(), expected);
            fs::remove_file(delayed)?;
            // A rider independently edits the next route in the abandoned batch.
            assert_eq!(observed[1].id, "999");
            observed[1].title = "Keep this rider edit".into();
            observed[1].revision = "2".into();
            provider.save(&observed);
        }
        let status = if phase == "before" {
            "unchanged"
        } else {
            "completed"
        };
        for _ in 0..2 {
            launch(&provider, status, 0)?;
            let s = snapshot(&owner);
            assert_eq!(s.history.len(), 1);
            assert_eq!(s.history[0].id, run);
            assert_eq!(s.history[0].status, status);
            assert_eq!(s.inventory.routes, observed);
            assert_eq!(provider.readback()?, observed);
            assert_eq!(provider.requests(), expected);
            let ownership = crate::mutations::ownership_index(&owner.store, ID)?;
            assert_eq!(
                ownership.verified_fields(&observed[0]),
                (phase != "before", false)
            );
        }
        eprintln!(
            "{phase} original run {run}, {status}, dispatches {}",
            expected.lines().count()
        );
    }
    Ok(())
}

#[test]
fn interrupted_restore_keeps_the_source_link_and_protected_title() -> Test {
    let (owner, provider) = setup();
    let initial = snapshot(&owner);
    owner.analyze(&scope(&initial), |_| {})?;
    let s = scope(&snapshot(&owner));
    let edit = owner.prepare_edit(s.clone(), "1000", vec!["title".into()], false)?;
    // Dropping the observer alone must not interrupt the journal or dispatch.
    let (events, observer) = std::sync::mpsc::channel();
    drop(observer);
    let source = owner.confirm_with_progress(&s, &edit.token, None, |progress| {
        assert!(events.send(progress).is_err());
    })?;
    let changed = snapshot(&owner);
    assert_eq!(changed.history[0].id, source);
    assert_ne!(
        changed.inventory.routes[0].title,
        initial.inventory.routes[0].title
    );
    assert_eq!(provider.requests(), "PATCH 1000\n");
    let stop = provider.0.join("interrupt");
    File::create(&stop)?;
    launch(&provider, "restore", ACCEPTED)?;
    fs::remove_file(stop)?;
    let interrupted = snapshot(&owner);
    let restore = &interrupted.history[0];
    assert_eq!(restore.parent.as_ref(), Some(&source));
    assert_eq!(restore.status, "unresolved");
    assert_eq!(provider.requests(), "PATCH 1000\nPATCH 1000\n");
    installed_reopen(&owner, "restore")?;
    launch(&provider, "check-restore", 0)?;
    let after = snapshot(&owner);
    assert_eq!(after.history.len(), 3); // Analysis, Review, Restore
    assert_eq!(after.history[0].id, restore.id);
    assert_eq!(after.history[1].changes[0].status, "restored");
    let route = &after.inventory.routes[0];
    assert_eq!(route.title, initial.inventory.routes[0].title);
    let title = crate::mutations::ownership(&owner.store, ID, route)?
        .0
        .unwrap();
    assert_eq!(title.owner, Ownership::Restored);
    owner.analyze(&scope(&after), |_| {})?;
    assert!(
        snapshot(&owner)
            .suggestions
            .get("1000")
            .is_none_or(|s| s.title.is_none())
    );
    assert_eq!(provider.requests(), "PATCH 1000\nPATCH 1000\n");
    Ok(())
}
