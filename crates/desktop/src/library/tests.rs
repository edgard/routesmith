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
fn notes_never_replace_ordered_stops(cx: &mut TestAppContext) {
    use std::sync::Arc;
    for kind in ["suggestion", "protection", "comparison", "archive"] {
        let p = Preview::open(1024., 720., cx);
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            crate::theme::set_text_scale(1.5, cx);
        });
        let mut s = standard_snapshot();
        let i = if kind == "archive" { 9 } else { 0 };
        let route = &mut s.inventory.routes[i];
        route.description = "Long route note. ".repeat(90);
        let mut last = route.stops[0].clone();
        last.name = "Final stop".into();
        let expected = format!("Stops: {} · Final stop", route.stops[0].name);
        route.stops.push(last);
        s.suggestions.clear();
        if matches!(kind, "suggestion" | "protection") {
            let q = s.suggestions.entry(route.id.clone()).or_default();
            if kind == "suggestion" {
                q.title = Some("New title".into());
                q.reason =
                    "Recorded route · Komoot · © OpenStreetMap contributors · Wikidata".into();
            } else {
                q.protection = Some("Restored title".into());
            }
        }
        let controller = cx.read(|cx| p.view.read(cx).controller.clone());
        controller.update(cx, |c, cx| {
            c.index = Some(Arc::new(crate::model::LibraryIndex::new(Arc::new(s))));
            cx.notify();
        });
        cx.run_until_parked();
        if kind == "comparison" {
            p.view.update(cx, |v, _| v.map.panel.reference = Some(1));
        }
        if kind == "archive" {
            p.check(cx, |w, cx| w.click("browse", cx));
            p.check(cx, |w, cx| w.click("shelf-archive", cx));
        }
        p.check(cx, |w, cx| {
            w.click(
                if i == 0 {
                    "details-1000"
                } else {
                    "details-991"
                },
                cx,
            )
        });
        p.check(cx, |w, cx| {
            assert_eq!(w.find("detail-stops").label(), Some(expected.as_str()));
            let start = w.find("detail-stops").bounds().top();
            for _ in 0..10 {
                if w.find("route-details").focused() == Some(true) {
                    break;
                }
                w.focus_next(cx);
                w.render_frame(cx);
            }
            assert_eq!(w.find("route-details").focused(), Some(true));
            w.press("end", cx);
            w.render_frame(cx);
            assert!(w.find("detail-stops").bounds().top() < start);
            w.press("home", cx);
            w.render_frame(cx);
            assert_eq!(w.find("detail-stops").bounds().top(), start);
            w.press("escape", cx);
        });
    }
}

fn standard_snapshot() -> routesmith_application::Snapshot {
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
    app.snapshot().unwrap().unwrap()
}

#[gpui_kit::test]
fn compact_grid_switch_resize_and_reorder_restore_by_route_id(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    p.click("Grid", cx);
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).position.columns, 2);
        assert_eq!(
            window.find("filters").bounds().left() - window.find("search").bounds().right(),
            px(6.)
        );
        assert!(window.find("organize").bounds().right() < window.find("List").bounds().left());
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
        let mut snapshot = standard_snapshot();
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
    p.click("Back to results", cx);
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
        assert_eq!(w.find("update").label(), Some("Update 1"));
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
        assert!(w.find("status").label().unwrap().contains("Archived 1"));
    });
    p.click("Undo", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("details-997").focused(), Some(true));
        assert_eq!(w.find("shelf-archive").label(), Some("Archive, 2"));
        assert!(w.try_find("undo-local").is_none());
    });
    p.click("Favorite Lakeside gravel", cx);
    p.click("Favorites, 4", cx);
    p.click("Unfavorite Lakeside gravel", cx);
    p.check(cx, |w, _| assert!(w.try_find("details-997").is_none()));
    p.click("Undo", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("details-997").focused(), Some(true))
    });
}

#[gpui_kit::test]
fn empty_sections_keep_creation_and_bottom_navigation_in_both_layouts(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let service = cx.read(|cx| p.view.read(cx).controller.clone());
    for id in ["city", "trips", "scenic", "effort", "coffee"] {
        service.update(cx, |c, cx| {
            c.organize(
                routesmith_domain::library::Edit::Delete { id: id.into() },
                cx,
            )
        });
        cx.run_until_parked();
    }
    for (width, height, action) in [(1440., 940., "New folder"), (1024., 720., "New tag")] {
        if width == 1024. {
            cx.simulate_window_resize(p.handle.into(), size(px(width), px(height)));
            p.click("Browse", cx);
        }
        p.check(cx, |w, _| {
            for id in ["Library", "shelf-gravel", "shelf-city", "shelf-coffee"] {
                assert!(w.try_find(id).is_none(), "{id}");
            }
            let folder = w.find("New folder").bounds();
            let tag = w.find("New tag").bounds();
            assert!(folder.bottom() <= tag.top() && folder.right() == tag.right());
            let history = w.find("History").bounds();
            assert!(
                history.top() > px(height - 200.)
                    && history.bottom() <= w.find("Settings").bounds().top()
            );
        });
        p.click(action, cx);
        p.check(cx, |w, cx| {
            assert!(w.try_find("sheet-content").is_none());
            assert!(w.find("Name").visible());
            w.press("escape", cx);
        });
    }
}

#[gpui_kit::test]
fn named_collection_errors_keep_the_draft_and_cancel_keeps_the_library(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("New tag", cx);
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
                    ("Disconnect Komoot?", 0, true),
                    ("AI provider", 2, false),
                    ("Personal NextGIS link", 1, false),
                    ("Remove credential?", 0, true),
                    ("Analyst and pricing", 5, false),
                    ("Service addresses", 4, false),
                    ("Private route points", 0, true),
                    ("Near home", 1, false),
                    ("Clear downloaded data?", 0, false),
                    ("Daily sync time", 1, false),
                    ("Enable daily sync", 0, false),
                    ("Turn off daily sync", 0, false),
                    ("Remove schedule", 0, false),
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
                                4 => open!(4),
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
                    assert!(w.try_find("password").is_none());
                    assert!(w.find("connect-komoot").bounds().bottom() <= px(height));
                    w.click("connect-komoot", cx);
                });
                p.check(cx, |w, cx| {
                    assert_eq!(w.find("email").focused(), Some(true));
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
                    w.press("enter", cx);
                });
                p.check(cx, |w, cx| {
                    assert_eq!(w.find("password").focused(), Some(true));
                    w.input("fixture", cx);
                    w.press("enter", cx);
                });
                cx.run_until_parked();
                p.check(cx, |w, _| {
                    assert!(w.try_find("password").is_none());
                });
                p.check(cx, |w, _| assert!(w.find("search").visible()));
                eprintln!(
                    "matrix {width} {height} imperial={imperial} scale={scale} welcome=2 dialog_shapes=18"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn wide_selection_shortcuts_keep_archive_explicit(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Select Lakeside gravel", cx);
    p.check(cx, |w, cx| {
        let footer = w.find("footer").bounds();
        let mut edge = w.find("status").bounds().right();
        for id in [
            "clear-selection",
            "tag-selection",
            "move-selection",
            "archive-selection",
            "export-selection",
            "update",
        ] {
            let b = w.find(id).bounds();
            assert!(
                b.left() >= edge && b.right() <= footer.right() && b.bottom() <= footer.bottom(),
                "{id} {b:?}"
            );
            edge = b.right();
        }
        w.click("archive-selection", cx);
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("cancel").focused(), Some(true));
        w.press("escape", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("shelf-archive").label(), Some("Archive, 2"));
        assert_eq!(w.find("select-997").checked(), Some(true));
    });
    p.click("Tag", cx);
    p.check(cx, |w, cx| {
        assert!(w.find_by_label("Scenic · None").visible());
        assert!(w.find_by_label("Café stop · All").visible());
        assert_eq!(w.find("apply-tags").disabled(), Some(true));
        w.press("escape", cx);
    });
    p.click("Move", cx);
    p.check(cx, |w, _| {
        assert!(w.find_by_label("Move to No folder").visible());
        assert!(w.try_find_by_label("Move to Kraków").is_none());
    });
}

#[gpui_kit::test]
fn filters_keep_selection_and_keyboard_scope(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("New smart folder", cx);
    p.check(cx, |w, _| assert_eq!(w.find("Sport").focused(), Some(true)));
    p.click("Distance, Any distance", cx);
    p.click("Under 50 km", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("filters").label(), Some("Filters · 1"));
        w.click("filters", cx);
        w.press("/", cx);
        w.input("River", cx);
    });
    let all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    p.check(cx, |w, cx| {
        w.press(all, cx);
        assert!(p.view.read(cx).selection.ids().is_empty());
        w.press("escape", cx);
    });
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert_eq!(v.query.distance, "lt50");
        assert_eq!(v.query.search, "");
        assert_eq!(w.find("filters").label(), Some("Filters · 1"));
        w.focus(&v.root.clone(), cx);
        w.press(all, cx);
    });
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert!(v.ids().count() > 1 && v.ids().count() < 9);
        assert_eq!(v.selection.ids().len(), v.ids().count());
    });
}

#[gpui_kit::test]
fn empty_inventory_distinguishes_local_cache_from_an_empty_komoot_account(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    let app = routesmith_application::Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    for (checked, heading, label) in [
        (false, "Connected to Komoot", "Refresh from Komoot"),
        (true, "No planned routes yet", "Retry refresh"),
    ] {
        let mut snapshot = app.snapshot().unwrap().unwrap();
        snapshot.inventory.routes.clear();
        snapshot.inventory.refreshed = checked.then_some(1);
        p.update(cx, |_, cx| {
            p.view.read(cx).controller.clone().update(cx, |c, cx| {
                c.index = Some(std::sync::Arc::new(crate::model::LibraryIndex::new(
                    std::sync::Arc::new(snapshot),
                )));
                cx.notify();
            })
        });
        p.check(cx, |w, _| {
            assert_eq!(w.find("empty-heading").label(), Some(heading));
            assert_eq!(w.find("sort").disabled(), Some(true));
            assert_eq!(w.find("refresh").label(), Some(label));
            assert!(w.find("refresh").bounds().top() >= w.find("footer").bounds().top());
            assert!(w.try_find("summary").is_none());
        });
    }
}

#[gpui_kit::test]
fn keyboard_focus_exposes_full_route_name_without_changing_selection(cx: &mut TestAppContext) {
    let p = Preview::open(860., 560., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let title = "River meadows via the old bridge and forest trails ".repeat(4);
    let mut snapshot = standard_snapshot();
    snapshot
        .inventory
        .routes
        .iter_mut()
        .find(|r| r.id == "1000")
        .unwrap()
        .title = title.clone();
    p.update(cx, |_, cx| {
        p.view.read(cx).controller.clone().update(cx, |c, cx| {
            c.index = Some(std::sync::Arc::new(crate::model::LibraryIndex::new(
                std::sync::Arc::new(snapshot),
            )));
            cx.notify();
        })
    });
    p.check(cx, |w, cx| w.click("details-1000", cx));
    p.check(cx, |w, cx| w.press("escape", cx));
    p.check(cx, |w, cx| {
        assert_eq!(w.find("details-1000").focused(), Some(true));
        let label = w.find("focused-route-name");
        assert!(label.label().unwrap().starts_with(&title));
        assert!(label.bounds().size.height > px(60.) && label.bounds().bottom() <= px(560.));
        assert!(label.visible() && label.bounds().right() <= px(860.));
        assert!(p.view.read(cx).selection.ids().is_empty());
        w.press("tab", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("focused-route-name").is_none())
    });
}
#[gpui_kit::test]
fn leaving_login_clears_the_form_and_restores_focus(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    p.update(cx, |_, cx| {
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, crate::controller::Controller::disconnect)
    });
    p.click("Connect Komoot", cx);
    p.check(cx, |w, cx| {
        w.input("sample", cx);
        w.press("enter", cx);
    });
    p.check(cx, |w, cx| {
        w.input("fixture", cx);
        w.press("escape", cx);
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("connect-komoot").focused(), Some(true));
        w.click("connect-komoot", cx);
    });
    p.check(cx, |w, _| {
        for id in ["email", "password"] {
            assert!(w.find(id).value().unwrap_or_default().is_empty());
        }
    });
}

fn bounds<const N: usize>(
    p: &Preview,
    cx: &mut TestAppContext,
    ids: [&'static str; N],
) -> [gpui_kit::Bounds<gpui_kit::Pixels>; N] {
    let mut bounds = None;
    p.check(cx, |w, _| bounds = Some(ids.map(|id| w.find(id).bounds())));
    bounds.unwrap()
}

#[gpui_kit::test]
fn toolbar_and_update_controls_stay_put(cx: &mut TestAppContext) {
    for (width, height, scale) in [(1440., 940., 1.), (1280., 800., 1.), (860., 560., 1.5)] {
        let p = Preview::open(width, height, cx);
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            crate::theme::set_text_scale(scale, cx);
        });
        let controls = [
            "search", "filters", "sort", "refresh", "organize", "List", "Grid", "Map",
        ];
        let baseline = bounds(&p, cx, controls);
        let service = cx.read(|cx| p.view.read(cx).controller.clone());
        for busy in [true, false] {
            service.update(cx, |s, cx| {
                s.busy = busy;
                cx.notify()
            });
            assert_eq!(bounds(&p, cx, controls), baseline);
        }
        let summary = bounds(&p, cx, ["totals"])[0];
        p.click("Select all matching routes", cx);
        assert_eq!(bounds(&p, cx, controls), baseline);
        assert_eq!(bounds(&p, cx, ["totals"])[0].top(), summary.top());
        p.check(cx, |w, cx| w.click("update", cx));
        let dialog = [
            "sheet-heading",
            "update-title",
            "update-review",
            "update-auto",
            "cancel-update",
            "submit-update",
        ];
        let open = bounds(&p, cx, dialog);
        for id in [
            "update-auto",
            "update-title",
            "update-description",
            "update-stops",
        ] {
            p.check(cx, |w, cx| w.click(id, cx));
            assert_eq!(bounds(&p, cx, dialog), open, "{width} {id}");
        }
        p.click("Cancel", cx);
        p.click("Filters", cx);
        p.click("Distance, Any distance", cx);
        p.click("Under 50 km", cx);
        p.click("Sort routes", cx);
        p.click("Longest first", cx);
        assert_eq!(bounds(&p, cx, controls), baseline);
        p.click("Save smart folder", cx);
        let form = ["folder-name", "cancel", "save-folder", "list-area"];
        let editing = bounds(&p, cx, form);
        p.click("Save folder", cx);
        assert_eq!(bounds(&p, cx, form), editing);
        p.check(cx, |w, _| assert!(w.find("folder-error").visible()));
    }
}

#[gpui_kit::test]
fn saving_and_validation_keep_actions_in_place(cx: &mut TestAppContext) {
    let p = Preview::open(860., 560., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::theme::set_text_scale(1.5, cx);
    });
    let service = cx.read(|cx| p.view.read(cx).controller.clone());
    p.click("Browse", cx);
    p.click("Settings", cx);
    p.click("Update preferences", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("library-data").bounds().top(),
            w.find("connections").bounds().top()
        )
    });
    p.click("Route titles", cx);
    let actions = ["back-library", "footer"];
    let saved = bounds(&p, cx, actions);
    service.update(cx, |s, cx| {
        s.busy = true;
        cx.notify()
    });
    assert_eq!(bounds(&p, cx, actions), saved);
    p.check(cx, |w, _| {
        assert_eq!(w.find("status").label(), Some("Updating settings"));
        for id in ["library-data", "connections", "Route titles"] {
            assert_eq!(w.find(id).disabled(), Some(true));
        }
    });
    service.update(cx, |s, cx| {
        s.busy = false;
        cx.notify()
    });
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            v.prompt(
                super::Prompt {
                    title: "Rename collection",
                    action: "Save",
                    danger: false,
                },
                "Edit the collection name.",
                [("Name", String::new(), false)],
                w,
                cx,
                |_, _, _| Err("Enter a unique name.".into()),
            )
        })
    });
    let form = ["sheet-heading", "Name", "cancel", "submit"];
    let open = bounds(&p, cx, form);
    p.click("Save", cx);
    assert_eq!(bounds(&p, cx, form), open);
    p.check(cx, |w, cx| {
        assert!(w.find("validation-error").visible());
        w.press("escape", cx);
    });
    service.update(cx, crate::controller::Controller::disconnect);
    cx.run_until_parked();
    p.check(cx, |w, cx| w.click("connect-komoot", cx));
    let login = ["email", "password", "cancel-login", "sign-in"];
    let empty = bounds(&p, cx, login);
    p.check(cx, |w, cx| w.click("sign-in", cx));
    assert_eq!(bounds(&p, cx, login), empty);
    p.check(cx, |w, _| assert!(w.find("login-error").visible()));
}

#[gpui_kit::test]
fn creating_from_selection_assigns_and_undoes_in_one_step(cx: &mut TestAppContext) {
    for (width, menu, action, submit) in [
        (1440., "Move", "Move to a new folder", "Create and move"),
        (
            860.,
            "Selection actions",
            "Apply a new tag",
            "Create and tag",
        ),
    ] {
        let p = Preview::open(width, 800., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        let org = |cx: &TestAppContext| {
            cx.read(|cx| {
                p.view
                    .read(cx)
                    .controller
                    .read(cx)
                    .snapshot()
                    .unwrap()
                    .organization
                    .clone()
            })
        };
        let before = org(cx);
        p.click("Select Lakeside gravel", cx);
        p.click(menu, cx);
        p.click(action, cx);
        p.check(cx, |w, cx| {
            assert_eq!(w.find("Name").focused(), Some(true));
            w.input("Weekend", cx);
        });
        p.click(submit, cx);
        let after = org(cx);
        let created = after.collections.last().unwrap();
        assert_eq!(created.name, "Weekend");
        let a = &after.assignments["997"];
        if menu == "Move" {
            assert_eq!(a.folder.as_ref(), Some(&created.id));
            assert_eq!(a.tags, before.assignments["997"].tags);
        } else {
            assert!(a.tags.contains(&created.id) && a.tags.contains("coffee"));
            assert_eq!(a.folder, before.assignments["997"].folder);
        }
        assert_eq!(after.assignments["1000"], before.assignments["1000"]);
        p.check(cx, |w, cx| {
            assert_eq!(
                p.view.read(cx).selection.ids().as_ref(),
                &["997".to_owned()].into()
            );
            assert!(w.find("clear-selection").visible());
            assert!(w.find("undo-local").visible());
        });
        p.click("Undo", cx);
        assert_eq!(org(cx), before);
    }
}

#[gpui_kit::test]
fn selection_lifetime_across_inspection_and_late_drafts(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let p = Preview::open(1440., 940., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        if grid {
            p.click("Grid", cx);
        }
        p.click("Select Lakeside gravel", cx);
        let origin = cx.read(|cx| p.view.read(cx).selection.ids().clone());
        let check = |cx: &mut TestAppContext| {
            p.check(cx, |w, cx| {
                let v = p.view.read(cx);
                assert!(
                    w.try_find("route-details").is_none(),
                    "unexpected route inspection in grid={grid}"
                );
                assert_eq!(v.selection.ids().as_ref(), &["997".to_owned()].into());
                assert!(std::sync::Arc::ptr_eq(&origin, v.selection.ids()));
                let totals = v.selection.summary(v.results.as_ref().unwrap());
                assert!(
                    totals.contains("1 selected")
                        && w.find("status").label().unwrap().contains(&totals)
                );
            })
        };
        for id in [
            "favorite-997",
            "refresh",
            "update",
            "cancel-update",
            "update",
            "submit-update",
            "batch-back",
        ] {
            p.check(cx, |w, cx| w.click(id, cx));
            if !matches!(id, "update" | "submit-update") {
                check(cx);
            }
        }
        p.click("Tag", cx);
        p.check(cx, |w, cx| w.click("tag-choice-scenic", cx));
        p.view.update(cx, |v, _| {
            let data = v.results.as_ref().unwrap();
            v.selection.select_all(data, false);
            v.selection.toggle(data, "997");
        });
        p.click("Apply tags", cx);
        p.check(cx, |w, cx| {
            assert!(w.find("tag-error").visible());
            assert!(
                !p.view
                    .read(cx)
                    .controller
                    .read(cx)
                    .snapshot()
                    .unwrap()
                    .organization
                    .assignments["997"]
                    .tags
                    .contains("scenic")
            );
            w.press("escape", cx);
        });
        p.check(cx, |w, cx| w.click("clear-selection", cx));
        p.check(cx, |_, cx| {
            assert!(p.view.read(cx).selection.ids().is_empty())
        });
    }
}

#[gpui_kit::test]
fn organize_thirty_five_without_reselection(cx: &mut TestAppContext) {
    let p = Preview::with_fixture(1440., 940., "organization", cx);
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
    let before = snapshot(cx);
    p.click("Select all matching routes", cx);
    let ids = cx.read(|cx| p.view.read(cx).selection.ids().clone());
    assert_eq!(ids.len(), 35);
    let check = |cx: &mut TestAppContext| {
        p.check(cx, |w, cx| {
            let v = p.view.read(cx);
            assert!(std::sync::Arc::ptr_eq(&ids, v.selection.ids()));
            assert!(
                w.find("status")
                    .label()
                    .unwrap()
                    .contains(&v.selection.summary(v.results.as_ref().unwrap()))
            );
            assert!(w.find("clear-selection").visible());
        })
    };
    p.click("Tag", cx);
    p.check(cx, |w, cx| {
        assert!(
            w.find("tag-choice-scenic")
                .label()
                .unwrap()
                .contains("Some")
        );
        w.click("tag-choice-effort", cx);
    });
    p.click("Apply tags", cx);
    for id in ids.iter() {
        let mut expected = before.organization.assignments[id].clone();
        expected.tags.insert("effort".into());
        assert_eq!(snapshot(cx).organization.assignments[id], expected);
    }
    check(cx);
    p.click("Undo", cx);
    assert_eq!(before.organization, snapshot(cx).organization);
    check(cx);
    p.click("Tag", cx);
    for id in [
        "tag-choice-scenic",
        "tag-choice-effort",
        "tag-choice-coffee",
        "apply-tags",
    ] {
        let mut reached = false;
        for _ in 0..12 {
            p.check(cx, |w, cx| {
                reached = w.find(id).focused() == Some(true);
                w.press(if reached { "space" } else { "tab" }, cx);
            });
            if reached {
                break;
            }
        }
        assert!(reached, "{id}");
    }
    check(cx);
    p.click("Move", cx);
    p.click("Move to Kraków", cx);
    check(cx);
    let saved = snapshot(cx);
    for id in ids.iter() {
        let a = &saved.organization.assignments[id];
        assert_eq!(a.tags, ["effort".to_owned(), "scenic".to_owned()].into());
        assert_eq!(a.folder.as_deref(), Some("city"));
    }
}

#[gpui_kit::test]
fn keyboard_tag_then_move_without_reselection(cx: &mut TestAppContext) {
    let p = Preview::with_fixture(1440., 940., "organization", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Select all matching routes", cx);
    let ids = cx.read(|cx| p.view.read(cx).selection.ids().clone());
    assert_eq!(ids.len(), 35);
    for id in [
        "tag-selection",
        "tag-choice-effort",
        "apply-tags",
        "move-selection",
    ] {
        let mut reached = false;
        for tabs in 0..96 {
            p.check(cx, |w, cx| {
                reached = w.find(id).focused() == Some(true);
                w.press(if reached { "space" } else { "tab" }, cx);
            });
            if reached {
                eprintln!("{id}: {tabs} navigation tabs");
                break;
            }
        }
        assert!(reached, "{id}");
    }
    p.check(cx, |w, _| {
        assert!(w.try_find_by_label("Move to Kraków").is_some())
    });
    for k in ["down", "down", "enter"] {
        p.check(cx, |w, cx| w.press(k, cx));
    }
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert!(std::sync::Arc::ptr_eq(&ids, v.selection.ids()));
        let s = v.controller.read(cx).snapshot().unwrap();
        for id in ids.iter() {
            let a = &s.organization.assignments[id];
            assert!(a.tags.contains("effort"));
            assert_eq!(a.folder.as_deref(), Some("city"));
        }
    });
}

#[gpui_kit::test]
fn new_tag_never_moves_to_a_different_selection(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for label in ["Select Lakeside gravel", "Tag", "Apply a new tag"] {
        p.click(label, cx);
    }
    p.check(cx, |w, cx| w.input("Weekend", cx));
    p.click("Select Lakeside gravel", cx);
    p.click("Select River meadows", cx);
    p.click("Create and tag", cx);
    p.check(cx, |w, cx| {
        assert!(
            w.find("validation-error")
                .label()
                .unwrap()
                .contains("Selection changed")
        );
        assert_eq!(w.find("Name").value(), Some("Weekend"));
        assert_eq!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .organization
                .collections
                .len(),
            5
        );
    });
}

#[gpui_kit::test]
fn smart_folder_uses_the_search_visible_when_saved(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Filters", cx);
    p.click("Save smart folder", cx);
    p.check(cx, |w, cx| {
        w.input("Lakes", cx);
        w.click("search", cx);
        w.input("Lakeside", cx);
    });
    p.click("Save folder", cx);
    p.check(cx, |_, cx| {
        let index = &p.view.read(cx).results.as_ref().unwrap().index;
        let saved = index.snapshot.organization.collections.last().unwrap();
        assert_eq!(saved.name, "Lakes");
        assert_eq!(saved.query.as_ref().unwrap().search, "Lakeside");
        assert_eq!(index.shelf(&saved.id).count, 1);
    });
}

#[gpui_kit::test]
fn gpx_picker_authority_conflicts_and_late_files(cx: &mut TestAppContext) {
    for (verified, conflict) in [(false, false), (true, false), (true, true)] {
        let p = Preview::open(1440., 940., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        p.view.update(cx, |v, _| v.ops.verified_picker = verified);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("River meadows.gpx");
        if conflict {
            std::fs::write(&file, "keep").unwrap();
        }
        p.click("Select River meadows", cx);
        p.click("Export GPX", cx);
        let dialog = cx.read(|cx| p.view.read(cx).ops.dialog.as_ref().unwrap().1);
        p.click("Choose folder", cx);
        cx.simulate_path_prompt_response(|_| Some(vec![dir.path().into()]));
        cx.run_until_parked();
        if !verified || conflict {
            p.check(cx, |w, cx| {
                assert!(p.view.read(cx).ops.dialog.as_ref().unwrap().1 == dialog);
                assert_eq!(
                    w.find("confirm-change").label(),
                    Some(if conflict {
                        "Keep both"
                    } else {
                        "Export 1 GPX file"
                    })
                );
                assert_eq!(file.exists(), conflict);
                if !conflict {
                    std::fs::write(&file, "keep").unwrap();
                }
                w.click("confirm-change", cx);
            });
            cx.run_until_parked();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
            assert!(dir.path().join("River meadows (2).gpx").exists());
        } else {
            assert!(file.exists());
        }
        p.check(cx, |w, cx| {
            assert!(w.try_find("change-dialog").is_none());
            assert!(w.find("export-details").visible());
            assert!(p.view.read(cx).selection.ids().is_empty());
        });
        p.update(cx, |_, cx| {
            p.view
                .read(cx)
                .controller
                .clone()
                .update(cx, crate::controller::Controller::disconnect)
        });
        cx.read(|cx| assert!(p.view.read(cx).controller.read(cx).export_report.is_none()));
    }
}

#[gpui_kit::test]
fn file_actions_report_success_and_reject_a_changed_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Select Lakeside gravel", cx);
    p.click("Export GPX", cx);
    assert!(!cx.did_prompt_for_paths());
    p.check(cx, |w, cx| {
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        w.press("enter", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("change-dialog").is_none());
        assert_eq!(w.find("export-selection").focused(), Some(true));
    });
    assert!(!cx.did_prompt_for_paths());
    p.click("Export GPX", cx);
    p.click("Choose folder", cx);
    assert!(cx.did_prompt_for_paths());
    p.check(cx, |w, _| assert!(w.find("change-dialog").visible()));
    p.view.update(cx, |v, _| {
        v.selection.toggle(v.results.as_ref().unwrap(), "1000");
    });
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    cx.run_until_parked();
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("The library or selection changed")
        );
        assert!(w.try_find("confirm-change").is_none());
    });
    p.click("Close", cx);
    p.click("Export GPX", cx);
    p.click("Choose folder", cx);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        assert!(w.try_find("sheet-heading").is_none());
        assert_eq!(p.view.read(cx).selection.ids().len(), 2);
    });
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    p.click("Settings", cx);
    p.click("Save backup", cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    p.click("Preview restore", cx);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    p.check(cx, |w, _| assert!(w.try_find("change-dialog").is_none()));
    p.click("Save backup", cx);
    assert!(cx.did_prompt_for_new_path());
    let path = dir.path().join("Routesmith.json");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert!(path.exists());
    p.check(cx, |w, _| {
        assert_eq!(w.find("status").label(), Some("Library backup saved."))
    });
    let before = cx.read(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .clone()
    });
    p.click("Preview restore", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        let impact = w.find("change-details");
        let text = impact.label().unwrap();
        assert!(text.contains(&before.account) && text.contains("Replace local organization"));
        assert_eq!(
            w.find("confirm-change").label(),
            Some("Replace organization")
        );
        assert_eq!(w.find("cancel-change").focused(), Some(true));
        w.press("escape", cx);
    });
    let foreign = std::fs::read_to_string(&path)
        .unwrap()
        .replace(&before.account, "990009");
    std::fs::write(&path, foreign).unwrap();
    p.click("Preview restore", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        let state = p.view.read(cx).controller.read(cx);
        assert!(
            state
                .error
                .as_deref()
                .unwrap()
                .contains("different Komoot account")
        );
        assert_eq!(state.snapshot().unwrap().version, before.version);
        assert!(w.try_find("confirm-change").is_none());
    });
}

fn add_smart(
    p: &Preview,
    cx: &mut TestAppContext,
    name: &str,
    query: routesmith_domain::library::Query,
) -> String {
    use routesmith_domain::library::{Edit, Kind};
    p.update(cx, |_, cx| {
        p.view.read(cx).controller.clone().update(cx, |c, cx| {
            c.organize(
                Edit::Create {
                    name: name.into(),
                    kind: Kind::Smart,
                    query: Some(query),
                },
                cx,
            )
        });
    });
    cx.update(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .organization
            .collections
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .id
            .clone()
    })
}

#[gpui_kit::test]
fn saved_search_export_keeps_tracks_and_exposes_the_report(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::theme::set_text_scale(1.5, cx);
    });
    let folder = tempfile::tempdir().unwrap();
    let original = folder.path().join("River meadows.gpx");
    std::fs::write(&original, "previous").unwrap();
    let search = add_smart(&p, cx, "Current trips", super::blank("all"));
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| v.reset_query(&search, w, cx))
    });
    p.click("Select all matching routes", cx);
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            let ids = v
                .ids()
                .filter(|id| v.selection.ids().contains(*id))
                .map(str::to_owned)
                .collect::<Vec<_>>();
            assert_eq!(ids.len(), 9);
            let trigger = cx.focus_handle();
            v.preview_intent(
                crate::controller::Intent::ChooseFolder(ids),
                &trigger,
                w,
                cx,
            );
        })
    });
    let keyboard_confirm = |label: &str, cx: &mut TestAppContext| {
        p.check(cx, |w, cx| {
            assert_eq!(w.find("cancel-change").focused(), Some(true));
            assert_eq!(w.find("confirm-change").label(), Some(label));
            assert!(
                w.find("change-details")
                    .label()
                    .unwrap()
                    .contains("River meadows.gpx")
            );
            w.press("tab", cx);
        });
        p.check(cx, |w, cx| {
            assert_eq!(w.find("confirm-change").focused(), Some(true));
            w.press(
                if label == "Choose folder" {
                    "enter"
                } else {
                    "space"
                },
                cx,
            );
        });
    };
    keyboard_confirm("Choose folder", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![folder.path().to_owned()]));
    cx.run_until_parked();
    p.check(cx, |w, _| {
        assert!(
            w.find("change-details")
                .label()
                .unwrap()
                .contains(&folder.path().display().to_string())
        )
    });
    keyboard_confirm("Keep both", cx);
    p.check(cx, |w, cx| {
        assert!(w.try_find("sheet-heading").is_none());
        assert!(w.find("export-details").visible());
        w.click("export-details", cx);
    });
    p.check(cx, |w, cx| {
        let report = w.find("export-report");
        let text = report.label().unwrap();
        assert_eq!(report.role(), Some(gpui_kit::Role::Label));
        assert_eq!(w.find_all_by_label(text).len(), 1);
        let summary = "9 exported · 0 skipped";
        assert_eq!(w.find("status").label(), Some(summary));
        assert_eq!(
            w.find_all_by_role(gpui_kit::Role::Status)
                .iter()
                .filter(|el| el.label() == Some(summary))
                .count(),
            1
        );
        assert!(text.contains("River meadows.gpx → River meadows (2).gpx"));
        assert_eq!(text.lines().count(), 9);
        let snapshot = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        let river = snapshot
            .inventory
            .routes
            .iter()
            .find(|r| r.title == "River meadows")
            .unwrap();
        let file = std::fs::read_to_string(folder.path().join("River meadows (2).gpx")).unwrap();
        let points = river
            .segments
            .iter()
            .flatten()
            .map(|pt| format!("<trkpt lat=\"{}\" lon=\"{}\">", pt.lat, pt.lon))
            .collect::<Vec<_>>();
        assert!(!points.is_empty());
        assert_eq!(
            file.lines()
                .filter(|line| line.starts_with("<trkpt"))
                .map(|line| line.split_inclusive('>').next().unwrap())
                .collect::<Vec<_>>(),
            points
        );
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "previous");
        w.press("tab", cx);
    });
    p.check(cx, |w, cx| {
        if w.find("notice-content").focused() != Some(true) {
            w.press("tab", cx);
        }
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("notice-content").focused(), Some(true));
        w.press("end", cx);
    });
    p.check(cx, |w, _| {
        assert!(
            w.find("export-report").bounds().bottom() <= w.find("notice-content").bounds().bottom()
        )
    });
    p.check(cx, |w, cx| w.press("escape", cx));
    p.check(cx, |w, _| {
        assert!(w.try_find("export-report").is_none());
        assert_eq!(w.find("export-details").focused(), Some(true));
    });
    p.check(cx, |w, cx| w.click("refresh", cx));
    p.click("GPX details", cx);
    p.check(cx, |w, _| {
        assert!(
            w.find("export-report")
                .label()
                .unwrap()
                .contains("River meadows (2).gpx")
        )
    });
}

#[gpui_kit::test]
fn blocked_removal_shows_direct_dependencies_at_large_text(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::theme::set_text_scale(1.5, cx);
    });
    let base = add_smart(&p, cx, "Base rides", super::blank("all"));
    let child = add_smart(&p, cx, "Local rides", super::blank(&base));
    add_smart(&p, cx, "Weekend rides", super::blank(&base));
    add_smart(&p, cx, "Indirect", super::blank(&child));
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| v.reset_query(&base, w, cx))
    });
    p.click("Organize", cx);
    p.click("Remove collection", cx);
    p.click("Remove", cx);
    p.check(cx, |w, cx| {
        let error = w.find("validation-error");
        let label = error.label().unwrap();
        assert_eq!(error.role(), Some(gpui_kit::Role::Alert));
        assert_eq!(w.find_all_by_label(label).len(), 1);
        assert!(
            label.contains("Local rides")
                && label.contains("Weekend rides")
                && !label.contains("Indirect")
        );
        assert!(error.bounds().right() <= w.find("prompt").bounds().right());
        w.press("tab", cx);
        w.press("end", cx);
    });
    p.check(cx, |w, _| {
        assert!(w.find("validation-error").bounds().bottom() <= w.find("prompt").bounds().bottom())
    });
}

#[gpui_kit::test]
fn empty_archived_search_and_empty_archive(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut query = super::blank("archive");
    query.search = "no such route".into();
    let child = add_smart(&p, cx, "Old trips", query);
    for grid in [false, true] {
        if grid {
            p.click("Grid", cx);
        }
        p.update(cx, |w, cx| {
            p.view.update(cx, |v, cx| v.reset_query(&child, w, cx))
        });
        p.check(cx, |w, cx| {
            assert_eq!(p.view.read(cx).grid, grid);
            assert_eq!(w.find("empty-heading").label(), Some("No matching routes"));
            assert!(w.try_find("update").is_none());
            assert!(w.try_find("clear-filters").is_none());
        });
        p.click("Back to all routes", cx);
        p.check(cx, |_, cx| assert_eq!(p.view.read(cx).query.base, "all"));
    }
    let mut s = standard_snapshot();
    for a in s.organization.assignments.values_mut() {
        a.archived = false;
    }
    p.update(cx, |_, cx| {
        p.view.read(cx).controller.clone().update(cx, |c, cx| {
            c.index = Some(crate::model::LibraryIndex::new(std::sync::Arc::new(s)).into());
            cx.notify();
        })
    });
    p.click("Archive, 0", cx);
    for grid in [true, false] {
        if !grid {
            p.click("List", cx);
        }
        p.check(cx, |w, cx| {
            assert_eq!(p.view.read(cx).grid, grid);
            assert_eq!(w.find("empty-heading").label(), Some("No archived routes"));
            assert!(w.try_find("update").is_none());
        });
    }
}

#[gpui_kit::test]
fn nested_home_setup_retains_scope(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let parent = add_smart(&p, cx, "Nearby rides", super::blank("near"));
    let child = add_smart(&p, cx, "Local rides", super::blank(&parent));
    p.update(cx, |w, cx| {
        p.view.update(cx, |v, cx| v.reset_query(&child, w, cx))
    });
    p.click("Choose home", cx);
    p.check(cx, |w, cx| {
        w.click("Town or coordinates", cx);
        w.input("Krakow", cx);
    });
    p.click("Save home", cx);
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert_eq!(v.query.base, child);
        let index = &v.results.as_ref().unwrap().index;
        assert!(index.snapshot.preferences.home.is_some());
        assert_eq!(index.shelf(&child).count, index.shelf("near").count);
        assert!(w.try_find("home-settings").is_none());
    });
}

#[gpui_kit::test]
fn near_home_opens_directly_after_an_automatic_settings_save(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for action in [
        "Settings",
        "Opening view, List",
        "Grid",
        "Near home, 0",
        "Choose home",
    ] {
        p.click(action, cx);
    }
    p.check(cx, |w, cx| {
        assert!(w.find("Town or coordinates").visible());
        let prefs = &p
            .view
            .read(cx)
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .preferences;
        assert!(prefs.home.is_none());
        assert_eq!(prefs.view, "grid");
    });
}

#[gpui_kit::test]
fn first_login_opens_library_and_services_are_opt_in(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.update(cx, |_, cx| {
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, crate::controller::Controller::disconnect)
    });
    p.click("Connect Komoot", cx);
    p.check(cx, |w, cx| {
        w.input("sample", cx);
        w.press("enter", cx);
    });
    p.check(cx, |w, cx| {
        w.input("fixture", cx);
        w.press("enter", cx);
    });
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        let s = v.controller.read(cx).snapshot().unwrap();
        assert!(s.history.is_empty() && !s.schedule.enabled && !s.policy.enabled);
        assert!(s.preferences.geocoder.is_empty() && !s.preferences.nextgis);
        assert!(w.try_find("open-routes").is_none() && w.try_find("sheet-heading").is_none());
        assert!(w.find("search").visible() && v.search.focus_handle(cx).is_focused(w));
    });
    p.click("Settings", cx);
    p.check(cx, |w, cx| w.click("connections", cx));
    p.check(cx, |w, cx| w.click("setup-services", cx));
    for id in ["manage-ai", "manage-nextgis", "advanced"] {
        p.check(cx, |w, cx| {
            assert!(w.find("open-routes").visible());
            w.within("notice-content").click(id, cx);
        });
        p.check(cx, |w, cx| {
            w.click(
                if id == "advanced" {
                    "done"
                } else {
                    "close-service"
                },
                cx,
            )
        });
    }
    p.check(cx, |w, cx| {
        w.within("notice-content").click("street-map-setting", cx)
    });
    p.check(cx, |w, cx| {
        assert!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .preferences
                .disable_online_map
        );
        w.click("setup-geocoder", cx);
    });
    p.check(cx, |w, cx| {
        let s = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        assert_eq!(
            s.preferences.geocoder,
            "https://nominatim.openstreetmap.org/reverse"
        );
        assert!(!s.preferences.private_points && !s.preferences.nextgis && !s.schedule.enabled);
        w.click("setup-geocoder", cx);
    });
    p.click("Open library", cx);
    p.check(cx, |w, cx| {
        assert!(w.find("search").visible());
        assert!(
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .preferences
                .geocoder
                .is_empty()
        );
    });
}
