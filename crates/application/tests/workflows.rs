//! The same host commands as Review, Full Auto, and the per-user worker.
//! The disposable account never contacts a provider, vault or real timer.
#![cfg(feature = "synthetic")]

use routesmith_adapters::store::{Record, Store};
use routesmith_application::{Desktop, Preferences, Scope, Snapshot, scheduled_auto};
use routesmith_domain::library::Edit;
use std::cell::Cell;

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
fn grant(app: &Desktop) {
    let scope = scope(&state(app));
    let permit = app.prepare_grant(scope.clone()).unwrap();
    app.confirm(&scope, &permit.token, None).unwrap();
}
fn archive(app: &Desktop, id: &str, value: bool) {
    app.edit(
        &scope(&state(app)),
        Edit::Archive {
            ids: vec![id.into()],
            value,
        },
    )
    .unwrap()
}

// Interrupt a specific durable write in the disposable account. Keep the
// previous checkpoint intact, just as a failed SQLite transaction would.
fn interrupt_write(s: &Snapshot, database: &str, condition: &str) -> rusqlite::Connection {
    let path = std::fs::read_dir(&s.data)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.to_string_lossy()
                .ends_with(&format!(".{database}.sqlite"))
        })
        .unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute_batch(&format!(
        "CREATE TRIGGER interrupt BEFORE UPDATE ON records WHEN {condition}
         BEGIN SELECT RAISE(ABORT, 'simulated local write failure'); END;"
    ))
    .unwrap();
    db
}

#[test]
fn interrupted_auto_batch_retains_one_recoverable_run_before_and_after_dispatch() -> Test {
    for daily in [false, true] {
        for boundary in ["Pending", "Applied"] {
            let (app, s) = setup();
            let storage = store(&s);
            let db = interrupt_write(
                &s,
                "journal",
                &format!(r#"instr(CAST(NEW.data AS TEXT), '"{boundary}"') > 0"#),
            );
            if daily {
                assert!(
                    scheduled_auto(&storage, &storage.writer()?, &s.account, &s.preferences)
                        .is_err()
                );
            } else {
                let result = app.auto(&scope(&s), |_| {})?;
                assert_eq!(result.status, "unresolved");
                assert!(result.message.contains("Check status"));
            }
            db.execute_batch("DROP TRIGGER interrupt")?;
            let interrupted = state(&app);
            assert_eq!(interrupted.history.len(), 1);
            let run = &interrupted.history[0];
            assert_eq!(run.status, "unresolved");
            assert_eq!(run.source, if daily { "Daily" } else { "Full Auto" });
            assert!(!run.changes.is_empty());
            assert!(run.message.contains("Check status"));
            let resolved = app.resolve(&scope(&interrupted), &run.id, false)?;
            assert_eq!(resolved.id, run.id);
            assert_eq!(resolved.updated, usize::from(boundary == "Applied"));
            assert_eq!(state(&app).history.len(), 1);
        }
    }
    Ok(())
}

#[test]
fn refresh_before_status_check_preserves_ownership_for_save_and_restore() -> Test {
    let (app, s) = setup();
    let storage = store(&s);
    let id = "1000";
    let assessment = || {
        storage
            .read::<serde_json::Value>(&s.account, Record::Assessment)
            .unwrap()
            .unwrap()[id]
            .clone()
    };
    app.analyze(&scope(&s), |_| {})?;
    let mut source = String::new();
    for restoring in [false, true] {
        let prior = state(&app);
        let original = assessment();
        let fields = vec!["title".into(), "description".into(), "stops".into()];
        let preview = if restoring {
            app.prepare_restore(scope(&prior), &source, vec![id.into()], fields, false)?
        } else {
            app.prepare_edit(scope(&prior), id, fields, false)?
        };
        let db = interrupt_write(
            &s,
            "journal",
            r#"instr(CAST(OLD.data AS TEXT), '"Pending"') > 0 AND
            instr(CAST(NEW.data AS TEXT), '"Pending"') = 0"#,
        );
        assert!(app.confirm(&scope(&prior), &preview.token, None).is_err());
        db.execute_batch("DROP TRIGGER interrupt")?;
        let reopened = app.reopen();
        let interrupted = state(&reopened);
        let run = &interrupted.history[0];
        assert_eq!(run.status, "unresolved");
        reopened.refresh(&scope(&interrupted), |_| {})?;
        let refreshed = state(&reopened);
        let changed = &refreshed.inventory.routes[0];
        assert_ne!(changed.title, prior.inventory.routes[0].title);
        assert_ne!(changed.description, prior.inventory.routes[0].description);
        assert_ne!(changed.stops, prior.inventory.routes[0].stops);
        assert_eq!(assessment(), original);
        let analysis = reopened.analyze(&scope(&refreshed), |_| {})?;
        assert!(analysis.gaps[id][0].contains("Check status"));
        assert_eq!(assessment(), original);
        let checked = reopened.resolve(&scope(&state(&reopened)), &run.id, false)?;
        assert_eq!(checked.updated, 1);
        source = checked.id;
        let observed = assessment();
        assert_eq!(observed["title"]["value"], changed.title);
        assert_eq!(
            observed["title"]["owner"],
            if restoring { "Restored" } else { "Managed" }
        );
        assert_eq!(observed["manual_description"], false);
        assert_eq!(observed["manual_stops"], false);
        assert_eq!(observed["paused"], restoring);
    }
    Ok(())
}

#[test]
fn auto_observation_failure_keeps_verified_changes_and_restore_in_one_run() -> Test {
    for daily in [false, true] {
        let (app, s) = setup();
        let db = interrupt_write(&s, "assessment", "1");
        let storage = store(&s);
        if daily {
            assert!(
                scheduled_auto(&storage, &storage.writer()?, &s.account, &s.preferences).is_err()
            );
        } else {
            let result = app.auto(&scope(&s), |_| {})?;
            assert!(result.updated > 0);
            assert!(result.message.contains("Refresh"));
        }
        db.execute_batch("DROP TRIGGER interrupt")?;
        let after = state(&app);
        assert_eq!(after.history.len(), 1);
        let run = &after.history[0];
        assert_eq!(run.source, if daily { "Daily" } else { "Full Auto" });
        assert_eq!(run.status, "failed");
        assert!(run.updated > 0);
        assert!(run.message.contains("Refresh"));
        assert!(
            run.changes
                .iter()
                .any(|c| c.status == "applied" && c.restorable)
        );
        app.refresh(&scope(&after), |_| {})?;
        assert_eq!(state(&app).history.len(), 1);
    }
    Ok(())
}

#[test]
fn automatic_defaults_and_daily_never_consume_a_manual_personal_rename() -> Test {
    use routesmith_application::{ReviewChoice, RouteUpdate};
    for daily in [false, true] {
        let (app, initial) = setup();
        let prefs = Preferences {
            automatic_updates: true,
            titles: true,
            descriptions: true,
            stops: false,
            ..initial.preferences.clone()
        };
        app.preferences(&scope(&initial), prefs.clone())?;
        if daily {
            app.schedule(&scope(&state(&app)), true)?;
        }
        app.analyze(&scope(&state(&app)), |_| {})?;
        let s = state(&app);
        let r = s.inventory.routes.iter().find(|r| r.id == "1000").unwrap();
        let q = &s.suggestions[&r.id];
        let plan = app.prepare_review(
            scope(&s),
            None,
            vec![ReviewChoice {
                id: r.id.clone(),
                revision: r.revision.clone(),
                proposal: q.clone(),
                fields: [true, false, false],
                alternate: false,
                personal: Some((r.title.clone(), q.title.clone().unwrap())),
            }],
        )?;
        assert_eq!(plan.summary().edits, 1);
        if daily {
            let storage = store(&s);
            let writer = storage.writer()?;
            scheduled_auto(&storage, &writer, &s.account, &prefs)?;
        } else {
            app.update_routes(
                &scope(&s),
                &RouteUpdate {
                    all_active: false,
                    ids: [r.id.clone()].into(),
                    fields: [prefs.titles, prefs.descriptions, prefs.stops],
                    automatic: prefs.automatic_updates,
                },
                |_| {},
            )?;
        }
        let preview = app.publish_review(plan)?;
        assert!(app.confirm(&scope(&s), &preview.token, None).is_err());
        let after = state(&app);
        let row = after
            .inventory
            .routes
            .iter()
            .find(|row| row.id == r.id)
            .unwrap();
        assert_eq!(row.title, r.title);
        assert_ne!(row.description, r.description);
        assert_eq!(row.stops, r.stops);
        assert_eq!(after.history.len(), s.history.len() + 1);
        assert_eq!(after.history[0].deleted, 0);
        assert_eq!(after.schedule.enabled, daily);
        assert_eq!(after.policy, s.policy);
        assert_eq!(after.preferences, prefs);
    }
    Ok(())
}

#[test]
fn foreground_and_daily_share_all_category_and_permission_combinations() -> Test {
    for mask in 0..8 {
        for remove in [false, true] {
            for daily in [false, true] {
                let (app, initial) = setup();
                let prefs = Preferences {
                    titles: mask & 1 != 0,
                    descriptions: mask & 2 != 0,
                    stops: mask & 4 != 0,
                    ..initial.preferences.clone()
                };
                app.preferences(&scope(&initial), prefs.clone())?;
                if daily {
                    app.schedule(&scope(&state(&app)), true)?;
                }
                if remove {
                    grant(&app);
                }
                let launch = state(&app);
                assert_eq!(
                    (
                        launch.preferences.clone(),
                        launch.schedule.enabled,
                        launch.policy.enabled
                    ),
                    (prefs.clone(), daily, remove)
                );
                assert_eq!(launch.schedule.next.is_some(), daily);
                let storage = store(&launch);
                if daily {
                    let writer = storage.writer()?;
                    let result = scheduled_auto(&storage, &writer, &launch.account, &prefs)?;
                    assert_eq!(result.deleted, usize::from(remove));
                } else {
                    let run = app.auto(&scope(&launch), |_| {})?;
                    assert_eq!(state(&app).history[0].id, run.id);
                }
                let after = state(&app);
                let run = &after.history[0];
                assert_eq!(run.source, if daily { "Daily" } else { "Full Auto" });
                assert!(
                    matches!(run.status.as_str(), "completed" | "unchanged"),
                    "mask={mask} {remove} {daily} {run:?}"
                );
                assert_eq!((run.checked, run.archived, run.requests), (9, 2, 0));
                assert_eq!(run.deleted, usize::from(remove));
                assert_eq!(after.pairs.len(), usize::from(!remove));
                assert_eq!(after.inventory.routes.len(), 11 - usize::from(remove));
                assert_eq!(run.updated, if mask & 6 == 0 { 0 } else { 5 });
                assert_eq!(after.policy.enabled, remove);
                for r in &after.inventory.routes {
                    let before = initial
                        .inventory
                        .routes
                        .iter()
                        .find(|other| other.id == r.id)
                        .unwrap();
                    let eligible = matches!(r.id.as_str(), "1000" | "999" | "998" | "997" | "996");
                    assert_eq!(
                        before.title, r.title,
                        "never silently claim a first-seen title"
                    );
                    assert_eq!(before.segments, r.segments);
                    assert_eq!(
                        r.description != before.description,
                        eligible && prefs.descriptions
                    );
                    assert_eq!(r.stops != before.stops, eligible && prefs.stops);
                }
                if mask == 0 {
                    assert!(
                        storage
                            .read::<serde_json::Value>(&launch.account, Record::Evidence)?
                            .is_none()
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn stop_through_another_window_is_scoped_recorded_and_safe_to_retry() -> Test {
    let (app, s) = setup();
    let other = app.reopen();
    let stopped = Cell::new(false);
    let run = app.analyze(&scope(&s), |event| {
        if event.phase == "Analysis" && event.completed == 2 && !stopped.replace(true) {
            let job = other.progress().unwrap().unwrap();
            assert_eq!(job.sequence, event.sequence);
            assert!(other.stop("990002", &event.job).is_err());
            assert!(other.stop(&s.account, "old").is_err());
            other.stop(&s.account, &event.job).unwrap();
        }
    })?;
    assert!(stopped.get());
    assert_eq!(run.status, "stopped");
    assert_eq!(run.checked, 2);
    assert!(other.progress()?.is_none());
    let partial = state(&other);
    assert_eq!(partial.inventory.routes, s.inventory.routes);
    assert_eq!(partial.history[0].id, run.id);
    let finished = other.analyze(&scope(&partial), |_| {})?;
    assert_eq!(
        (finished.checked, finished.archived, finished.proposed),
        (9, 2, 8)
    );
    assert!(other.stop(&s.account, &run.id).is_err());
    assert_eq!(state(&other).history.len(), 2);
    Ok(())
}

#[test]
fn verified_save_undo_backup_restart_and_account_round_trip_preserve_only_the_right_state() -> Test
{
    let (root, s) = setup();
    let id = "1000";
    let path = tempfile::tempdir()?;
    let backup = path.path().join("organization.json");
    root.edit(
        &scope(&s),
        Edit::Favorite {
            id: id.into(),
            value: false,
        },
    )?;
    root.backup(&scope(&state(&root)), &backup)?;
    let analysis = root.analyze(&scope(&state(&root)), |_| {})?;
    assert_eq!(analysis.proposed, 8);
    let analyzed = state(&root);
    let preview = root.prepare_edit(scope(&analyzed), id, vec!["title".into()], false)?;
    assert!(
        root.reopen()
            .confirm(&scope(&analyzed), &preview.token, None)
            .is_err()
    );
    archive(&root, id, true);
    let archived = state(&root);
    assert!(archived.pairs.is_empty() && !archived.suggestions.contains_key(id));
    assert!(
        root.confirm(&scope(&archived), &preview.token, None)
            .is_err()
    );
    let replace = root.prepare_replace(scope(&archived), &backup)?;
    root.confirm(&scope(&archived), &replace.token, None)?;
    let active = state(&root);
    assert_eq!(active.pairs.len(), 1);
    assert_eq!(active.suggestions.len(), 7);
    let draft = root.prepare_edit(
        scope(&active),
        id,
        vec!["title".into(), "description".into()],
        true,
    )?;
    let saved = root.confirm(&scope(&active), &draft.token, None)?;
    let app = root.reopen();
    let after = state(&app);
    let changed = &after.inventory.routes[0];
    assert_eq!(changed.id, id);
    assert_eq!(
        Some(&changed.title),
        active.suggestions[id].alternate.as_ref()
    );
    assert!(!changed.description.is_empty());
    assert!(after.suggestions[id].title.is_none() && after.suggestions[id].description.is_none());
    assert!(after.suggestions[id].stop.is_some());
    assert!(
        app.prepare_edit(scope(&after), id, vec!["title".into()], false)
            .is_err()
    );
    let undo = app.prepare_restore(
        scope(&after),
        &saved,
        vec![id.into()],
        vec!["title".into()],
        false,
    )?;
    app.confirm(&scope(&after), &undo.token, None)?;
    let restored = state(&app);
    assert_eq!(restored.history.len(), 3);
    assert_eq!(restored.history[0].parent.as_ref(), Some(&saved));
    assert_eq!(
        restored.inventory.routes[0].title,
        s.inventory.routes[0].title
    );
    assert_eq!(
        restored.inventory.routes[0].description,
        changed.description
    );
    assert_eq!(
        restored.history[1]
            .changes
            .iter()
            .filter(|c| c.restorable)
            .count(),
        1
    );
    app.schedule(&scope(&restored), true)?;
    grant(&app);
    let open = state(&app);
    assert!(open.policy.enabled && open.schedule.enabled);
    let pending = app.prepare_removal(scope(&open), "994".into(), id.into())?;
    assert!(
        app.connect(Some(scope(&open)), "invalid".into(), String::new())
            .is_err()
    );
    assert_eq!(state(&app).version, open.version);
    app.connect(Some(scope(&open)), "alternate".into(), String::new())?;
    let other = state(&app);
    assert!(
        other.history.is_empty()
            && other.suggestions.is_empty()
            && !other.policy.enabled
            && !other.schedule.enabled
    );
    assert!(app.progress()?.is_none());
    assert!(app.confirm(&scope(&other), &pending.token, None).is_err());
    app.refresh(&scope(&other), |_| {})?;
    let empty = state(&app);
    assert!(empty.inventory.refreshed.is_some() && empty.inventory.routes.is_empty());
    let quiet = app.analyze(&scope(&empty), |_| {})?;
    assert_eq!((quiet.checked, quiet.proposed, quiet.requests), (0, 0, 0));
    app.connect(Some(scope(&state(&app))), String::new(), String::new())?;
    let back = state(&app);
    assert_eq!(back.inventory.routes, restored.inventory.routes);
    assert!(!back.schedule.enabled && !back.policy.enabled);
    assert_eq!(back.history.len(), 3);
    assert!(!back.organization.assignments[id].favorite);
    app.clear(&scope(&back))?;
    let cleared = state(&app);
    assert!(
        cleared.inventory.routes.is_empty()
            && cleared.inventory.refreshed.is_none()
            && cleared.suggestions.is_empty()
    );
    assert_eq!(cleared.history.len(), 3);
    app.refresh(&scope(&cleared), |_| {})?;
    let again = state(&app);
    assert_eq!(again.inventory.routes, back.inventory.routes);
    app.analyze(&scope(&again), |_| {})?;
    let analyzed = state(&app);
    assert_eq!(
        analyzed.suggestions[id].protection.as_deref(),
        Some("Restored title")
    );
    assert_eq!(analyzed.history.len(), 4);
    Ok(())
}

#[test]
fn private_geocoding_cannot_follow_a_changed_destination_or_load_an_unpicked_file() -> Test {
    let (app, s) = setup();
    let mut p = Preferences {
        geocoder: "https://first.example/reverse".into(),
        private_points: true,
        ..s.preferences.clone()
    };
    assert!(app.preferences(&scope(&s), p.clone()).is_err());
    p.private_points = false;
    app.preferences(&scope(&s), p.clone())?;
    p.private_points = true;
    app.preferences(&scope(&state(&app)), p.clone())?;
    p.geocoder = "https://second.example/reverse".into();
    assert!(app.preferences(&scope(&state(&app)), p.clone()).is_err());
    p.private_points = false;
    app.preferences(&scope(&state(&app)), p.clone())?;
    p.map_path = "/tmp/elsewhere.mbtiles".into();
    assert!(app.preferences(&scope(&state(&app)), p).is_err());
    let changed = state(&app);
    assert!(changed.preferences.map_path.is_empty() && !changed.preferences.private_points);
    Ok(())
}

#[test]
fn backup_exchange_with_equal_archive_totals_replaces_membership_by_id() -> Test {
    let (app, s) = setup();
    app.analyze(&scope(&s), |_| {})?;
    let folder = tempfile::tempdir()?;
    for id in ["1000", "994"] {
        let path = folder.path().join(format!("{id}.json"));
        archive(&app, id, true);
        archive(&app, "990", false);
        app.backup(&scope(&state(&app)), &path)?;
        archive(&app, "990", true);
        archive(&app, id, false);
        let initial = state(&app);
        assert_eq!(initial.pairs.len(), 1);
        let plan = app.prepare_replace(scope(&initial), &path)?;
        let name = initial
            .inventory
            .routes
            .iter()
            .find(|r| r.id == id)
            .unwrap()
            .title
            .as_str();
        assert!(
            plan.message
                .contains(&format!("Move to Archive — {name} ({id})"))
        );
        assert!(
            plan.message
                .contains("Restore to active — Old town loop (990)")
        );
        assert!(plan.message.contains("9 active · 2 excluded"));
        app.confirm(&scope(&initial), &plan.token, None)?;
        let changed = state(&app);
        assert!(changed.pairs.is_empty() && !changed.suggestions.contains_key(id));
        assert!(
            changed.organization.assignments[id].archived
                && !changed.organization.assignments["990"].archived
        );
        assert!(
            app.prepare_removal(scope(&changed), "994".into(), "1000".into())
                .is_err()
        );
        archive(&app, id, false);
        archive(&app, "990", true);
    }
    Ok(())
}

#[test]
fn a_restored_stop_pauses_both_automatic_fields_even_after_clearing_cached_assessments() -> Test {
    let (app, s) = setup();
    app.analyze(&scope(&s), |_| {})?;
    let analyzed = state(&app);
    let stop = app.prepare_edit(scope(&analyzed), "1000", vec!["stops".into()], false)?;
    let saved = app.confirm(&scope(&analyzed), &stop.token, None)?;
    let changed = state(&app);
    let undo = app.prepare_restore(
        scope(&changed),
        &saved,
        vec!["1000".into()],
        vec!["stops".into()],
        false,
    )?;
    app.confirm(&scope(&changed), &undo.token, None)?;
    app.clear(&scope(&state(&app)))?;
    app.refresh(&scope(&state(&app)), |_| {})?;
    let fresh = state(&app);
    let result = app.auto(&scope(&fresh), |_| {})?;
    assert_eq!(result.updated, 4);
    let after = state(&app);
    assert_eq!(
        after.inventory.routes[0].description,
        s.inventory.routes[0].description
    );
    assert_eq!(after.inventory.routes[0].stops, s.inventory.routes[0].stops);
    Ok(())
}

#[test]
fn units_recompute_only_measurements_and_invalidate_a_stale_approval_without_charging() -> Test {
    let (app, s) = setup();
    app.analyze(&scope(&s), |_| {})?;
    let metric = state(&app);
    let draft = app.prepare_edit(scope(&metric), "1000", vec!["description".into()], false)?;
    app.preferences(
        &scope(&metric),
        Preferences {
            imperial: true,
            ..metric.preferences.clone()
        },
    )?;
    let imperial = state(&app);
    assert_eq!(metric.suggestions.len(), imperial.suggestions.len());
    let proposal = &imperial.suggestions["1000"];
    assert_eq!(proposal.title, metric.suggestions["1000"].title);
    assert!(proposal.description.as_ref().unwrap().contains(" mi "));
    assert!(proposal.stop.as_ref().unwrap().contains(" ft"));
    assert!(app.confirm(&scope(&imperial), &draft.token, None).is_err());
    assert_eq!(imperial.history.len(), 1);
    assert_eq!(imperial.history[0].requests, 0);
    Ok(())
}

#[test]
fn another_instance_sees_recent_changes_and_logout_without_opening_a_private_snapshot() -> Test {
    let (app, s) = setup();
    let other = app.reopen();
    assert_eq!(other.stamp()?, s.stamp);
    archive(&app, "1000", true);
    assert_ne!(other.stamp()?, s.stamp);
    let updated = state(&app);
    assert_eq!(other.stamp()?, updated.stamp);
    app.disconnect(&scope(&updated))?;
    assert!(other.stamp()?.is_empty());
    assert!(other.snapshot()?.is_none());
    Ok(())
}
