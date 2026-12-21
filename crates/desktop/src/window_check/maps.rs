//! Exercise the preview window only. No desktop capture or installed account.
use super::*;
use gpui_kit::{px, size};
use std::path::Path;

pub(super) async fn run(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/window-check");
    let path = dir.join("calibration.mbtiles");
    assert!(
        path.exists(),
        "Generate the calibration MBTiles fixture first"
    );
    handle
        .update(cx, |_, w, _| w.resize(size(px(1440.), px(940.))))
        .unwrap();
    let settle = || Duration::from_millis(350);
    cx.background_executor().timer(settle()).await;
    for (action, scene) in [
        ("Map", "map"),
        ("area", "area"),
        ("escape", ""),
        ("review", "review-map"),
        ("expand", "expanded"),
        ("escape", ""),
        ("escape", ""),
        ("copies", "duplicates"),
        ("escape", ""),
        ("load", "raster"),
        ("zoom-in", "zoom"),
        ("clear-background", ""),
        ("fit", ""),
        ("resize", "map-compact"),
        ("review", "review-compact"),
    ] {
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                match action {
                    "load" => view
                        .read(cx)
                        .controller
                        .clone()
                        .update(cx, |c, cx| c.use_test_map(path.clone(), cx)),
                    "escape" => w.press("escape", cx),
                    "resize" => w.resize(size(px(1024.), px(720.))),
                    _ => w.click(action, cx),
                }
            })
            .unwrap();
        if action == "load" || action == "clear-background" {
            cx.update(|cx| view.read(cx).controller.read(cx).wait_idle())
                .await;
        }
        cx.background_executor().timer(settle()).await;
        if scene.is_empty() {
            continue;
        }
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                println!(
                    "{scene}: {:?}, controls {:?}",
                    w.find("map").bounds(),
                    w.find("map-controls").bounds()
                );
                if action == "load" || action == "zoom-in" {
                    assert_eq!(
                        w.find("credit").label(),
                        Some("© Routesmith calibration grid")
                    );
                    let service = view.read(cx).controller.clone();
                    let stats = service.read(cx).tile_stats();
                    assert!(stats.decoded > 0);
                    for _ in 0..20 {
                        w.render_frame(cx);
                    }
                    assert_eq!(service.read(cx).tile_stats(), stats);
                    println!("Settled {stats:?}");
                }
                capture(w, scene);
            })
            .unwrap();
    }
}
