//! Opt-in check of a real window. Only rasterize this application's own scene.
use gpui_kit::{
    AnyWindowHandle, AsyncApp, Entity,
    test::{TestQueryExt, TestWindowExt},
};
use std::time::Duration;

use crate::Library;
#[cfg(target_os = "macos")]
mod layouts;
#[cfg(target_os = "macos")]
mod maps;
mod measure;
#[cfg(target_os = "macos")]
mod workflow;

pub async fn verify(handle: AnyWindowHandle, view: Entity<Library>, cx: &mut AsyncApp) {
    let idle = cx.update(|cx| view.read(cx).controller.read(cx).wait_idle());
    idle.await;
    cx.update(|cx| {
        let service = view.read(cx).controller.read(cx);
        assert!(service.error.is_none(), "{:?}", service.error);
    });
    if let Ok(mode) = std::env::var("ROUTESMITH_BENCH_VIEW") {
        crate::library::benchmark::run(handle, &view, &mode, cx).await;
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        return;
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os().any(|arg| arg == "--layouts") {
        layouts::run(handle, &view, cx).await;
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        return;
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os().any(|arg| arg == "--workflow") {
        workflow::run(handle, &view, cx).await;
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        return;
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os().any(|arg| arg == "--map-walk") {
        maps::run(handle, &view, cx).await;
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        return;
    }
    if std::env::args_os().any(|arg| arg == "--probe") {
        measure::run(handle, &view, cx).await;
        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        return;
    }
    // Let GPUI decode the embedded landscape on its background executor.
    cx.background_executor().timer(Duration::from_secs(2)).await;
    handle
        .update(cx, |_, window, cx| {
            assert!(cx.reduce_motion());
            window.render_frame(cx);
            let bounds = |id| window.find(id).bounds();
            println!(
                "Reduced motion enabled. Cover {:?}, heading {:?}, footer {:?}",
                bounds("cover"),
                bounds("heading"),
                bounds("footer")
            );
            assert_eq!(window.find("search").label(), Some("Search routes"));
            #[cfg(target_os = "macos")]
            capture(window, "library");
            window.click("summary", cx);
        })
        .unwrap();
    cx.background_executor()
        .timer(Duration::from_millis(250))
        .await;
    handle
        .update(cx, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find_by_label("Cancel").focused(), Some(true));
            #[cfg(target_os = "macos")]
            capture(window, "confirmation");
            window.press("escape", cx);
        })
        .unwrap();
    cx.background_executor()
        .timer(Duration::from_millis(250))
        .await;
    handle
        .update(cx, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("summary").focused(), Some(true));
            println!("Cancel and restored focus verified.");
            #[cfg(not(target_os = "macos"))]
            window.remove_window();
        })
        .unwrap();
    #[cfg(target_os = "macos")]
    if std::env::args_os().any(|arg| arg == "--walk") {
        for (target, scene) in [
            ("select-997", "selected"),
            ("Grid", "grid"),
            ("details-997", "details"),
            ("back", "return"),
            ("List", ""),
            ("Grid", "return"),
            ("filters", "filters"),
            ("Settings", "settings"),
            ("update-preferences", "update-preferences"),
            ("Descriptions", "draft"),
            ("shelf-all", "compact"),
        ] {
            handle
                .update(cx, |_, window, cx| {
                    window.click(target, cx);
                    if scene == "compact" {
                        window.resize(gpui_kit::size(gpui_kit::px(1024.), gpui_kit::px(720.)));
                    }
                })
                .unwrap();
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            handle
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    match scene {
                        "return" => assert_eq!(window.find("details-997").focused(), Some(true)),
                        "" => (),
                        _ => {
                            if scene == "compact" {
                                assert!(window.find("browse").visible());
                                assert_eq!(
                                    window.find("route-999").bounds().top(),
                                    window.find("route-1000").bounds().top()
                                );
                                assert!(
                                    window.find("route-998").bounds().top()
                                        > window.find("route-1000").bounds().top()
                                );
                            }
                            capture(window, scene);
                        }
                    }
                })
                .unwrap();
        }
    }
    // Exercise AppKit's standard close button action on this test window.
    #[cfg(target_os = "macos")]
    {
        let app = objc2_app_kit::NSApplication::sharedApplication(
            objc2::MainThreadMarker::new().unwrap(),
        );
        // A background app can have a visible window without a designated main window.
        let windows = app.windows();
        let preview = windows
            .iter()
            .find(|window| window.isVisible() && window.canBecomeMainWindow())
            .expect("visible preview window");
        preview.performClose(None);
    }
}

#[cfg(target_os = "macos")]
fn capture(window: &gpui_kit::Window, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/window-check");
    std::fs::create_dir_all(&dir).unwrap();
    window
        .render_to_image()
        .unwrap()
        .save(dir.join(format!("{name}.png")))
        .unwrap();
}
