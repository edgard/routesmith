use super::{Library, init};
use gpui_kit::{
    App, AppContext, ElementInputHandler, Entity, TestAppContext, Window, WindowHandle,
    base::Root,
    px, size,
    test::{TestEventExt, TestInput, TestQueryExt, TestWindowExt},
};

pub(crate) struct Preview {
    pub(crate) handle: WindowHandle<Root>,
    pub(crate) view: Entity<Library>,
}

impl Preview {
    pub(crate) fn open(width: f32, height: f32, cx: &mut TestAppContext) -> Self {
        Self::with_fixture(width, height, "standard", cx)
    }

    pub(crate) fn with_fixture(
        width: f32,
        height: f32,
        fixture: &'static str,
        cx: &mut TestAppContext,
    ) -> Self {
        cx.update(init);
        let mut content = None;
        let handle = cx.open_window(size(px(width), px(height)), |window, cx| {
            let controller = cx.new(|cx| super::Controller::for_fixture(fixture, cx));
            let library = cx.new(|cx| Library::new(controller, window, cx));
            content = Some(library.clone());
            Root::new(library, window, cx)
        });
        let preview = Self {
            handle,
            view: content.unwrap(),
        };
        cx.run_until_parked();
        preview.update(cx, |window, cx| {
            window.render_frame(cx);
            let state = preview.view.read(cx).controller.read(cx);
            assert!(state.error.is_none(), "{:?}", state.error);
            assert!(!state.busy);
        });
        preview
    }

    pub(crate) fn update(&self, cx: &mut TestAppContext, run: impl FnOnce(&mut Window, &mut App)) {
        cx.update_window(self.handle.into(), |_, window, cx| run(window, cx))
            .unwrap();
        cx.run_until_parked();
    }

    pub(crate) fn check(&self, cx: &mut TestAppContext, check: impl FnOnce(&mut Window, &mut App)) {
        self.update(cx, |window, cx| {
            window.render_frame(cx);
            check(window, cx);
        });
    }

    pub(crate) fn scroll_updates(&self, cx: &mut TestAppContext) {
        self.check(cx, |w, cx| {
            w.scroll(
                "update-form",
                gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                    gpui_kit::px(0.),
                    gpui_kit::px(-800.),
                )),
                cx,
            )
        });
    }

    pub(crate) fn click(&self, label: &'static str, cx: &mut TestAppContext) {
        self.update(cx, |window, cx| {
            window.render_frame(cx);
            let button = window.find_by_label(label);
            assert!(button.visible());
            window.pointer_down(button.bounds().center(), gpui_kit::MouseButton::Left, cx);
            window.pointer_up(button.bounds().center(), gpui_kit::MouseButton::Left, cx);
        });
    }
}

#[test]
fn linux_client_frame_is_outside_the_library() {
    use super::library::client_area;
    use gpui_kit::{Edges, Tiling};

    let library = size(px(1440.), px(940.));
    let floating = size(px(1482.), px(1016.));
    let tiled = size(px(1440.), px(974.));
    assert_eq!(
        client_area(floating, Edges::all(px(20.)), Tiling::default()),
        library
    );
    assert_eq!(
        client_area(tiled, Edges::all(px(0.)), Tiling::tiled()),
        library
    );
}

#[gpui_kit::test]
fn reference_bounds(cx: &mut TestAppContext) {
    for (width, height, rail, cover, pad, foot) in [
        (1440., 940., 320., 168., 40., 84.),
        (1280., 800., 264., 144., 24., 72.),
        (1024., 720., 0., 144., 24., 72.),
    ] {
        let p = Preview::open(width, height, cx);
        p.update(cx, |window, _| {
            let banner = window.find("cover").bounds();
            assert_eq!(banner.left(), px(rail));
            assert_eq!(banner.size, size(px(width - rail), px(cover)));
            let heading = window.find("heading").bounds();
            assert_eq!(heading.left(), px(rail + pad));
            if width == 1280. {
                assert_eq!(window.find("New folder").bounds().left(), px(212.));
                assert_eq!(window.find("shelf-all").bounds().top(), px(88.));
                assert_eq!(window.find("Settings").bounds().top(), px(752.));
            }
            if width == 1440. {
                assert_eq!(heading.top(), px(60.));
            }
            assert_eq!(window.find("footer").bounds().top(), px(height - foot));
            assert_eq!(window.find("search").label(), Some("Search routes"));
            assert_eq!(window.find("search").bounds().size.height, px(40.));
        });
    }
}

#[gpui_kit::test]
fn compact_toolbar_keeps_search_space_and_button_names_at_large_text(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    let (large, normal) = if cfg!(target_os = "macos") {
        ("cmd-=", "cmd-0")
    } else {
        ("ctrl-=", "ctrl-0")
    };
    p.update(cx, |window, cx| {
        window.press("/", cx);
        window.press(large, cx);
    });
    p.check(cx, |window, cx| {
        assert_eq!(window.find("heading").bounds().size.height, px(72.));
        assert_eq!(window.find("route-1000").bounds().size.height, px(90.));
        assert!(window.find("search").bounds().size.width >= px(400.));
        assert_eq!(window.find("filters").label(), Some("Filters"));
        assert_eq!(window.find("refresh").label(), Some("Refresh"));
        assert_eq!(window.find("search").focused(), Some(true));
        window.press(normal, cx);
    });
    p.check(cx, |window, _| {
        assert_eq!(window.find("heading").bounds().size.height, px(48.));
        assert_eq!(window.find("route-1000").bounds().size.height, px(60.));
    });
}

#[gpui_kit::test]
fn search_accepts_composition_and_literal_slash(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.update(cx, |window, cx| window.press("/", cx));
    p.update(cx, |window, cx| {
        let search = window.find("search");
        assert_eq!(search.focused(), Some(true));
        let input = p.view.read(cx).search.clone();
        let mut editor = TestInput::new(ElementInputHandler::new(search.bounds(), input), window);
        editor.compose_text(None, "Ojco", Some(4..4), cx);
        assert!(editor.marked_text_range(cx).is_some());
        editor.commit_text("Ojców", cx);
        assert_eq!(editor.marked_text_range(cx), None);
        // Candidate updates replace only the marked suffix, in UTF-16 offsets.
        editor.compose_text(None, "にほん", Some(3..3), cx);
        assert_eq!(editor.marked_text_range(cx), Some(5..8));
        editor.compose_text(None, "日本", Some(0..2), cx);
        assert_eq!(editor.marked_text_range(cx), Some(5..7));
        editor.compose_text(None, "", None, cx);
        assert_eq!(editor.marked_text_range(cx), None);
    });
    p.update(cx, |window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("search").value(), Some("Ojców"));
        window.input("/", cx);
        assert_eq!(window.find("search").value(), Some("Ojców/"));
    });
}

#[gpui_kit::test]
fn escape_closes_filters_before_clearing_search_and_restores_focus(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.update(cx, |window, cx| {
        window.press("/", cx);
        window.input("Niepołomice", cx);
    });
    p.click("Filters", cx);
    p.check(cx, |window, cx| {
        assert!(window.find("Sport").visible());
        window.press("tab", cx);
        window.press("escape", cx);
    });
    p.check(cx, |window, _| {
        assert!(window.try_find("Sport").is_none());
        assert_eq!(window.find("search").value(), Some("Niepołomice"));
        assert_eq!(window.find("filters").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn cancel_gets_focus_and_escape_restores_trigger(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Route summary", cx);
    p.update(cx, |window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find_by_label("Cancel").focused(), Some(true));
        window.press("escape", cx);
    });
    p.update(cx, |window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("summary").focused(), Some(true));
        assert!(window.try_find("dialog").is_none());
    });
}

#[gpui_kit::test]
fn summary_copies_only_the_filtered_totals_after_confirmation(cx: &mut TestAppContext) {
    let p = Preview::open(1280., 800., cx);
    p.click("No folder, 2", cx);
    p.click("Route summary", cx);
    p.click("Cancel", cx);
    p.update(cx, |_, cx| assert!(cx.read_from_clipboard().is_none()));
    p.click("Route summary", cx);
    p.click("Copy summary", cx);
    p.update(cx, |_, cx| {
        let text = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(text, "2 routes   ·   124.9 km   ·   1,338 m ascent");
    });
}

#[gpui_kit::test]
fn offline_workflow_favorite_survives_refresh_and_failure(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.check(cx, |window, _| {
        assert_eq!(window.find("shelf-all").label(), Some("All routes, 9"));
        assert_eq!(window.find("shelf-archive").label(), Some("Archive, 2"));
        assert_eq!(
            window.find("favorite-997").label(),
            Some("Favorite Lakeside gravel")
        );
    });
    p.click("Favorite Lakeside gravel", cx);
    p.check(cx, |window, _| {
        assert_eq!(window.find("shelf-favorites").label(), Some("Favorites, 4"));
        assert_eq!(
            window.find("favorite-997").label(),
            Some("Unfavorite Lakeside gravel")
        );
    });
    p.click("Refresh", cx);
    p.click("Favorites, 4", cx);
    p.check(cx, |window, cx| {
        assert_eq!(
            p.view.read(cx).ids().collect::<Vec<_>>(),
            ["1000", "998", "997", "995"]
        );
        assert_eq!(
            window.find("favorite-997").label(),
            Some("Unfavorite Lakeside gravel")
        );
        let controller = p.view.read(cx).controller.clone();
        controller.update(cx, |c, _| c.fail_next_refresh());
    });
    p.click("Refresh", cx);
    p.check(cx, |window, cx| {
        assert!(window.find("retry").visible());
        assert!(window.find("route-997").visible());
        assert!(p.view.read(cx).controller.read(cx).error.is_some());
    });
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("sheet-heading").label(),
            Some("Couldn’t refresh your routes")
        )
    });
    p.click("Stay offline", cx);
    p.check(cx, |window, _| {
        assert!(
            window
                .find("status")
                .label()
                .unwrap()
                .starts_with("Offline")
        );
        assert!(window.try_find("refresh").is_none());
        assert_eq!(window.find("retry").label(), Some("Retry refresh"));
        assert!(window.find("route-997").visible());
    });
    p.click("Retry refresh", cx);
    p.check(cx, |window, cx| {
        assert!(window.try_find("retry").is_none());
        assert!(p.view.read(cx).controller.read(cx).error.is_none());
        assert_eq!(
            window.find("favorite-997").label(),
            Some("Unfavorite Lakeside gravel")
        );
    });
}

#[gpui_kit::test]
fn compact_navigation_restores_focus_and_updates_matches(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Browse", cx);
    p.check(cx, |window, cx| {
        assert_eq!(window.find("sheet-content").bounds().size.width, px(304.));
        window.press("escape", cx);
    });
    p.check(cx, |window, _| {
        assert!(window.try_find("sheet-content").is_none());
        assert_eq!(window.find("browse").focused(), Some(true));
    });
    cx.update(|cx| crate::theme::set_text_scale(1.5, cx));
    p.click("Browse", cx);
    p.click("No folder, 2", cx);
    p.check(cx, |window, cx| {
        assert!(window.try_find("sheet-content").is_none());
        assert_eq!(window.find("browse").focused(), Some(true));
        assert_eq!(window.find("heading").label(), Some("No folder"));
        assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), ["994", "992"]);
    });
}

#[gpui_kit::test]
fn empty_state_clears_and_shelves_reset_the_query(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Near home, 0", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("empty-heading").label(),
            Some("Choose a home location")
        )
    });
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Choose home", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("Town or coordinates").focused(), Some(true));
        w.input("Krakow", cx);
    });
    p.click("Save home", cx);
    p.check(cx, |w, cx| {
        let v = p.view.read(cx);
        assert_eq!(w.find("heading").label(), Some("Near home"));
        assert!(v.ids().count() > 0);
        assert!(w.try_find("empty").is_none());
        let s = v.controller.read(cx).snapshot().unwrap();
        assert_eq!(s.preferences.home.as_ref().unwrap().radius, 10);
        assert!(s.history.is_empty());
    });
    p.click("Kraków, 4", cx);
    p.check(cx, |window, cx| {
        assert!(window.try_find("empty").is_none());
        window.press("/", cx);
        window.input("absent", cx);
    });
    p.check(cx, |w, _| {
        assert_eq!(w.find("empty-heading").label(), Some("No matching routes"))
    });
    p.click("Clear search and filters", cx);
    p.check(cx, |w, cx| {
        assert_eq!(p.view.read(cx).ids().count(), 4);
        assert!(w.try_find("empty").is_none());
        w.press("/", cx);
        w.input("absent", cx);
    });
    p.click("Archive, 2", cx);
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), ["991", "990"]);
        assert!(window.find("route-991").visible());
        assert!(window.find("search").value().unwrap_or_default().is_empty());
    });
}

#[gpui_kit::test]
fn list_reaches_the_last_row_and_returns_to_the_first(cx: &mut TestAppContext) {
    let p = Preview::with_fixture(1440., 940., "overview", cx);
    p.update(cx, |window, cx| {
        window.press("pagedown", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("count-all").bounds().center().x,
            window.find("count-archive").bounds().center().x
        );
        assert!(window.try_find("route-100000").is_none());
        window.press("pageup", cx);
    });
    for position in [0, 9999, 0] {
        p.update(cx, |window, cx| {
            let library = p.view.read(cx);
            assert_eq!(library.ids().count(), 10_000);
            window.press(if position == 0 { "home" } else { "end" }, cx);
            window.render_frame(cx);
            let bounds = window.find("list-area").bounds();
            let row = window.find(format!("route-{}", 100000 + position));
            assert!(row.visible());
            assert_eq!(row.bounds().size.height, px(64.));
            if position == 0 {
                assert_eq!(row.bounds().top(), bounds.top());
                assert!(window.try_find("route-109999").is_none());
            } else {
                assert_eq!(row.bounds().bottom(), bounds.bottom());
                assert_eq!(
                    window.find("count-all").bounds().center().x,
                    window.find("count-archive").bounds().center().x
                );
                assert!(window.try_find("route-100000").is_none());
            }
            assert!((1..80).contains(&p.view.read(cx).rows.peak.get()));
        });
    }
    p.click("Grid", cx);
    p.click("Select all matching routes", cx);
    for (key, id) in [("home", 100000), ("end", 109999), ("home", 100000)] {
        p.update(cx, |window, cx| {
            window.press(key, cx);
            window.render_frame(cx);
            let area = window.find("list-area").bounds();
            let card = window.find(format!("route-{id}"));
            assert!(card.visible());
            assert_eq!(card.bounds().size.height, px(190.));
            if key == "home" {
                assert_eq!(card.bounds().top(), area.top());
            } else {
                assert_eq!(card.bounds().bottom() + px(14.), area.bottom());
            }
            assert_eq!(window.find(format!("select-{id}")).checked(), Some(true));
            assert!(
                window
                    .find("status")
                    .label()
                    .unwrap()
                    .starts_with("10000 selected")
            );
            assert!((1..80).contains(&p.view.read(cx).rows.peak.get()));
        });
    }
}

#[gpui_kit::test]
fn refresh_keeps_the_library_searchable_while_writes_are_disabled(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.update(cx, |window, cx| {
        let controller = p.view.read(cx).controller.clone();
        controller.update(cx, |service, cx| service.refresh(cx));
        window.render_frame(cx);
        assert!(window.find("route-997").visible());
        assert_eq!(window.find("refresh").disabled(), Some(true));
        assert_eq!(window.find("favorite-997").disabled(), Some(true));
        assert_eq!(
            window.find("status").label(),
            Some("Updating offline library")
        );
        window.press("/", cx);
        window.input("Lakeside", cx);
    });
    p.check(cx, |window, cx| {
        assert_eq!(p.view.read(cx).ids().collect::<Vec<_>>(), ["997"]);
        assert_eq!(window.find("search").value(), Some("Lakeside"));
        assert_ne!(window.find("refresh").disabled(), Some(true));
        assert!(window.find("favorite-997").visible());
    });
}

#[gpui_kit::test]
fn keyboard_navigation_returns_to_the_active_destination(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Archive, 2", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("shelf-archive").focused(), Some(true));
        w.press("tab", cx);
        assert_eq!(w.find("New smart folder").focused(), Some(true));
    });
    p.click("Settings", cx);
    p.check(cx, |window, _| {
        assert_eq!(window.find("Settings").focused(), Some(true));
    });
    cx.simulate_window_resize(p.handle.into(), size(px(1024.), px(720.)));
    p.check(cx, |window, _| {
        assert_eq!(window.find("browse").focused(), Some(true));
    });
    cx.simulate_window_resize(p.handle.into(), size(px(1440.), px(940.)));
    p.check(cx, |window, _| {
        assert_eq!(window.find("Settings").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn sidebar_counts_share_the_create_button_center(cx: &mut TestAppContext) {
    for (width, height) in [(1440., 940.), (1280., 800.), (1024., 720.)] {
        let p = Preview::open(width, height, cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        if width < 1200. {
            p.click("Browse", cx);
        }
        for scale in [1., 1.5] {
            cx.update(|cx| crate::theme::set_text_scale(scale, cx));
            p.check(cx, |w, _| {
                let x = w.find("New smart folder").bounds().center().x;
                for id in ["count-all", "count-near", "New folder", "duplicate-count"] {
                    let center = w.find(id).bounds().center().x;
                    assert!(
                        (center - x).abs() <= px(1.),
                        "{id} {width} {scale} {center:?} vs {x:?}"
                    );
                }
            });
        }
    }
}

#[gpui_kit::test]
fn expanding_an_open_drawer_keeps_keyboard_navigation(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Browse", cx);
    cx.simulate_window_resize(p.handle.into(), size(px(1280.), px(800.)));
    p.check(cx, |window, cx| {
        assert!(window.try_find("sheet-content").is_none());
        assert!(window.find("rail").visible());
        assert_eq!(window.find("shelf-all").focused(), Some(true));
        window.press("/", cx);
        assert_eq!(window.find("search").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn refresh_is_read_only_and_preserves_selection_in_list_and_map(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Select Lakeside gravel", cx);
    for id in ["refresh", "refresh-map"] {
        if id == "refresh-map" {
            p.click("Map", cx);
        }
        let before = cx.read(|cx| {
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .clone()
        });
        p.check(cx, |w, cx| w.click(id, cx));
        p.check(cx, |w, cx| {
            let view = p.view.read(cx);
            let state = view.controller.read(cx);
            let after = state.snapshot().unwrap();
            assert!(state.error.is_none());
            assert!(!std::sync::Arc::ptr_eq(&before, after));
            assert_eq!(before.organization, after.organization);
            assert_eq!(before.inventory.routes, after.inventory.routes);
            assert!(after.history.is_empty());
            if id == "refresh-map" {
                assert_eq!(w.find("map-selected").label(), Some("1 selected"));
            } else {
                assert_eq!(w.find("select-997").checked(), Some(true));
            }
            assert!(w.try_find("sheet-heading").is_none());
        });
    }
}
