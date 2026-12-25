use super::*;
use crate::tests::Preview;
use gpui_kit::test::TestWindowExt;
use std::cell::Cell;

fn current(controller: &Entity<Controller>, cx: &mut TestAppContext) -> Arc<Snapshot> {
    cx.run_until_parked();
    cx.read(|cx| {
        let state = controller.read(cx);
        assert_eq!(state.error, None);
        assert!(!state.busy && !state.revoking && state.progress.is_none());
        state.snapshot().unwrap().clone()
    })
}

fn preview(controller: &Entity<Controller>, cx: &mut TestAppContext, intent: Intent) -> u64 {
    let id = controller.update(cx, |state, cx| {
        let id = state.prepare(intent.clone(), cx).unwrap();
        assert!(state.busy && state.pending.is_none());
        assert_eq!(state.prepare(intent.clone(), cx), None);
        id
    });
    let snapshot = current(controller, cx);
    cx.read(|cx| {
        let plan = controller.read(cx).pending.as_ref().unwrap();
        assert_eq!(plan.id, id);
        assert_eq!(plan.account, snapshot.account);
        assert_eq!(plan.intent, intent);
    });
    id
}

fn submit(controller: &Entity<Controller>, cx: &mut TestAppContext, id: u64) -> Arc<Snapshot> {
    controller.update(cx, |state, cx| {
        state.confirm(id, cx);
        assert!(state.pending.is_none() && state.busy);
        let generation = state.generation;
        state.confirm(id, cx);
        assert_eq!(state.generation, generation);
    });
    let result = current(controller, cx);
    controller.update(cx, |state, cx| {
        state.confirm(id, cx);
        assert!(!state.busy);
        assert_eq!(
            state.run_result().map(|r| &r.run.id),
            result.history.first().map(|r| &r.id)
        );
    });
    result
}

#[gpui_kit::test]
fn receipts_follow_the_exact_run_and_account_not_the_selection(cx: &mut TestAppContext) {
    use RunDisposition::*;
    use routesmith_application::Run;
    let controller = ready(cx);
    controller.update(cx, |c, _| {
        let mut snapshot = c.desktop.as_ref().unwrap().snapshot().unwrap().unwrap();
        let cases = [
            ("completed", 0, Clean),
            ("unchanged", 0, Unchanged),
            ("completed", 1, Partial),
            ("stopped", 0, Stopped),
            ("failed", 0, Failed),
            ("unresolved", 0, Recovery),
            ("paused", 0, Recovery),
        ];
        for (i, (status, deferred, _)) in cases.iter().enumerate() {
            snapshot.history.insert(
                0,
                Run {
                    id: i.to_string(),
                    status: (*status).into(),
                    deferred: *deferred,
                    ..Default::default()
                },
            );
        }
        c.index = Some(Arc::new(LibraryIndex::new(Arc::new(snapshot))));
        for (i, (_, _, expected)) in cases.iter().enumerate() {
            c.reconcile_outcome(Outcome::Run(i.to_string()), None);
            let receipt = c.run_result().unwrap();
            assert_eq!(receipt.run.id, i.to_string());
            assert_eq!(receipt.disposition, *expected);
            assert!(matches!(c.selection_effect, SelectionEffect::Reconcile));
        }
        c.last_run.as_mut().unwrap().account = "other account".into();
        assert!(c.run_result().is_none());
        c.busy = true;
        assert!(!c.publish(c.generation - 1, Err(Failure::AccountChanged)));
        assert!(c.snapshot().is_some());
        assert!(c.publish(c.generation, Err(Failure::AccountChanged)));
        assert!(c.run_result().is_none());
    });
}

#[gpui_kit::test]
fn daily_inspection_coalesces_wakes_and_discards_obsolete_checks(cx: &mut TestAppContext) {
    let c = ready(cx);
    let before = current(&c, cx);
    c.update(cx, |v, cx| {
        v.inspect_daily(cx);
        v.inspect_daily(cx);
        assert!(v.observation.is_some() && v.daily_pending);
        v.generation += 1;
    });
    cx.run_until_parked();
    c.update(cx, |v, cx| {
        assert!(v.daily_pending && v.observation.is_none());
        v.probe(cx);
    });
    let after = current(&c, cx);
    assert_eq!(before.stamp, after.stamp);
    assert_eq!(before.schedule, after.schedule);
    cx.read(|cx| assert!(!c.read(cx).daily_pending));
}

#[gpui_kit::test]
fn wake_after_expiry_retires_the_open_approval_without_running_analysis(cx: &mut TestAppContext) {
    let c = ready(cx);
    c.update(cx, Controller::analyze);
    let before = current(&c, cx);
    let due = before.evidence_boundary.unwrap();
    let id = preview(
        &c,
        cx,
        Intent::Edit {
            id: "1000".into(),
            fields: vec!["title".into()],
            alternate: false,
        },
    );
    c.update(cx, |v, cx| v.probe_at(due - 1, cx));
    cx.run_until_parked();
    c.update(cx, |v, cx| {
        assert!(v.pending.is_some());
        v.probe_at(due + 60000, cx);
    });
    let after = current(&c, cx);
    assert_eq!(before.history.len(), after.history.len());
    assert_eq!(before.inventory.routes, after.inventory.routes);
    c.update(cx, |v, cx| {
        assert!(v.pending.is_none());
        assert!(v.notice.as_ref().unwrap().contains("expired"));
        v.confirm(id, cx);
        assert!(!v.busy);
    });
}

#[gpui_kit::test]
fn edit_then_restore_preserves_the_entire_route_and_the_history_link(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let initial = current(&controller, cx);
    let river = &initial.inventory.routes[0];
    assert_eq!(
        (river.id.as_str(), river.title.as_str()),
        ("1000", "River meadows")
    );
    controller.update(cx, |state, cx| state.favorite(LAKESIDE, cx));
    assert!(current(&controller, cx).organization.assignments[LAKESIDE].favorite);
    controller.update(cx, Controller::refresh);
    assert!(current(&controller, cx).organization.assignments[LAKESIDE].favorite);

    controller.update(cx, Controller::analyze);
    let analyzed = current(&controller, cx);
    assert_eq!(analyzed.suggestions.len() + analyzed.pairs.len(), 8);
    let title = analyzed.suggestions["1000"].title.clone().unwrap();
    let save = preview(
        &controller,
        cx,
        Intent::Edit {
            id: river.id.clone(),
            fields: vec!["title".into()],
            alternate: false,
        },
    );
    let saved = submit(&controller, cx, save);
    assert_eq!(saved.history.len(), 2);
    let change = &saved.history[0];
    assert_eq!((change.updated, change.changes.len()), (1, 1));
    assert_eq!(change.changes[0].field, "title");
    let mut expected = initial.inventory.routes.clone();
    expected[0]
        .revision
        .clone_from(&saved.inventory.routes[0].revision);
    expected[0].title = title;
    assert_eq!(saved.inventory.routes, expected);
    let job = cx.read(|cx| {
        controller
            .read(cx)
            .desktop
            .as_ref()
            .unwrap()
            .progress()
            .unwrap()
            .unwrap()
    });
    assert!(job.finished);
    assert_ne!(job.job, change.id);

    let restore = preview(
        &controller,
        cx,
        Intent::Restore {
            run: change.id.clone(),
            ids: vec![river.id.clone()],
            fields: vec!["title".into()],
        },
    );
    let restored = submit(&controller, cx, restore);
    expected[0]
        .revision
        .clone_from(&restored.inventory.routes[0].revision);
    expected[0].title.clone_from(&river.title);
    assert_eq!(restored.inventory.routes, expected);
    assert_eq!(restored.history.len(), 3);
    assert_eq!(restored.history[0].parent.as_ref(), Some(&change.id));

    controller.update(cx, Controller::reopen);
    let reopened = current(&controller, cx);
    assert_eq!(reopened.data, initial.data);
    assert_eq!(reopened.history[0].id, restored.history[0].id);
    assert_eq!(reopened.history[0].parent.as_ref(), Some(&change.id));
    assert!(reopened.organization.assignments[LAKESIDE].favorite);
    controller.update(cx, Controller::analyze);
    let checked = current(&controller, cx);
    assert_eq!(checked.inventory.routes, expected);
    assert!(
        checked
            .suggestions
            .get("1000")
            .is_none_or(|s| s.title.is_none())
    );
}

#[gpui_kit::test]
fn dismiss_before_ready_cancel_supersede_reopen_and_external_change_all_expire_removal(
    cx: &mut TestAppContext,
) {
    let controller = ready(cx);
    let initial = current(&controller, cx);
    let remove = Intent::Remove {
        copy: "994".into(),
        keeper: "1000".into(),
    };
    let dismissed = controller.update(cx, |state, cx| {
        let id = state.prepare(remove.clone(), cx).unwrap();
        state.cancel(id, cx);
        id
    });
    current(&controller, cx);
    controller.update(cx, |state, cx| {
        assert!(state.pending.is_none());
        state.confirm(dismissed, cx);
        assert!(!state.busy);
    });
    let cancelled = preview(&controller, cx, remove.clone());
    controller.update(cx, |state, cx| {
        state.cancel(cancelled, cx);
        state.confirm(cancelled, cx);
        assert!(state.pending.is_none() && !state.busy);
    });
    let old = preview(&controller, cx, remove.clone());
    let latest = preview(&controller, cx, remove.clone());
    assert_ne!(old, latest);
    controller.update(cx, |state, cx| {
        state.cancel(old, cx);
        state.confirm(old, cx);
        assert_eq!(state.pending.as_ref().unwrap().id, latest);
        state.reopen(cx);
    });
    current(&controller, cx);
    controller.update(cx, |state, cx| {
        state.confirm(latest, cx);
        assert!(!state.busy && state.pending.is_none());
    });
    let stale = preview(&controller, cx, remove);
    controller.update(cx, |state, cx| {
        let other = state.desktop.as_ref().unwrap().reopen();
        other.revoke(&initial.account).unwrap();
        state.confirm(stale, cx);
    });
    cx.run_until_parked();
    controller.update(cx, |state, cx| {
        assert!(state.error.is_some() && state.pending.is_none());
        state.confirm(stale, cx);
        assert!(!state.busy);
        state.probe(cx);
    });
    let end = current(&controller, cx);
    assert_ne!(end.version, initial.version);
    assert_eq!(end.inventory.routes, initial.inventory.routes);
    assert!(end.history.is_empty());
}

// Hold a real writer in another session at a published checkpoint. No sleeps,
// fabricated events, or GPUI scheduler work on the blocked thread.
fn during_external<T: Send>(
    controller: &Entity<Controller>,
    cx: &mut TestAppContext,
    phase: &str,
    completed: usize,
    run: impl FnOnce(&Desktop, &Scope, &dyn Fn(Progress)) -> Result<T, String> + Send,
    check: impl FnOnce(&Progress, &mut TestAppContext),
) -> T {
    let (writer, scope) = cx.read(|cx| {
        let state = controller.read(cx);
        (
            state.desktop.as_ref().unwrap().reopen(),
            scope(state.snapshot().unwrap()),
        )
    });
    let (started, event) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let timeout = Duration::from_secs(10);
    let result = std::thread::scope(|threads| {
        let task = threads.spawn(move || {
            let paused = Cell::new(false);
            run(&writer, &scope, &|p| {
                if p.phase == phase && p.completed == completed && !paused.replace(true) {
                    started.send(p).unwrap();
                    gate.recv_timeout(timeout).expect("blocked external job");
                }
            })
        });
        let event = event.recv_timeout(timeout).unwrap();
        controller.update(cx, Controller::probe);
        cx.run_until_parked();
        cx.read(|cx| {
            let state = controller.read(cx);
            let active = state.progress.as_ref().unwrap();
            assert!(state.busy && state.external);
            assert_eq!(active.job, event.job);
            assert_eq!(active.sequence, event.sequence);
        });
        check(&event, cx);
        release.send(()).unwrap();
        drop(release);
        task.join().unwrap().unwrap()
    });
    controller.update(cx, Controller::probe);
    cx.run_until_parked();
    result
}

#[gpui_kit::test]
fn only_stop_the_displayed_job_and_retry_after_two_completions(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    let initial = current(&controller, cx);
    p.click("Settings", cx);
    p.click("Update preferences", cx);
    p.scroll_updates(cx);
    p.check(cx, |window, cx| window.click("grant", cx));
    p.check(cx, |window, _| {
        assert!(window.find("change-dialog").visible())
    });
    let stopped = during_external(
        &controller,
        cx,
        "Analysis",
        2,
        |writer, scope, progress| writer.analyze(scope, progress),
        |event, cx| {
            controller.update(cx, |state, cx| {
                for (account, job) in [("990002", &*event.job), (&*event.account, "stale")] {
                    state.stop(account, job, cx);
                    assert!(!state.stop_requested);
                    assert!(state.desktop.as_ref().unwrap().stop(account, job).is_err());
                }
            });
            cx.dispatcher
                .advance_clock(std::time::Duration::from_millis(201));
            cx.run_until_parked();
            p.check(cx, |window, cx| {
                assert!(window.try_find("change-dialog").is_none());
                assert!(
                    window
                        .find("activity")
                        .label()
                        .unwrap()
                        .contains("Analysis · 2 of")
                );
                window.click("stop", cx);
            });
            p.check(cx, |window, _| {
                assert_eq!(window.find("stop").disabled(), Some(true))
            });
            cx.read(|cx| {
                let state = controller.read(cx);
                assert!(state.busy && state.stop_requested && state.error.is_none());
                assert!(state.snapshot().unwrap().history.is_empty());
            });
        },
    );
    let partial = current(&controller, cx);
    assert_eq!((stopped.status.as_str(), stopped.checked), ("stopped", 2));
    assert_eq!(partial.inventory.routes, initial.inventory.routes);
    assert_eq!(partial.history[0].id, stopped.id);
    p.click("History", cx);
    p.check(cx, |window, _| {
        assert!(window.try_find("stop").is_none());
        assert_eq!(window.find("run-id").label(), Some(stopped.id.as_str()));
        assert!(
            window
                .find(format!("run-{}", stopped.id))
                .label()
                .unwrap()
                .contains("stopped")
        );
    });
    controller.update(cx, |state, cx| {
        assert!(!state.external && !state.stop_requested);
        assert!(
            state
                .desktop
                .as_ref()
                .unwrap()
                .stop(&partial.account, &stopped.id)
                .is_err()
        );
        state.analyze(cx);
    });
    let complete = current(&controller, cx);
    assert_eq!(complete.history.len(), 2);
    let run = &complete.history[0];
    assert_eq!((run.checked, run.archived, run.proposed), (9, 2, 8));
    cx.read(|cx| {
        assert_eq!(
            controller.read(cx).run_result().map(|r| &r.run.id),
            Some(&run.id)
        )
    });
}

#[gpui_kit::test]
fn use_search_and_navigation_while_refresh_is_held_and_keep_only_latest_results(
    cx: &mut TestAppContext,
) {
    let p = Preview::open(1440., 940., cx);
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    let previous = current(&controller, cx);
    during_external(
        &controller,
        cx,
        "Discovery",
        0,
        |writer, scope, progress| writer.refresh(scope, progress),
        |_, cx| {
            p.update(cx, |window, cx| window.press("/", cx));
            p.update(cx, |window, cx| window.input("River", cx));
            p.check(cx, |_, cx| {
                assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), ["1000"]);
            });
            p.click("Favorites, 3", cx);
            p.click("All routes, 9", cx);
            p.check(cx, |window, cx| {
                let search = window.find("search");
                assert!(search.value().unwrap_or_default().is_empty());
                if search.focused() != Some(true) {
                    window.press("/", cx);
                }
                window.input("Lakeside", cx);
            });
            p.check(cx, |_, cx| {
                assert!(controller.read(cx).busy);
                assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), [LAKESIDE]);
            });
        },
    );
    assert!(!Arc::ptr_eq(&previous, &current(&controller, cx)));
    p.check(cx, |_, cx| {
        assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), [LAKESIDE])
    });
}

#[gpui_kit::test]
fn withdrawal_invalidates_preview_and_works_on_both_sides_of_handoff(cx: &mut TestAppContext) {
    for (phase, sent) in [("Checking both tracks", false), ("Removal sent", true)] {
        let p = Preview::open(1440., 940., cx);
        let controller = cx.read(|cx| p.view.read(cx).controller.clone());
        controller.update(cx, |state, cx| {
            state.save_preferences(
                |p| (p.titles, p.descriptions, p.stops) = (false, false, false),
                cx,
            );
        });
        let saved = current(&controller, cx);
        assert!(saved.history.is_empty() && !saved.policy.enabled && !saved.schedule.enabled);
        let grant = preview(&controller, cx, Intent::Grant);
        let allowed = submit(&controller, cx, grant);
        assert!(allowed.policy.enabled && allowed.history.is_empty());
        let stale = preview(
            &controller,
            cx,
            Intent::Remove {
                copy: "994".into(),
                keeper: "1000".into(),
            },
        );
        controller.update(cx, |state, cx| {
            state.revoke(cx);
            state.confirm(stale, cx);
            assert!(state.revoking && state.pending.is_none());
        });
        let withdrawn = current(&controller, cx);
        assert!(!withdrawn.policy.enabled && withdrawn.history.is_empty());
        assert_eq!(withdrawn.inventory.routes, saved.inventory.routes);
        let grant = preview(&controller, cx, Intent::Grant);
        let launch = submit(&controller, cx, grant);
        let activity = during_external(
            &controller,
            cx,
            phase,
            0,
            |writer, scope, progress| writer.auto(scope, progress),
            |_, cx| {
                p.check(cx, |window, cx| window.click("withdraw", cx));
                p.check(cx, |window, _| {
                    assert!(window.try_find("withdraw").is_none())
                });
                cx.read(|cx| {
                    let state = controller.read(cx);
                    assert!(state.busy && !state.revoking && state.error.is_none());
                    assert!(!state.deletion_enabled());
                    let live = read(state.desktop.as_ref().unwrap()).unwrap();
                    assert!(!live.policy.enabled && live.policy.revision > launch.policy.revision);
                });
            },
        );
        let mut expected = saved.inventory.routes.clone();
        if sent {
            expected.retain(|route| route.id != "994");
        }
        assert_eq!(activity.deleted, usize::from(sent));
        for _ in 0..2 {
            controller.update(cx, |state, cx| state.resolve(&activity.id, false, cx));
            let checked = current(&controller, cx);
            assert!(!checked.policy.enabled);
            assert_eq!(checked.inventory.routes, expected);
            assert_eq!(checked.history.len(), 1);
            assert_eq!(checked.history[0].id, activity.id);
            assert_eq!(checked.history[0].deleted, usize::from(sent));
        }
    }
}

#[gpui_kit::test]
fn update_binds_the_selected_ids_and_ignores_duplicate_permission(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let grant = preview(&controller, cx, Intent::Grant);
    let initial = submit(&controller, cx, grant);
    controller.update(cx, |v, cx| {
        v.update_routes(
            routesmith_application::RouteUpdate {
                all_active: false,
                ids: ["1000".into()].into(),
                fields: [false, true, false],
                automatic: true,
            },
            cx,
        )
    });
    let after = current(&controller, cx);
    let run = &after.history[0];
    assert_eq!((&*run.source, run.checked, run.deleted), ("Update", 1, 0));
    assert!(after.policy.enabled);
    assert_eq!(after.inventory.routes.len(), initial.inventory.routes.len());
    assert!(
        run.changes
            .iter()
            .all(|c| c.id == "1000" && c.field == "description")
    );
}

#[gpui_kit::test]
fn switch_disconnect_and_reconnect_never_transfer_state(cx: &mut TestAppContext) {
    let c = ready(cx);
    let initial = current(&c, cx);
    let old = preview(&c, cx, Intent::Grant);
    c.update(cx, |v, cx| {
        v.connect("invalid".into(), "fixture".into(), cx)
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let v = c.read(cx);
        assert!(v.error.is_some() && v.pending.is_none());
        assert_eq!(v.snapshot().unwrap().account, initial.account);
    });
    c.update(cx, |v, cx| {
        v.connect("alternate".into(), "fixture".into(), cx)
    });
    let second = current(&c, cx);
    assert_ne!(second.account, initial.account);
    c.update(cx, |v, cx| v.confirm(old, cx));
    assert!(!current(&c, cx).policy.enabled);
    c.update(cx, Controller::disconnect);
    cx.run_until_parked();
    cx.read(|cx| assert!(c.read(cx).signed_out()));
    c.update(cx, |v, cx| v.connect("sample".into(), "fixture".into(), cx));
    let back = current(&c, cx);
    assert_eq!(back.account, initial.account);
    assert!(!back.schedule.enabled && !back.policy.enabled);
}

#[gpui_kit::test]
fn multi_tag_write_is_atomic_and_rejects_stale_membership(cx: &mut TestAppContext) {
    let c = ready(cx);
    let app = cx.read(|cx| c.read(cx).desktop.clone().unwrap());
    let before = current(&c, cx);
    let edit = Edit::Tags {
        ids: vec!["1000".into(), LAKESIDE.into()],
        changes: [("scenic".into(), true), ("coffee".into(), false)].into(),
    };
    app.edit(
        &scope(&before),
        Edit::Favorite {
            id: LAKESIDE.into(),
            value: true,
        },
    )
    .unwrap();
    let changed = app.snapshot().unwrap().unwrap();
    assert!(app.edit_with_undo(&scope(&before), edit.clone()).is_err());
    assert!(
        app.edit_with_undo(
            &scope(&changed),
            Edit::Tags {
                ids: vec!["1000".into()],
                changes: [("scenic".into(), false), ("missing".into(), false)].into()
            }
        )
        .is_err()
    );
    let db = std::fs::read_dir(&before.data)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".organization.sqlite"))
        .unwrap();
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_tags BEFORE UPDATE ON records BEGIN SELECT RAISE(ABORT, 'fixture tag failure'); END;").unwrap();
    let fresh = app.snapshot().unwrap().unwrap();
    assert_eq!(fresh.organization, changed.organization);
    assert!(app.edit_with_undo(&scope(&fresh), edit.clone()).is_err());
    assert_eq!(
        app.reopen().snapshot().unwrap().unwrap().organization,
        changed.organization
    );
    conn.execute_batch("DROP TRIGGER reject_tags").unwrap();
    let receipt = app
        .edit_with_undo(&scope(&app.snapshot().unwrap().unwrap()), edit)
        .unwrap();
    let saved = app.snapshot().unwrap().unwrap();
    assert_ne!(saved.organization, changed.organization);
    app.undo_edit(&scope(&saved), receipt).unwrap();
    assert_eq!(
        app.snapshot().unwrap().unwrap().organization,
        changed.organization
    );
}

#[gpui_kit::test]
fn undo_restores_mixed_assignments_once_and_rejects_a_changed_library(cx: &mut TestAppContext) {
    let c = ready(cx);
    let initial = current(&c, cx);
    let ids = vec!["1000".to_owned(), LAKESIDE.to_owned()];
    let change = Edit::Move { ids, folder: None };
    c.update(cx, |v, cx| v.organize(change.clone(), cx));
    let moved = current(&c, cx);
    assert_ne!(moved.organization, initial.organization);
    c.update(cx, |v, cx| v.undo_local(cx));
    assert_eq!(current(&c, cx).organization, initial.organization);
    c.update(cx, |v, cx| {
        assert!(v.undo.is_none());
        v.organize(change, cx);
    });
    let moved = current(&c, cx);
    let (desktop, change) = c.update(cx, |v, _| {
        (v.desktop.clone().unwrap(), v.undo.take().unwrap())
    });
    desktop
        .edit(
            &scope(&moved),
            Edit::Favorite {
                id: LAKESIDE.into(),
                value: true,
            },
        )
        .unwrap();
    let later = desktop.snapshot().unwrap().unwrap();
    assert!(desktop.undo_edit(&scope(&later), *change.receipt).is_err());
    assert_eq!(
        desktop.snapshot().unwrap().unwrap().organization,
        later.organization
    );
}

#[gpui_kit::test]
fn bulk_actions_backup_replace_and_gpx_are_scoped(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let backup = temp.path().join("organization.json");
    let c = ready(cx);
    let initial = current(&c, cx);
    let ids = vec!["1000".to_owned(), LAKESIDE.to_owned()];
    let edit = |cx: &mut TestAppContext, edit| {
        c.update(cx, |v, cx| v.organize(edit, cx));
        current(&c, cx)
    };
    let named = edit(
        cx,
        Edit::Create {
            name: "Weekend".into(),
            kind: Kind::Tag,
            query: None,
        },
    );
    let tag = named
        .organization
        .collections
        .iter()
        .find(|t| t.name == "Weekend")
        .unwrap()
        .id
        .clone();
    edit(
        cx,
        Edit::Tag {
            ids: ids.clone(),
            tag: tag.clone(),
            add: true,
        },
    );
    let archived = edit(
        cx,
        Edit::Archive {
            ids: ids.clone(),
            value: true,
        },
    );
    assert_eq!(archived.inventory.routes, initial.inventory.routes);
    assert!(
        ids.iter()
            .all(|id| archived.organization.assignments[id].archived
                && archived.organization.assignments[id].tags.contains(&tag))
    );
    let output = backup.clone();
    c.update(cx, |s, cx| s.write(cx, move |d, s| d.backup(s, &output)));
    current(&c, cx);
    assert!(
        !std::fs::read_to_string(&backup)
            .unwrap()
            .contains("password")
    );
    let active = edit(
        cx,
        Edit::Archive {
            ids: ids.clone(),
            value: false,
        },
    );
    let replace = Intent::Replace(backup);
    let cancel = preview(&c, cx, replace.clone());
    c.update(cx, |s, cx| s.cancel(cancel, cx));
    assert_eq!(current(&c, cx).organization, active.organization);
    let replace = preview(&c, cx, replace);
    assert_eq!(submit(&c, cx, replace).organization, archived.organization);
    let export = |cx: &mut TestAppContext| {
        let choose = preview(&c, cx, Intent::ChooseFolder(ids.clone()));
        let original = c.update(cx, |v, _| {
            assert!(v.choose_folder(choose));
            v.choosing.as_ref().unwrap().message.clone()
        });
        let id = preview(&c, cx, Intent::Export(ids.clone(), temp.path().into()));
        cx.read(|cx| assert_eq!(c.read(cx).pending.as_ref().unwrap().message, original));
        id
    };
    let cancel = export(cx);
    c.update(cx, |s, cx| s.cancel(cancel, cx));
    assert_eq!(temp.path().read_dir().unwrap().count(), 1);
    let first = export(cx);
    let after = submit(&c, cx, first);
    assert_eq!(after.inventory.routes, initial.inventory.routes);
    let paths = temp
        .path()
        .read_dir()
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().unwrap() == "gpx")
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 2);
    let saved = paths
        .iter()
        .map(|p| std::fs::read(p).unwrap())
        .collect::<Vec<_>>();
    let second = export(cx);
    cx.read(|cx| assert!(c.read(cx).pending.as_ref().unwrap().name_conflict));
    submit(&c, cx, second);
    assert_eq!(temp.path().read_dir().unwrap().count(), 5);
    for (path, bytes) in paths.iter().zip(saved) {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        assert!(std::fs::read_to_string(path).unwrap().contains("<trkpt"));
    }
}

#[gpui_kit::test]
fn schedule_and_cache_actions_preserve_unrelated_state(cx: &mut TestAppContext) {
    let c = ready(cx);
    let initial = current(&c, cx);
    c.update(cx, |v, cx| {
        v.save_preferences(
            |p| {
                p.notifications = false;
                p.time = "16:20".into();
                p.view = "map".into();
            },
            cx,
        )
    });
    let saved = current(&c, cx);
    assert!(!saved.schedule.enabled && saved.history.is_empty());
    c.update(cx, |v, cx| v.write(cx, |d, s| d.schedule(s, true)));
    let enabled = current(&c, cx);
    assert!(enabled.schedule.enabled);
    assert_eq!(enabled.schedule.time.as_deref(), Some("16:20"));
    c.update(cx, |v, cx| v.write(cx, |d, s| d.schedule(s, false)));
    assert!(!current(&c, cx).schedule.enabled);
    c.update(cx, |v, cx| v.write(cx, |d, s| d.clear(s)));
    let cleared = current(&c, cx);
    assert_eq!(cleared.organization, initial.organization);
    assert_eq!(cleared.preferences, saved.preferences);
    assert!(cleared.inventory.routes.is_empty());
    c.update(cx, Controller::refresh);
    assert_eq!(current(&c, cx).inventory.routes, initial.inventory.routes);
}
