use super::*;
use crate::tests::Preview;
use gpui_kit::{ScrollDelta, TestAppContext, point, test::TestWindowExt};
use routesmith_application::{Desktop, Scope};

fn analyzed() -> Desktop {
    let app = Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let scope = || {
        let s = app.snapshot().unwrap().unwrap();
        Scope {
            account: s.account,
            version: s.version,
        }
    };
    app.refresh(&scope(), |_| {}).unwrap();
    app.analyze(&scope(), |_| {}).unwrap();
    app
}

#[test]
fn verified_revision_retains_exclusions_not_personal_authority() {
    let app = analyzed();
    let before = Arc::new(app.snapshot().unwrap().unwrap());
    let mut review = Review::default();
    review.reconcile(&before);
    let r = &before.inventory.routes[0];
    let q = &before.suggestions[&r.id];
    assert!(Choices::personal(r, q));
    review.change(r, q, |c| c.selected = [false, true, false]);
    let scope = Scope {
        account: before.account.clone(),
        version: before.version.clone(),
    };
    let plan = app
        .prepare_review(scope.clone(), None, review.request(&before, Some(0), false))
        .unwrap();
    let token = app.publish_review(plan).unwrap().token;
    app.confirm(&scope, &token, None).unwrap();
    review.change(r, q, |c| c.selected[0] = true);
    let after = Arc::new(app.snapshot().unwrap().unwrap());
    let current = after
        .inventory
        .routes
        .iter()
        .find(|row| row.id == r.id)
        .unwrap();
    assert_ne!(current.revision, r.revision);
    review.rebase_verified(&after, &after.history[0]);
    review.reconcile(&after);
    let suggestion = &after.suggestions[&r.id];
    assert!(Choices::defaults(current, suggestion).selected[2]);
    assert_eq!(review.raw(current, suggestion).selected, [false; 3]);
}

#[test]
fn expiry_drops_only_expired_draft_fields() {
    let app = analyzed();
    let before = Arc::new(app.snapshot().unwrap().unwrap());
    let mut review = Review::default();
    review.reconcile(&before);
    let route = &before.inventory.routes[0];
    let proposal = &before.suggestions[&route.id];
    assert!(review.can_compare_titles(route, proposal));
    review.route = Some(route.id.clone());
    review.title_only = true;
    review.drafts.insert(
        route.id.clone(),
        Draft {
            original: route.title.clone(),
            revision: route.revision.clone(),
            suggestion: proposal.clone(),
            choices: Choices {
                selected: [true, false, true],
                alternate: true,
            },
        },
    );
    let mut after = app.snapshot().unwrap().unwrap();
    let q = after.suggestions.get_mut(&route.id).unwrap();
    q.title = None;
    q.alternate = None;
    let after = Arc::new(after);
    review.reconcile(&after);
    let choices = review.choices(route, &after.suggestions[&route.id]);
    assert_eq!(choices.fields(), ["stops"]);
    assert!(!choices.alternate);
    assert!(!review.title_only);
}

#[test]
fn drafts_follow_identity_across_reordering_and_expire_on_changed_evidence() {
    let app = analyzed();
    let snapshot = Arc::new(app.snapshot().unwrap().unwrap());
    let original = &snapshot.inventory.routes[0];
    let proposal = &snapshot.suggestions[&original.id];
    let mut partial = Choices::available(original, proposal);
    assert_eq!(partial.fields(), ["title", "description", "stops"]);
    partial.selected[1..].fill(false);
    assert_eq!(partial.fields(), ["title"]);
    for change in [
        "account",
        "route",
        "revision",
        "original",
        "reason",
        "waypoint",
        "alternate",
        "archive",
    ] {
        let mut review = Review::default();
        review.reconcile(&snapshot);
        assert_eq!(
            review
                .queue
                .iter()
                .map(|&i| snapshot.inventory.routes[i].id.as_str())
                .collect::<Vec<_>>(),
            ["1000", "999", "998", "997", "996", "995", "994", "993"]
        );
        assert_eq!(review.pair_count(), 1);
        review.drafts.insert(
            original.id.clone(),
            Draft {
                original: original.title.clone(),
                revision: original.revision.clone(),
                suggestion: proposal.clone(),
                choices: partial,
            },
        );
        let mut reordered = app.snapshot().unwrap().unwrap();
        reordered.inventory.routes.swap(0, 1);
        reordered.version.push('X');
        review.reconcile(&Arc::new(reordered));
        assert_eq!(review.choices(original, proposal), partial);
        let mut changed = app.snapshot().unwrap().unwrap();
        let r = &mut changed.inventory.routes[0];
        let q = changed.suggestions.get_mut(&original.id).unwrap();
        match change {
            "account" => changed.account.push('X'),
            "route" => r.id.push('X'),
            "revision" => r.revision.push('X'),
            "original" => r.title.push('X'),
            "reason" => q.reason.push('X'),
            "waypoint" => q.waypoint.as_mut().unwrap().lat += 0.0001,
            "alternate" => q.alternate = Some("Different".into()),
            _ => {
                changed
                    .organization
                    .assignments
                    .get_mut(&original.id)
                    .unwrap()
                    .archived = true
            }
        }
        review.reconcile(&Arc::new(changed));
        assert!(review.drafts.is_empty(), "retained obsolete {change}");
        review.reconcile(&snapshot);
        assert_eq!(
            review.choices(original, proposal).selected,
            [false, true, true]
        );
    }
}

#[test]
fn masks_and_mixed_actions_never_invent_personal_opt_ins() {
    use routesmith_domain::policy::Ownership;
    let mut s = analyzed().snapshot().unwrap().unwrap();
    let mut r = s.inventory.routes[0].clone();
    let mut q = s.suggestions[&r.id].clone();
    q.ownership = Some(Ownership::Managed);
    q.stop = None;
    q.waypoint = None;
    s.suggestions.clear();
    s.pairs.clear();
    s.inventory.routes.clear();
    s.organization.assignments.clear();
    for i in 0..32 {
        r.id = (2000 + i).to_string();
        s.inventory.routes.push(r.clone());
        s.suggestions.insert(r.id.clone(), q.clone());
    }
    let s = Arc::new(s);
    let mut review = Review::default();
    review.reconcile(&s);
    review.toggle_category(&s, 1);
    review.toggle_route(&r, &q);
    let ready = review.request(&s, None, false);
    assert_eq!(ready.len(), 31);
    assert!(
        ready
            .iter()
            .all(|c| c.fields == [true, false, false] && c.id != r.id)
    );
    review.toggle_category(&s, 1);
    assert_eq!(review.category_counts(&s), [(31, 31), (31, 31), (0, 0)]);
    review.toggle_route(&r, &q);
    review.change(&r, &q, |c| c.selected[0] = false);
    assert_eq!(review.category_counts(&s)[0], (31, 32));
    review.toggle_category(&s, 0);
    assert_eq!(review.category_counts(&s)[0], (32, 32));
    review.change(&r, &q, |c| c.selected[0] = false);
    review.toggle_route(&r, &q);
    assert_eq!(review.choices(&r, &q).selected, [true, true, false]);
    let app = analyzed();
    let s = Arc::new(app.snapshot().unwrap().unwrap());
    let r = &s.inventory.routes[0];
    let q = &s.suggestions[&r.id];
    let mut review = Review::default();
    review.reconcile(&s);
    review.set_all(&s, true);
    assert!(!review.choices(r, q).selected[0]);
    review.change(r, q, |c| c.selected[0] = true);
    review.set_all(&s, true);
    assert!(review.request(&s, Some(0), true)[0].personal.is_some());
    review.change(r, q, |c| c.alternate = true);
    assert!(review.request(&s, Some(0), true).is_empty());
    review.change(r, q, |c| c.selected[0] = true);
    review.set_all(&s, false);
    assert!(review.request(&s, None, false).is_empty());
    review.set_all(&s, true);
    assert!(!review.choices(r, q).selected[0]);
    let mut blank = r.clone();
    blank.title.clear();
    assert!(Choices::defaults(&blank, q).selected[0]);
    for owner in [None, Some(Ownership::Manual), Some(Ownership::Restored)] {
        let mut protected = q.clone();
        protected.ownership = owner;
        assert!(!Choices::available(&blank, &protected).selected[0]);
    }
}

#[test]
fn protected_or_unchanged_fields_are_excluded_independently() {
    let r = Route {
        title: "Keep".into(),
        ..Default::default()
    };
    let mut s = Suggestion {
        title: Some("Other".into()),
        protection: Some("Restored".into()),
        description: Some("Available".into()),
        stop: Some("No location".into()),
        ..Default::default()
    };
    assert_eq!(Choices::available(&r, &s).fields(), ["description"]);
    s.protection = None;
    s.title = Some(" Keep ".into());
    s.description = Some(String::new());
    assert!(Choices::available(&r, &s).fields().is_empty());
}

fn click(p: &Preview, id: &'static str, cx: &mut TestAppContext) {
    p.check(cx, |w, cx| {
        assert!(w.find(id).visible(), "{id} not visible");
        w.click(id, cx);
    });
}

fn policy_visible(w: &Window) {
    assert!(w.try_find("full-compare").is_none());
    assert!(
        w.find("pair-policy")
            .label()
            .unwrap()
            .contains("Automatic deletion")
    );
    assert!(w.find("defer-pair").visible());
    assert!(w.find("review-removal").visible());
}

#[gpui_kit::test]
fn partial_review_survives_queue_and_both_comparisons_and_cancel(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    // Include both the lost-favorite and automatic deletion warnings. The
    // standard short message fits without scrolling. No Auto job is run.
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    c.update(cx, |c, cx| c.favorite("994", cx));
    cx.run_until_parked();
    let grant = c.update(cx, |c, cx| c.prepare(Intent::Grant, cx).unwrap());
    cx.run_until_parked();
    c.update(cx, |c, cx| c.confirm(grant, cx));
    cx.run_until_parked();
    for id in ["select-all", "update", "submit-update", "batch-inspect-0"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert!(
            v.controller.read(cx).error.is_none(),
            "{:?}",
            v.controller.read(cx).error
        );
        assert_eq!(v.review.len(), 8);
        assert_eq!(w.find("queue").label(), Some("Selected · 1 of 8"));
        assert_eq!(
            w.find("review-route").label(),
            Some("River meadows · Route 1000")
        );
        assert_eq!(w.find("review-title").checked(), Some(false));
        assert!(w.find("suggested-stop").visible());
    });
    for id in [
        "review-title",
        "review-description",
        "review-stop",
        "review-next",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").label(), Some("Selected · 2 of 8"))
    });
    click(&p, "review-previous", cx);
    let partial = |cx: &mut TestAppContext| {
        p.check(cx, |w, _| {
            assert_eq!(w.find("review-title").checked(), Some(true));
            assert_eq!(w.find("review-description").checked(), Some(false));
            assert_eq!(w.find("review-stop").checked(), Some(false));
            assert_eq!(
                w.find("review-status").label(),
                Some("1 of 3 selected · This route only")
            );
        })
    };
    partial(cx);
    click(&p, "quick-compare", cx);
    p.check(cx, |w, cx| {
        policy_visible(w);
        assert_eq!(
            w.find("quick-keeper").label(),
            Some("Keep · River meadows · Route 1000")
        );
        assert_eq!(
            w.find("quick-copy").label(),
            Some("Older copy · Meadows short list · Route 994")
        );
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("quick-compare").focused(), Some(true))
    });
    click(&p, "quick-compare", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("pair-summary").label(),
            Some("Exact pair 1 of 1 · Keep 1000 · Copy 994")
        )
    });
    click(&p, "review-removal", cx);
    p.check(cx, |w, cx| {
        let c = p.view.read(cx).controller.read(cx);
        assert!(c.error.is_none(), "{:?}", c.error);
        let warning_text = &c.pending.as_ref().unwrap().message;
        assert!(warning_text.contains("Favorite removed."));
        assert!(warning_text.contains("daily sync"));
        assert_eq!(
            c.pending.as_ref().unwrap().intent,
            Intent::Remove {
                copy: "994".into(),
                keeper: "1000".into()
            }
        );
        assert_eq!(w.find("loss-warning").label(), Some("Permanent removal"));
        assert_eq!(w.find("confirm-change").label(), Some("Delete older copy"));
        let warning = w.find("change-message").bounds();
        let cancel = w.find("cancel-change").bounds();
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        w.focus_prev(cx);
        w.render_frame(cx);
        assert_eq!(w.find("change-details").focused(), Some(true));
        w.press("end", cx);
        w.render_frame(cx);
        assert!(w.find("change-message").bounds().top() < warning.top());
        assert_eq!(w.find("cancel-change").bounds(), cancel);
        w.press("home", cx);
        w.render_frame(cx);
        assert_eq!(w.find("change-message").bounds().top(), warning.top());
        w.scroll(
            "change-details",
            ScrollDelta::Pixels(point(px(0.), px(-600.))),
            cx,
        );
        w.render_frame(cx);
        assert!(
            w.find("change-message").bounds().top() < warning.top(),
            "warning {warning:?} did not scroll inside {:?}",
            w.find("change-details").bounds()
        );
        assert_eq!(w.find("cancel-change").bounds(), cancel);
        w.click("cancel-change", cx);
    });
    c.update(cx, Controller::refresh);
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        let c = p.view.read(cx).controller.read(cx);
        assert!(c.pending.is_none());
        let s = c.snapshot().unwrap();
        for id in ["994", "1000"] {
            assert!(s.inventory.routes.iter().any(|r| r.id == id));
        }
        assert!(
            s.history
                .iter()
                .all(|run| run.deleted == 0 && run.updated == 0)
        );
        assert_eq!(w.find("review-removal").focused(), Some(true));
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("quick-compare").focused(), Some(true))
    });
    partial(cx);
    click(&p, "back-map", cx);
    click(&p, "batch-back", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("update").focused(), Some(true))
    });
    click(&p, "clear-selection", cx);
    click(&p, "review", cx);
    click(&p, "batch-inspect-0", cx);
    partial(cx);
}

#[gpui_kit::test]
fn batch_landing_shares_choices_and_saves_only_the_visible_decision(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    for id in ["select-all", "update", "submit-update"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert!(w.try_find("review-details").is_none());
        assert!(w.try_find("back-map").is_none());
        assert_eq!(w.find("batch-rows").focused(), Some(true));
        assert_eq!(
            w.find("batch-save").label(),
            Some("Save 10 edits to Komoot · 5 routes · Offline sample"),
            "{:?}",
            w.find("batch-status").label()
        );
        assert!(w.find("batch-save").bounds().right() <= px(1024.));
    });
    click(&p, "batch-clear", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-save").disabled(), Some(true))
    });
    click(&p, "batch-expand-0", cx);
    click(&p, "batch-field-0", cx);
    click(&p, "batch-inspect-0", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("review-title").checked(), Some(true));
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-field-0").checked(), Some(true))
    });
    click(&p, "batch-expand-0", cx);
    click(&p, "batch-route-1", cx);
    let before = cx.read(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .clone()
    });
    assert_eq!(before.history.len(), 1);
    click(&p, "batch-save", cx);
    p.check(cx, |w, cx| {
        assert!(w.try_find("confirm-change").is_none());
        let v = p.view.read(cx);
        let s = v.controller.read(cx).snapshot().unwrap();
        assert_eq!(s.history.len(), 2, "{:?}", v.controller.read(cx).error);
        let run = &s.history[0];
        assert_eq!((run.updated, run.deleted, run.requests), (2, 0, 0));
        assert!(run.changes.iter().all(|c| c.status == "applied"
            && ((c.id == "1000" && c.field == "title") || (c.id == "999" && c.field != "title"))));
        assert_eq!(v.selection.ids().len(), 7);
        assert!(w.find("result-history").visible());
    });
}

#[gpui_kit::test]
fn focused_batch_and_detail_keys_never_transfer_approval(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-all", "update", "submit-update"] {
        click(&p, id, cx);
    }
    let key = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    for k in ["down", "space", "up", "enter", "right"] {
        p.check(cx, |w, cx| w.press(k, cx));
    }
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).review.route.as_deref(), Some("999"));
        assert_eq!(w.find("review-apply").disabled(), Some(true));
        w.press(key, cx);
    });
    p.check(cx, |w, cx| w.press("left", cx));
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("review-apply").label(),
            Some("Save & next · 2 edits · Route 1000 · Offline sample")
        );
        w.press("escape", cx);
    });
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("batch-save").label(),
            Some("Save 8 edits to Komoot · 4 routes · Offline sample")
        );
        assert_eq!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .history
                .len(),
            1
        );
        w.press("enter", cx);
    });
    p.check(cx, |w, cx| w.press(key, cx));
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        let s = v.controller.read(cx).snapshot().unwrap();
        assert_eq!(s.history.len(), 2);
        assert_eq!(s.history[0].changes.len(), 2);
        assert!(s.history[0].changes.iter().all(|c| c.id == "1000"));
    });
}

#[gpui_kit::test]
fn text_input_map_and_queue_do_not_authorize_review(cx: &mut TestAppContext) {
    use gpui_kit::{Focusable, InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke};
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let key = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    for id in ["update-all", "submit-update", "batch-inspect-0"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let keystroke = Keystroke::parse_with_os(key, cx.platform_info().os).unwrap();
        w.dispatch_event(
            KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: true,
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    });
    p.check(cx, |w, cx| {
        let editor = p.view.read(cx).search.focus_handle(cx);
        w.focus(&editor, cx);
        w.press(key, cx);
    });
    click(&p, "expand", cx);
    p.check(cx, |w, cx| w.press(key, cx));
    click(&p, "expand", cx);
    click(&p, "queue", cx);
    p.check(cx, |w, cx| {
        assert!(w.find("close-queue").visible());
        w.press(key, cx);
    });
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert_eq!(v.controller.read(cx).snapshot().unwrap().history.len(), 1);
        assert_eq!(v.review.route.as_deref(), Some("1000"));
    });
}

#[gpui_kit::test]
fn held_shortcut_cannot_cross_the_842_edit_boundary(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke};
    let p = Preview::with_fixture(1440., 940., "review-421", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-all", "update", "submit-update"] {
        click(&p, id, cx);
    }
    let key = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    let send = |cx: &mut TestAppContext, held: Option<bool>| {
        p.check(cx, |w, cx| {
            let keystroke = Keystroke::parse_with_os(key, cx.platform_info().os).unwrap();
            if let Some(is_held) = held {
                w.dispatch_event(
                    KeyDownEvent {
                        keystroke,
                        is_held,
                        prefer_character_input: false,
                    }
                    .to_platform_input(),
                    cx,
                );
            } else {
                w.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
            }
        })
    };
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("batch-save").label(),
            Some("Save 842 edits to Komoot · 421 routes · Offline sample")
        )
    });
    send(cx, Some(false));
    click(&p, "batch-inspect-0", cx);
    send(cx, Some(true));
    send(cx, None);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("review-apply").label(),
            Some("Save & next · 2 edits · Route 700000 · Offline sample")
        )
    });
    send(cx, Some(false));
    click(&p, "back-map", cx);
    send(cx, None);
    send(cx, Some(false));
    p.check(cx, |w, cx| {
        let h = cx.focus_handle();
        w.focus(&h, cx);
    });
    send(cx, None);
    click(&p, "batch-clear", cx);
    p.check(cx, |w, cx| {
        w.focus(
            &p.view
                .read(cx)
                .review
                .origin
                .as_ref()
                .unwrap()
                .queue
                .clone(),
            cx,
        )
    });
    send(cx, Some(false));
    click(&p, "batch-all", cx);
    send(cx, Some(true));
    send(cx, None);
    click(&p, "batch-inspect-0", cx);
    p.check(cx, |w, cx| {
        assert_eq!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .history
                .len(),
            1
        );
        w.press(key, cx);
    });
    send(cx, Some(true));
    send(cx, None);
    p.check(cx, |_, cx| {
        let s = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        assert_eq!(s.history.len(), 2);
        assert_eq!((s.history[0].updated, s.history[0].changes.len()), (1, 2));
    });
}

#[gpui_kit::test]
fn exceptions_and_personal_only_fields_have_no_bulk_authority(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-995", "update", "submit-update"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-save").disabled(), Some(true));
        assert!(w.try_find("batch-route-0").is_none());
        assert_eq!(w.find("batch-issues").label(), Some("Needs attention · 1"));
    });
    for id in [
        "batch-issues",
        "back-map",
        "batch-back",
        "clear-selection",
        "select-1000",
        "update",
        "update-description",
        "update-stops",
        "submit-update",
        "batch-all",
        "batch-expand-0",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-category-0").disabled(), Some(true));
        assert!(w.try_find("batch-route-0").is_none());
        assert_eq!(w.find("batch-field-0").checked(), Some(false));
        assert_eq!(w.find("batch-save").disabled(), Some(true));
    });
    click(&p, "batch-field-0", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("batch-summary-0").label(),
            Some("1 edit · Replaces your title")
        );
        assert_eq!(
            w.find("batch-save").label(),
            Some("Save 1 edit to Komoot · 1 route · Offline sample")
        )
    });
    click(&p, "batch-inspect-0", cx);
    click(&p, "review-skip", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("batch-save").disabled(), Some(true));
        assert!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .history
                .iter()
                .all(|r| r.updated == 0)
        );
    });
}

#[gpui_kit::test]
#[ignore = "large release fixture with durable per-route verification"]
fn one_batch_activation_at_every_execution_size(cx: &mut TestAppContext) {
    use std::time::Duration;
    for (name, n) in [("review-1", 1), ("review-100", 100), ("review-1000", 1000)] {
        let p = Preview::with_fixture(1440., 940., name, cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        for id in [
            "update-all",
            "update-title",
            "update-stops",
            "submit-update",
        ] {
            click(&p, id, cx);
        }
        cx.dispatcher.advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        p.check(cx, |w, cx| {
            let button = w.find("batch-save");
            assert_ne!(
                button.disabled(),
                Some(true),
                "{name} {:?}",
                w.find("batch-status").label()
            );
            assert!(
                button
                    .label()
                    .unwrap()
                    .starts_with(&format!("Save {n} edit"))
            );
            assert!(w.try_find("review-details").is_none());
            w.click("batch-save", cx);
        });
        let mut run = String::new();
        p.check(cx, |w, cx| {
            let v = p.view.read(cx);
            let s = v.controller.read(cx).snapshot().unwrap();
            assert_eq!(s.history.len(), 2, "{name}");
            assert_eq!((s.history[0].updated, s.history[0].changes.len()), (n, n));
            assert_eq!(s.history[0].requests, 0);
            assert!(v.selection.ids().is_empty());
            assert!(w.try_find("sheet-heading").is_none());
            run = s.history[0].id.clone();
            w.click("result-history", cx);
        });
        p.check(cx, |w, _| {
            assert_eq!(w.find("run-id").label(), Some(run.as_str()))
        });
    }
}

#[gpui_kit::test]
fn final_save_does_not_open_an_unrelated_first_route(cx: &mut TestAppContext) {
    let p = Preview::with_fixture(1440., 940., "review-100", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "update-all",
        "update-title",
        "update-stops",
        "submit-update",
        "batch-inspect-0",
        "review-apply",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).review.route.as_deref(), Some("700001"));
        p.view
            .update(cx, |v, cx| v.show_entry(v.review.len() - 1, w, cx));
    });
    p.check(cx, |w, cx| {
        assert!(
            w.find("review-apply")
                .label()
                .unwrap()
                .starts_with("Save changes")
        );
        w.click("review-apply", cx);
    });
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert!(
            v.review.in_batch(),
            "route {:?}, queue {}",
            v.review.route,
            v.review.len()
        );
        assert_eq!(v.review.len(), 98);
        assert_eq!(v.controller.read(cx).snapshot().unwrap().history.len(), 3);
        assert!(w.find("result-history").visible());
    });
}

#[gpui_kit::test]
fn compact_queue_and_escape_keep_the_right_focus(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-all", "update", "submit-update", "batch-inspect-0"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert!(w.find("review-apply").bounds().right() <= px(1024.));
        let details = w.find("review-details").bounds();
        let stop = w.find("review-stop").bounds();
        assert!(
            stop.bottom() <= details.bottom(),
            "stop {stop:?} below {details:?}"
        );
        w.click("queue", cx);
    });
    p.check(cx, |w, cx| w.press("escape", cx));
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").focused(), Some(true));
        assert_eq!(
            w.find("review-route").label(),
            Some("River meadows · Route 1000")
        );
    });
}

#[gpui_kit::test]
fn large_text_review_scrolls_without_moving_actions(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    for id in ["select-all", "update", "submit-update", "batch-inspect-0"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let apply = w.find("review-apply").bounds();
        let details = w.find("review-details").bounds();
        assert!(details.bottom() <= apply.top());
        w.scroll(
            "review-details",
            ScrollDelta::Pixels(point(px(0.), px(-600.))),
            cx,
        );
        w.render_frame(cx);
        let stop = w.find("review-stop").bounds();
        assert!(stop.bottom() <= details.bottom() && stop.top() >= details.top());
        assert_eq!(w.find("review-apply").bounds(), apply);
    });
    click(&p, "quick-compare", cx);
    p.check(cx, |w, _| {
        policy_visible(w);
        assert!(w.find("defer-pair").bounds().bottom() <= px(720.));
    });
    p.check(cx, |w, _| {
        let badge = w.find("pair-position");
        assert_eq!(badge.label(), Some("Exact pair 1 of 1"));
        assert!(badge.bounds().right() <= w.find("browse").bounds().left());
        assert!(
            w.find("review-keeper").bounds().left() <= w.find("footer").bounds().left() + px(8.)
        );
    });
    click(&p, "review-removal", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        assert!(w.find("confirm-change").bounds().bottom() <= px(720.));
    });
}

#[gpui_kit::test]
fn compact_duplicate_entry_returns_to_list_and_its_button(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    click(&p, "browse", cx);
    click(&p, "duplicates", cx);
    p.check(cx, |w, _| policy_visible(w));
    click(&p, "defer-pair", cx);
    p.check(cx, |w, _| {
        assert!(w.find("list-area").visible());
        assert_eq!(w.find("browse").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn verified_title_links_to_the_exact_review_run_on_its_route_only(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "select-all",
        "update",
        "submit-update",
        "batch-inspect-0",
        "review-alternate",
        "review-title",
        "title-alternate",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("review-title").checked(), Some(false));
        assert_eq!(w.find("choose-title").disabled(), Some(true));
    });
    click(&p, "review-title", cx);
    click(&p, "choose-title", cx);
    p.check(cx, |_, cx| {
        let s = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        let changes = &s.history[0].changes;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].id, "1000");
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("sheet-heading").is_none());
        assert_eq!(
            w.find("result-status").label(),
            Some("Changes verified in offline sample · 1 title")
        );
    });
    let id = cx.read(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .run_result()
            .unwrap()
            .run
            .id
            .clone()
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("review-history").is_none());
        assert_eq!(w.find("result-history").label(), Some("View history"));
        assert_eq!(
            w.find("review-status").label(),
            Some("2 of 2 selected · This route only")
        );
    });
    click(&p, "review-next", cx);
    p.check(cx, |w, _| assert!(w.try_find("review-history").is_none()));
    // A later operation clears last_run. The link still belongs to this route.
    p.update(cx, |_, cx| {
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, Controller::reopen);
    });
    click(&p, "review-previous", cx);
    cx.update(|cx| set_text_scale(1.5, cx));
    cx.simulate_window_resize(p.handle.into(), gpui_kit::size(px(1024.), px(720.)));
    p.check(cx, |w, _| {
        let history = w.find("review-history").bounds();
        assert!(
            history.right() <= w.find("review-next").bounds().left(),
            "{history:?}"
        );
    });
    click(&p, "review-history", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("run-id").label(), Some(id.as_str()))
    });
}

#[gpui_kit::test]
fn notification_preserves_review_controls_and_keep_both_respects_permission(
    cx: &mut TestAppContext,
) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    let grant = c.update(cx, |c, cx| c.prepare(Intent::Grant, cx).unwrap());
    cx.run_until_parked();
    c.update(cx, |c, cx| c.confirm(grant, cx));
    cx.run_until_parked();
    for id in [
        "select-all",
        "update",
        "submit-update",
        "batch-inspect-0",
        "queue",
        "queue-1",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").label(), Some("Selected · 2 of 8"))
    });
    click(&p, "review-previous", cx);
    let mut map_before = None;
    p.check(cx, |w, _| map_before = Some(w.find("map").bounds()));
    c.update(cx, |c, cx| {
        c.error = Some("The route changed.".into());
        cx.notify();
    });
    cx.run_until_parked();
    let visible = |id: &'static str, cx: &mut TestAppContext| {
        p.check(cx, |w, _| {
            assert!(w.find("activity").visible());
            assert!(
                w.find(id).bounds().bottom() <= w.viewport_size().height,
                "{id}"
            );
        })
    };
    visible("review-apply", cx);
    p.check(cx, |w, _| {
        assert_eq!(Some(w.find("map").bounds()), map_before);
        assert!(w.find("activity-card").bounds().top() >= w.find("map-controls").bounds().bottom());
    });
    click(&p, "expand", cx);
    visible("profile", cx);
    click(&p, "expand", cx);
    for id in ["quick-compare", "defer-pair", "dismiss"] {
        click(&p, id, cx);
    }
    visible("defer-pair", cx);
    visible("review-removal", cx);
    click(&p, "dismiss-activity", cx);
    p.check(cx, |w, cx| {
        assert!(w.try_find("activity-card").is_none());
        assert_eq!(c.read(cx).error.as_deref(), Some("The route changed."));
    });
    click(&p, "defer-pair", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("dismiss").focused(), Some(true));
        assert!(c.read(cx).deletion_enabled());
    });
    click(&p, "keep-permanent", cx);
    p.check(cx, |_, cx| {
        let s = c.read(cx).snapshot().unwrap();
        assert!(!s.policy.enabled);
        assert_eq!(s.pairs.len(), 1);
    });
}

#[gpui_kit::test]
fn queue_picker_fits_eight_routes_and_returns_to_the_current_card(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    c.update(cx, Controller::analyze);
    cx.run_until_parked();
    for id in ["review", "batch-inspect-0", "queue"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        let first = w.find("queue-0").bounds();
        assert_eq!(
            first.top() - w.find("close-queue").bounds().bottom(),
            px(16.)
        );
        assert_eq!(first.size.height, px(76.));
        assert!(w.find("queue-7").visible());
    });
    click(&p, "queue-7", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").label(), Some("Full queue · 8 of 8"))
    });
}

#[gpui_kit::test]
fn full_queue_keeps_the_same_screen_and_draft_in_both_directions(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    c.update(cx, Controller::analyze);
    cx.run_until_parked();
    for id in [
        "review",
        "batch-inspect-0",
        "review-next",
        "review-title",
        "queue",
        "queue-2",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert!(w.try_find("route-details").is_none());
        assert_eq!(w.find("queue").label(), Some("Full queue · 3 of 8"));
    });
    click(&p, "review-previous", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").label(), Some("Full queue · 2 of 8"));
        assert_eq!(w.find("review-title").checked(), Some(true));
        assert_eq!(w.find("queue").focused(), Some(true));
    });
    for id in ["queue", "queue-6"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert!(w.find("quick-compare").visible());
        assert_eq!(w.find("review-next").label(), Some("Keep both for now"));
    });
    click(&p, "review-next", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("queue").label(), Some("Full queue · 8 of 8"));
        assert_eq!(c.read(cx).snapshot().unwrap().history.len(), 1);
    });
}

#[test]
fn broad_review_explains_protections_without_repeating_unrelated_notes() {
    let review = Review::default();
    let q = Suggestion {
        reason: "Recorded route · Komoot · © OpenStreetMap contributors · Wikidata Keeping your description.".into(),
        ..Default::default()
    };
    assert_eq!(
        review.note(&q, [false, false, true], false),
        "© OpenStreetMap contributors"
    );
    assert_eq!(
        review.note(&q, [false, false, true], true),
        "Komoot · © OpenStreetMap contributors · Wikidata"
    );
    assert!(
        review
            .note(&q, [false; 3], false)
            .contains("Keeping your description.")
    );
}

#[gpui_kit::test]
fn stop_only_review_separates_sources_from_the_action(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        set_text_scale(1.5, cx);
    });
    let mut snapshot = analyzed().snapshot().unwrap().unwrap();
    let draft = snapshot.suggestions.get_mut("1000").unwrap();
    draft.reason = "Recorded route · Komoot · © OpenStreetMap contributors · Wikidata Keeping your description.".into();
    let label = format!("Add stop: {}", draft.stop.as_ref().unwrap());
    let id = snapshot.history[0].id.clone();
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    p.view.update(cx, |v, _| {
        v.ops.updating = Some(routesmith_application::RouteUpdate {
            all_active: false,
            ids: ["1000".into()].into(),
            fields: [false, false, true],
            automatic: false,
        });
    });
    controller.update(cx, |c, cx| {
        c.index = Some(Arc::new(crate::model::LibraryIndex::new(Arc::new(
            snapshot,
        ))));
        c.record_run(id);
        cx.notify();
    });
    cx.run_until_parked();
    click(&p, "batch-expand-0", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-field-2").label(), Some(label.as_str()));
        assert_eq!(w.find("batch-field-2").checked(), Some(true));
        assert!(w.try_find("batch-field-1").is_none());
        assert_eq!(
            w.find("batch-note").label(),
            Some("© OpenStreetMap contributors")
        );
        assert!(w.find("batch-note").bounds().top() >= w.find("batch-field-2").bounds().bottom());
    });
    click(&p, "batch-inspect-0", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("review-stop").checked(), Some(true));
        assert_eq!(
            w.find("review-note").label(),
            Some("Komoot · © OpenStreetMap contributors · Wikidata")
        );
        assert_eq!(w.find("review-apply").disabled(), Some(true));
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("batch-field-2").checked(), Some(true))
    });
}

#[gpui_kit::test]
fn partial_update_shows_verified_edit_and_reasons_for_missing_fields(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut snapshot = analyzed().snapshot().unwrap().unwrap();
    let draft = snapshot.suggestions.get_mut("1000").unwrap();
    draft.title = None;
    draft.alternate = None;
    draft.waypoint = None;
    draft.stop = None;
    let run = &mut snapshot.history[0];
    run.deferred = 1;
    run.gaps.insert(
        "1000".into(),
        vec!["Title unavailable".into(), "No verified stop".into()],
    );
    let id = run.id.clone();
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    p.view.update(cx, |v, _| {
        v.ops.updating = Some(routesmith_application::RouteUpdate {
            all_active: false,
            ids: ["1000".into()].into(),
            fields: [true; 3],
            automatic: false,
        });
    });
    controller.update(cx, |c, cx| {
        c.index = Some(Arc::new(crate::model::LibraryIndex::new(Arc::new(
            snapshot,
        ))));
        c.record_run(id);
        cx.notify();
    });
    cx.run_until_parked();
    click(&p, "batch-inspect-0", cx);
    p.check(cx, |w, _| {
        // This injected snapshot has no matching service-side proposal.
        assert_eq!(w.find("review-apply").disabled(), Some(true));
        assert_eq!(w.find("review-description").checked(), Some(true));
        let reasons = w.find("review-reasons");
        assert_eq!(reasons.label(), Some("Title unavailable\nNo verified stop"));
        assert!(reasons.bounds().bottom() <= w.find("review-apply").bounds().top());
    });
}

#[gpui_kit::test]
fn verified_removal_offers_but_never_approves_the_next_pair(cx: &mut TestAppContext) {
    let p = Preview::with_fixture(1440., 940., "pairs", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let snapshot = |cx: &TestAppContext| {
        cx.read(|cx| {
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .clone()
        })
    };
    assert_eq!(snapshot(cx).pairs.len(), 2);
    for id in ["duplicates", "review-removal", "confirm-change"] {
        click(&p, id, cx);
    }
    let after = snapshot(cx);
    assert_eq!(after.history.len(), 1);
    assert_eq!(after.pairs.len(), 1);
    p.check(cx, |w, _| assert!(w.try_find("change-dialog").is_none()));
    click(&p, "result-compare", cx);
    p.check(cx, |w, _| {
        assert!(
            w.find("pair-summary")
                .label()
                .unwrap()
                .contains(&after.pairs[0].copy)
        );
        assert!(w.try_find("confirm-change").is_none());
    });
    click(&p, "defer-pair", cx);
    assert_eq!(snapshot(cx).history.len(), 1);
}

#[gpui_kit::test]
fn comparing_a_copy_discloses_local_losses_before_confirmation(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    if !cx.read(|cx| {
        c.read(cx)
            .snapshot()
            .unwrap()
            .organization
            .assignments
            .get("994")
            .is_some_and(|a| a.favorite)
    }) {
        c.update(cx, |c, cx| c.favorite("994", cx));
        cx.run_until_parked();
    }
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| v.enter_duplicates(w, cx))
    });
    p.check(cx, |w, _| {
        assert!(w.find("copy-losses").label().unwrap().contains("Favorite"))
    });
    click(&p, "review-removal", cx);
    p.check(cx, |w, _| {
        assert!(
            w.find("change-details")
                .label()
                .unwrap()
                .contains("Favorite removed")
        )
    });
    click(&p, "cancel-change", cx);
    cx.read(|cx| {
        let s = c.read(cx).snapshot().unwrap();
        assert_eq!(s.pairs.len(), 1);
        assert!(s.organization.assignments["994"].favorite && s.history.is_empty());
    });
    for id in ["review-removal", "confirm-change", "result-history"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let s = c.read(cx).snapshot().unwrap();
        assert_eq!(s.history[0].deleted, 1);
        assert!(s.pairs.is_empty());
        assert!(!s.inventory.routes.iter().any(|r| r.id == "994"));
        assert!(s.inventory.routes.iter().any(|r| r.id == "1000"));
        assert!(w.try_find("restore").is_none());
        assert_eq!(
            w.find("status").label(),
            Some("Deleted routes can’t be restored from History.")
        );
    });
    click(&p, "duplicates", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("duplicate-state").label(),
            Some("No exact copies await review.")
        );
        assert!(w.try_find("sheet-heading").is_none());
    });
    click(&p, "back-library", cx);
    p.view
        .update(cx, |v, _| v.ops.refresh_error = Some("Offline".into()));
    click(&p, "duplicates", cx);
    p.check(cx, |w, _| {
        assert!(w.find("refresh-duplicates").visible());
        assert!(w.try_find("review-removal").is_none());
    });
}
