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
fn keyboard_interaction_budget_from_ready_controls(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let activate = |id: &'static str, cx: &mut TestAppContext| {
        for tabs in 0..96 {
            let mut focused = false;
            p.check(cx, |w, cx| {
                focused = w.find(id).focused() == Some(true);
                w.press(if focused { "space" } else { "tab" }, cx);
            });
            if focused {
                eprintln!("{id}: {tabs} navigation tabs, one activation");
                return;
            }
        }
        panic!("keyboard could not reach {id}");
    };
    p.check(cx, |w, _| assert!(w.try_find("sheet-heading").is_none()));
    let before = snapshot(&p, cx);
    activate("refresh", cx);
    assert!(!Arc::ptr_eq(&before, &snapshot(&p, cx)));
    activate("favorite-997", cx);
    assert_ne!(favorite(&before), favorite(&snapshot(&p, cx)));
    activate("duplicates", cx);
    p.check(cx, |w, cx| {
        assert!(w.find("pair-summary").visible() && w.find("comparison-details").visible());
        w.press("escape", cx);
    });
    activate("update-all", cx);
    activate("submit-update", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("batch-rows").focused(), Some(true));
        w.press(
            if cfg!(target_os = "macos") {
                "cmd-enter"
            } else {
                "ctrl-enter"
            },
            cx,
        );
    });
    let s = snapshot(&p, cx);
    assert_eq!(s.history.len(), 2);
    assert_eq!((s.history[0].updated, s.history[0].changes.len()), (5, 10));
    p.check(cx, |w, _| assert!(w.try_find("sheet-heading").is_none()));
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
    click(&p, "batch-inspect-0", cx);
    let analyzed = snapshot(&p, cx);
    assert_eq!(analyzed.history[0].source, "Analysis");
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).review.len(), 8);
        assert_eq!(
            w.find("review-route").label(),
            Some("River meadows · Route 1000")
        );
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("review-title").checked(), Some(false))
    });
    for id in ["review-title", "review-description", "review-stop"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("review-apply").label(),
            Some("Save & next · 1 edit · Route 1000 · Offline sample")
        );
        w.click("review-apply", cx);
    });
    p.check(cx, |w, cx| {
        assert!(w.try_find("confirm-change").is_none());
        assert_eq!(p.view.read(cx).review.route.as_deref(), Some("999"));
        assert_eq!(w.find("queue").focused(), Some(true));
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

    click(&p, "result-history", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find(format!("run-{}", run.id)).focused(), Some(true));
        assert!(w.try_find("restore-scope").is_none());
        assert!(w.find("back-library").visible());
        assert!(w.find("restore").visible());
        assert!(w.find("history-compare").visible());
    });
    click(&p, "show-changes", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("restore-scope").label(),
            Some("Restore 1 field on 1 route")
        );
        assert_eq!(
            w.find("Route · 1000").label(),
            Some("River meadows · Route 1000")
        );
    });
    click(&p, "Field · title", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("restore-scope").label(),
            Some("Choose fields and routes to restore")
        );
        assert!(w.try_find("restore").is_none());
        assert_eq!(
            w.find("status").label(),
            Some("Select at least one route and field to restore.")
        );
    });
    click(&p, "Field · title", cx);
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
    p.check(cx, |w, _| {
        assert!(w.try_find("sheet-heading").is_none());
        assert!(
            w.find("result-status")
                .label()
                .unwrap()
                .contains("restored")
        );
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
        assert_eq!(w.find(format!("run-{}", restore.id)).focused(), Some(true));
        assert_eq!(
            w.find("status").label(),
            Some("Route IDs, tracks and visibility stayed the same.")
        );
        assert!(w.find("source-run").visible());
    });
    let mut expected = before.inventory.routes.clone();
    expected
        .iter_mut()
        .find(|r| r.id == "1000")
        .unwrap()
        .revision
        .clone_from(&river(&restored).revision);
    assert_eq!(restored.inventory.routes, expected);
    p.click("All routes, 9", cx);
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
    p.click("All routes, 9", cx);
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
        "shelf-all",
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
        assert_eq!(
            w.find("submit-update").label(),
            Some("Find improvements 9 routes · Offline sample")
        );
        assert_eq!(w.find("cancel-update").focused(), Some(true));
    });
    for id in [
        "update-auto",
        "update-title",
        "update-description",
        "update-stops",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("update-review").disabled(), Some(true));
        assert_eq!(w.find("update-auto").disabled(), Some(true));
        assert_eq!(
            w.find("submit-update").label(),
            Some("Check 9 routes · Offline sample")
        );
    });
    click(&p, "submit-update", cx);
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
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("result-status").label(),
            Some("Route check complete · 9 checked")
        )
    });
    assert_eq!(after.inventory.routes, before.inventory.routes);
    assert_eq!(after.preferences, before.preferences);
    for id in ["update-all", "update-auto", "submit-update"] {
        click(&p, id, cx);
    }
    let done = snapshot(&p, cx);
    assert!(done.policy.enabled && done.history[0].updated > 1);
    assert_eq!(done.history[0].deleted, 0);
    click(&p, "result-history", cx);
    p.check(cx, |w, _| {
        assert!(w.try_find("restore").is_none());
        assert_eq!(
            w.find("show-changes").label(),
            Some("Choose what to restore")
        );
        assert_eq!(
            w.find("back-library").bounds().right(),
            w.find("footer").bounds().right()
        );
    });
    click(&p, "show-changes", cx);
    p.check(cx, |w, _| assert!(w.find("restore").visible()));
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
            "shelf-all",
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
        p.check(cx, |w, _| {
            assert!(w.try_find("dismiss-activity").is_none());
            assert!(
                w.find("activity")
                    .label()
                    .unwrap()
                    .contains("needs verification")
            );
        });
        click(&p, "open-run", cx);
        p.check(cx, |w, cx| {
            assert_eq!(w.find("run-id").label(), Some(run.id.as_str()));
            assert!(w.find("verify-now").visible());
            w.click("verify-now", cx);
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
            click(&p, "show-changes", cx);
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
        click(&p, "batch-back", cx);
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
            let actions = w.find("selection-actions").bounds();
            assert!(
                actions.left() >= status.right()
                    && actions.right() <= w.find("update").bounds().left()
            );
            assert!(actions.top() >= footer.top() && actions.bottom() <= footer.bottom());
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
fn inline_receipt_preserves_focus_and_keyboard_details(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt;
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    for id in [
        "select-all",
        "update",
        "update-title",
        "update-description",
        "update-stops",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    let assert_result = |w: &Window| {
        assert!(w.try_find("sheet-heading").is_none());
        assert_eq!(
            w.find_all_by_role(gpui_kit::Role::Status)
                .iter()
                .filter(|n| n.label() == Some("Route check complete · 9 checked"))
                .count(),
            1
        );
        assert!(w.find("result-history").bounds().right() <= px(1024.));
        assert!(w.find("result-details").bounds().bottom() <= px(720.));
    };
    p.check(cx, |w, cx| {
        assert_result(w);
        assert!(p.view.read(cx).ops.update.is_focused(w));
    });
    cx.dispatcher
        .advance_clock(std::time::Duration::from_secs(60));
    p.check(cx, |w, _| assert_result(w));
    for _ in 0..50 {
        let mut reached = false;
        p.check(cx, |w, cx| {
            reached = w.find("result-details").focused() == Some(true);
            w.press(if reached { "enter" } else { "tab" }, cx);
        });
        if reached {
            break;
        }
    }
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("Route check complete")
        );
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_result(w);
        assert_eq!(w.find("result-details").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn history_explains_a_checks_only_update(cx: &mut TestAppContext) {
    checks_only(cx, false);
}

#[gpui_kit::test]
fn checks_only_overrides_automatic_default(cx: &mut TestAppContext) {
    checks_only(cx, true);
}

fn checks_only(cx: &mut TestAppContext, automatic: bool) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.update(cx, |_, cx| {
        p.view.read(cx).controller.clone().update(cx, |c, cx| {
            c.save_preferences(|prefs| prefs.automatic_updates = automatic, cx)
        })
    });
    for id in [
        "select-all",
        "update",
        "update-title",
        "update-description",
        "update-stops",
        "submit-update",
        "result-history",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let s = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        let run = &s.history[0];
        assert_eq!(s.preferences.automatic_updates, automatic);
        assert_eq!((run.requests, run.updated, run.deleted), (0, 0, 0));
        assert_eq!(
            w.find("status").label(),
            Some("No changes were sent to Komoot.")
        );
        assert!(w.try_find("restore").is_none());
    });
}

#[gpui_kit::test]
fn one_route_review_never_inherits_cached_fields_or_other_routes(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "select-all",
        "update",
        "submit-update",
        "batch-back",
        "clear-selection",
        "select-1000",
        "update",
        "update-title",
        "update-stops",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    click(&p, "batch-inspect-0", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("queue").label(), Some("Selected · 1 of 1"));
        assert!(w.try_find("review-next").is_none());
        assert_eq!(
            w.find("review-skip").bounds().size.height,
            gpui_kit::px(48.)
        );
        assert!(w.try_find("review-title").is_none() && w.try_find("review-stop").is_none());
        assert!(w.try_find("review-alternate").is_none());
        assert_eq!(w.find("review-description").checked(), Some(true));
        assert_eq!(p.view.read(cx).review.len(), 1);
    });
    let checked = snapshot(&p, cx);
    assert_eq!(
        (checked.history[0].checked, checked.history[0].updated),
        (1, 0)
    );
    click(&p, "review-apply", cx);
    p.check(cx, |w, _| {
        assert!(w.try_find("sheet-heading").is_none());
        assert_eq!(
            w.find("result-status").label(),
            Some("Changes verified in offline sample · 1 description")
        )
    });
    let done = snapshot(&p, cx);
    assert_eq!(done.history[0].changes.len(), 1);
    let change = &done.history[0].changes[0];
    assert_eq!((&*change.id, &*change.field), ("1000", "description"));
}

#[gpui_kit::test]
fn all_active_is_deliberate_preserves_filters_and_never_selects(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("No folder, 2", cx);
    click(&p, "Grid", cx);
    let visible = cx.read(|cx| p.view.read(cx).ids().map(str::to_owned).collect::<Vec<_>>());
    assert_eq!(visible.len(), 2);
    click(&p, "update-all", cx);
    p.check(cx, |w, _| {
        let scope = w.find("update-scope");
        let label = scope.label().unwrap();
        assert!(
            label.contains("All 9 active routes")
                && label.contains("outside this filter")
                && label.contains("Archive excluded")
        );
    });
    click(&p, "cancel-update", cx);
    assert!(snapshot(&p, cx).history.is_empty());
    for id in ["update-all", "submit-update"] {
        click(&p, id, cx);
    }
    let after = snapshot(&p, cx);
    assert_eq!((after.history[0].checked, after.history[0].updated), (9, 0));
    click(&p, "batch-back", cx);
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert!(v.grid && v.selection.ids().is_empty());
        assert_eq!(v.ids().collect::<Vec<_>>(), visible);
        w.click("select-all", cx);
    });
    p.check(cx, |w, _| assert!(w.try_find("update-all").is_none()));
    click(&p, "shelf-archive", cx);
    p.check(cx, |w, _| {
        assert!(w.try_find("update-all").is_none() && w.try_find("update").is_none())
    });
}

#[test]
fn drift_explains_additions_and_equal_count_changes_by_id() {
    let app = routesmith_application::Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let s = app.snapshot().unwrap().unwrap();
    app.refresh(
        &routesmith_application::Scope {
            account: s.account,
            version: s.version,
        },
        |_| {},
    )
    .unwrap();
    let make = |count| {
        let mut s = app.snapshot().unwrap().unwrap();
        let route = s.inventory.routes.remove(0);
        s.inventory.routes = (0..count)
            .map(|i| {
                let mut r = route.clone();
                r.id = (2000 + i).to_string();
                r
            })
            .collect();
        s
    };
    let before = make(248);
    let mut after = make(251);
    let diff = update::scope_diff(&before, &after);
    assert!(diff.contains("248 → 251") && diff.contains("Added (3)") && diff.contains("2250"));
    after.inventory.routes.truncate(248);
    after.inventory.routes[0].id = "3000".into();
    after.inventory.routes[1].revision = "second".into();
    let diff = update::scope_diff(&before, &after);
    for expected in [
        "248 → 248",
        "Added (1)",
        "Removed (1)",
        "Changed (1)",
        "3000",
        "2000",
        "2001",
    ] {
        assert!(diff.contains(expected));
    }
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
        "shelf-all",
    ] {
        click(&p, id, cx);
    }
    let saved = snapshot(&p, cx);
    assert!(
        saved.preferences.automatic_updates
            && !saved.preferences.titles
            && saved.history.is_empty()
    );
    p.click("No folder, 2", cx);
    for id in ["select-all", "Grid", "update"] {
        click(&p, id, cx);
    }
    let selected = cx.read(|cx| p.view.read(cx).selection.ids().clone());
    assert_eq!(selected.len(), 2);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("submit-update").label(),
            Some("Update 2 routes · Offline sample")
        );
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
        assert!(w.try_find("submit-update").is_none());
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("Review your selection")
        );
        w.click("recheck-selection", cx);
    });
    assert!(snapshot(&p, cx).history.is_empty());
}

#[gpui_kit::test]
fn successive_results_replace_the_receipt_not_recovery_or_attention(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    let mut s = snapshot(&p, cx);
    for (id, status) in [
        ("partial", "completed"),
        ("halted", "stopped"),
        ("clean", "unchanged"),
        ("pending", "unresolved"),
    ] {
        let run = routesmith_application::Run {
            id: id.into(),
            source: "Review".into(),
            status: status.into(),
            checked: 3,
            deferred: usize::from(id == "partial"),
            message: "Check this saved field".into(),
            ..Default::default()
        };
        p.view.update(cx, |v, _| {
            v.ops.receipt = Some(feedback::Receipt::update(&run, false))
        });
        let mut next = cx
            .read(|cx| controller.read(cx).review_source().unwrap())
            .snapshot()
            .unwrap()
            .unwrap();
        next.history = s.history.clone();
        next.history.insert(0, run);
        s = Arc::new(next);
        controller.update(cx, |c, cx| {
            c.index = Some(Arc::new(crate::model::LibraryIndex::new(s.clone())));
            c.record_run(id.into());
            cx.notify();
        });
        p.check(cx, |w, _| {
            assert_eq!(w.try_find("result-status").is_some(), id != "pending");
            assert!(w.try_find("sheet-heading").is_none());
            if id == "clean" {
                let earlier = w.find("attention-results").bounds();
                assert!(w.find("result-history").bounds().right() <= earlier.left());
                assert!(earlier.right() <= w.find("result-strip").bounds().right());
                assert!(
                    w.find("result-strip").bounds().bottom() <= w.find("footer").bounds().top()
                );
            }
            if matches!(id, "clean" | "pending") {
                assert_eq!(
                    w.find("attention-results").label(),
                    Some(if id == "clean" {
                        "2 earlier runs need attention"
                    } else {
                        "2 runs need attention"
                    })
                );
            }
        });
    }
    click(&p, "attention-results", cx);
    p.check(cx, |w, _| {
        assert!(w.find("attention-run-0").visible());
        assert!(w.find("attention-run-1").visible());
    });
    click(&p, "clear-attention", cx);
    p.check(cx, |w, _| {
        assert!(w.try_find("attention-results").is_none());
        assert!(w.find("open-run").visible());
        assert!(w.try_find("dismiss-activity").is_none());
    });
}

#[gpui_kit::test]
fn progress_cannot_outlive_a_short_job(cx: &mut TestAppContext) {
    use std::time::Duration;
    let p = Preview::open(1024., 720., cx);
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    for ms in [199, 200, 201] {
        controller.update(cx, |c, cx| {
            c.busy = true;
            c.progress = Some(routesmith_application::Progress {
                account: c.snapshot().unwrap().account.clone(),
                job: format!("job-{ms}"),
                sequence: 1,
                completed: 1,
                total: 4,
                finished: false,
                failed: false,
                phase: "Discovery".into(),
                verified: 0,
                review: None,
            });
            cx.notify();
        });
        p.check(cx, |w, _| {
            assert!(w.find("stop").visible());
            assert!(w.try_find("activity-progress").is_none());
        });
        cx.dispatcher.advance_clock(Duration::from_millis(ms));
        if ms != 200 {
            cx.run_until_parked();
            p.check(cx, |w, _| {
                assert_eq!(w.try_find("activity-progress").is_some(), ms > 200)
            });
        }
        controller.update(cx, |c, cx| {
            c.busy = false;
            c.progress = None;
            cx.notify();
        });
        cx.dispatcher.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        p.check(cx, |w, _| assert!(w.try_find("activity-card").is_none()));
    }
}

#[gpui_kit::test]
fn progress_follows_the_job_not_the_workspace(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    let account = snapshot(&p, cx).account.clone();
    controller.update(cx, |c, cx| {
        c.busy = true;
        c.progress = Some(routesmith_application::Progress {
            account: account.clone(),
            job: "review-A".into(),
            sequence: 1,
            completed: 3,
            total: 10,
            verified: 2,
            review: Some(routesmith_application::ReviewProgress {
                verified: 2,
                waiting: 7,
                in_flight: 1,
                ..Default::default()
            }),
            finished: false,
            failed: false,
            phase: "Saving".into(),
        });
        cx.notify();
    });
    click(&p, "view-progress", cx);
    for id in ["History", "Settings", "shelf-all"] {
        click(&p, id, cx);
        p.check(cx, |w, cx| {
            let details = w.find("progress-details");
            let info = details.label().unwrap();
            assert!(info.contains(&account) && info.contains("2 verified"));
            assert!(
                info.contains("Stop prevents new submissions")
                    && info.contains("still need verification")
            );
            assert!(w.find("stop").visible());
            assert_eq!(
                controller.read(cx).progress.as_ref().unwrap().job,
                "review-A"
            );
        });
    }
    click(&p, "view-progress", cx);
    p.check(cx, |w, cx| {
        w.press("/", cx);
        w.input("River", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.find("route-1000").visible());
        assert!(w.try_find("route-999").is_none());
    });
    click(&p, "view-progress", cx);
    controller.update(cx, |c, cx| {
        c.progress.as_mut().unwrap().job = "review-B".into();
        cx.notify();
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("progress-details").is_none());
        assert_eq!(w.find("activity").label(), Some("Working…"));
    });
    controller.update(cx, |c, cx| {
        c.busy = false;
        c.progress = None;
        cx.notify();
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("activity-card").is_none());
        assert!(w.try_find("route-999").is_none());
    });
}

#[gpui_kit::test]
fn progress_floats_without_moving_content_or_taking_focus(cx: &mut TestAppContext) {
    for (width, height, scale) in [(1440., 940., 1.), (860., 560., 1.5)] {
        let p = Preview::open(width, height, cx);
        cx.update(|cx| set_text_scale(scale, cx));
        let controller = cx.read(|cx| p.view.read(cx).controller.clone());
        let mut before = None;
        p.check(cx, |w, cx| {
            w.press("/", cx);
            before = Some(w.find("cover").bounds());
        });
        controller.update(cx, |c, cx| {
            c.busy = true;
            c.progress = Some(routesmith_application::Progress {
                account: "test".into(),
                job: "sync".into(),
                sequence: 1,
                completed: 2,
                total: 71,
                finished: false,
                failed: false,
                phase: "Updating routes".into(),
                verified: 1,
                review: None,
            });
            cx.notify();
        });
        p.check(cx, |w, _| {
            assert!(w.find("stop").visible());
            assert!(w.try_find("activity-progress").is_none());
        });
        cx.dispatcher
            .advance_clock(std::time::Duration::from_millis(200));
        cx.run_until_parked();
        p.check(cx, |w, _| {
            let cover = w.find("cover").bounds();
            assert_eq!(Some(cover), before);
            assert_eq!(w.find("search").focused(), Some(true));
            let card = w.find("activity-card").bounds();
            assert!(card.bottom() <= cover.bottom());
            let progress = w.find("activity-progress").bounds();
            let expected = (f32::from(card.size.width) - 34.) * 2. / 71.;
            assert!((f32::from(progress.size.width) - expected).abs() < 1.);
            assert!(progress.bottom() <= w.find("stop").bounds().top());
            let heading = w.find("heading").bounds();
            let totals = w.find("totals").bounds();
            assert!(
                card.left() >= heading.right(),
                "{width} {card:?} {heading:?} {totals:?}"
            );
            assert!(card.bottom() <= totals.top() || card.left() >= totals.right());
            assert!(w.find("stop").bounds().right() <= card.right());
            if let Some(menu) = w.try_find("browse") {
                assert!(card.right() <= menu.bounds().left());
            }
        });
        controller.update(cx, |c, cx| {
            let progress = c.progress.as_mut().unwrap();
            progress.phase = "Discovery".into();
            progress.verified = 0;
            cx.notify();
        });
        p.check(cx, |w, _| {
            let status = w.find("activity");
            let activity = status.label().unwrap();
            assert!(activity.starts_with("Checking library") && activity.ends_with("2 of 71"));
        });
        controller.update(cx, |c, cx| {
            c.busy = false;
            c.progress = None;
            cx.notify();
        });
        p.check(cx, |w, _| {
            assert!(w.try_find("activity-card").is_none());
            assert_eq!(Some(w.find("cover").bounds()), before);
        });
    }
}

#[gpui_kit::test]
fn update_rechecks_komoot_after_failed_refresh_without_a_separate_retry(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    controller.update(cx, |c, _| c.fail_next_refresh());
    for id in ["refresh", "dismiss", "select-1000"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert!(w.try_find("retry").is_none());
        assert_eq!(w.find("status").label(), Some("Offline · 1 selected"));
    });
    for id in [
        "update",
        "update-title",
        "update-stops",
        "submit-update",
        "batch-inspect-0",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert!(p.view.read(cx).ops.refresh_error.is_none());
        assert_eq!(
            w.find("review-apply").label(),
            Some("Save changes · 1 edit · Route 1000 · Offline sample")
        );
    });
    click(&p, "review-apply", cx);
    let done = snapshot(&p, cx);
    assert_eq!(done.history.len(), 2);
    assert_eq!(done.history[0].updated, 1);
    assert_eq!(done.history[0].changes[0].field, "description");
}

#[gpui_kit::test]
fn changed_route_reopens_choices_without_replaying_update(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    click(&p, "select-1000", cx);
    let request = routesmith_application::RouteUpdate {
        all_active: false,
        ids: ["1000".into()].into(),
        fields: [false, true, false],
        automatic: true,
    };
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            v.open_update(
                Some((request, routesmith_application::UPDATE_CHANGED.into())),
                w,
                cx,
            )
        });
    });
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("update-intro").label(),
            Some(routesmith_application::UPDATE_CHANGED)
        );
        assert_eq!(w.find("update-title").checked(), Some(false));
        assert_eq!(w.find("update-description").checked(), Some(true));
        assert_eq!(w.find("update-stops").checked(), Some(false));
        assert_eq!(
            w.find("submit-update").label(),
            Some("Update 1 route · Offline sample")
        );
    });
    assert!(snapshot(&p, cx).history.is_empty());
    click(&p, "submit-update", cx);
    let done = snapshot(&p, cx);
    assert_eq!(done.history.len(), 1);
    assert_eq!(done.history[0].updated, 1);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("result-status").label(),
            Some("Updated 1 route · 1 checked")
        )
    });
}

#[gpui_kit::test]
fn automatic_update_explains_a_previous_restore(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let before = snapshot(&p, cx);
    for id in [
        "select-1000",
        "update",
        "update-auto",
        "update-title",
        "update-stops",
        "submit-update",
        "result-history",
        "show-changes",
        "restore",
        "confirm-change",
        "back-library",
        "select-1000",
        "update",
        "update-auto",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    let after = snapshot(&p, cx);
    assert_eq!(river(&before).description, river(&after).description);
    assert_eq!(after.history[2].updated, 1);
    assert_eq!(after.history[1].source, "Restore");
    let run = &after.history[0];
    assert_eq!(
        (run.checked, run.updated, run.deferred, run.requests),
        (1, 0, 0, 0)
    );
    assert!(
        run.message
            .contains("A restore paused description and stop edits")
    );
    assert!(run.message.contains("Review before applying"));
    click(&p, "result-details", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("Kept existing values")
        );
        assert_eq!(w.find("update-reasons").label(), Some(run.message.as_str()));
    });
}

#[gpui_kit::test]
fn deferred_update_explains_what_was_left_unchanged(cx: &mut TestAppContext) {
    let p = Preview::open(860., 560., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    let reason =
        "Title · Final review scored 73/100 (minimum 80). Too generic to distinguish this route.";
    let run = routesmith_application::Run {
        id: "test-title".into(),
        status: "completed".into(),
        source: "Analysis".into(),
        checked: 1,
        deferred: 1,
        requests: 3,
        gaps: [("1000".into(), vec![reason.into()])].into(),
        ..Default::default()
    };
    let app = routesmith_application::Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let mut data = app.snapshot().unwrap().unwrap();
    data.history.insert(0, run.clone());
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    controller.update(cx, |c, cx| {
        c.index = Some(Arc::new(crate::model::LibraryIndex::new(Arc::new(data))));
        cx.notify();
    });
    cx.run_until_parked();
    p.update(cx, |w, cx| {
        p.view
            .update(cx, |v, cx| v.update_result(&run, false, w, cx))
    });
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("No verified edits available")
        );
        assert_eq!(w.find("update-reasons").label(), Some(reason));
        assert!(
            w.find("update-summary")
                .label()
                .unwrap()
                .contains("3 AI requests")
        );
        assert!(w.try_find("review-apply").is_none());
        assert!(w.find("result-done").bounds().bottom() <= w.viewport_size().height);
        w.click("details-history", cx);
    });
    p.check(cx, |w, cx| {
        assert!(
            w.find("history-reasons-1000")
                .label()
                .unwrap()
                .contains(reason)
        );
        w.click("run-test-title", cx);
    });
    p.check(cx, |w, _| {
        assert!(
            w.find("detail-reasons-1000")
                .label()
                .unwrap()
                .contains(reason)
        );
    });
}

#[gpui_kit::test]
fn known_missing_key_can_cancel_or_check_once_without_changing_defaults(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    c.update(cx, |v, _| v.remember_ai(true));
    c.update(cx, |v, cx| {
        v.save_preferences(|prefs| prefs.ai = "https://example.org/v1".into(), cx)
    });
    cx.run_until_parked();
    cx.read(|cx| assert!(c.read(cx).needs_ai_key()));
    let before = snapshot(&p, cx);
    click(&p, "update-all", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("submit-update").disabled(), Some(true))
    });
    click(&p, "update-key", cx);
    p.check(cx, |w, cx| w.press("escape", cx));
    assert!(snapshot(&p, cx).history.is_empty());
    for id in [
        "update-all",
        "skip-titles",
        "update-description",
        "update-stops",
        "submit-update",
    ] {
        click(&p, id, cx);
    }
    let after = snapshot(&p, cx);
    assert_eq!(after.history.len(), 1);
    assert_eq!(
        (
            after.history[0].checked,
            after.history[0].updated,
            after.history[0].requests
        ),
        (9, 0, 0)
    );
    assert_eq!(before.preferences, after.preferences);
    assert!(!after.policy.enabled && !after.schedule.enabled);
}

#[gpui_kit::test]
fn unavailable_ai_can_return_to_the_same_selection_without_retrying(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    click(&p, "select-1000", cx);
    let initial = snapshot(&p, cx);
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            v.provider_issue(
                "Set up an AI key for this destination in Connections before analyzing titles."
                    .into(),
                routesmith_application::RouteUpdate {
                    all_active: false,
                    ids: ["1000".into()].into(),
                    fields: [true, true, false],
                    automatic: false,
                },
                w,
                cx,
            )
        });
    });
    click(&p, "change-update-options", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("update-title").checked(), Some(false));
        assert_eq!(w.find("update-description").checked(), Some(true));
        assert_eq!(w.find("update-stops").checked(), Some(false));
        assert_eq!(
            w.find("submit-update").label(),
            Some("Find improvements 1 route · Offline sample")
        );
    });
    assert_eq!(snapshot(&p, cx).version, initial.version);
    click(&p, "submit-update", cx);
    click(&p, "batch-inspect-0", cx);
    let done = snapshot(&p, cx);
    assert_eq!(done.preferences, initial.preferences);
    assert_eq!(
        (
            done.history.len(),
            done.history[0].checked,
            done.history[0].requests,
            done.history[0].updated
        ),
        (1, 1, 0, 0)
    );
    p.check(cx, |w, _| {
        assert_eq!(w.find("review-description").checked(), Some(true))
    });
}
