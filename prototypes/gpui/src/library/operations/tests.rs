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
    click(&p, "analyze", cx);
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
    click(&p, "analyze", cx);
    let protected = snapshot(&p, cx);
    assert!(protected.suggestions["1000"].protection.is_some());
    assert_eq!(protected.inventory.routes, expected);
}

#[gpui_kit::test]
fn full_auto_requires_separate_permission_and_an_explicit_run(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Full Auto", cx);
    for label in ["Route titles", "Descriptions", "Stops"] {
        p.click(label, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("auto-run").disabled(), Some(true))
    });
    click(&p, "save-settings", cx);
    let prefs = snapshot(&p, cx);
    assert!(
        !prefs.preferences.titles && !prefs.preferences.descriptions && !prefs.preferences.stops
    );
    assert!(prefs.history.is_empty() && !prefs.policy.enabled);
    p.check(cx, |w, _| {
        assert_eq!(w.find("auto-run").disabled(), Some(true))
    });
    click(&p, "grant", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        w.press("escape", cx);
    });
    assert!(!snapshot(&p, cx).policy.enabled);
    p.check(cx, |w, _| assert_eq!(w.find("grant").focused(), Some(true)));
    for id in ["grant", "confirm-change"] {
        click(&p, id, cx);
    }
    let grant = snapshot(&p, cx);
    assert!(grant.history.is_empty() && grant.policy.enabled);
    for id in ["auto-run", "cancel-change", "withdraw"] {
        click(&p, id, cx);
    }
    let withdrawn = snapshot(&p, cx);
    assert!(withdrawn.history.is_empty() && !withdrawn.policy.enabled);
    assert!(withdrawn.policy.revision > grant.policy.revision);
    for id in ["grant", "confirm-change", "auto-run", "confirm-change"] {
        click(&p, id, cx);
    }
    let done = snapshot(&p, cx);
    assert_eq!(done.history.len(), 1);
    let run = &done.history[0];
    assert_eq!(
        (&*run.source, run.deleted, run.updated),
        ("Full Auto", 1, 0)
    );
    assert!(done.inventory.routes.iter().all(|r| r.id != "994"));
    assert_eq!(river(&done), river(&prefs));
}

#[gpui_kit::test]
fn an_interrupted_run_opens_in_history_and_check_status_only_reads_back(cx: &mut TestAppContext) {
    // This exercises the actual window commands. The separate engine harness
    // also verifies provider send counts and fresh-process recovery.
    for (boundary, updated, status) in [("Pending", 0, "unchanged"), ("Applied", 1, "completed")] {
        let p = Preview::open(1440., 940., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        p.click("Full Auto", cx);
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
        click(&p, "auto-run", cx);
        let _ = snapshot(&p, cx);
        click(&p, "confirm-change", cx);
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
        click(&p, "analyze", cx);
        click(&p, "back-map", cx);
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
            assert!(w.try_find("analyze").is_none() && w.try_find("review").is_none());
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
