//! Exercise the real preview window against the disposable standard account.
use super::*;
use gpui_kit::{px, size};

pub(super) async fn run(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    let service = cx.update(|cx| view.read(cx).controller.clone());
    for (action, scene) in [
        ("large", "library"),
        ("shelf-near", "no-home"),
        ("all-routes", ""),
        ("New folder", "new-folder"),
        ("escape", ""),
        ("New smart folder", "filters"),
        ("filters", ""),
        ("favorite-997", ""),
        ("refresh", "refresh"),
        ("select-all", "selected"),
        ("update", "update"),
        ("submit-update", "batch"),
        ("batch-inspect-0", "review"),
        ("queue", "queue"),
        ("close-queue", ""),
        ("review-alternate", "titles"),
        ("review-alternate", ""),
        ("review-title", ""),
        ("review-description", ""),
        ("review-stop", ""),
        ("quick-compare", "pair"),
        ("review-removal", "removal"),
        ("large-text", "removal-large-text"),
        ("default-text", ""),
        ("cancel-change", ""),
        ("escape", ""),
        ("compact", "compact"),
        ("large", ""),
        ("review-apply", "applied"),
        ("result-history", "history"),
        ("run-info", "run-info"),
        ("done", ""),
        ("show-changes", "restore-fields"),
        ("restore", "restore"),
        ("confirm-change", "restored"),
        ("shelf-all", ""),
        ("History", ""),
        ("reopen", "reopened"),
        ("compact", "compact-history"),
        ("large", ""),
        ("Settings", "settings"),
        ("connections", "connections"),
        ("manage-komoot", "manage-komoot"),
        ("close-service", ""),
        ("manage-ai", "manage-ai"),
        ("ai-advanced", ""),
        ("models", "pricing"),
        ("cancel", ""),
        ("manage-nextgis", "manage-nextgis"),
        ("close-service", ""),
        ("advanced", "advanced"),
        ("done", ""),
        ("update-preferences", "preferences"),
        ("Apply automatically", "defaults"),
        ("Review before applying", ""),
        ("large-text", ""),
        ("scroll-updates", "daily-large-text"),
        ("default-text", ""),
        ("scroll-updates", ""),
        ("schedule-details", "registration"),
        ("dismiss", ""),
        ("grant", "permission"),
        ("cancel-change", ""),
        ("shelf-all", ""),
        ("update", ""),
        ("update-auto", "automatic"),
        ("update-title", ""),
        ("update-description", ""),
        ("update-stops", "checks-only"),
        ("submit-update", "checked"),
        ("smallest", "smallest"),
    ] {
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                match action {
                    "scroll-updates" => w.scroll(
                        "update-form",
                        gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-800.))),
                        cx,
                    ),
                    "large-text" => {
                        w.resize(size(px(1024.), px(720.)));
                        crate::theme::set_text_scale(1.5, cx);
                    }
                    "default-text" => {
                        crate::theme::set_text_scale(1., cx);
                        w.resize(size(px(1440.), px(940.)));
                    }
                    "smallest" => w.resize(size(px(860.), px(560.))),
                    "large" => w.resize(size(px(1440.), px(940.))),
                    "compact" => w.resize(size(px(1024.), px(720.))),
                    "reopen" => service.update(cx, |c, cx| c.reopen(cx)),
                    "run-info" => {
                        let id = &service.read(cx).snapshot().unwrap().history[0].id;
                        w.click(format!("run-{id}"), cx);
                    }
                    "escape" => w.press("escape", cx),
                    _ => w.click(action, cx),
                }
            })
            .unwrap();
        cx.update(|cx| service.read(cx).wait_idle()).await;
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                let state = service.read(cx);
                assert!(state.error.is_none(), "{:?}", state.error);
                let s = state.snapshot().unwrap();
                if action == "refresh" || action == "reopen" {
                    assert!(s.organization.assignments["997"].favorite);
                }
                if state.pending.is_some() {
                    assert_eq!(w.find("cancel-change").focused(), Some(true));
                }
                if scene.is_empty() {
                    return;
                }
                capture(w, &format!("p4-{scene}"));
                if matches!(scene, "library" | "review") {
                    let account = s.account.clone();
                    service.update(cx, |c, cx| {
                        if scene == "library" {
                            c.progress = Some(routesmith_application::Progress {
                                account,
                                job: "preview".into(),
                                sequence: 1,
                                completed: 4,
                                total: 9,
                                finished: false,
                                failed: false,
                                phase: "Updating routes".into(),
                                verified: 3,
                                review: None,
                            });
                        } else {
                            c.error = Some(
                                "The route changed. Refresh to see the latest details.".into(),
                            );
                        }
                        cx.notify();
                    });
                    w.render_frame(cx);
                    assert!(w.find("activity-card").visible());
                    capture(w, &format!("p4-{scene}-notice"));
                    service.update(cx, |c, cx| {
                        c.error = None;
                        c.progress = None;
                        cx.notify();
                    });
                    w.render_frame(cx);
                }
                let s = service.read(cx).snapshot().unwrap();
                match scene {
                    "removal" | "removal-large-text" | "permission" => {
                        assert!(
                            w.find("confirm-change").bounds().bottom() <= w.viewport_size().height
                        );
                        assert_eq!(w.find("cancel-change").focused(), Some(true));
                        let theme = gpui_kit::component::Theme::global(cx);
                        assert_eq!(
                            theme.button_danger_foreground,
                            gpui_kit::Hsla::from(gpui_kit::rgb(crate::theme::PAPER))
                        );
                        assert!(w.find("loss-warning").visible());
                        assert!(
                            w.find("cancel-change").bounds().right()
                                < w.find("confirm-change").bounds().left()
                        );
                    }
                    "daily-large-text" => {
                        for id in ["grant", "Enable daily sync", "time"] {
                            let item = w.find(id);
                            assert!(
                                item.visible()
                                    && item.bounds().right() <= w.find("footer").bounds().right(),
                                "{id}"
                            );
                        }
                    }
                    "settings" => {
                        assert!(w.find("save-backup").visible() && w.find("replace").visible());
                    }
                    "new-folder" => assert_eq!(w.find("Name").focused(), Some(true)),
                    "checks-only" => {
                        assert_eq!(
                            w.find("submit-update").label(),
                            Some("Check 8 routes · Offline sample")
                        )
                    }
                    "checked" => {
                        assert_eq!(s.history[0].checked, 8);
                        assert_eq!(s.history[0].updated, 0);
                        assert!(w.try_find("sheet-heading").is_none());
                        assert_eq!(
                            w.find("result-status").label(),
                            Some("Route check complete · 8 checked")
                        );
                        assert!(w.find("result-history").visible());
                    }
                    "run-info" => {
                        let done = w.find("done").bounds();
                        assert_eq!(done.right(), px(968.));
                        assert_eq!(done.size.height, px(48.));
                    }
                    "batch" => {
                        assert!(w.try_find("map").is_none());
                        assert_eq!(s.history[0].checked, 9);
                        assert!(w.find("batch-inspect-0").visible());
                    }
                    "applied" => {
                        let run = &s.history[0];
                        assert_eq!((run.updated, run.changes.len()), (1, 1));
                        assert_eq!(run.changes[0].id, "1000");
                        assert_eq!(run.changes[0].field, "title");
                        assert_eq!(run.changes[0].status, "applied");
                        assert!(w.try_find("confirm-change").is_none());
                    }
                    "review" | "pair" | "compact" => {
                        let bounds = w.find("map").bounds();
                        println!("{scene} map {bounds:?}");
                        if scene != "compact" {
                            assert_eq!(bounds.size, size(px(1120.), px(372.)));
                        }
                        if scene == "review" {
                            assert_eq!(w.find("queue").label(), Some("Selected · 1 of 8"));
                            assert_eq!(w.find("review-title").checked(), Some(false));
                        }
                    }
                    "history" | "restored" | "reopened" | "compact-history" | "preferences" => {
                        let header = w.find("heading").bounds();
                        let footer = w.find("footer").bounds();
                        println!("{scene} heading {header:?}, footer {footer:?}");
                        if scene != "compact-history" {
                            assert_eq!(
                                (header.left(), header.top(), footer.size.height),
                                (px(360.), px(60.), px(84.))
                            );
                        }
                    }
                    "smallest" => {
                        let footer = w.find("footer").bounds();
                        assert!(w.find("update-all").visible());
                        assert!(w.try_find("selection-actions").is_none());
                        assert!(w.find("status").bounds().bottom() <= footer.bottom());
                        println!(
                            "Completed selection cleared; all-active entry fits in {footer:?}"
                        );
                    }
                    _ => println!("{scene} captured"),
                }
                if action == "reopen" {
                    assert_eq!(s.history.len(), 3);
                    assert_eq!(s.history[0].parent.as_ref(), Some(&s.history[1].id));
                    assert_eq!(s.history[1].changes.len(), 1);
                    assert_eq!(s.history[1].changes[0].field, "title");
                    assert!(s.history.iter().all(|r| r.deleted == 0));
                    assert_eq!(
                        s.inventory
                            .routes
                            .iter()
                            .find(|r| r.id == "1000")
                            .unwrap()
                            .title,
                        "River meadows"
                    );
                }
            })
            .unwrap();
    }

    // This runner uses the disposable preview profile only.
    cx.update(|cx| service.update(cx, |c, cx| c.disconnect(cx)));
    cx.update(|cx| service.read(cx).wait_idle()).await;
    for (width, height) in [(1440., 940.), (1024., 720.)] {
        handle
            .update(cx, |_, w, _| w.resize(size(px(width), px(height))))
            .unwrap();
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.find("connect-komoot").visible());
                capture(w, &format!("p4-welcome-{width}"));
                w.click("connect-komoot", cx);
                w.render_frame(cx);
                for id in ["email", "password", "sign-in"] {
                    assert!(w.find(id).visible() && w.find(id).bounds().bottom() <= px(height));
                }
                capture(w, &format!("p4-login-{width}"));
                w.press("escape", cx);
                w.render_frame(cx);
                assert_eq!(w.find("connect-komoot").focused(), Some(true));
            })
            .unwrap();
    }

    for step in ["connect-komoot", "email", "password", "sign-in"] {
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                w.click(step, cx);
                match step {
                    "email" => w.input("sample", cx),
                    "password" => w.input("fixture", cx),
                    _ => (),
                }
            })
            .unwrap();
        cx.background_executor()
            .timer(Duration::from_millis(150))
            .await;
    }
    cx.update(|cx| service.read(cx).wait_idle()).await;
    for (width, height, scale) in [(1440., 940., 1.), (1024., 720., 1.5)] {
        handle
            .update(cx, |_, w, cx| {
                crate::theme::set_text_scale(scale, cx);
                w.resize(size(px(width), px(height)));
            })
            .unwrap();
        cx.background_executor()
            .timer(Duration::from_millis(450))
            .await;
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.try_find("open-routes").is_none());
                assert!(w.try_find("sheet-heading").is_none());
                assert!(w.find("search").visible());
                capture(w, &format!("p4-signed-in-{width}"));
            })
            .unwrap();
    }
}
