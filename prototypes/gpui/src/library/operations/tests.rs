use super::*;
use crate::tests::Preview;
use gpui_kit::{TestAppContext, test::TestWindowExt};
use routesmith_application::Snapshot;

fn click(p: &Preview, id: &'static str, cx: &mut TestAppContext) {
    p.check(cx, |w, cx| w.click(id, cx));
}

fn snapshot(p: &Preview, cx: &TestAppContext) -> Arc<Snapshot> {
    cx.read(|cx| {
        let c = p.view.read(cx).controller.read(cx);
        assert!(c.error.is_none(), "{:?}", c.error);
        assert!(!c.busy);
        c.snapshot().unwrap().clone()
    })
}

fn river(s: &Snapshot) -> &routesmith_domain::Route {
    s.inventory.routes.iter().find(|r| r.id == "1000").unwrap()
}

fn favorite(s: &Snapshot) -> bool {
    s.organization
        .assignments
        .get("997")
        .is_some_and(|a| a.favorite)
}

#[gpui_kit::test]
fn nine_step_offline_workflow(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let before = snapshot(&p, cx);
    p.check(cx, |_, cx| {
        let data = p.view.read(cx).results.as_ref().unwrap();
        assert_eq!(data.index.shelf("all").count, 9);
        assert_eq!(data.index.shelf("archive").count, 2);
    });
    assert!(!favorite(&before));
    click(&p, "favorite-997", cx);
    assert!(favorite(&snapshot(&p, cx)));
    click(&p, "refresh", cx);
    assert!(favorite(&snapshot(&p, cx)));
    for id in ["select-all", "update", "submit-update"] {
        click(&p, id, cx);
    }
    let analyzed = snapshot(&p, cx);
    assert_eq!(analyzed.history[0].source, "Analysis");
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).review.len(), 8);
        assert_eq!(
            w.find("review-route").label(),
            Some("River meadows · Route 1000")
        );
    });
    for id in ["review-description", "review-stop", "review-apply"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let c = p.view.read(cx).controller.read(cx);
        assert_eq!(
            c.pending.as_ref().unwrap().intent,
            Intent::Edit {
                id: "1000".into(),
                fields: vec!["title".into()],
                alternate: false,
            }
        );
        assert!(
            w.find("change-details")
                .label()
                .unwrap()
                .contains("River meadows")
        );
        w.click("confirm-change", cx);
    });
    let edited = snapshot(&p, cx);
    let run = &edited.history[0];
    assert_eq!(edited.history.len(), 2);
    assert_eq!(run.source, "Review");
    assert_eq!((run.updated, run.changes.len()), (1, 1));
    let change = &run.changes[0];
    assert_eq!(
        (&*change.id, &*change.field, &*change.status),
        ("1000", "title", "applied")
    );
    assert_eq!(change.before, river(&before).title);
    assert_ne!(change.before, change.after);
    assert_eq!(
        change.after,
        analyzed.suggestions["1000"].title.as_deref().unwrap()
    );
    // Compare every track point, stop, planner fingerprint and unrelated field.
    let mut expected = before.inventory.routes.clone();
    let route = expected.iter_mut().find(|r| r.id == "1000").unwrap();
    route.title.clone_from(&change.after);
    route.revision.clone_from(&river(&edited).revision);
    assert_eq!(edited.inventory.routes, expected);

    p.click("History", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find(format!("run-{}", run.id)).focused(), Some(true))
    });
    click(&p, "restore", cx);
    p.check(cx, |w, cx| {
        let c = p.view.read(cx).controller.read(cx);
        let preview = c.pending.as_ref().unwrap();
        assert_eq!(preview.title, "Restore 1 field on 1 route?");
        assert_eq!(
            preview.intent,
            Intent::Restore {
                run: run.id.clone(),
                ids: vec!["1000".into()],
                fields: vec!["title".into()]
            }
        );
        let details = w.find("change-details");
        let text = details.label().unwrap();
        assert!(text.contains(&run.id) && text.contains(&edited.account));
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        w.click("confirm-change", cx);
    });
    let restored = snapshot(&p, cx);
    assert_eq!(restored.history.len(), 3);
    let restore = &restored.history[0];
    assert_eq!(
        (&*restore.source, restore.updated, restore.changes.len()),
        ("Restore", 1, 1)
    );
    assert_eq!(restore.changes[0].status, "applied");
    p.check(cx, |w, _| {
        assert_eq!(w.find(format!("run-{}", restore.id)).focused(), Some(true))
    });
    let mut expected = before.inventory.routes.clone();
    expected
        .iter_mut()
        .find(|r| r.id == "1000")
        .unwrap()
        .revision
        .clone_from(&river(&restored).revision);
    assert_eq!(restored.inventory.routes, expected);
    p.click("Library", cx);
    p.click("History", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("run-id").label(), Some(restore.id.as_str()));
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, |c, cx| c.reopen(cx));
    });
    let reopened = snapshot(&p, cx);
    assert!(favorite(&reopened));
    assert_eq!(reopened.inventory.routes, expected);
    assert_eq!(reopened.history.len(), 3);
    assert_eq!(reopened.history[0].id, restore.id);
    assert_eq!(reopened.history[0].parent.as_ref(), Some(&run.id));
    cx.update(|cx| set_text_scale(1.5, cx));
    p.check(cx, |w, _| {
        let source = w.find("source-run").bounds();
        assert!(
            source.right() <= w.find("footer").bounds().right(),
            "{source:?}"
        );
    });
    click(&p, "source-run", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("run-id").label(), Some(run.id.as_str()))
    });
    p.click("Library", cx);
    for id in ["update", "submit-update"] {
        click(&p, id, cx);
    }
    let protected = snapshot(&p, cx);
    assert!(protected.suggestions["1000"].protection.is_some());
    assert_eq!(protected.inventory.routes, expected);
}

#[gpui_kit::test]
fn update_prompts_once_and_never_uses_daily_deletion_permission(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    click(&p, "Settings", cx);
    click(&p, "update-preferences", cx);
    p.scroll_updates(cx);
    for id in ["grant", "cancel-change"] {
        click(&p, id, cx);
    }
    assert!(!snapshot(&p, cx).policy.enabled);
    for id in [
        "grant",
        "confirm-change",
        "Library",
        "select-all",
        "update",
        "update-auto",
        "cancel-update",
    ] {
        click(&p, id, cx);
    }
    let before = snapshot(&p, cx);
    assert!(before.policy.enabled && before.history.is_empty());
    click(&p, "update", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("submit-update").label(), Some("Review 9 routes"));
        assert_eq!(w.find("cancel-update").focused(), Some(true));
    });
    for id in [
        "update-auto",
        "update-title",
        "update-description",
        "update-stops",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    let after = snapshot(&p, cx);
    let run = &after.history[0];
    assert_eq!(
        (
            run.checked,
            run.pairs,
            run.requests,
            run.updated,
            run.deleted
        ),
        (9, 1, 0, 0, 0)
    );
    assert_eq!(after.inventory.routes, before.inventory.routes);
    assert_eq!(after.preferences, before.preferences);
    for id in ["update", "update-auto", "submit-update"] {
        click(&p, id, cx);
    }
    let done = snapshot(&p, cx);
    assert!(done.policy.enabled && done.history[0].updated > 0);
    assert_eq!(done.history[0].deleted, 0);
    assert!(done.inventory.routes.iter().any(|r| r.id == "994"));
    click(&p, "Settings", cx);
    p.scroll_updates(cx);
    click(&p, "withdraw", cx);
    assert!(!snapshot(&p, cx).policy.enabled);
}

#[gpui_kit::test]
fn an_interrupted_run_opens_in_history_and_check_status_only_reads_back(cx: &mut TestAppContext) {
    // This exercises the actual window commands. The separate engine harness
    // also verifies provider send counts and fresh-process recovery.
    for (boundary, updated, status) in [("Pending", 0, "unchanged"), ("Applied", 1, "completed")] {
        let p = Preview::open(1440., 940., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        p.click("Settings", cx);
        p.click("Update preferences", cx);
        p.click("Route titles", cx);
        p.click("Stops", cx);
        click(&p, "save-settings", cx);
        let start = snapshot(&p, cx);
        assert!(
            start.synthetic && std::path::Path::new(&start.data).starts_with(std::env::temp_dir())
        );
        let path = std::fs::read_dir(&start.data)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|f| f.to_string_lossy().ends_with(".journal.sqlite"))
            .unwrap();
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute_batch(&format!(
            "CREATE TRIGGER interrupt BEFORE UPDATE ON records
             WHEN EXISTS (SELECT 1 FROM json_each(CAST(NEW.data AS TEXT), '$.ops')
                          WHERE json_extract(value, '$.state') = '{boundary}')
             BEGIN SELECT RAISE(ABORT, 'fixture journal write interrupted'); END;"
        ))
        .unwrap();
        // Installing the trigger changes the store stamp. Acquire fresh
        // authority first, exactly as the production observer would.
        p.update(cx, |_, cx| {
            p.view
                .read(cx)
                .controller
                .clone()
                .update(cx, Controller::reopen)
        });
        for id in [
            "Library",
            "select-all",
            "update",
            "update-auto",
            "submit-update",
        ] {
            click(&p, id, cx);
        }
        db.execute_batch("DROP TRIGGER interrupt").unwrap();
        drop(db);
        let interrupted = snapshot(&p, cx);
        let run = &interrupted.history[0];
        assert_eq!(run.status, "unresolved");
        p.update(cx, |_, cx| {
            p.view
                .read(cx)
                .controller
                .clone()
                .update(cx, Controller::reopen)
        });
        click(&p, "open-run", cx);
        p.check(cx, |w, cx| {
            assert_eq!(w.find("run-id").label(), Some(run.id.as_str()));
            w.click("check-status", cx);
        });
        let checked = snapshot(&p, cx);
        assert_eq!(checked.history.len(), 1);
        let after = &checked.history[0];
        assert_eq!(after.id, run.id);
        assert_eq!(after.status, status);
        assert_eq!(after.updated, updated);
        assert_eq!(
            after
                .changes
                .iter()
                .filter(|c| c.status == "applied")
                .count(),
            updated
        );
        if updated == 1 {
            click(&p, "restore", cx);
            p.check(cx, |w, cx| {
                assert_eq!(w.find("cancel-change").focused(), Some(true));
                w.press("escape", cx);
            });
            p.check(cx, |w, cx| {
                assert_eq!(w.find("restore").focused(), Some(true));
                assert!(p.view.read(cx).controller.read(cx).pending.is_none());
            });
            assert_eq!(snapshot(&p, cx).version, checked.version);
        }
    }
}

#[gpui_kit::test]
fn compact_history_and_library_actions_fit_the_smallest_window(cx: &mut TestAppContext) {
    for (width, height, scale) in [
        (860., 560., 1.),
        (1024., 720., 1.),
        (1200., 720., 1.),
        (860., 560., 1.5),
        (1024., 720., 1.5),
        (1200., 720., 1.5),
    ] {
        let p = Preview::open(width, height, cx);
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            set_text_scale(scale, cx);
        });
        for id in ["select-all", "update", "submit-update"] {
            click(&p, id, cx);
        }
        click(&p, "back-map", cx);
        click(&p, "clear-selection", cx);
        p.check(cx, |w, _| {
            assert!(w.find("review").bounds().right() <= w.find("footer").bounds().right())
        });
        p.click("Select all matching routes", cx);
        p.check(cx, |w, _| {
            let footer = w.find("footer").bounds();
            let status = w.find("status").bounds();
            assert!(
                status.top() >= footer.top() && status.bottom() <= footer.bottom(),
                "{status:?} {footer:?}"
            );
            let actions = w.find("organize").bounds();
            assert!(actions.right() <= footer.right() && actions.left() >= status.right());
            assert!(
                w.find("update").bounds().right() <= footer.right()
                    && w.try_find("review").is_none()
            );
        });
        if width < 1200. {
            p.click("Browse", cx);
        }
        p.click("History", cx);
        p.check(cx, |w, _| {
            assert!(w.find("run-id").visible());
            assert_eq!(w.find("footer").bounds().bottom(), px(height));
        });
    }
}

#[gpui_kit::test]
fn one_route_review_never_inherits_cached_fields_or_other_routes(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "select-all",
        "update",
        "submit-update",
        "back-map",
        "clear-selection",
        "select-1000",
        "update",
        "update-title",
        "update-stops",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert_eq!(w.find("queue").label(), Some("Selected · 1 of 1"));
        assert!(w.try_find("review-title").is_none() && w.try_find("review-stop").is_none());
        assert_eq!(w.find("review-description").checked(), Some(true));
        assert_eq!(p.view.read(cx).review.len(), 1);
    });
    let checked = snapshot(&p, cx);
    assert_eq!(
        (checked.history[0].checked, checked.history[0].updated),
        (1, 0)
    );
    for id in ["review-apply", "confirm-change"] {
        click(&p, id, cx);
    }
    let done = snapshot(&p, cx);
    assert_eq!(done.history[0].changes.len(), 1);
    let change = &done.history[0].changes[0];
    assert_eq!((&*change.id, &*change.field), ("1000", "description"));
}

#[gpui_kit::test]
fn filtered_select_all_uses_saved_defaults_without_expanding_the_scope(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "Settings",
        "update-preferences",
        "Apply automatically",
        "Route titles",
        "save-settings",
        "Library",
    ] {
        click(&p, id, cx);
    }
    let saved = snapshot(&p, cx);
    assert!(
        saved.preferences.automatic_updates
            && !saved.preferences.titles
            && saved.history.is_empty()
    );
    p.click("Gravel under 50 km, 2", cx);
    for id in ["select-all", "Grid", "update"] {
        click(&p, id, cx);
    }
    let selected = cx.read(|cx| p.view.read(cx).selection.ids().clone());
    assert_eq!(selected.len(), 2);
    p.check(cx, |w, _| {
        assert_eq!(w.find("submit-update").label(), Some("Update 2 routes"));
        assert_eq!(w.find("update-title").checked(), Some(false));
    });
    click(&p, "update-stops", cx);
    click(&p, "submit-update", cx);
    let done = snapshot(&p, cx);
    assert_eq!(done.preferences, saved.preferences);
    let run = &done.history[0];
    assert_eq!((run.checked, run.deleted), (2, 0));
    assert!(
        run.changes
            .iter()
            .all(|c| selected.contains(&c.id) && c.field == "description")
    );
    for r in &saved.inventory.routes {
        if !selected.contains(&r.id) {
            assert!(done.inventory.routes.contains(r));
        }
    }
}

#[gpui_kit::test]
fn changed_selection_cannot_confirm_the_open_update(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-997", "update"] {
        click(&p, id, cx);
    }
    p.view.update(cx, |v, cx| {
        v.selection.clear();
        cx.notify();
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("submit-update").disabled(), Some(true));
        w.press("escape", cx);
    });
    assert!(snapshot(&p, cx).history.is_empty());
}
