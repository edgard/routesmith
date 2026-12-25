//! Render the same ten views in every local size, unit and Kit text setting.
use super::*;
use gpui_kit::{px, size};

pub(super) async fn run(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    let service = cx.update(|cx| view.read(cx).controller.clone());
    cx.update(|cx| service.update(cx, |c, cx| c.analyze(cx)));
    cx.update(|cx| service.read(cx).wait_idle()).await;
    for imperial in [false, true] {
        let units = if imperial { "mi" } else { "km" };
        if imperial {
            cx.update(|cx| {
                service.update(cx, |c, cx| c.save_preferences(|p| p.imperial = true, cx))
            });
            cx.update(|cx| service.read(cx).wait_idle()).await;
        }
        for scale in [100, 150] {
            cx.update(|cx| crate::theme::set_text_scale(scale as f32 / 100., cx));
            for (width, height) in [(1440, 940), (1280, 800), (1024, 720)] {
                handle
                    .update(cx, |_, w, _| {
                        w.resize(size(px(width as f32), px(height as f32)))
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                for (id, scene) in [
                    ("List", "list"),
                    ("Grid", "grid"),
                    ("Map", "map"),
                    ("List", ""),
                    ("select-all", ""),
                    ("update", "update"),
                    ("cancel-update", ""),
                    ("clear-selection", ""),
                    ("review", ""),
                    ("batch-inspect-0", "review"),
                    ("back-map", ""),
                    ("batch-back", ""),
                    ("duplicates", "duplicates"),
                    ("back-map", ""),
                    ("Settings", ""),
                    ("update-preferences", "preferences"),
                    ("connections", "connections"),
                    ("library-data", ""),
                    ("History", "history"),
                    ("Settings", "settings"),
                    ("shelf-all", ""),
                ] {
                    let nav = matches!(id, "History" | "Settings" | "shelf-all" | "duplicates");
                    if nav && width == 1024 {
                        handle.update(cx, |_, w, cx| w.click("browse", cx)).unwrap();
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                    }
                    handle.update(cx, |_, w, cx| w.click(id, cx)).unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    if scene.is_empty() {
                        continue;
                    }
                    handle
                        .update(cx, |_, w, cx| {
                            w.render_frame(cx);
                            assert_eq!(
                                w.viewport_size(),
                                size(px(width as f32), px(height as f32))
                            );
                            let key = format!("p5-{width}-{units}-{scale}-{scene}");
                            let mut line = key.clone();
                            for name in [
                                "rail",
                                "browse",
                                "wordmark",
                                "cover",
                                "totals",
                                "scope",
                                "account",
                                "route-1000",
                                "heading",
                                "footer",
                                "map",
                                "map-controls",
                                "profile",
                                "review-apply",
                                "review-removal",
                                "back-library",
                                "run-id",
                                "update-preferences",
                                "update-options",
                                "cancel-update",
                                "submit-update",
                                "review",
                                "search",
                            ] {
                                if let Some(item) = w.try_find(name) {
                                    let b = item.bounds();
                                    line.push_str(&format!(
                                        " {name}={},{},{},{}",
                                        f32::from(b.left()),
                                        f32::from(b.top()),
                                        f32::from(b.size.width),
                                        f32::from(b.size.height)
                                    ));
                                }
                            }
                            println!("{line}");
                            if let Some(brand) = w.try_find("wordmark") {
                                let b = brand.bounds();
                                assert!(
                                    b.left() >= px(0.)
                                        && b.right() <= w.find("rail").bounds().right(),
                                    "{key}"
                                );
                                assert!(
                                    b.top() >= px(0.)
                                        && b.bottom() <= w.find("shelf-all").bounds().top(),
                                    "{key}"
                                );
                            }
                            if let Some(cover) = w.try_find("cover") {
                                let heading = w.find("heading").bounds();
                                let totals = w.find("totals").bounds();
                                assert_eq!(
                                    heading.size.height,
                                    px(48. * scale as f32 / 100.),
                                    "{key}"
                                );
                                assert!(
                                    heading.bottom() <= totals.top()
                                        && totals.bottom() <= cover.bounds().bottom(),
                                    "{key}"
                                );
                            }
                            if let Some(account) = w.try_find("account") {
                                assert!(
                                    w.find("scope").bounds().right() <= account.bounds().left(),
                                    "{key}"
                                );
                                assert!(
                                    account.bounds().right() <= w.find("footer").bounds().right(),
                                    "{key}"
                                );
                            }
                            if scene == "list" && width == 1280 && scale == 100 {
                                let left = w.find("filters").bounds().left();
                                assert!(f32::from(left - px(622.)).abs() <= 8., "{key} {left:?}");
                            }
                            if matches!(
                                scene,
                                "settings" | "preferences" | "connections" | "history"
                            ) {
                                assert_eq!(w.find("footer").bounds().size.height, px(84.), "{key}");
                            }
                            if scene == "duplicates" && width == 1024 {
                                for (id, x, width) in
                                    [("defer-pair", 635., 169.), ("review-removal", 816., 184.)]
                                {
                                    let b = w.find(id).bounds();
                                    assert!(
                                        f32::from(b.left() - px(x)).abs() <= 8.
                                            && f32::from(b.size.width - px(width)).abs() <= 8.,
                                        "{key} {id} {b:?}"
                                    );
                                }
                            }
                            if scene == "map" {
                                for mode in ["List", "Grid", "Map"] {
                                    let bounds = w.find(mode).bounds();
                                    assert!(
                                        bounds.size.width >= px(84. * scale as f32 / 100. - 1.)
                                            && bounds.right() <= px(width as f32),
                                        "{key} {mode} {bounds:?}"
                                    );
                                }
                            }
                            if matches!(scene, "map" | "review" | "duplicates") {
                                assert_eq!(w.find("footer").bounds().size.height, px(84.), "{key}");
                                if scene == "review" {
                                    assert_eq!(
                                        w.find("profile").bounds().size.height,
                                        px(if width == 1440 { 94. } else { 84. }),
                                        "{key}"
                                    );
                                }
                            }
                            if scene == "grid" && scale == 100 && width == 1024 {
                                let last = w.find("route-997").bounds();
                                assert_eq!(
                                    last.bottom(),
                                    w.find("footer").bounds().top() - px(4.),
                                    "{key}"
                                );
                            }
                            let expected = match scene {
                                "list" | "grid" => "review",
                                "review" => "review-apply",
                                "update" => {
                                    assert_eq!(w.find("cancel-update").focused(), Some(true));
                                    for id in [
                                        "update-title",
                                        "update-description",
                                        "update-stops",
                                        "update-auto",
                                        "update-review",
                                        "submit-update",
                                        "cancel-update",
                                    ] {
                                        let button = w.find(id);
                                        let bounds = button.bounds();
                                        assert!(
                                            button.visible()
                                                && bounds.left() >= px(0.)
                                                && bounds.top() >= px(0.)
                                                && bounds.right() <= px(width as f32)
                                                && bounds.bottom() <= px(height as f32),
                                            "{key} {id} {bounds:?}"
                                        );
                                    }
                                    "submit-update"
                                }
                                "map" => "map",
                                "duplicates" => "review-removal",
                                "history" => "run-id",
                                _ => "back-library",
                            };
                            assert!(w.find(expected).visible(), "{key}");
                            if scene == "list" || scene == "grid" {
                                assert!(w.find("totals").label().unwrap().contains(units));
                                if scene == "grid" {
                                    let select = w.find("select-1000").bounds();
                                    let heart = w.find("favorite-1000").bounds();
                                    assert!(
                                        (select.center().y - heart.center().y).abs() <= px(1.),
                                        "{key}"
                                    );
                                    let inset = |id: &str| {
                                        w.find(format!("grid-ascent-{id}")).bounds().left()
                                            - w.find(format!("route-{id}")).bounds().left()
                                    };
                                    assert!(
                                        (inset("1000") - inset("999")).abs() <= px(1.),
                                        "{key}"
                                    );
                                }
                                if scene == "grid" && width == 1440 && scale == 100 {
                                    let last = w.find("route-992").bounds();
                                    let footer = w.find("footer").bounds();
                                    assert!(last.bottom() <= footer.top(), "{key}");
                                    assert!(
                                        w.find("select-all").bounds().top() >= footer.top(),
                                        "{key}"
                                    );
                                }
                                assert_eq!(
                                    w.find("route-1000").bounds().top()
                                        == w.find("route-999").bounds().top(),
                                    scene == "grid"
                                );
                            } else if scene == "duplicates" {
                                assert!(
                                    w.find("pair-summary").visible()
                                        && w.find("comparison-details").visible()
                                );
                            } else if nav {
                                assert_eq!(w.find("heading").label(), Some(id));
                            }
                            capture(w, &key);
                        })
                        .unwrap();
                }
            }
        }
    }
}
