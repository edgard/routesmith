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
        assert_eq!(w.find("loss-warning").label(), Some("Permanent removal"));
        assert_eq!(w.find("confirm-change").label(), Some("Delete permanently"));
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
    click(&p, "full-compare", cx);
    click(&p, "defer-pair", cx);
    p.check(cx, |w, _| {
        assert!(w.find("list-area").visible());
        assert_eq!(w.find("browse").focused(), Some(true));
    });
}

#[test]
fn partial_save_keeps_the_displayed_next_route_after_inventory_reorders() {
    let app = analyzed();
    let before = Arc::new(app.snapshot().unwrap().unwrap());
    let mut review = Review::default();
    review.reconcile(&before);
    let request = routesmith_application::RouteUpdate {
        ids: ["1000".into(), "999".into(), "998".into()].into(),
        fields: [true, true, false],
        automatic: false,
    };
    review.scope_update(Some((request, &before.history[0].id)), &before);
    review.route = Some("999".into());
    let scope = Scope {
        account: before.account.clone(),
        version: before.version.clone(),
    };
    let edit = app
        .prepare_edit(scope.clone(), "999", vec!["title".into()], false)
        .unwrap();
    let run = app.confirm(&scope, &edit.token, None).unwrap();
    let mut saved = app.snapshot().unwrap().unwrap();
    saved.inventory.routes.swap(0, 1);
    let saved = Arc::new(saved);
    review.saved_draft(&saved, &run);
    review.reconcile(&saved);

    assert!(saved.suggestions["999"].description.is_some());
    assert!(review.can_advance_after("999", &saved));
    let at = review.position(&saved).unwrap();
    assert_eq!(at, 1);
    assert_eq!(saved.inventory.routes[review.queue[at - 1]].id, "1000");
    assert_eq!(saved.inventory.routes[review.queue[at + 1]].id, "998");
    review.route = Some("998".into());
    assert!(!review.can_advance_after("998", &saved));
    review.scope_update(None, &saved);
    assert_eq!(saved.inventory.routes[review.queue[0]].id, "999");
}

#[gpui_kit::test]
fn completing_a_middle_route_advances_past_the_skipped_route(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in [
        "select-1000",
        "select-999",
        "select-998",
        "update",
        "update-title",
        "update-stops",
        "submit-update",
        "review-next",
        "review-apply",
        "confirm-change",
        "result-next",
    ] {
        click(&p, id, cx);
    }
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).review.route.as_deref(), Some("998"));
        assert_eq!(w.find("queue").label(), Some("Selected · 2 of 2"));
    });
    for id in ["review-apply", "confirm-change"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert_eq!(w.find("result-next").label(), Some("Back to library"));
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
        "review-description",
        "review-alternate",
        "title-alternate",
        "choose-title",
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
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("Changes verified in Komoot")
        );
        w.press("escape", cx);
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
            Some("1 of 2 selected · This route only")
        );
        assert_eq!(w.find("review-description").checked(), Some(false));
        assert_eq!(w.find("review-stop").checked(), Some(true));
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
        assert_eq!(w.find("review-description").checked(), Some(false));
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
    for id in ["select-all", "update", "submit-update", "queue", "queue-1"] {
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
    for id in ["quick-compare", "keep-both", "dismiss", "full-compare"] {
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
    for id in ["review", "queue"] {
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
    for id in ["review", "review-next", "review-title", "queue", "queue-2"] {
        click(&p, id, cx);
    }
    p.check(cx, |w, _| {
        assert!(w.try_find("route-details").is_none());
        assert_eq!(w.find("queue").label(), Some("Full queue · 3 of 8"));
    });
    click(&p, "review-previous", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("queue").label(), Some("Full queue · 2 of 8"));
        assert_eq!(w.find("review-title").checked(), Some(false));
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
            ids: ["1000".into()].into(),
            fields: [true; 3],
            automatic: false,
        });
    });
    controller.update(cx, |c, cx| {
        c.index = Some(Arc::new(crate::model::LibraryIndex::new(Arc::new(
            snapshot,
        ))));
        c.last_run = Some(id);
        cx.notify();
    });
    cx.run_until_parked();
    p.check(cx, |w, _| {
        assert_eq!(w.find("review-apply").label(), Some("Apply 1 edit"));
        assert_eq!(w.find("review-description").checked(), Some(true));
        let reasons = w.find("review-reasons");
        assert_eq!(reasons.label(), Some("Title unavailable\nNo verified stop"));
        assert!(reasons.bounds().bottom() <= w.find("review-apply").bounds().top());
    });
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
    click(&p, "full-compare", cx);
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
}
