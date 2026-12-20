use crate::tests::Preview;
use gpui_kit::{
    TestAppContext, px, size,
    test::{TestEventExt, TestQueryExt, TestWindowExt},
};

#[gpui_kit::test]
fn shared_selection_is_explicit_and_independent_of_favorites_and_details(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Select all matching routes", cx);
    p.check(cx, |window, cx| {
        assert_eq!(
            window.find("status").label(),
            Some("9 selected   ·   426.3 km   ·   4,092 m ascent")
        );
        assert_eq!(p.view.read(cx).selection.ids().len(), 9);
        assert_eq!(
            window.find("totals").label(),
            Some("9 routes   ·   426.3 km   ·   4,092 m ascent · 9 selected")
        );
    });
    p.click("Select Lakeside gravel", cx);
    p.click("Grid", cx);
    p.check(cx, |window, cx| {
        let v = p.view.read(cx);
        assert!(v.grid);
        assert_eq!(v.position.columns, 3);
        assert_eq!(v.selection.ids().len(), 8);
        assert_eq!(window.find("select-997").checked(), Some(false));
        assert_eq!(window.find("select-1000").checked(), Some(true));
    });
    p.click("Favorite Lakeside gravel", cx);
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).selection.ids().len(), 8);
        assert_eq!(window.find("select-997").checked(), Some(false));
        assert_eq!(
            window.find("favorite-997").label(),
            Some("Unfavorite Lakeside gravel")
        );
        window.click("details-997", cx);
    });
    p.check(cx, |window, cx| {
        assert!(window.find("route-details").visible());
        assert_eq!(window.find("review-status").label(), Some("Not analyzed"));
        window.press("escape", cx);
    });
    p.check(cx, |window, _| {
        assert_eq!(window.find("details-997").focused(), Some(true))
    });
    p.click("List", cx);
    p.click("Grid", cx);
    p.check(cx, |window, cx| {
        assert_eq!(window.find("details-997").focused(), Some(true));
        window.press("/", cx);
        window.input("Lakeside", cx);
    });
    p.check(cx, |window, cx| {
        assert!(p.view.read(cx).selection.ids().is_empty());
        assert!(
            window
                .find("totals")
                .label()
                .unwrap()
                .ends_with(" · 0 selected")
        );
        assert_eq!(window.find("search").focused(), Some(true));
        assert_eq!(window.find("select-all").checked(), Some(false));
    });
}

#[gpui_kit::test]
fn compact_grid_switch_resize_and_reorder_restore_by_route_id(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    p.click("Grid", cx);
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).position.columns, 2);
        let first = window.find("route-1000").bounds();
        let other = window.find("route-999").bounds();
        let third = window.find("route-998").bounds();
        assert_eq!(first.top(), other.top());
        assert_eq!(first.left(), third.left());
        assert_eq!(other.left() - first.right(), px(14.));
        assert_eq!(third.top() - first.bottom(), px(14.));
        window.press("end", cx);
    });
    p.check(cx, |window, _| {
        assert!(window.find("route-992").visible());
        assert!(window.try_find("route-1000").is_none());
    });
    p.click("List", cx);
    p.check(cx, |window, _| assert!(window.find("route-1000").visible()));
    p.click("Grid", cx);
    p.check(cx, |window, cx| {
        assert!(window.find("route-992").visible());
        window.press("home", cx);
    });
    // Same membership and length, new snapshot positions. Keep the anchored
    // route and the exact partial-row inset for both return paths.
    p.update(cx, |_, cx| {
        let view = p.view.read(cx);
        let controller = view.controller.clone();
        let app = routesmith_application::Desktop::open_fixture("standard").unwrap();
        app.connect(None, String::new(), String::new()).unwrap();
        let initial = app.snapshot().unwrap().unwrap();
        app.refresh(
            &routesmith_application::Scope {
                account: initial.account,
                version: initial.version,
            },
            |_| {},
        )
        .unwrap();
        let mut snapshot = app.snapshot().unwrap().unwrap();
        for pos in [&view.position, &view.other] {
            pos.restore(0, 7.);
        }
        snapshot.inventory.routes.swap(0, 2);
        controller.update(cx, |c, cx| {
            c.index = Some(std::sync::Arc::new(crate::model::LibraryIndex::new(
                std::sync::Arc::new(snapshot),
            )));
            cx.notify();
        });
    });
    for mode in ["Grid", "List"] {
        p.click(mode, cx);
        p.check(cx, |window, _| {
            assert_eq!(
                window.find("route-1000").bounds().top(),
                window.find("list-area").bounds().top() - px(7.)
            );
        });
    }
    p.click("Grid", cx);
    cx.simulate_window_resize(p.handle.into(), size(px(1440.), px(940.)));
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).position.columns, 3);
        assert!(window.find("route-1000").visible());
    });
}

#[gpui_kit::test]
fn toolbar_filters_sort_and_save_a_reusable_smart_folder(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Filters", cx);
    p.click("Distance, Any distance", cx);
    p.click("Under 50 km", cx);
    p.click("Sort routes", cx);
    p.click("Longest first", cx);
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert_eq!(v.sort, 3);
        assert_eq!(v.query.distance, "lt50");
        assert!((1..9).contains(&v.ids().count()));
    });
    let mut ids = cx.read(|cx| p.view.read(cx).ids().map(str::to_owned).collect::<Vec<_>>());
    p.click("Save smart folder", cx);
    p.click("Folder name", cx);
    p.update(cx, |window, cx| window.input("Łagodne / short", cx));
    p.click("Save folder", cx);
    p.click("Refresh", cx);
    p.click("Select all matching routes", cx);
    p.click("All routes, 9", cx);
    ids.sort_by_key(|s| std::cmp::Reverse(s.parse::<u32>().unwrap()));
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert!(v.selection.ids().is_empty());
        assert_eq!(v.sort, 0);
    });
    p.check(cx, |window, cx| {
        let title = format!("Łagodne / short, {}", ids.len());
        let target = window.find_by_label(&title).bounds().center();
        window.pointer_down(target, gpui_kit::MouseButton::Left, cx);
        window.pointer_up(target, gpui_kit::MouseButton::Left, cx);
    });
    p.check(cx, |window, cx| {
        assert_eq!(window.find("heading").label(), Some("Łagodne / short"));
        assert!(p.view.read(cx).ids().eq(ids.iter().map(String::as_str)));
    });
}

#[gpui_kit::test]
fn returning_after_compact_resize_reveals_the_focused_route(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.update(cx, |window, cx| window.click("details-993", cx));
    p.click("Back", cx);
    p.click("Grid", cx);
    cx.simulate_window_resize(p.handle.into(), size(px(1024.), px(560.)));
    p.click("List", cx);
    p.check(cx, |window, _| {
        let target = window.find("details-993");
        assert_eq!(target.focused(), Some(true));
        assert!(target.bounds().bottom() <= window.find("list-area").bounds().bottom());
    });
}

#[gpui_kit::test]
fn update_requires_an_active_selection(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Archive, 2", cx);
    p.check(cx, |w, _| assert!(w.try_find("update").is_none()));
    p.click("Select all matching routes", cx);
    p.check(cx, |w, _| {
        assert!(w.find("totals").label().unwrap().ends_with("2 selected"));
        assert!(w.find("organize").visible());
    });
    p.click("Clear selection", cx);
    p.click("Map", cx);
    p.check(cx, |w, _| assert!(w.try_find("review").is_none()));
    p.click("List", cx);
    p.click("All routes, 9", cx);
    p.click("Select Lakeside gravel", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("update").label(), Some("Update 1…"));
        let v = p.view.read(cx);
        let ids = v.selection.ids().iter().cloned().collect();
        v.controller.clone().update(cx, |c, cx| {
            c.organize(
                routesmith_domain::library::Edit::Archive { ids, value: true },
                cx,
            )
        });
    });
    p.check(cx, |w, cx| {
        assert!(p.view.read(cx).selection.ids().is_empty());
        assert!(w.try_find("update").is_none());
        assert!(w.find("status").label().unwrap().contains("Updated 1"));
    });
}

#[gpui_kit::test]
fn named_collection_errors_keep_the_draft_and_cancel_keeps_the_library(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            v.new_collection("New tag", routesmith_domain::library::Kind::Tag, w, cx)
        })
    });
    p.check(cx, |w, cx| {
        w.click("Name", cx);
        w.input("KRAKOW", cx);
    });
    p.click("Create", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("Name").value(), Some("KRAKOW"));
        assert!(w.find("validation-error").visible());
        w.press("escape", cx);
    });
    p.check(cx, |w, _| assert!(w.try_find("submit").is_none()));
}

#[gpui_kit::test]
fn welcome_and_scoped_dialog_layout_matrix(cx: &mut TestAppContext) {
    use super::Prompt;
    use crate::{controller::Controller, theme::set_text_scale};
    for (width, height) in [(1440., 940.), (1280., 800.), (1024., 720.)] {
        let p = Preview::open(width, height, cx);
        let service = cx.read(|cx| p.view.read(cx).controller.clone());
        for imperial in [false, true] {
            for scale in [1., 1.5] {
                cx.update(|cx| {
                    cx.set_reduce_motion(true);
                    set_text_scale(scale, cx);
                });
                service.update(cx, |v, cx| {
                    v.save_preferences(|prefs| prefs.imperial = imperial, cx)
                });
                cx.run_until_parked();
                for (title, count, danger) in [
                    ("Switch Komoot account", 2, false),
                    ("Sign out of Komoot?", 0, true),
                    ("AI provider", 1, false),
                    ("Personal NextGIS link", 1, false),
                    ("Remove credential?", 0, true),
                    ("Models and pricing", 6, false),
                    ("Service addresses", 5, false),
                    ("Private route points", 0, true),
                    ("Near home", 1, false),
                    ("Clear cached downloads?", 0, true),
                    ("Daily sync time", 1, false),
                    ("Enable daily sync", 0, true),
                    ("Remove daily sync", 0, true),
                    ("New tag", 1, false),
                    ("Rename collection", 1, false),
                    ("Remove collection", 0, true),
                    ("Archive", 0, false),
                    ("Analyze routes?", 0, false),
                    ("End remaining work?", 0, true),
                ] {
                    p.update(cx, |w, cx| {
                        p.view.update(cx, |v, cx| {
                            let fields = ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"]
                                .map(|label| (label, String::new(), false));
                            let prompt = Prompt {
                                title,
                                action: "Confirm",
                                danger,
                            };
                            macro_rules! open {
                                ($n:literal) => {
                                    v.prompt::<$n>(
                                        prompt,
                                        "Review the current account and scope before proceeding.",
                                        fields[..$n].to_vec().try_into().unwrap(),
                                        w,
                                        cx,
                                        |_, _, _| panic!("Escape must not dispatch"),
                                    )
                                };
                            }
                            match count {
                                0 => open!(0),
                                1 => open!(1),
                                2 => open!(2),
                                5 => open!(5),
                                _ => open!(6),
                            }
                        })
                    });
                    p.check(cx, |w, cx| {
                        let cancel = w.find("cancel");
                        let submit = w.find("submit");
                        assert!(
                            cancel.visible()
                                && submit.visible()
                                && cancel.bounds().right() <= submit.bounds().left(),
                            "{title}"
                        );
                        assert!(
                            submit.bounds().right() <= px(width)
                                && submit.bounds().bottom() <= px(height)
                        );
                        if danger {
                            assert_eq!(cancel.focused(), Some(true), "{title}");
                        }
                        if count == 6 {
                            for label in ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"] {
                                w.render_frame(cx);
                                let field = w.find(label);
                                assert_eq!(field.focused(), Some(true), "{label}");
                                assert!(
                                    field.bounds().bottom() <= w.find("prompt").bounds().bottom(),
                                    "{label} {:?}",
                                    field.bounds()
                                );
                                w.focus_next(cx);
                            }
                        }
                        w.press("escape", cx);
                    });
                    p.check(cx, |w, _| assert!(w.try_find("submit").is_none()));
                }
                service.update(cx, Controller::disconnect);
                cx.run_until_parked();
                p.check(cx, |w, cx| {
                    for id in ["email", "password", "sign-in"] {
                        let input = w.find(id);
                        assert!(
                            input.visible()
                                && input.bounds().right() <= px(width)
                                && input.bounds().bottom() <= px(height)
                        );
                    }
                    w.click("email", cx);
                    w.input("sample", cx);
                    w.click("password", cx);
                    w.input("fixture", cx);
                    w.click("sign-in", cx);
                });
                p.check(cx, |w, _| assert!(w.find("search").visible()));
                eprintln!(
                    "matrix {width} {height} imperial={imperial} scale={scale} welcome=1 dialog_shapes=19"
                );
            }
        }
    }
}
