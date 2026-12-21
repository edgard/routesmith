use super::*;
use crate::tests::Preview;
use gpui_kit::{
    TestAppContext, size,
    test::{TestEventExt, TestWindowExt},
};

fn click(p: &Preview, id: &'static str, cx: &mut TestAppContext) {
    p.check(cx, |w, cx| w.click(id, cx));
}

#[gpui_kit::test]
fn visibility_reference_and_area_leave_the_library_selection_intact(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Select Lakeside gravel", cx);
    p.click("Map", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("shown").label(), Some("9 of 9 tracks shown"));
        assert_eq!(w.find("list-area").bounds().size.height, px(288.));
        assert_eq!(w.find("route-1000").bounds().size, size(px(1040.), px(96.)));
        assert_eq!(w.find("map-selected").label(), Some("1 selected"));
        w.click("compare-against", cx);
    });
    p.click("Limestone valley", cx);
    let check = |cx: &mut TestAppContext, count, id: &str| {
        p.check(cx, |_, cx| {
            let v = p.view.read(cx);
            let map = &v.map.panel;
            assert_eq!(map.shown.len(), count);
            assert_eq!(
                v.results
                    .as_ref()
                    .unwrap()
                    .index
                    .row(map.reference.unwrap())
                    .route
                    .id,
                id
            );
            assert_eq!(
                v.selection.ids().as_ref(),
                &HashSet::from(["997".to_owned()])
            );
        })
    };
    check(cx, 9, "999");
    click(&p, "visible-999", cx);
    check(cx, 8, "1000");
    click(&p, "only-998", cx);
    check(cx, 1, "998");
    p.check(cx, |w, _| {
        assert_eq!(w.find("compare-against").disabled(), Some(true))
    });
    click(&p, "show-all", cx);
    check(cx, 9, "999");
    click(&p, "area", cx);
    p.check(cx, |w, cx| {
        assert!(
            p.view.read(cx).map.panel.draft.is_some(),
            "no draft after button"
        );
        let original = w.find("rectangle").bounds();
        w.press("right", cx);
        w.press("shift-down", cx);
        w.render_frame(cx);
        assert!(
            p.view.read(cx).map.panel.draft.is_some(),
            "draft cleared by arrows"
        );
        let moved = w.find("rectangle").bounds();
        assert_eq!(moved.left(), original.left() + px(10.));
        assert_eq!(moved.bottom(), original.bottom() + px(10.));
        for _ in 0..12 {
            w.press("right", cx);
        }
        w.press("enter", cx);
    });
    p.check(cx, |w, cx| {
        let panel = &p.view.read(cx).map.panel;
        assert!(panel.area.is_some() && panel.draft.is_none());
        assert!(panel.shown.len() < 9);
        w.press("escape", cx);
    });
    check(cx, 9, "999");
    click(&p, "Grid", cx);
    p.check(cx, |w, cx| {
        assert!(p.view.read(cx).grid);
        assert_eq!(w.find("select-997").checked(), Some(true));
    });
}

#[gpui_kit::test]
fn gesture_selection_and_camera_share_map_coordinates(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Map", cx);
    let drag = |cx: &mut TestAppContext| {
        p.check(cx, |w, cx| {
            let start = w.find("map").bounds().center();
            let end = start + point(px(100.), px(56.));
            w.pointer_down(start, MouseButton::Left, cx);
            w.pointer_move(end, Some(MouseButton::Left), cx);
            w.pointer_up(end, MouseButton::Left, cx);
        })
    };
    drag(cx);
    p.check(cx, |w, cx| {
        assert!(p.view.read(cx).map.panel.area.is_some());
        assert_eq!(w.find("rectangle").bounds().size, size(px(100.), px(56.)));
    });
    click(&p, "pan", cx);
    drag(cx);
    click(&p, "zoom-in", cx);
    p.check(cx, |w, cx| {
        let panel = &p.view.read(cx).map.panel;
        assert_eq!(panel.pan, XY { x: 150., y: 84. });
        assert_eq!(w.find("rectangle").bounds().size, size(px(150.), px(84.)));
        w.click("fit", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("rectangle").bounds().size, size(px(100.), px(56.)))
    });
}

#[gpui_kit::test]
fn pointer_and_keyboard_restore_same_sample_and_focus(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Map", cx);
    click(&p, "review", cx);
    let cursor = |cx: &App| {
        let v = p.view.read(cx);
        v.map
            .current()
            .cursor(&v.results.as_ref().unwrap().index.geo)
            .unwrap()
    };
    let mut clicked = None;
    p.check(cx, |w, cx| {
        let plot = w.find("elevation").bounds();
        let pos = point(plot.left() + plot.size.width * 0.37, plot.center().y);
        w.pointer_down(pos, MouseButton::Left, cx);
        w.pointer_up(pos, MouseButton::Left, cx);
        clicked = Some(cursor(cx));
        assert!(clicked.unwrap().0 > 0);
        w.press("left", cx);
        assert_eq!(cursor(cx).0 + 1, clicked.unwrap().0);
        w.press("right", cx);
        assert_eq!(Some(cursor(cx)), clicked);
    });
    click(&p, "expand", cx);
    for expanded in [true, false] {
        p.check(cx, |w, cx| {
            let v = p.view.read(cx);
            assert_eq!(v.map.expanded, expanded);
            assert_eq!(Some(cursor(cx)), clicked);
            let (_, sample) = clicked.unwrap();
            let layout = v.map.current().layout.unwrap();
            let projected = layout.project(sample.lat, sample.lon);
            let pos = w.find("marker").bounds().center() - w.find("map").bounds().origin;
            assert!((f32::from(pos.x) as f64 - projected.x).abs() <= 1.);
            assert!((f32::from(pos.y) as f64 - projected.y).abs() <= 1.);
            if expanded {
                w.press("escape", cx)
            } else {
                assert_eq!(w.find("expand").focused(), Some(true));
            }
        });
    }
}

#[gpui_kit::test]
fn shared_map_bounds_and_return_from_read_only_comparisons(cx: &mut TestAppContext) {
    for (width, height, rail, h) in [
        (1440., 940., 320., 412.),
        (1280., 800., 264., 328.),
        (1024., 720., 0., 295.2),
    ] {
        let p = Preview::open(width, height, cx);
        p.click("Map", cx);
        for action in ["copies", "review", "inspect-999"] {
            p.check(cx, |w, cx| {
                let map = w.find("map").bounds();
                assert_eq!(map.left(), px(rail));
                assert_eq!(map.size.width, px(width - rail));
                assert!((f32::from(map.size.height) - h).abs() <= 1.);
                let inset = if cfg!(target_os = "macos") && rail == 0. {
                    30.
                } else {
                    24.
                };
                assert_eq!(w.find("map-controls").bounds().top(), px(inset));
                if width == 1440. && action == "copies" {
                    assert!(w.find("copies").bounds().right() < px(840.));
                    assert!(
                        w.find("review-other").bounds().right() < w.find("review").bounds().left()
                    );
                }
                w.click(action, cx);
                w.render_frame(cx);
                assert_eq!(w.find("map").bounds(), map);
                if action == "copies" {
                    assert!(w.try_find("profile").is_none());
                    assert!(w.find("comparison-details").visible());
                } else {
                    assert_eq!(
                        w.find("profile").bounds().size.height,
                        px(if width == 1440. { 94. } else { 84. })
                    );
                    assert_eq!(w.find("profile").bounds().top(), map.bottom());
                }
                assert_eq!(w.find("footer").bounds().size.height, px(84.));
                let n = if action == "copies" { 2 } else { 1 };
                assert_eq!(p.view.read(cx).map.current().rows.len(), n);
                w.press("escape", cx);
            });
            p.check(cx, |w, cx| {
                assert!(w.find("shown").visible());
                assert_eq!(w.find(action).focused(), Some(true), "return from {action}");
                assert!(p.view.read(cx).map.detail.is_none());
            });
        }
    }
}

#[gpui_kit::test]
fn empty_overlay_keeps_escape_and_restores_the_expansion_trigger(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Map", cx);
    click(&p, "only-1000", cx);
    click(&p, "visible-1000", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("shown").label(), Some("0 of 9 tracks shown"));
        w.click("expand", cx);
    });
    p.check(cx, |w, cx| {
        assert!(p.view.read(cx).map.expanded);
        assert_eq!(w.find("expand").focused(), Some(true));
        w.press("escape", cx);
    });
    p.check(cx, |w, cx| {
        assert!(!p.view.read(cx).map.expanded);
        assert_eq!(w.find("expand").focused(), Some(true));
        assert_eq!(w.find("shown").label(), Some("0 of 9 tracks shown"));
        w.click("show-all", cx);
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("shown").label(), Some("9 of 9 tracks shown"));
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.find("list-area").visible());
        assert_eq!(w.find("Map").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn comparing_without_copies_offers_the_other_visible_ride(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Map", cx);
    click(&p, "only-999", cx);
    click(&p, "visible-998", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("review").label(), Some("Review Limestone valley"));
        assert_eq!(w.find("review-other").label(), Some("Review Forest lanes"));
        w.click("review-other", cx);
    });
    p.check(cx, |w, cx| w.press("escape", cx));
    p.check(cx, |w, _| {
        assert_eq!(w.find("review-other").focused(), Some(true))
    });
}

#[gpui_kit::test]
fn protected_title_without_edits_opens_the_track_directly(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let c = cx.read(|cx| p.view.read(cx).controller.clone());
    c.update(cx, crate::controller::Controller::analyze);
    cx.run_until_parked();
    click(&p, "details-995", cx);
    p.check(cx, |w, _| {
        assert!(w.try_find("detail-review").is_none());
        assert!(w.try_find("detail-apply").is_none());
    });
    click(&p, "detail-map", cx);
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert!(w.find("back-map").visible());
        let i = v.map.current().reference.unwrap();
        assert_eq!(v.results.as_ref().unwrap().index.row(i).route.id, "995");
        assert!(!v.review.editing());
    });
}

#[gpui_kit::test]
fn smallest_map_fits_a_full_row_and_keeps_comparison_actions_aligned(cx: &mut TestAppContext) {
    let p = Preview::open(860., 560., cx);
    cx.update(|cx| crate::theme::set_text_scale(1.5, cx));
    p.click("Map", cx);
    p.check(cx, |w, cx| {
        assert!(w.find("route-1000").bounds().bottom() <= w.find("list-area").bounds().bottom());
        assert_eq!(
            w.find("reference-1000").bounds().right(),
            w.find("compare-against").bounds().right()
        );
        w.click("copies", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.find("comparison-details").visible());
        assert_eq!(
            w.find("defer-pair").bounds().center().y,
            w.find("review-removal").bounds().center().y
        );
    });
}
