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
        assert_eq!(review.choices(original, proposal).selected, [true; 3]);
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
    let note = w.find("quick-policy").bounds();
    assert!(note.top() >= w.find("quick-details").bounds().bottom());
    assert!(note.bottom() <= w.find("keep-both").bounds().top());
    assert!(note.size.height >= px(44.));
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
    for id in ["select-all", "update", "submit-update"] {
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
        assert_eq!(w.find("review-title").checked(), Some(true));
        assert!(w.find("suggested-stop").visible());
    });
    for id in ["review-description", "review-stop", "review-next"] {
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
    click(&p, "full-compare", cx);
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
    p.check(cx, |w, _| {
        assert_eq!(w.find("update").focused(), Some(true))
    });
    click(&p, "clear-selection", cx);
    click(&p, "review", cx);
    partial(cx);
}

#[gpui_kit::test]
fn compact_queue_and_escape_keep_the_right_focus(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["select-all", "update", "submit-update"] {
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
    for id in ["select-all", "update", "submit-update"] {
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
        assert!(w.find("full-compare").bounds().bottom() <= px(720.));
    });
    click(&p, "full-compare", cx);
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
    click(&p, "duplicates", cx);
    p.check(cx, |w, _| policy_visible(w));
    click(&p, "full-compare", cx);
    click(&p, "defer-pair", cx);
    p.check(cx, |w, _| {
        assert!(w.find("list-area").visible());
        assert_eq!(w.find("duplicates").focused(), Some(true));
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
        "review-alternate",
        "review-description",
        "review-stop",
        "review-apply",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        let c = p.view.read(cx).controller.read(cx);
        assert_eq!(
            c.pending.as_ref().unwrap().intent,
            Intent::Edit {
                id: "1000".into(),
                fields: vec!["title".into()],
                alternate: true
            }
        );
        w.click("confirm-change", cx);
    });
    let id = cx.read(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .last_run
            .clone()
            .unwrap()
    });
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("review-history").label(),
            Some("Title verified · View history")
        );
        assert_eq!(
            w.find("review-status").label(),
            Some("2 of 2 selected · This route only")
        );
    });
    click(&p, "review-next", cx);
    p.check(cx, |w, _| assert!(w.try_find("review-history").is_none()));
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
