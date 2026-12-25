use super::*;
use crate::{Progress, mutations};
use routesmith_domain::{library::Edit, policy::Ownership};
use std::{cell::Cell, sync::mpsc::sync_channel, thread, time::Duration};

// Hold a real callback until the second session's command has returned. No
// sleeps or polling. A missing notification must fail instead of hanging.
fn blocked<T: Send>(
    phase: &str,
    completed: usize,
    job: impl FnOnce(&dyn Fn(Progress)) -> T + Send,
    during: impl FnOnce(Progress),
) -> T {
    let (arrive, paused) = sync_channel(0);
    let (release, resume) = sync_channel(0);
    let timeout = Duration::from_secs(30);
    thread::scope(|threads| {
        let task = threads.spawn(move || {
            let held = Cell::new(false);
            job(&|event| {
                if event.phase == phase && event.completed == completed && !held.replace(true) {
                    arrive.send(event).unwrap();
                    resume.recv_timeout(timeout).unwrap();
                }
            })
        });
        during(paused.recv_timeout(timeout).unwrap());
        release.send(()).unwrap();
        task.join().unwrap()
    })
}

fn grant(app: &Desktop) {
    let s = scope(&snapshot(app));
    let permit = app.prepare_grant(s.clone()).unwrap();
    app.confirm(&s, &permit.token, None).unwrap();
    assert!(app.confirm(&s, &permit.token, None).is_err());
    let saved = snapshot(app);
    assert!(saved.policy.enabled && !saved.schedule.enabled && saved.history.is_empty());
}

#[test]
fn cancel_reopen_replacement_and_external_changes_never_authorize_a_send() -> Test {
    let (app, provider) = setup();
    let removal = |s: &Scope| {
        app.prepare_removal(s.clone(), "994".into(), "1000".into())
            .unwrap()
    };
    let s = scope(&snapshot(&app));
    let preview = removal(&s);
    app.cancel(&preview.token);
    assert!(app.confirm(&s, &preview.token, None).is_err());
    let old = removal(&s);
    let replacement = removal(&s);
    assert!(app.confirm(&s, &old.token, None).is_err());
    let other = app.reopen();
    assert!(other.confirm(&s, &replacement.token, None).is_err());
    app.cancel(&replacement.token);

    // Keep the original handle's pending slot alive. Only the other handle
    // sees these changes directly, so confirmation must re-read authority.
    let stale = removal(&s);
    other.edit(
        &s,
        Edit::Favorite {
            id: "997".into(),
            value: true,
        },
    )?;
    assert_ne!(snapshot(&app).version, s.version);
    assert!(app.confirm(&s, &stale.token, None).is_err());
    let s = scope(&snapshot(&app));
    let wrong = removal(&s);
    other.connect(Some(s.clone()), "alternate".into(), String::new())?;
    let alternate = scope(&snapshot(&other));
    assert_ne!(alternate.account, s.account);
    assert!(app.confirm(&s, &wrong.token, None).is_err());
    other.connect(Some(alternate), String::new(), String::new())?;
    let s = scope(&snapshot(&app));
    assert!(app.confirm(&s, &wrong.token, None).is_err());
    let canceled = app.prepare_grant(s.clone())?;
    app.cancel(&canceled.token);
    assert!(app.confirm(&s, &canceled.token, None).is_err());
    let obsolete = app.prepare_grant(s.clone())?;
    other.revoke(&s.account)?;
    assert!(app.confirm(&s, &obsolete.token, None).is_err());
    assert!(!snapshot(&app).policy.enabled);

    grant(&app);
    let granted = snapshot(&app);
    let token = removal(&scope(&granted));
    other.revoke(ID)?;
    assert!(app.confirm(&scope(&granted), &token.token, None).is_err());
    let fresh = snapshot(&app);
    assert!(!fresh.policy.enabled && fresh.policy.revision > granted.policy.revision);
    assert!(app.confirm(&scope(&fresh), &token.token, None).is_err());
    assert!(fresh.history.is_empty());
    assert_eq!(fresh.pairs, granted.pairs);
    assert_eq!(fresh.inventory.routes, provider.readback()?);
    assert_eq!(provider.requests(), "");
    Ok(())
}

#[test]
fn double_submit_during_edit_and_restore_consumes_each_token_once() -> Test {
    let (app, provider) = setup();
    let original = snapshot(&app);
    app.analyze(&scope(&original), |_| {})?;
    let submit = |s: &Scope, token: &str, prior: usize| {
        let result = blocked(
            "Preflight",
            0,
            |progress| app.confirm_with_progress(s, token, None, progress),
            |_| {
                assert!(app.confirm(s, token, None).is_err());
                assert_eq!(provider.requests(), "PATCH 1000\n".repeat(prior));
            },
        )
        .unwrap();
        assert!(app.confirm(s, token, None).is_err());
        assert!(app.confirm(&scope(&snapshot(&app)), token, None).is_err());
        assert_eq!(provider.requests(), "PATCH 1000\n".repeat(prior + 1));
        result
    };
    let s = scope(&snapshot(&app));
    let edit = app.prepare_edit(s.clone(), "1000", vec!["title".into()], false)?;
    let source = submit(&s, &edit.token, 0);
    let changed = snapshot(&app);
    assert_eq!(changed.history[0].id, source);
    assert_eq!(changed.history[0].updated, 1);
    let restore = || {
        app.prepare_restore(
            scope(&changed),
            &source,
            vec!["1000".into()],
            vec!["title".into()],
            false,
        )
    };
    let canceled = restore()?;
    app.cancel(&canceled.token);
    assert!(
        app.confirm(&scope(&changed), &canceled.token, None)
            .is_err()
    );
    let restore = submit(&scope(&changed), &restore()?.token, 1);
    let reopened = app.reopen();
    let restored = snapshot(&reopened);
    assert_eq!(restored.history[0].id, restore);
    assert_eq!(restored.history[0].parent.as_ref(), Some(&source));
    assert_eq!(restored.history[1].id, source);
    let route = &restored.inventory.routes[0];
    let mut before = original.inventory.routes[0].clone();
    before.revision.clone_from(&route.revision);
    assert_eq!(route, &before);
    assert_eq!(
        mutations::ownership(&reopened.store, ID, route)?
            .0
            .unwrap()
            .owner,
        Ownership::Restored
    );
    Ok(())
}

#[test]
fn withdrawal_is_acknowledged_on_each_side_of_the_actual_handoff() -> Test {
    for (phase, extra_copy) in [
        ("Checking both tracks", false),
        ("Removal sent", false),
        ("Removal sent", true),
    ] {
        let (app, provider) = setup();
        configure(&app, false);
        if extra_copy {
            // A second candidate makes "no more sends" observable in this job.
            let mut rows = provider.readback()?;
            let mut extra = rows[0].clone();
            extra.id = "980".into();
            rows.push(extra);
            provider.save(&rows);
            app.refresh(&scope(&snapshot(&app)), |_| {})?;
        }
        grant(&app);
        let launch = snapshot(&app);
        assert_eq!(launch.pairs.len(), 1 + usize::from(extra_copy));
        let other = app.reopen();
        let sent = phase == "Removal sent";
        let requests = if sent { "DELETE 994\n" } else { "" };
        let run = blocked(
            phase,
            0,
            |progress| app.auto(&scope(&launch), progress),
            |event| {
                assert_eq!(event.total, launch.pairs.len());
                assert_eq!(provider.requests(), requests);
                other.revoke(ID).unwrap();
                let policy = snapshot(&other).policy;
                assert!(!policy.enabled && policy.revision > launch.policy.revision);
            },
        )?;
        assert!(run.message.contains("permission changed"));
        assert_eq!((run.updated, run.deleted), (0, usize::from(sent)));
        let mut expected = launch.inventory.routes;
        if sent {
            expected.retain(|route| route.id != "994");
        }
        for _ in 0..2 {
            let checked = other.resolve(&scope(&snapshot(&other)), &run.id, false)?;
            assert_eq!(checked.id, run.id);
            assert_eq!(checked.deleted, usize::from(sent));
            let s = snapshot(&other);
            assert_eq!(s.history.len(), 1);
            assert_eq!(s.inventory.routes, expected);
            assert_eq!(provider.readback()?, expected);
            assert_eq!(provider.requests(), requests);
        }
    }
    Ok(())
}

#[test]
fn second_session_stops_after_two_and_retry_has_no_stale_progress() -> Test {
    let (app, provider) = setup();
    let other = app.reopen();
    let s = snapshot(&app);
    let run = blocked(
        "Analysis",
        2,
        |progress| app.analyze(&scope(&s), progress),
        |event| {
            let live = other.progress().unwrap().unwrap();
            assert_eq!(
                (live.job.as_str(), live.sequence),
                (event.job.as_str(), event.sequence)
            );
            assert!(other.stop("990002", &event.job).is_err());
            assert!(other.stop(ID, "stale").is_err());
            other.stop(ID, &event.job).unwrap();
        },
    )?;
    assert_eq!((run.status.as_str(), run.checked), ("stopped", 2));
    assert!(other.progress()?.is_none());
    let stopped = snapshot(&other);
    assert_eq!(stopped.history[0].id, run.id);
    assert_eq!(stopped.history[0].checked, 2);
    let retry = other.analyze(&scope(&stopped), |_| {})?;
    assert_eq!((retry.status.as_str(), retry.checked), ("completed", 9));
    assert_eq!(provider.requests(), "");
    Ok(())
}

#[test]
fn selected_updates_reject_empty_archived_unknown_and_changed_targets_before_work() -> Test {
    let (app, provider) = setup();
    let before = snapshot(&app);
    let s = scope(&before);
    let mut request = crate::RouteUpdate {
        all_active: false,
        ids: Default::default(),
        fields: [true; 3],
        automatic: true,
    };
    assert!(app.update_routes(&s, &request, |_| {}).is_err());
    let archived = before
        .organization
        .assignments
        .iter()
        .find(|(_, a)| a.archived)
        .unwrap()
        .0;
    for id in ["missing", archived.as_str()] {
        request.ids = ["1000".into(), id.to_owned()].into();
        assert!(app.update_routes(&s, &request, |_| {}).is_err());
    }
    request.ids = ["1000".into()].into();
    let mut routes = provider.readback()?;
    let changed = routes.iter_mut().find(|r| r.id == "1000").unwrap();
    changed.elevation_fingerprint = Some([1; 32]);
    changed.title = "Changed remotely".into();
    provider.save(&routes);
    let run = app.update_routes(&s, &request, |_| {})?;
    assert_eq!(
        (&*run.status, run.checked, run.requests, run.updated),
        ("failed", 0, 0, 0)
    );
    assert!(app.update_routes(&s, &request, |_| {}).is_err());
    assert_eq!(provider.requests(), "");
    assert_eq!(run.message, crate::UPDATE_CHANGED);
    let refreshed = snapshot(&app);
    assert_eq!(refreshed.inventory.routes, routes);
    let retry = app.update_routes(&scope(&refreshed), &request, |_| {})?;
    assert_eq!(retry.checked, 1);
    Ok(())
}

#[test]
fn all_active_update_is_closed_over_displayed_inventory() -> Test {
    for scenario in ["addition", "replacement", "revision", "removal"] {
        let (app, provider) = setup();
        let before = snapshot(&app);
        let mut request = crate::RouteUpdate {
            all_active: true,
            ids: before
                .inventory
                .routes
                .iter()
                .filter(|r| {
                    !before
                        .organization
                        .assignments
                        .get(&r.id)
                        .is_some_and(|a| a.archived)
                })
                .map(|r| r.id.clone())
                .collect(),
            fields: [true; 3],
            automatic: true,
        };
        let first = request.ids.pop_first().unwrap();
        assert!(
            app.update_routes(&scope(&before), &request, |_| {})
                .is_err()
        );
        request.ids.insert(first.clone());
        let mut rows = provider.readback()?;
        let i = rows.iter().position(|r| r.id == first).unwrap();
        match scenario {
            "revision" => rows[i].revision = "new".into(),
            "removal" => {
                rows.remove(i);
            }
            "replacement" => rows[i].id = "12000".into(),
            _ => {
                let mut route = rows[i].clone();
                route.id = "12000".into();
                rows.push(route);
            }
        }
        provider.save(&rows);
        let run = app.update_routes(&scope(&before), &request, |_| {})?;
        assert_eq!(run.message, crate::UPDATE_CHANGED, "{scenario}");
        assert_eq!(
            (run.checked, run.requests, run.updated, run.deleted),
            (0, 0, 0, 0)
        );
        assert_eq!(provider.requests(), "");
    }
    Ok(())
}

#[test]
fn update_accepts_missing_elevation_evidence_once_and_rejects_later_changes() -> Test {
    let (app, provider) = setup();
    let request = crate::RouteUpdate {
        all_active: false,
        ids: ["1000".into()].into(),
        fields: [false, true, false],
        automatic: false,
    };
    let mut routes = provider.readback()?;
    let index = routes.iter().position(|r| r.id == "1000").unwrap();
    assert_eq!(routes[index].elevation_fingerprint, None);
    routes[index].elevation_fingerprint = Some([1; 32]);
    provider.save(&routes);
    let started = Cell::new(false);
    let run = app.update_routes(&scope(&snapshot(&app)), &request, |event| {
        if event.phase == "Analysis" && event.completed == 0 {
            assert_eq!(event.total, 1);
            started.set(true);
        }
    })?;
    assert!(started.get());
    assert_eq!((run.status.as_str(), run.checked), ("completed", 1));
    let refreshed = snapshot(&app);
    assert_eq!(refreshed.inventory.routes, routes);

    routes[index].elevation_fingerprint = Some([2; 32]);
    provider.save(&routes);
    let run = app.update_routes(&scope(&refreshed), &request, |_| {})?;
    assert_eq!(run.message, crate::UPDATE_CHANGED);
    assert_eq!(run.checked, 0);
    assert_eq!(provider.requests(), "");
    Ok(())
}

#[test]
fn update_excludes_new_arrivals_and_unselected_routes_even_with_deletion_permission() -> Test {
    let (app, provider) = setup();
    configure(&app, false);
    grant(&app);
    let before = snapshot(&app);
    let mut routes = provider.readback()?;
    let mut new = routes.iter().find(|r| r.id == "997").unwrap().clone();
    new.id = "654321".into();
    routes.push(new);
    provider.save(&routes);
    let request = crate::RouteUpdate {
        all_active: false,
        ids: ["1000".into()].into(),
        fields: [false, true, false],
        automatic: true,
    };
    let run = app.update_routes(&scope(&before), &request, |_| {})?;
    assert_eq!(
        (run.checked, run.updated, run.deleted, run.requests),
        (1, 1, 0, 0),
        "{run:?}"
    );
    assert!(
        run.changes
            .iter()
            .all(|c| c.id == "1000" && c.field == "description")
    );
    let after = provider.readback()?;
    for r in &routes {
        if r.id != "1000" {
            assert!(after.contains(r));
        }
    }
    assert_eq!(snapshot(&app).preferences, before.preferences);
    Ok(())
}

#[test]
fn plans_enforce_the_confirmed_operation_and_selected_ids() {
    let (app, provider) = setup();
    let s = snapshot(&app);
    let mut route = s
        .inventory
        .routes
        .iter()
        .find(|r| r.id == "1000")
        .unwrap()
        .clone();
    route.title = "Proposed title".into();
    assert!(
        mutations::prepare(&app.store, &s, "Review", vec![], vec![s.pairs[0].clone()]).is_err()
    );
    assert!(mutations::prepare(&app.store, &s, "Duplicates", vec![route.clone()], vec![]).is_err());
    let usage = crate::Run {
        id: "run".into(),
        source: "Update".into(),
        ..Default::default()
    };
    let mut request = crate::RouteUpdate {
        all_active: false,
        ids: ["997".into()].into(),
        fields: [true; 3],
        automatic: true,
    };
    let prepare = |u: &crate::RouteUpdate| {
        mutations::prepare_automatic(&app.store, &s, &usage, Some(u), vec![route.clone()], vec![])
    };
    assert!(prepare(&request).is_err());
    request.ids.insert(route.id.clone());
    assert!(prepare(&request).is_ok());
    assert_eq!(provider.requests(), "");
}
