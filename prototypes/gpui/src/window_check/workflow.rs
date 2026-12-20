//! Exercise the real preview window against the disposable standard account.
use super::*;
use gpui_kit::{px, size};

pub(super) async fn run(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    let service = cx.update(|cx| view.read(cx).controller.clone());
    for (action, scene) in [
        ("large", "library"),
        ("favorite-997", ""),
        ("refresh", ""),
        ("select-all", ""),
        ("update", "update"),
        ("submit-update", "review"),
        ("review-description", ""),
        ("review-stop", ""),
        ("quick-compare", "quick"),
        ("full-compare", "pair"),
        ("review-removal", "removal"),
        ("cancel-change", ""),
        ("escape", ""),
        ("compact", "compact"),
        ("large", ""),
        ("review-apply", "edit"),
        ("confirm-change", "applied"),
        ("History", "history"),
        ("restore", "restore"),
        ("confirm-change", "restored"),
        ("Library", ""),
        ("History", ""),
        ("reopen", "reopened"),
        ("compact", "compact-history"),
        ("large", ""),
        ("Settings", ""),
        ("update-preferences", "preferences"),
        ("scroll-updates", ""),
        ("grant", "permission"),
        ("cancel-change", ""),
        ("Library", ""),
        ("update", ""),
        ("update-auto", "automatic"),
        ("cancel-update", ""),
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
                    "smallest" => w.resize(size(px(860.), px(560.))),
                    "large" => w.resize(size(px(1440.), px(940.))),
                    "compact" => w.resize(size(px(1024.), px(720.))),
                    "reopen" => service.update(cx, |c, cx| c.reopen(cx)),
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
                match scene {
                    "review" | "pair" | "compact" => {
                        let bounds = w.find("map").bounds();
                        println!("{scene} map {bounds:?}");
                        if scene != "compact" {
                            assert_eq!(bounds.size, size(px(1120.), px(412.)));
                        }
                        if scene == "review" {
                            assert_eq!(w.find("queue").label(), Some("Selected · 1 of 8"));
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
                        assert!(w.try_find("review").is_none() && w.find("update").visible());
                        let actions = w.find("organize");
                        assert!(actions.visible() && actions.bounds().right() <= footer.right());
                        assert!(w.find("status").bounds().bottom() <= footer.bottom());
                        println!("Selected routes fit in {footer:?}");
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
}
