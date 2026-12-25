//! Exercise the same service used by the desktop commands, with a disposable
//! database and local inventory. Never open the real account or OS keychain.
#![cfg(feature = "synthetic")]

use routesmith_adapters::store::{Record, Store};
use routesmith_application::{Desktop, Inventory, Preferences, Scope, Snapshot};
use routesmith_domain::library::Edit;
use std::{cell::RefCell, fs};
use tempfile::tempdir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn snapshot(app: &Desktop) -> Snapshot {
    app.snapshot().unwrap().expect("signed in")
}

fn scope(s: &Snapshot) -> Scope {
    Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    }
}

fn sign_in(app: &Desktop) -> Snapshot {
    app.connect(None, String::new(), String::new()).unwrap();
    snapshot(app)
}

fn library() -> (Desktop, Snapshot) {
    let app = Desktop::open().unwrap();
    let account = sign_in(&app);
    app.refresh(&scope(&account), |_| {}).unwrap();
    let s = snapshot(&app);
    (app, s)
}

fn checks_only(app: &Desktop, s: &Snapshot) -> Snapshot {
    let prefs = Preferences {
        titles: false,
        descriptions: false,
        stops: false,
        ..s.preferences.clone()
    };
    app.preferences(&scope(s), prefs).unwrap();
    snapshot(app)
}

#[test]
fn fresh_account_has_no_authority_credentials_or_exportable_cache() -> TestResult {
    let app = Desktop::open()?;
    assert!(app.snapshot()?.is_none());
    assert!(app.progress()?.is_none());
    let s = sign_in(&app);
    assert!(s.synthetic);
    assert!(s.history.is_empty());
    assert!(!s.policy.enabled);
    assert!(!s.schedule.enabled);
    assert_eq!(s.preferences, Preferences::default());
    assert!(s.inventory.routes.is_empty());
    assert!(s.inventory.refreshed.is_none());
    assert_eq!(s.bytes, 0);
    assert!(app.connect(None, String::new(), String::new()).is_err());
    assert!(app.provider(&scope(&s), "ai", false, None).is_err());
    let dir = tempdir()?;
    let path = dir.path().join("backup.json");
    assert!(app.backup(&scope(&s), &path).is_err());
    assert!(!path.exists());
    assert!(app.prepare_export(scope(&s), vec!["1000".into()]).is_err());
    assert_eq!(snapshot(&app).version, s.version);
    Ok(())
}

#[test]
fn discovery_stop_preserves_complete_inventory_and_reports_stopped() -> TestResult {
    let (app, s) = library();
    let observer = app.reopen();
    for actor in [&app, &observer] {
        let error = app
            .refresh(&scope(&s), |event| {
                if !event.finished {
                    actor.stop(&event.account, &event.job).unwrap();
                } else {
                    assert!(!event.failed);
                    assert_eq!(event.phase, "Stopped");
                }
            })
            .unwrap_err();
        assert!(error.contains("stopped"));
        assert_eq!(snapshot(&app).version, s.version);
    }
    Ok(())
}

#[test]
fn refresh_publishes_reattachable_progress_and_a_complete_persisted_inventory() -> TestResult {
    let app = Desktop::open()?;
    let before = sign_in(&app);
    let events = RefCell::new(Vec::new());
    app.refresh(&scope(&before), |event| {
        let current = app.progress().unwrap().unwrap();
        assert_eq!(current.job, event.job);
        assert_eq!(current.sequence, event.sequence);
        assert_eq!(current.finished, event.finished);
        assert_eq!(event.account, before.account);
        assert!(event.completed <= event.total);
        if !event.finished {
            assert_eq!(snapshot(&app).version, before.version);
        }
        events.borrow_mut().push(event);
    })?;
    let events = events.into_inner();
    assert!(events.len() >= 2);
    assert!(!events[0].finished);
    assert!(events.windows(2).all(|pair| {
        pair[0].job == pair[1].job && pair[0].sequence < pair[1].sequence && !pair[0].finished
    }));
    let end = events.last().unwrap();
    let s = snapshot(&app);
    assert!(end.finished && end.total > 0);
    assert_eq!(end.completed, end.total);
    assert_eq!(end.total, s.inventory.routes.len());
    assert!(s.inventory.refreshed.is_some() && s.bytes > 0);
    assert!(s.history.is_empty());
    assert_ne!(s.version, before.version);
    assert_eq!(app.progress()?.unwrap().job, end.job);

    let reopened = Store::at(s.data.into(), s.cache.into())?;
    assert_eq!(reopened.read_account()?.as_ref(), Some(&s.account));
    let saved: Inventory = reopened.read(&s.account, Record::Downloads)?.unwrap();
    assert_eq!(saved.routes, s.inventory.routes);
    assert_eq!(saved.refreshed, s.inventory.refreshed);
    Ok(())
}

#[test]
fn selection_is_atomic_and_organization_survives_refresh_and_reconnect() -> TestResult {
    let (app, s) = library();
    let ids = vec!["1000".to_owned(), "999".to_owned()];
    let archive = |ids| Edit::Archive { ids, value: true };
    assert!(
        app.edit(&scope(&s), archive(vec![ids[0].clone(), "1".into()]))
            .is_err()
    );
    assert_eq!(snapshot(&app).organization, s.organization);
    let mut other = scope(&s);
    other.account = "42".into();
    assert!(app.edit(&other, archive(ids.clone())).is_err());
    app.edit(
        &scope(&s),
        Edit::Tag {
            ids: ids.clone(),
            tag: "coffee".into(),
            add: true,
        },
    )?;
    assert!(app.edit(&scope(&s), archive(ids.clone())).is_err());
    let tagged = snapshot(&app);
    app.edit(
        &scope(&tagged),
        Edit::Move {
            ids: ids.clone(),
            folder: None,
        },
    )?;
    app.edit(&scope(&snapshot(&app)), archive(ids.clone()))?;
    let updated = snapshot(&app);
    let mut expected = s.organization;
    for id in ids {
        let assignment = expected.assignments.get_mut(&id).unwrap();
        assignment.tags.insert("coffee".into());
        assignment.folder = None;
        assignment.archived = true;
    }
    assert_eq!(updated.organization, expected);
    assert!(!s.pairs.is_empty() && updated.pairs.is_empty());
    assert_eq!(updated.inventory.routes, s.inventory.routes);
    app.refresh(&scope(&updated), |_| {})?;
    let refreshed = snapshot(&app);
    assert_eq!(refreshed.organization, expected);
    app.disconnect(&scope(&refreshed))?;
    let resumed = sign_in(&app);
    assert_eq!(resumed.organization, expected);
    assert_eq!(resumed.inventory.routes, refreshed.inventory.routes);
    Ok(())
}

#[test]
fn backup_replacement_is_previewed_bound_to_account_and_limited_to_organization() -> TestResult {
    let (app, original) = library();
    let dir = tempdir()?;
    let path = dir.path().join("library.json");
    app.backup(&scope(&original), &path)?;
    let bytes = fs::read(&path)?;
    assert!(app.backup(&scope(&original), &path).is_err());
    assert_eq!(fs::read(&path)?, bytes);
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert!(doc.get("preferences").is_none() && doc.get("policy").is_none());
    doc["account"] = "42".into();
    let foreign = dir.path().join("other.json");
    fs::write(&foreign, serde_json::to_vec(&doc)?)?;
    assert!(app.prepare_replace(scope(&original), &foreign).is_err());

    app.edit(
        &scope(&original),
        Edit::Archive {
            ids: vec!["1000".into()],
            value: true,
        },
    )?;
    let current = checks_only(&app, &snapshot(&app));
    let plan = app.prepare_replace(scope(&current), &path)?;
    assert!(plan.message.contains(&current.account) && plan.message.contains("1000"));
    assert_eq!(snapshot(&app).organization, current.organization);
    app.cancel(&plan.token);
    assert!(app.confirm(&scope(&current), &plan.token, None).is_err());
    assert_eq!(snapshot(&app).organization, current.organization);
    let plan = app.prepare_replace(scope(&current), &path)?;
    app.confirm(&scope(&current), &plan.token, None)?;
    let restored = snapshot(&app);
    assert_eq!(restored.organization, original.organization);
    assert_eq!(restored.inventory.routes, original.inventory.routes);
    assert_eq!(restored.preferences, current.preferences);
    assert_eq!(restored.policy.revision, current.policy.revision);
    Ok(())
}

#[test]
fn export_checks_selection_and_consumes_only_the_confirmed_preview_once() -> TestResult {
    let (app, s) = library();
    let dir = tempdir()?;
    let destination = Some(dir.path());
    let ids = vec!["1000".to_owned(), "999".to_owned()];
    for invalid in [
        vec![],
        vec![ids[0].clone(); 2],
        vec![ids[0].clone(), "1".into()],
    ] {
        assert!(app.prepare_export(scope(&s), invalid).is_err());
    }
    let old = app.prepare_export(scope(&s), ids.clone())?;
    let plan = app.prepare_export(scope(&s), ids)?;
    assert!(plan.message.contains("River meadows.gpx"));
    assert!(plan.message.contains("Limestone valley.gpx"));
    app.cancel(&old.token);
    assert!(app.confirm(&scope(&s), &old.token, destination).is_err());
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    let result = app.confirm(&scope(&s), &plan.token, destination)?;
    assert!(app.confirm(&scope(&s), &plan.token, destination).is_err());
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    for name in ["River meadows.gpx", "Limestone valley.gpx"] {
        assert!(result.contains(name));
        assert!(fs::read_to_string(dir.path().join(name))?.contains("<trkpt "));
    }
    assert_eq!(snapshot(&app).version, s.version);
    Ok(())
}

#[test]
fn stale_or_canceled_plans_cannot_be_replayed_after_undo() -> TestResult {
    let (app, s) = library();
    let dir = tempdir()?;
    let export = || app.prepare_export(scope(&s), vec!["1000".into()]);
    let canceled = export()?;
    app.cancel(&canceled.token);
    assert!(
        app.confirm(&scope(&s), &canceled.token, Some(dir.path()))
            .is_err()
    );
    let no_destination = export()?;
    assert!(
        app.confirm(&scope(&s), &no_destination.token, None)
            .is_err()
    );
    assert!(
        app.confirm(&scope(&s), &no_destination.token, Some(dir.path()))
            .is_err()
    );
    let stale = export()?;
    let favorite = |value| Edit::Favorite {
        id: "1000".into(),
        value,
    };
    app.edit(&scope(&s), favorite(false))?;
    let edited = snapshot(&app);
    assert_ne!(s.version, edited.version);
    assert!(
        app.confirm(&scope(&s), &stale.token, Some(dir.path()))
            .is_err()
    );
    app.edit(&scope(&edited), favorite(true))?;
    assert!(
        app.confirm(&scope(&s), &stale.token, Some(dir.path()))
            .is_err()
    );
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}

#[test]
fn automatic_deletion_requires_explicit_consent_and_can_be_withdrawn_during_refresh() -> TestResult
{
    let (app, original) = library();
    let s = checks_only(&app, &original);
    let declined = app.prepare_grant(scope(&s))?;
    assert!(declined.message.contains(&s.account));
    assert!(declined.message.contains("permanent") && declined.message.contains("daily"));
    app.cancel(&declined.token);
    assert!(app.confirm(&scope(&s), &declined.token, None).is_err());
    let mistaken_export = app.prepare_grant(scope(&s))?;
    let dir = tempdir()?;
    assert!(
        app.confirm(&scope(&s), &mistaken_export.token, Some(dir.path()))
            .is_err()
    );
    assert!(
        app.confirm(&scope(&s), &mistaken_export.token, None)
            .is_err()
    );
    assert!(!snapshot(&app).policy.enabled);
    let grant = app.prepare_grant(scope(&s))?;
    app.confirm(&scope(&s), &grant.token, None)?;
    let allowed = snapshot(&app);
    assert!(allowed.policy.enabled && allowed.policy.revision > s.policy.revision);
    assert!(allowed.history.is_empty());
    assert_eq!(allowed.preferences, s.preferences);
    assert!(app.revoke("42").is_err());
    app.refresh(&scope(&allowed), |p| {
        if p.sequence == 1 {
            app.revoke(&allowed.account).unwrap();
        }
    })?;
    let withdrawn = snapshot(&app);
    assert!(!withdrawn.policy.enabled && withdrawn.policy.revision > allowed.policy.revision);
    assert!(app.confirm(&scope(&s), &grant.token, None).is_err());
    assert_eq!(withdrawn.inventory.routes, original.inventory.routes);
    assert!(withdrawn.history.is_empty());
    assert_eq!(withdrawn.preferences, s.preferences);
    Ok(())
}

#[test]
fn checks_only_history_excludes_archive_and_survives_cleared_downloads() -> TestResult {
    let (app, original) = library();
    assert!(original.history.is_empty());
    let s = checks_only(&app, &original);
    let result = app.auto(&scope(&s), |_| {})?;
    assert_eq!(result.status, "unchanged");
    assert_eq!((result.updated, result.deleted), (0, 0));
    let checked = snapshot(&app);
    assert_eq!(checked.inventory.routes, original.inventory.routes);
    assert_eq!(checked.history.len(), 1);
    let run = &checked.history[0];
    assert_eq!(run.source, "Full Auto");
    assert_eq!((run.checked, run.archived, run.pairs), (9, 2, 1));
    assert_eq!(Some(run.at), checked.inventory.refreshed);

    app.clear(&scope(&checked))?;
    let cleared = snapshot(&app);
    assert_eq!(cleared.bytes, 0);
    assert!(cleared.inventory.routes.is_empty() && cleared.inventory.refreshed.is_none());
    assert!(cleared.pairs.is_empty());
    assert_eq!(cleared.organization, checked.organization);
    assert_eq!(cleared.preferences, checked.preferences);
    assert_eq!(cleared.history[0].id, run.id);
    assert!(
        app.prepare_export(scope(&cleared), vec!["1000".into()])
            .is_err()
    );
    app.auto(&scope(&cleared), |_| {})?;
    let next = snapshot(&app);
    assert_eq!(next.history.len(), 2);
    assert_eq!(next.history[1].id, run.id);
    assert_ne!(next.history[0].id, run.id);
    assert_eq!(next.inventory.routes, original.inventory.routes);
    Ok(())
}

#[test]
fn sign_out_forgets_progress_pending_previews_and_deletion_authority() -> TestResult {
    let (app, original) = library();
    let grant = app.prepare_grant(scope(&original))?;
    app.confirm(&scope(&original), &grant.token, None)?;
    let allowed = snapshot(&app);
    let pending = app.prepare_export(scope(&allowed), vec!["1000".into()])?;
    app.disconnect(&scope(&allowed))?;
    assert!(app.snapshot()?.is_none());
    assert!(app.progress()?.is_none());
    assert!(app.refresh(&scope(&allowed), |_| {}).is_err());
    let resumed = sign_in(&app);
    assert!(!resumed.policy.enabled);
    assert_eq!(resumed.account, allowed.account);
    assert!(app.progress()?.is_none());
    let dir = tempdir()?;
    assert!(
        app.confirm(&scope(&resumed), &pending.token, Some(dir.path()))
            .is_err()
    );
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}

#[test]
fn offline_analysis_is_scoped_read_only_and_excludes_archived_decisions() -> TestResult {
    let (app, s) = library();
    let run = app.analyze(&scope(&s), |_| {})?;
    let analyzed = snapshot(&app);
    let items = &analyzed.suggestions;
    assert_eq!(items.values().filter(|v| v.protection.is_none()).count(), 5);
    assert_eq!(items.values().filter(|v| v.protection.is_some()).count(), 2);
    assert_eq!(s.pairs.len(), 1);
    let keeper = &s.pairs[0].keeper;
    assert!(items.contains_key(keeper));
    assert!(!items.contains_key(&s.pairs[0].copy));
    assert_eq!(s.inventory.routes, analyzed.inventory.routes);
    assert_eq!(analyzed.history[0].id, run.id);
    assert_eq!(run.proposed, 8);
    app.edit(
        &scope(&analyzed),
        Edit::Archive {
            ids: vec![keeper.clone()],
            value: true,
        },
    )?;
    assert!(app.analyze(&scope(&s), |_| {}).is_err());
    let latest = snapshot(&app);
    assert!(latest.pairs.is_empty());
    assert!(!latest.suggestions.contains_key(keeper));
    Ok(())
}
