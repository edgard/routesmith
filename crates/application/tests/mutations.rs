#![cfg(feature = "synthetic")]
//! End-to-end journal checks use a disposable provider, SQLite files and the
//! desktop service. No OS vault, live account, paid request or timer is opened.
use routesmith_adapters::store::{Record, Store};
use routesmith_application::{Desktop, Run, Scope, Snapshot, mutations};
use routesmith_domain::{Route, library::Edit, policy::Ownership};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

type Test = Result<(), Box<dyn std::error::Error>>;
fn state(app: &Desktop) -> Snapshot {
    app.snapshot().unwrap().unwrap()
}
fn scope(s: &Snapshot) -> Scope {
    Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    }
}
fn setup() -> (Desktop, Snapshot) {
    let app = Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    app.refresh(&scope(&state(&app)), |_| {}).unwrap();
    let s = state(&app);
    (app, s)
}
fn store(s: &Snapshot) -> Store {
    Store::at(s.data.clone().into(), s.cache.clone().into()).unwrap()
}
fn route<'a>(s: &'a Snapshot, id: &str) -> &'a Route {
    s.inventory.routes.iter().find(|r| r.id == id).unwrap()
}
fn fields(names: &[&str]) -> Vec<String> {
    names.iter().map(|f| (*f).into()).collect()
}

#[test]
fn restart_after_handoff_or_before_checkpoint_reconciles_exactly_once() -> Test {
    for boundary in ["Removal sent", "Committing checkpoint", "Verification"] {
        let (app, s) = setup();
        let store = store(&s);
        let pair = &s.pairs[0];
        let (plan, _) = mutations::prepare(&store, &s, "Duplicates", vec![], s.pairs.clone())?;
        let writer = store.writer()?;
        let reached = Cell::new(false);
        let crashed = catch_unwind(AssertUnwindSafe(|| {
            mutations::execute_with_events(
                &store,
                &writer,
                &s,
                plan,
                || false,
                |phase, _, _| {
                    if phase == boundary {
                        let record: serde_json::Value =
                            store.read(&s.account, Record::Journal).unwrap().unwrap();
                        let op = record["ops"].as_object().unwrap().values().next().unwrap();
                        assert_eq!(record["account"], s.account);
                        assert_eq!(
                            op["state"],
                            if boundary == "Verification" {
                                "Applied"
                            } else {
                                "Pending"
                            }
                        );
                        assert_eq!(op["before"]["id"], pair.copy);
                        assert_eq!(op["intent"]["Remove"]["keeper"]["id"], pair.keeper);
                        assert!(op["before"]["segments"][0].as_array().unwrap().len() > 1);
                        assert!(op["losses"]["checkpoints"].is_object());
                        assert!(op["losses"]["assignment"].is_object());
                        reached.set(true);
                        panic!("simulate application exit");
                    }
                },
                &Run::default(),
            )
        }));
        assert!(crashed.is_err() && reached.get());
        drop(writer);
        let interrupted = state(&app);
        let run = interrupted.history[0].id.clone();
        assert_eq!(interrupted.history[0].status, "unresolved");
        assert_eq!(interrupted.inventory.routes, s.inventory.routes);
        if boundary == "Removal sent" {
            // The provider already removed the copy. A different keeper
            // timeline under the same revision and GPX must stay unresolved
            // across restarts, including when a checkpoint is missing.
            let original: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
            for missing in [true, false] {
                let mut record = original.clone();
                let op = record["ops"]
                    .as_object_mut()
                    .unwrap()
                    .values_mut()
                    .next()
                    .unwrap();
                if missing {
                    op.as_object_mut().unwrap().remove("keeper_evidence");
                } else {
                    op["keeper_evidence"]["planner"]["timeline"][0][1] =
                        serde_json::json!({"milliseconds": 1001});
                }
                store
                    .writer()?
                    .write(&s.account, Record::Journal, &record)?;
                let result = app.resolve(&scope(&state(&app)), &run, false)?;
                assert_eq!(result.status, "unresolved");
                assert_eq!(result.deleted, 0);
                assert_eq!(state(&app).inventory.routes, s.inventory.routes);
            }
            store
                .writer()?
                .write(&s.account, Record::Journal, &original)?;
        }
        assert!(
            mutations::prepare(&store, &interrupted, "Duplicates", vec![], s.pairs.clone())
                .is_err()
        );
        assert!(
            routesmith_application::scheduled_auto(
                &store,
                &store.writer()?,
                &s.account,
                &s.preferences
            )
            .is_err()
        );
        let daily = state(&app);
        assert_eq!(daily.history[0].source, "Daily");
        assert_eq!(daily.history[0].status, "failed");
        assert_eq!(daily.history[1].id, run);
        assert_eq!(daily.history[1].status, "unresolved");
        assert_eq!(daily.inventory.routes, s.inventory.routes);
        for _ in 0..2 {
            let result = app.resolve(&scope(&state(&app)), &run, false)?;
            assert_eq!(result.id, run);
            assert_eq!(result.deleted, 1);
            assert_eq!(result.changes.len(), 1);
            assert_eq!(result.status, "completed");
        }
        let verified = state(&app);
        assert_eq!(verified.history.len(), 2);
        assert!(verified.pairs.is_empty());
        assert_eq!(route(&verified, &pair.keeper), route(&s, &pair.keeper));
    }
    Ok(())
}

fn edit_two_routes(store: &Store, original: &Snapshot) -> Result<Run, String> {
    let mut edits = original.inventory.routes[..2].to_vec();
    for r in &mut edits {
        r.title = format!("New title {}", r.id);
        r.description = format!("New note {}", r.id);
    }
    let (plan, _) = mutations::prepare(store, original, "Review", edits, vec![])?;
    mutations::execute(
        store,
        &store.writer()?,
        original,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )
}

#[test]
fn checking_a_pending_edit_preserves_undo_for_a_verified_route_without_gpx() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let mut run = edit_two_routes(&store, &original)?;
    let first = &original.inventory.routes[0].id;
    let second = &original.inventory.routes[1].id;
    // The provider accepted both edits, but only the first was verified.
    let mut journal: serde_json::Value = store.read(&original.account, Record::Journal)?.unwrap();
    let pending = journal["ops"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .find(|op| op["before"]["id"] == *second)
        .unwrap();
    pending["state"] = "Pending".into();
    run.status = "unresolved".into();
    for row in run.changes.iter_mut().filter(|c| c.id == *second) {
        row.status = "pending".into();
        row.restorable = false;
    }
    store
        .writer()?
        .write(&original.account, Record::Journal, &journal)?;
    store
        .writer()?
        .write(&original.account, Record::Summary, &[&run])?;
    check_without_gpx(&app, &original, &run, first)
}

#[test]
fn checking_a_verified_checkpoint_before_the_summary_preserves_undo_without_gpx() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let mut edit = original.inventory.routes[0].clone();
    edit.description = "New note".into();
    let (plan, _) = mutations::prepare(&store, &original, "Review", vec![edit], vec![])?;
    let writer = store.writer()?;
    let crash = catch_unwind(AssertUnwindSafe(|| {
        mutations::execute_with_events(
            &store,
            &writer,
            &original,
            plan,
            || false,
            |phase, _, _| {
                if phase == "Verification" {
                    panic!("exit after the verified checkpoint");
                }
            },
            &Run::default(),
        )
    }));
    assert!(crash.is_err());
    drop(writer);
    let app = app.reopen();
    let run = &state(&app).history[0];
    assert_eq!(run.changes[0].status, "prepared");
    check_without_gpx(&app, &original, run, &original.inventory.routes[0].id)
}

fn check_without_gpx(app: &Desktop, original: &Snapshot, run: &Run, first: &str) -> Test {
    let store = store(original);
    let mut journal: serde_json::Value = store.read(&original.account, Record::Journal)?.unwrap();
    let complete = journal["provider"].clone();
    let missing = journal["provider"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["id"] == first)
        .unwrap();
    missing["segments"] = serde_json::json!([]);
    missing["elevation_fingerprint"] = serde_json::Value::Null;
    store
        .writer()?
        .write(&original.account, Record::Journal, &journal)?;
    let checked = app.resolve(&scope(&state(app)), &run.id, false)?;
    assert_eq!(checked.status, "completed");
    assert_eq!(checked.changes.len(), run.changes.len());
    assert!(checked.changes.iter().all(|row| row.restorable));
    let undo = || {
        app.prepare_restore(
            scope(&state(app)),
            &run.id,
            vec![first.into()],
            fields(&["description"]),
            false,
        )
    };
    assert!(undo().is_err());
    journal = store.read(&original.account, Record::Journal)?.unwrap();
    journal["provider"] = complete;
    store
        .writer()?
        .write(&original.account, Record::Journal, &journal)?;
    app.refresh(&scope(&state(app)), |_| {})?;
    let fresh = state(app);
    let recovered = fresh.history.iter().find(|r| r.id == run.id).unwrap();
    assert!(
        recovered
            .changes
            .iter()
            .any(|row| row.id == first && row.field == "description" && row.restorable)
    );
    undo()?;
    Ok(())
}

#[test]
fn an_inconclusive_second_restore_preserves_undo_on_the_first_route() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let source = edit_two_routes(&store, &original)?;
    let s = state(&app);
    let (plan, _) = mutations::prepare_restore(&store, &s, &source.id, vec![], fields(&["title"]))?;
    let writer = store.writer()?;
    let crash = catch_unwind(AssertUnwindSafe(|| {
        mutations::execute_with_events(
            &store,
            &writer,
            &s,
            plan,
            || false,
            |phase, done, _| {
                if phase == "Committing checkpoint" && done == 1 {
                    panic!("exit before saving the second verification");
                }
            },
            &Run::default(),
        )
    }));
    assert!(crash.is_err());
    let saved: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
    let mut delayed = saved.clone();
    let pending = saved["ops"]
        .as_object()
        .unwrap()
        .values()
        .find(|op| op["state"] == "Pending")
        .unwrap();
    let id = &pending["before"]["id"];
    *delayed["provider"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["id"] == *id)
        .unwrap() = pending["before"].clone();
    writer.write(&s.account, Record::Journal, &delayed)?;
    drop(writer);
    let app = app.reopen();
    let run = state(&app).history[0].id.clone();
    for status in ["unresolved", "completed"] {
        let checked = app.resolve(&scope(&state(&app)), &run, false)?;
        assert_eq!(checked.status, status);
        let fresh = state(&app);
        assert_eq!(
            fresh.history[1]
                .changes
                .iter()
                .filter(|c| c.field == "description" && c.restorable)
                .count(),
            2
        );
        if status == "unresolved" {
            store.writer()?.write(&s.account, Record::Journal, &saved)?;
        }
    }
    let fresh = state(&app);
    app.prepare_restore(
        scope(&fresh),
        &source.id,
        vec![],
        fields(&["description"]),
        false,
    )?;
    Ok(())
}

#[test]
fn ending_a_paused_restore_with_stale_downloads_preserves_unrestored_fields() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let source = edit_two_routes(&store, &original)?;
    let edited = state(&app);
    let preview = app.prepare_restore(
        scope(&edited),
        &source.id,
        vec![],
        fields(&["title"]),
        false,
    )?;
    let run = app.confirm_with_progress(&scope(&edited), &preview.token, None, |p| {
        if p.verified == 1 && !p.finished {
            app.stop(&p.account, &p.job).unwrap();
        }
    })?;
    // Crash after the paused Summary was written but before Downloads was replaced.
    store
        .writer()?
        .write(&edited.account, Record::Downloads, &edited.inventory)?;
    let app = app.reopen();
    let paused = state(&app);
    assert_eq!(paused.history[0].status, "paused");
    assert_eq!(paused.history[0].updated, 1);
    let restored = paused.history[0]
        .changes
        .iter()
        .find(|c| c.status == "applied")
        .unwrap();
    let id = &restored.id;
    assert_eq!(app.resolve(&scope(&paused), &run, true)?.status, "stopped");
    let ended = state(&app);
    assert_eq!(ended.inventory.routes, edited.inventory.routes);
    assert_eq!(ended.history[1].changes.len(), 4);
    for row in &ended.history[1].changes {
        let undone = row.id == *id && row.field == "title";
        assert_eq!(row.status, if undone { "restored" } else { "applied" });
        assert_eq!(row.restorable, !undone, "{} {}", row.id, row.field);
    }
    let restore_note = |s: &Snapshot| {
        app.prepare_restore(
            scope(s),
            &source.id,
            vec![id.clone()],
            fields(&["description"]),
            false,
        )
    };
    assert!(restore_note(&ended).is_err());
    app.refresh(&scope(&ended), |_| {})?;
    let fresh = state(&app);
    assert_eq!(fresh.history[1].changes, ended.history[1].changes);
    assert_eq!(route(&fresh, id).title, route(&original, id).title);
    assert_eq!(
        route(&fresh, id).description,
        route(&edited, id).description
    );
    let preview = restore_note(&fresh)?;
    app.confirm(&scope(&fresh), &preview.token, None)?;
    assert_eq!(
        route(&state(&app), id).description,
        route(&original, id).description
    );
    Ok(())
}

#[test]
fn interrupted_restore_reconciles_pending_readback_and_completed_checkpoint() -> Test {
    for boundary in ["Preflight", "Committing checkpoint", "Verification"] {
        for count in [1, 2] {
            let (app, original) = setup();
            let store = store(&original);
            let mut edits = original.inventory.routes[..count].to_vec();
            for r in &mut edits {
                r.description = format!("New note for {}", r.id);
            }
            let (plan, _) = mutations::prepare(&store, &original, "Review", edits, vec![])?;
            let source = mutations::execute(
                &store,
                &store.writer()?,
                &original,
                plan,
                || false,
                |_, _| {},
                &Run::default(),
            )?;
            let s = state(&app);
            let (plan, _) = mutations::prepare_restore(
                &store,
                &s,
                &source.id,
                vec![],
                fields(&["description"]),
            )?;
            let writer = store.writer()?;
            let original_journal =
                routesmith_application::maintenance::Journal::load(&store, &s.account)?;
            let reached = Cell::new(false);
            let crash = catch_unwind(AssertUnwindSafe(|| {
                mutations::execute_with_events(
                    &store,
                    &writer,
                    &s,
                    plan,
                    || false,
                    |phase, _, _| {
                        if phase == boundary {
                            reached.set(true);
                            panic!("terminate at {boundary}");
                        }
                    },
                    &Run::default(),
                )
            }));
            assert!(crash.is_err() && reached.get());
            if boundary == "Preflight" {
                // Simulate losing the second of the two registration writes.
                // The recovery action is durable, the private approval is not.
                original_journal.persist(&writer)?;
            }
            let mut summaries: Vec<Run> = store.read(&s.account, Record::Summary)?.unwrap();
            mutations::retain(&store, &writer, &s.account, &mut summaries, i64::MAX)?;
            assert_eq!(summaries.len(), 2);
            drop(writer);
            let restarted = app.reopen();
            let interrupted = state(&restarted);
            let run = &interrupted.history[0];
            // Only "unresolved" exposes Check status in the History dialog.
            assert_eq!(run.status, "unresolved");
            assert_eq!(run.parent.as_deref(), Some(source.id.as_str()));
            let actual = mutations::fixture(&store, &s.account)?;
            let verified = restarted.resolve(&scope(&interrupted), &run.id, false)?;
            assert_eq!(verified.id, run.id);
            if boundary == "Preflight" {
                assert_eq!(actual, s.inventory.routes);
                assert_eq!(verified.updated, 0);
                assert_eq!(verified.status, "stopped");
                assert!(verified.message.contains("before dispatch"));
                assert!(verified.changes.iter().all(|row| row.status == "skipped"));
                let recovered = state(&restarted);
                assert!(
                    recovered.history[1]
                        .changes
                        .iter()
                        .all(|row| row.restorable)
                );
                assert_eq!(mutations::fixture(&store, &s.account)?, actual);
                continue;
            }
            assert_ne!(actual, s.inventory.routes);
            assert_eq!(verified.updated, 1);
            assert_eq!(
                verified.status,
                if count == 1 { "completed" } else { "paused" }
            );
            let recovered = state(&restarted);
            assert_eq!(recovered.inventory.routes, actual);
            assert_eq!(
                recovered.history[1]
                    .changes
                    .iter()
                    .filter(|row| row.restorable)
                    .count(),
                count - 1
            );
            if count == 2 {
                let pending = verified
                    .changes
                    .iter()
                    .find(|row| row.status == "prepared")
                    .unwrap();
                let resume = restarted.prepare_restore(
                    scope(&recovered),
                    &run.id,
                    vec![pending.id.clone()],
                    fields(&["description"]),
                    true,
                )?;
                restarted.cancel(&resume.token);
                assert_eq!(
                    restarted.resolve(&scope(&recovered), &run.id, true)?.status,
                    "stopped"
                );
                // Simulate interruption after the release checkpoint but
                // before replacing the paused History projection.
                store
                    .writer()?
                    .write(&s.account, Record::Summary, &recovered.history)?;
                let paused = state(&restarted);
                assert_eq!(paused.history[0].status, "paused");
                assert_eq!(
                    restarted.resolve(&scope(&paused), &run.id, true)?.status,
                    "stopped"
                );
            }
            assert_eq!(mutations::fixture(&store, &s.account)?, actual);
            assert_eq!(state(&restarted).history.len(), 2);
            routesmith_application::maintenance::Journal::load(&store, &s.account)?
                .ensure_ready(&s.account)?;
        }
    }
    Ok(())
}

#[test]
fn restore_recovery_retains_preflight_skips_once_with_the_original_reason() -> Test {
    for action in ["check", "end", "resume"] {
        let (app, s) = setup();
        let store = store(&s);
        let mut edits = s.inventory.routes[..3].to_vec();
        for r in &mut edits {
            r.description = format!("Notes for {}", r.id);
        }
        let ids = edits.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let (plan, _) = mutations::prepare(&store, &s, "Review", edits, vec![])?;
        let source = mutations::execute(
            &store,
            &store.writer()?,
            &s,
            plan,
            || false,
            |_, _| {},
            &Run::default(),
        )?;
        // The first tour was edited outside Routesmith after the original
        // save. Preview skips it without creating an inverse operation.
        let mut journal: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
        journal["provider"][0]["revision"] = "external".into();
        journal["provider"][0]["description"] = "Rider notes".into();
        store
            .writer()?
            .write(&s.account, Record::Journal, &journal)?;
        app.refresh(&scope(&state(&app)), |_| {})?;
        let fresh = state(&app);
        let (plan, preview) = mutations::prepare_restore(
            &store,
            &fresh,
            &source.id,
            ids.clone(),
            fields(&["description"]),
        )?;
        assert!(preview.details.contains("1 skipped"));
        let writer = store.writer()?;
        let result = catch_unwind(AssertUnwindSafe(|| {
            mutations::execute_with_events(
                &store,
                &writer,
                &fresh,
                plan,
                || action != "check",
                |phase, _, _| {
                    if phase == "Preflight" && action == "check" {
                        panic!("simulate interrupted restore");
                    }
                },
                &Run::default(),
            )
        }));
        drop(writer);
        if action == "check" {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap()?.status, "paused");
        }
        let restarted = app.reopen();
        let interrupted = state(&restarted);
        let run = &interrupted.history[0];
        let skip = run.changes.iter().find(|c| c.id == ids[0]).unwrap();
        assert_eq!(skip.status, "skipped");
        assert!(!skip.after.is_empty() && preview.details.contains(&skip.after));
        if action == "resume" {
            let resume = restarted.prepare_restore(
                scope(&interrupted),
                &run.id,
                ids[1..].to_vec(),
                fields(&["description"]),
                true,
            )?;
            assert!(resume.message.contains("1 skipped"));
            assert!(resume.message.contains(&skip.after));
            restarted.confirm(&scope(&interrupted), &resume.token, None)?;
        } else {
            restarted.resolve(&scope(&interrupted), &run.id, action == "end")?;
        }
        let after = state(&restarted);
        let recovered = &after.history[0];
        assert_eq!(recovered.id, run.id);
        assert_eq!(recovered.changes.len(), 3, "{action}");
        assert!(recovered.changes.contains(skip), "{action}");
        assert_eq!(recovered.updated, if action == "resume" { 2 } else { 0 });
        assert!(recovered.message.contains(if action == "end" {
            "3 skipped"
        } else {
            "1 skipped"
        }));
        assert_eq!(route(&after, &ids[0]).description, "Rider notes");
    }
    Ok(())
}

#[test]
fn resume_skips_changed_tours_and_only_restores_the_confirmed_archived_field() -> Test {
    let (app, s) = setup();
    let store = store(&s);
    let mut edits = s.inventory.routes[..4].to_vec();
    for r in &mut edits {
        r.title = format!("New title {}", r.id);
        r.description = format!("Notes for {}", r.id);
    }
    let ids = edits.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    let (plan, _) = mutations::prepare(&store, &s, "Review", edits, vec![])?;
    let source = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    let edited = state(&app);
    let restore = app.prepare_restore(
        scope(&edited),
        &source.id,
        ids[..3].to_vec(),
        fields(&["title", "description"]),
        false,
    )?;
    let pause = |progress: routesmith_application::Progress| {
        if !progress.finished {
            app.stop(&progress.account, &progress.job).unwrap();
        }
    };
    let run = app.confirm_with_progress(&scope(&edited), &restore.token, None, pause)?;
    let paused = state(&app);
    assert_eq!(paused.history[0].status, "paused");
    let resume = |s: &Snapshot| {
        app.prepare_restore(
            scope(s),
            &run,
            vec![ids[0].clone(), ids[1].clone(), ids[3].clone()],
            fields(&["title"]),
            true,
        )
    };
    // Archive changes invalidate the old preview. The next one must explicitly
    // name the archived tour, including the field that would be restored.
    let original = resume(&paused)?;
    app.edit(
        &scope(&paused),
        Edit::Archive {
            ids: vec![ids[1].clone()],
            value: true,
        },
    )?;
    assert!(app.confirm(&scope(&paused), &original.token, None).is_err());
    let archived = state(&app);
    let prior = resume(&archived)?;
    assert!(prior.message.contains("archived, will remain archived"));
    // A provider change after preview must invalidate confirmation. Only a
    // fresh preview can offer a narrower restore with a reason for the skip.
    let mut journal: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
    journal["provider"][0]["revision"] = "external".into();
    journal["provider"][0]["description"] = "Rider notes".into();
    store
        .writer()?
        .write(&s.account, Record::Journal, &journal)?;
    assert!(app.confirm(&scope(&archived), &prior.token, None).is_err());
    assert_eq!(state(&app).history[0].status, "paused");
    app.refresh(&scope(&state(&app)), |_| {})?;
    let refreshed = state(&app);
    let narrowed = resume(&refreshed)?;
    assert!(narrowed.message.contains("1 skipped"));
    assert!(narrowed.message.contains("changed"));
    assert!(narrowed.message.contains("archived, will remain archived"));
    assert!(
        narrowed
            .message
            .contains(&format!("title: New title {}", ids[1]))
    );
    assert!(!narrowed.message.contains("description:"));
    for i in [2, 3] {
        assert!(!narrowed.message.contains(&format!("New title {}", ids[i])));
    }
    app.cancel(&narrowed.token);
    assert_eq!(state(&app).history[0].status, "paused");
    for (routes, requested) in [
        (vec![ids[0].clone()], fields(&["title"])),
        (vec![ids[3].clone()], fields(&["title"])),
        (Vec::new(), fields(&["title"])),
        (vec![ids[1].clone()], Vec::new()),
    ] {
        assert!(
            app.prepare_restore(scope(&refreshed), &run, routes, requested, true)
                .is_err()
        );
    }
    assert_eq!(
        mutations::fixture(&store, &s.account)?,
        refreshed.inventory.routes
    );
    // Once confirmed, even a second interruption followed by the rider
    // reverting the stale tour cannot expand the narrowed approval.
    let accepted = resume(&refreshed)?;
    app.confirm_with_progress(&scope(&refreshed), &accepted.token, None, pause)?;
    let narrowed = state(&app);
    assert_eq!(narrowed.history[0].status, "paused");
    assert_eq!(narrowed.inventory.routes, refreshed.inventory.routes);
    let mut journal: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
    journal["provider"][0] = serde_json::to_value(&edited.inventory.routes[0])?;
    store
        .writer()?
        .write(&s.account, Record::Journal, &journal)?;
    app.refresh(&scope(&state(&app)), |_| {})?;
    let reverted = state(&app);
    let approved = app.prepare_restore(
        scope(&reverted),
        &run,
        ids.clone(),
        fields(&["title", "description"]),
        true,
    )?;
    assert!(approved.message.contains("archived, will remain archived"));
    assert!(!approved.message.contains("description:"));
    assert_eq!(app.confirm(&scope(&reverted), &approved.token, None)?, run);
    let done = state(&app);
    let result = &done.history[0];
    assert_eq!(result.updated, 1);
    assert_eq!(result.changes.len(), 2);
    let skip = result.changes.iter().find(|c| c.id == ids[0]).unwrap();
    assert_eq!((&*skip.field, &*skip.status), ("title", "skipped"));
    assert!(skip.after.contains("changed") && approved.message.contains(&skip.after));
    assert!(result.message.contains("1 skipped") && result.message.contains("6 unselected"));
    assert!(done.organization.assignments[&ids[1]].archived);
    assert_eq!(route(&done, &ids[1]).title, route(&s, &ids[1]).title);
    assert_eq!(
        route(&done, &ids[1]).description,
        route(&edited, &ids[1]).description
    );
    for i in [0, 2, 3] {
        assert_eq!(route(&done, &ids[i]), route(&reverted, &ids[i]));
    }
    Ok(())
}

// Model a stop arriving during the durable write just before transport handoff.
fn stopped_at_checkpoint(store: &Store, s: &Snapshot) -> bool {
    let journal: serde_json::Value = store.read(&s.account, Record::Journal).unwrap().unwrap();
    journal["ops"]
        .as_object()
        .unwrap()
        .values()
        .any(|op| op["state"] == "Pending")
}

#[test]
fn legacy_grants_do_not_authorize_connected_daily_removal() -> Test {
    let (app, s) = setup();
    let grant = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &grant.token, None)?;
    let mut s = state(&app);
    let store = store(&s);
    assert!(s.automatic_deletion());
    assert!(mutations::prepare(&store, &s, "Daily", vec![], s.pairs.clone()).is_ok());
    s.synthetic = false;
    assert!(!s.automatic_deletion());
    assert!(mutations::prepare(&store, &s, "Daily", vec![], s.pairs.clone()).is_err());
    let pair = s.pairs[0].clone();
    let copy = s
        .inventory
        .routes
        .iter_mut()
        .find(|r| r.id == pair.copy)
        .unwrap();
    copy.stops = copy.segments[0][1..=10]
        .iter()
        .map(|p| routesmith_domain::Stop {
            name: "Viewpoint".into(),
            lat: p.lat,
            lon: p.lon,
            highlight: None,
        })
        .collect();
    store
        .writer()?
        .write(&s.account, Record::Downloads, &s.inventory)?;
    let (_, warning) = mutations::prepare(&store, &s, "Duplicates", vec![], vec![pair])?;
    assert_eq!(warning.matches("Stop lost:").count(), 10);
    assert!(
        warning
            .lines()
            .next()
            .unwrap()
            .contains("after the last check")
    );
    app.revoke(&s.account)?;
    assert!(!state(&app).policy.enabled);
    Ok(())
}

#[test]
fn stop_during_checkpoint_prevents_manual_and_automatic_removal() -> Test {
    for source in ["Duplicates", "Full Auto"] {
        let (app, s) = setup();
        if source == "Full Auto" {
            let consent = app.prepare_grant(scope(&s))?;
            app.confirm(&scope(&s), &consent.token, None)?;
        }
        let s = state(&app);
        let store = store(&s);
        let (plan, _) = mutations::prepare(&store, &s, source, vec![], s.pairs.clone())?;
        let run = mutations::execute_with_events(
            &store,
            &store.writer()?,
            &s,
            plan,
            || stopped_at_checkpoint(&store, &s),
            |phase, _, _| assert_ne!(phase, "Removal sent"),
            &Run::default(),
        )?;
        assert_eq!(run.status, "stopped");
        assert_eq!(run.deleted, 0);
        assert_eq!(run.changes[0].status, "skipped");
        assert_eq!(mutations::fixture(&store, &s.account)?, s.inventory.routes);
        assert!(!stopped_at_checkpoint(&store, &s));
    }
    Ok(())
}

#[test]
fn stop_during_checkpoint_leaves_unsent_restore_available_for_resume() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let mut desired = original.inventory.routes[0].clone();
    desired.description.push_str(" A new note.");
    let (plan, _) = mutations::prepare(&store, &original, "Review", vec![desired], vec![])?;
    let saved = mutations::execute(
        &store,
        &store.writer()?,
        &original,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    let s = state(&app);
    let (plan, _) =
        mutations::prepare_restore(&store, &s, &saved.id, vec![], fields(&["description"]))?;
    let paused = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        plan,
        || stopped_at_checkpoint(&store, &s),
        |_, _| {},
        &Run::default(),
    )?;
    assert_eq!(paused.status, "paused");
    assert_eq!(paused.updated, 0);
    assert_eq!(paused.changes[0].status, "prepared");
    assert_eq!(mutations::fixture(&store, &s.account)?, s.inventory.routes);
    let reopened = app.reopen();
    let resume = state(&reopened);
    let (plan, _) = mutations::prepare_resume(
        &store,
        &resume,
        &paused.id,
        vec![original.inventory.routes[0].id.clone()],
        fields(&["description"]),
    )?;
    let restored = mutations::execute(
        &store,
        &store.writer()?,
        &resume,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    assert_eq!(restored.updated, 1);
    assert_eq!(
        state(&reopened).inventory.routes[0].description,
        original.inventory.routes[0].description
    );
    Ok(())
}

#[test]
fn withdrawal_and_regrant_never_extend_the_current_job_or_retract_a_sent_removal() -> Test {
    for sent in [false, true] {
        let (app, s) = setup();
        let consent = app.prepare_grant(scope(&s))?;
        app.confirm(&scope(&s), &consent.token, None)?;
        let s = state(&app);
        let store = store(&s);
        let (plan, _) = mutations::prepare(&store, &s, "Full Auto", vec![], s.pairs.clone())?;
        let writer = store.writer()?;
        let phase = if sent {
            "Removal sent"
        } else {
            "Checking both tracks"
        };
        let called = Cell::new(false);
        let result = mutations::execute_with_events(
            &store,
            &writer,
            &s,
            plan,
            || false,
            |event, _, _| {
                if event == phase {
                    app.revoke(&s.account).unwrap();
                    if !sent {
                        let revision = store.policy(&s.account).unwrap().revision;
                        writer.grant_if_current(&s.account, revision).unwrap();
                    }
                    called.set(true);
                }
            },
            &Run::default(),
        )?;
        assert!(called.get());
        assert_eq!(result.deleted, usize::from(sent));
        assert!(result.message.contains("permission changed"));
        let final_state = state(&app);
        assert_eq!(final_state.policy.enabled, !sent);
        assert_eq!(final_state.pairs.is_empty(), sent);
    }
    Ok(())
}

#[test]
fn changed_local_losses_through_backup_and_new_undo_records_require_another_preview() -> Test {
    let (app, s) = setup();
    let store = store(&s);
    let pair = &s.pairs[0];
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("backup.json");
    app.backup(&scope(&s), &path)?;
    let mut document: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    for (field, new_value) in [
        ("favorite", serde_json::json!(true)),
        ("tags", serde_json::json!(["coffee"])),
        ("folder", serde_json::json!("city")),
    ] {
        let s = state(&app);
        let (plan, _) = mutations::prepare(&store, &s, "Duplicates", vec![], s.pairs.clone())?;
        let row = document["routes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r[0] == pair.copy)
            .unwrap();
        row[1][field] = new_value;
        std::fs::write(&path, serde_json::to_vec(&document)?)?;
        let replace = app.prepare_replace(scope(&s), &path)?;
        app.confirm(&scope(&s), &replace.token, None)?;
        let altered = state(&app);
        assert!(
            mutations::execute(
                &store,
                &store.writer()?,
                &altered,
                plan,
                || false,
                |_, _| {},
                &Run::default()
            )
            .is_err()
        );
        assert_eq!(state(&app).pairs, s.pairs);
    }
    let s = state(&app);
    let mut copy = route(&s, &pair.copy).clone();
    copy.description = "Unique note".into();
    let (edit, _) = mutations::prepare(&store, &s, "Review", vec![copy], vec![])?;
    let source = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        edit,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    let next = state(&app);
    let index = mutations::ownership_index(&store, &next.account)?;
    assert_eq!(
        index.verified_fields(route(&next, &pair.copy)),
        (true, false)
    );
    let preview = app.prepare_removal(scope(&next), pair.copy.clone(), pair.keeper.clone())?;
    for loss in [
        "Favorite",
        "Café stop",
        "Kraków",
        "Unique note",
        "Undo lost",
        &source.id,
    ] {
        assert!(preview.message.contains(loss));
    }
    app.confirm(&scope(&next), &preview.token, None)?;
    let final_state = state(&app);
    assert!(!final_state.history[1].changes[0].restorable);
    assert!(
        app.prepare_restore(
            scope(&final_state),
            &source.id,
            vec![],
            fields(&["description"]),
            false
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn before_dispatch_conflict_has_no_side_effects_and_leaves_prior_cache_available() -> Test {
    let (app, s) = setup();
    let consent = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &consent.token, None)?;
    let s = state(&app);
    let store = store(&s);
    let mut damaged = s.inventory.routes[1].clone();
    damaged.stops.push(routesmith_domain::Stop {
        name: "Missing point".into(),
        ..Default::default()
    });
    let (plan, _) = mutations::prepare(&store, &s, "Full Auto", vec![damaged], s.pairs.clone())?;
    assert!(
        mutations::execute(
            &store,
            &store.writer()?,
            &s,
            plan,
            || false,
            |_, _| {},
            &Run::default()
        )
        .is_err()
    );
    assert_eq!(state(&app).inventory.routes, s.inventory.routes);
    assert_eq!(mutations::fixture(&store, &s.account)?, s.inventory.routes);
    assert!(state(&app).history.is_empty());
    Ok(())
}

#[test]
fn temporary_track_loss_during_an_unrelated_save_preserves_undo_until_reverified() -> Test {
    let (app, original) = setup();
    let store = store(&original);
    let save = |ids: &[&str]| {
        let s = state(&app);
        let changes = ids
            .iter()
            .map(|id| {
                let mut changed = route(&s, id).clone();
                changed.description.push_str(" A verified note.");
                changed
            })
            .collect();
        let (plan, _) = mutations::prepare(&store, &s, "Review", changes, vec![])?;
        mutations::execute(
            &store,
            &store.writer()?,
            &s,
            plan,
            || false,
            |_, _| {},
            &Run::default(),
        )
    };
    let refresh = |routes: &[Route]| -> Test {
        let mut journal: serde_json::Value =
            store.read(&original.account, Record::Journal)?.unwrap();
        journal["provider"] = serde_json::to_value(routes)?;
        store
            .writer()?
            .write(&original.account, Record::Journal, &journal)?;
        app.refresh(&scope(&state(&app)), |_| {})?;
        Ok(())
    };
    let source = save(&["999", "998", "997", "995", "994"])?;
    assert_eq!(source.updated, 5);
    let saved = state(&app);
    let mut missing = saved.inventory.routes.clone();
    for r in missing
        .iter_mut()
        .filter(|r| matches!(r.id.as_str(), "999" | "998" | "997" | "995" | "994"))
    {
        r.segments.clear();
        r.elevation_fingerprint = None;
        match r.id.as_str() {
            "998" => r.title.push_str(" changed"),
            "997" => r.revision.push('1'),
            "995" => {
                r.itinerary_unavailable = true;
                r.stops.clear();
                r.description.clear();
            }
            "994" => r.stops.clear(), // The detail response confirmed an empty itinerary.
            _ => {}
        }
    }
    refresh(&missing)?;
    assert_eq!(save(&["996"])?.updated, 1);
    let restore = |id: &str| {
        app.prepare_restore(
            scope(&state(&app)),
            &source.id,
            vec![id.into()],
            fields(&["description"]),
            false,
        )
    };
    assert!(restore("999").is_err());
    assert!(restore("995").is_err());
    let mut recovered = state(&app).inventory.routes;
    let locked = recovered.iter_mut().find(|r| r.id == "995").unwrap();
    *locked = route(&saved, "995").clone();
    let i = recovered.iter().position(|r| r.id == "999").unwrap();
    recovered[i] = route(&saved, "999").clone();
    recovered[i].segments[0][0].lat += 0.0001;
    refresh(&recovered)?;
    assert!(restore("999").is_err());
    recovered[i] = route(&saved, "999").clone();
    refresh(&recovered)?;
    let ready = state(&app);
    let run = ready.history.iter().find(|r| r.id == source.id).unwrap();
    assert_eq!(
        run.changes
            .iter()
            .filter(|c| c.restorable)
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["995", "999"]
    );
    restore("995")?;
    let preview = restore("999")?;
    app.confirm(&scope(&ready), &preview.token, None)?;
    assert_eq!(
        route(&state(&app), "999").description,
        route(&original, "999").description
    );
    Ok(())
}

#[test]
fn locked_unrelated_tracks_keep_names_reserved_without_blocking_verified_work() -> Test {
    let (app, s) = setup();
    let store = store(&s);
    let mut routes = s.inventory.routes.clone();
    for r in routes
        .iter_mut()
        .filter(|r| matches!(r.id.as_str(), "998" | "991"))
    {
        r.segments.clear();
    }
    let mut journal = serde_json::to_value(routesmith_application::maintenance::Journal::new(
        &s.account,
    ))?;
    journal["provider"] = serde_json::to_value(&routes)?;
    store
        .writer()?
        .write(&s.account, Record::Journal, &journal)?;
    app.refresh(&scope(&s), |_| {})?;
    let s = state(&app);
    assert_eq!(s.inventory.routes, routes);
    assert!(s.organization.assignments["991"].archived);
    let edit = |s: &Snapshot, changed: Route| {
        let (plan, _) = mutations::prepare(&store, s, "Review", vec![changed], vec![])?;
        mutations::execute(
            &store,
            &store.writer()?,
            s,
            plan,
            || false,
            |_, _| {},
            &Run::default(),
        )
    };
    let mut unavailable = route(&s, "998").clone();
    unavailable.description = "Missing evidence".into();
    assert!(edit(&s, unavailable).is_err());
    assert_eq!(state(&app).inventory.routes, routes);
    let mut conflict = route(&s, "999").clone();
    conflict.title.clone_from(&route(&s, "991").title);
    let skipped = edit(&s, conflict)?;
    assert_eq!(skipped.updated, 0);
    assert_eq!(skipped.changes[0].status, "skipped");
    let s = state(&app);
    let mut safe = route(&s, "999").clone();
    safe.description = "Verified independent edit".into();
    assert_eq!(edit(&s, safe)?.updated, 1);
    let verified = state(&app);
    let pair = &verified.pairs[0];
    let preview = app.prepare_removal(scope(&verified), pair.copy.clone(), pair.keeper.clone())?;
    app.confirm(&scope(&verified), &preview.token, None)?;
    let after = state(&app);
    assert_eq!(after.history[0].deleted, 1);
    assert_eq!(route(&after, "998"), route(&s, "998"));
    assert_eq!(route(&after, "991"), route(&s, "991"));
    Ok(())
}

#[test]
fn foreground_uses_the_shown_pair_and_daily_uses_its_own_fresh_discovery() -> Test {
    let (app, s) = setup();
    let prefs = routesmith_application::Preferences {
        titles: false,
        descriptions: false,
        stops: false,
        ..s.preferences.clone()
    };
    app.preferences(&scope(&s), prefs.clone())?;
    let s = state(&app);
    let consent = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &consent.token, None)?;
    let s = state(&app);
    let store = store(&s);
    let pair = &s.pairs[0];
    for mode in 0..=5 {
        let mut displayed = s.inventory.clone();
        match mode {
            0 | 5 => displayed.routes.retain(|route| route.id != pair.copy),
            1 => {
                displayed
                    .routes
                    .iter_mut()
                    .find(|r| r.id == pair.copy)
                    .unwrap()
                    .id = "888".into()
            }
            2 | 3 => {
                let target = if mode == 2 { &pair.keeper } else { &pair.copy };
                displayed
                    .routes
                    .iter_mut()
                    .find(|r| &r.id == target)
                    .unwrap()
                    .revision = "stale".into();
            }
            _ => {
                for r in displayed
                    .routes
                    .iter_mut()
                    .filter(|r| r.id == pair.copy || r.id == pair.keeper)
                {
                    r.segments[0][0].lat += 0.0001;
                }
            }
        }
        store
            .writer()?
            .write(&s.account, Record::Downloads, &displayed)?;
        let launch = state(&app);
        if mode < 5 {
            assert_eq!(launch.pairs.len(), usize::from(mode != 0));
            let result = app.auto(&scope(&launch), |_| {})?;
            assert_eq!(result.deleted, 0);
            assert_eq!(state(&app).pairs, s.pairs);
        } else {
            assert!(launch.pairs.is_empty());
            let result = routesmith_application::scheduled_auto(
                &store,
                &store.writer()?,
                &s.account,
                &prefs,
            )?;
            assert_eq!(result.deleted, 1);
            assert!(state(&app).pairs.is_empty());
        }
    }
    Ok(())
}

#[test]
fn account_switch_or_category_change_disposes_the_old_pair_token_and_authority() -> Test {
    let (app, s) = setup();
    let consent = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &consent.token, None)?;
    let s = state(&app);
    let pair = &s.pairs[0];
    let stale = app.prepare_removal(scope(&s), pair.copy.clone(), pair.keeper.clone())?;
    app.preferences(
        &scope(&s),
        routesmith_application::Preferences {
            titles: false,
            ..s.preferences.clone()
        },
    )?;
    assert!(app.confirm(&scope(&s), &stale.token, None).is_err());
    let s = state(&app);
    let replacement = app.prepare_removal(scope(&s), pair.copy.clone(), pair.keeper.clone())?;
    app.connect(Some(scope(&s)), "alternate".into(), String::new())?;
    let other = state(&app);
    assert_ne!(other.account, s.account);
    assert!(!other.policy.enabled);
    assert!(
        app.confirm(&scope(&other), &replacement.token, None)
            .is_err()
    );
    app.refresh(&scope(&other), |_| {})?;
    let empty = state(&app);
    assert!(empty.inventory.routes.is_empty() && empty.inventory.refreshed.is_some());
    app.connect(Some(scope(&empty)), String::new(), String::new())?;
    let returned = state(&app);
    assert!(!returned.policy.enabled);
    assert_eq!(returned.pairs, s.pairs);
    assert!(
        app.confirm(&scope(&returned), &replacement.token, None)
            .is_err()
    );
    Ok(())
}

#[test]
fn restore_three_titles_from_six_edits_keeps_the_other_fields_until_expiry() -> Test {
    let (app, s) = setup();
    let store = store(&s);
    let mut desired = s.inventory.routes[..4].to_vec();
    for (index, r) in desired.iter_mut().enumerate() {
        if index < 3 {
            r.title = format!("Hill {}", r.id);
        }
        if index < 2 {
            r.description = format!("Note {}", r.id);
        }
        if index == 3 {
            let p = &r.segments[0][45];
            r.stops.push(routesmith_domain::Stop {
                name: "Lookout".into(),
                lat: p.lat,
                lon: p.lon,
                highlight: None,
            });
        }
    }
    let (plan, _) = mutations::prepare(&store, &s, "Review", desired, vec![])?;
    let source = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    assert_eq!((source.updated, source.changes.len()), (4, 6));
    let current = state(&app);
    let ids = current.inventory.routes[..3]
        .iter()
        .rev()
        .map(|r| r.id.clone())
        .collect();
    let preview =
        app.prepare_restore(scope(&current), &source.id, ids, fields(&["title"]), false)?;
    assert!(
        preview.title.as_deref() == Some("Restore 3 fields on 3 routes?")
            && preview.message.contains("3 unselected")
    );
    app.confirm(&scope(&current), &preview.token, None)?;
    let restored = state(&app);
    assert_eq!(restored.history[0].updated, 3);
    let remaining = restored.history[1]
        .changes
        .iter()
        .filter(|change| change.restorable)
        .collect::<Vec<_>>();
    assert_eq!(
        remaining
            .iter()
            .filter(|row| row.field == "description")
            .count(),
        2
    );
    assert_eq!(
        remaining.iter().filter(|row| row.field == "stops").count(),
        1
    );
    let mut history = restored.history.clone();
    mutations::retain(
        &store,
        &store.writer()?,
        &s.account,
        &mut history,
        source.at + 366 * 86_400_000,
    )?;
    assert!(history.is_empty());
    let verified = route(&restored, &s.inventory.routes[0].id);
    assert_eq!(
        mutations::ownership(&store, &s.account, verified)?
            .0
            .unwrap()
            .owner,
        Ownership::Restored
    );
    let journal: serde_json::Value = store.read(&s.account, Record::Journal)?.unwrap();
    assert!(journal["ops"].as_object().unwrap().is_empty());
    Ok(())
}

#[test]
fn review_only_issues_approved_fields_once_and_restores_them_separately() -> Test {
    let (app, original) = setup();
    app.analyze(&scope(&original), |_| {})?;
    let s = state(&app);
    let id = s
        .suggestions
        .iter()
        .find(|(_, q)| q.title.is_some() && q.description.is_some() && q.waypoint.is_some())
        .unwrap()
        .0;
    let before = route(&s, id);
    let review = app.prepare_edit(
        scope(&s),
        id,
        fields(&["title", "description", "stops"]),
        false,
    )?;
    assert_eq!(state(&app).inventory.routes, s.inventory.routes);
    let run = app.confirm(&scope(&s), &review.token, None)?;
    let changed = state(&app);
    assert!(app.confirm(&scope(&changed), &review.token, None).is_err());
    let saved = route(&changed, id);
    let index = mutations::ownership_index(&store(&changed), &changed.account)?;
    assert_eq!(index.verified_fields(saved), (true, true));
    let mut matched = saved.clone();
    matched.revision.push('1');
    assert_eq!(index.verified_fields(&matched), (false, false));
    matched.revision.clone_from(&saved.revision);
    matched.stops.pop();
    assert_eq!(index.verified_fields(&matched), (false, false));
    assert_ne!(saved.title, before.title);
    assert_ne!(saved.description, before.description);
    assert_eq!(saved.stops.len(), before.stops.len() + 1);
    assert_eq!(saved.segments, before.segments);
    assert_eq!(changed.history[0].updated, 1);
    assert_eq!(changed.history[0].changes.len(), 3);
    assert!(changed.history[0].changes.iter().all(|c| c.restorable));
    let title = app.prepare_restore(
        scope(&changed),
        &run,
        vec![id.clone()],
        fields(&["title"]),
        false,
    )?;
    assert_eq!(title.title.as_deref(), Some("Restore 1 field on 1 route?"));
    assert!(title.message.contains(&run));
    let restore = app.confirm(&scope(&changed), &title.token, None)?;
    let partial = state(&app);
    assert_eq!(partial.history[0].id, restore);
    assert_eq!(partial.history[0].parent.as_ref(), Some(&run));
    assert_eq!(partial.history[0].requests, 0);
    assert_eq!(
        partial.history[1]
            .changes
            .iter()
            .filter(|row| row.restorable)
            .count(),
        2
    );
    let now = route(&partial, id);
    assert_eq!(now.title, before.title);
    assert_eq!(now.description, saved.description);
    assert_eq!(now.stops, saved.stops);
    assert_ne!(saved.revision, now.revision);
    let index = mutations::ownership_index(&store(&partial), &partial.account)?;
    assert_eq!(index.verified_fields(now), (false, false));
    assert!(!mutations::ownership(&store(&partial), &partial.account, now)?.1);
    let rest = app.prepare_restore(
        scope(&partial),
        &run,
        vec![],
        fields(&["description", "stops"]),
        false,
    )?;
    app.confirm(&scope(&partial), &rest.token, None)?;
    let final_state = state(&app);
    let restored = route(&final_state, id);
    assert_eq!(restored.stops, before.stops);
    assert_eq!(restored.description, before.description);
    assert_eq!(restored.segments, before.segments);
    let index = mutations::ownership_index(&store(&final_state), &final_state.account)?;
    assert_eq!(index.verified_fields(restored), (true, true));
    let (title, paused) =
        mutations::ownership(&store(&final_state), &final_state.account, restored)?;
    assert_eq!(title.unwrap().owner, Ownership::Restored);
    assert!(paused);
    assert!(
        app.prepare_restore(scope(&final_state), &run, vec![], fields(&["title"]), false)
            .is_err()
    );
    app.clear(&scope(&final_state))?;
    app.refresh(&scope(&state(&app)), |_| {})?;
    assert_eq!(route(&state(&app), id), restored);
    Ok(())
}

#[test]
fn explicit_pair_approval_binds_losses_and_excludes_deletion_from_undo() -> Test {
    let (app, s) = setup();
    let pair = s.pairs[0].clone();
    let prepare =
        |s: &Snapshot| app.prepare_removal(scope(s), pair.copy.clone(), pair.keeper.clone());
    let declined = prepare(&s)?;
    app.cancel(&declined.token);
    assert!(app.confirm(&scope(&s), &declined.token, None).is_err());
    let stale = prepare(&s)?;
    app.edit(
        &scope(&s),
        Edit::Favorite {
            id: pair.copy.clone(),
            value: true,
        },
    )?;
    assert!(app.confirm(&scope(&s), &stale.token, None).is_err());
    let s = state(&app);
    assert_eq!(s.pairs, std::slice::from_ref(&pair));
    let permit = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &permit.token, None)?;
    let s = state(&app);
    let current = prepare(&s)?;
    for text in [
        &s.account,
        &pair.copy,
        &pair.keeper,
        &route(&s, &pair.copy).title,
        &route(&s, &pair.keeper).title,
    ] {
        assert!(current.message.contains(text));
    }
    assert!(
        current.message.contains("Favorite")
            && current.message.contains("daily")
            && current.message.contains("https://www.komoot.com/tour/")
    );
    let run = app.confirm(&scope(&s), &current.token, None)?;
    let after = state(&app);
    assert!(after.pairs.is_empty());
    assert_eq!(after.history[0].deleted, 1);
    assert_eq!(after.history[0].updated, 0);
    assert!(!after.history[0].changes[0].restorable);
    assert!(!after.organization.assignments.contains_key(&pair.copy));
    assert_eq!(route(&after, &pair.keeper), route(&s, &pair.keeper));
    assert_eq!(
        after.organization.assignments[&pair.keeper],
        s.organization.assignments[&pair.keeper]
    );
    assert!(
        app.prepare_restore(scope(&after), &run, vec![], fields(&["title"]), false)
            .is_err()
    );
    app.refresh(&scope(&after), |_| {})?;
    assert!(state(&app).pairs.is_empty());
    Ok(())
}

#[test]
fn four_route_history_can_stop_resume_narrowly_and_end_without_replay() -> Test {
    let (app, s) = setup();
    let store = store(&s);
    let mut edits = s.inventory.routes[..4].to_vec();
    for r in &mut edits {
        r.title = format!("Test {}", r.id);
        r.description = format!("Notes for {}", r.id);
    }
    let (plan, _) = mutations::prepare(&store, &s, "Review", edits.clone(), vec![])?;
    let source = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        plan,
        || false,
        |_, _| {},
        &Run::default(),
    )?;
    assert_eq!(source.updated, 4);
    assert_eq!(source.changes.len(), 8);
    let s = state(&app);
    let plan = app.prepare_restore(
        scope(&s),
        &source.id,
        vec![],
        fields(&["title", "description"]),
        false,
    )?;
    let stopped = app.confirm_with_progress(&scope(&s), &plan.token, None, |p| {
        if p.verified == 1 && !p.finished {
            app.stop(&p.account, &p.job).unwrap();
        }
    })?;
    let paused = state(&app);
    assert_eq!(paused.history[0].status, "paused");
    assert_eq!(paused.history[0].updated, 1);
    assert!(mutations::prepare(&store, &paused, "Full Auto", vec![], vec![]).is_err());
    let remaining = paused.history[0]
        .changes
        .iter()
        .find(|row| row.status == "prepared")
        .unwrap()
        .id
        .clone();
    let resume = app.prepare_restore(
        scope(&paused),
        &stopped,
        vec![remaining.clone()],
        fields(&["title"]),
        true,
    )?;
    assert_eq!(app.confirm(&scope(&paused), &resume.token, None)?, stopped);
    let resumed = state(&app);
    assert_eq!(resumed.history[0].updated, 2);
    assert_eq!(
        resumed.history[0]
            .changes
            .iter()
            .filter(|c| c.status == "applied")
            .count(),
        3
    );
    let left = resumed.history[1]
        .changes
        .iter()
        .filter(|c| c.restorable)
        .count();
    assert_eq!(left, 5);
    assert_eq!(
        route(&resumed, &remaining).description,
        route(&s, &remaining).description
    );
    let end = app.prepare_restore(
        scope(&resumed),
        &source.id,
        vec![],
        fields(&["description"]),
        false,
    )?;
    let run = app.confirm_with_progress(&scope(&resumed), &end.token, None, |p| {
        if !p.finished {
            app.stop(&p.account, &p.job).unwrap();
        }
    })?;
    let paused = state(&app);
    assert_eq!(paused.history[0].status, "paused");
    assert_eq!(app.resolve(&scope(&paused), &run, true)?.status, "stopped");
    let ended = state(&app);
    assert_eq!(ended.inventory.routes, resumed.inventory.routes);
    assert!(
        app.prepare_restore(scope(&ended), &run, vec![], vec![], true)
            .is_err()
    );
    Ok(())
}

#[test]
fn revocation_in_preflight_blocks_only_unsent_deletions_and_never_grants_new_ones() -> Test {
    let (app, s) = setup();
    let permit = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &permit.token, None)?;
    let s = state(&app);
    let store = store(&s);
    let mut changed = s.inventory.routes[1].clone();
    changed.description = "Verified independent edit".into();
    let (plan, _) = mutations::prepare(&store, &s, "Full Auto", vec![changed], s.pairs.clone())?;
    let revoked = Cell::new(false);
    let usage = Run {
        checked: 9,
        requests: 4,
        cost: Some(0.01),
        gaps: std::collections::BTreeMap::from([("999".into(), vec!["stops".into()])]),
        ..Default::default()
    };
    let outcome = mutations::execute(
        &store,
        &store.writer()?,
        &s,
        plan,
        || false,
        |done, _| {
            if done == 0 {
                app.revoke(&s.account).unwrap();
                revoked.set(true);
            }
        },
        &usage,
    )?;
    assert!(revoked.get());
    assert_eq!(
        (outcome.deleted, outcome.updated, outcome.checked),
        (0, 1, 9)
    );
    assert_eq!(outcome.cost, usage.cost);
    assert_eq!(outcome.requests, usage.requests);
    assert_eq!(outcome.gaps, usage.gaps);
    assert_eq!(state(&app).pairs, s.pairs);
    let saved: Vec<Run> = store.read(&s.account, Record::Summary)?.unwrap();
    assert_eq!(saved[0].id, outcome.id);
    assert_eq!(
        saved[0]
            .changes
            .iter()
            .filter(|c| c.status == "skipped")
            .count(),
        1
    );
    Ok(())
}
