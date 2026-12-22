//! P1 diagnostics stop at a verified GPUI draw. The paired presentation
//! harness and display-latency verdict belong to later phases.
use crate::Library;
use gpui_kit::{AnyWindowHandle, AsyncApp, Entity, test::TestWindowExt};
use std::time::{Duration, Instant};

pub(super) async fn run(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    let count = cx.update(|cx| view.read(cx).ids().count());
    let first = if count == 9 { 1000 } else { 100000 };
    handle
        .update(cx, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find(format!("route-{first}")).visible());
            match count {
                9 => {
                    assert!(
                        view.read(cx)
                            .ids()
                            .eq((992..=1000).rev().map(|id| id.to_string()))
                    );
                    assert_eq!(window.find("shelf-archive").label(), Some("Archive, 2"));
                }
                10_000 => assert!(
                    view.read(cx)
                        .ids()
                        .eq((100000..110000).map(|id| id.to_string()))
                ),
                1 => assert!(view.read(cx).ids().eq(["100000"])),
                _ => panic!("unexpected library size"),
            }
            assert_eq!(
                window
                    .find("totals")
                    .label()
                    .unwrap()
                    .split_whitespace()
                    .next(),
                Some(count.to_string().as_str())
            );
            window.press("/", cx);
            assert_eq!(window.find("search").focused(), Some(true));
            let root = view.read(cx).root.clone();
            window.focus(&root, cx);
            println!("READY count={count} viewport={:?}", window.viewport_size());
        })
        .unwrap();
    if std::env::args_os().any(|arg| arg == "--idle") {
        // Leave the window alone while an external sampler reads CPU and RSS.
        cx.background_executor()
            .timer(Duration::from_secs(95))
            .await;
    }
    if count == 10_000 {
        for position in [0, 9999, 0] {
            handle
                .update(cx, |_, window, cx| {
                    window.press(if position == 0 { "home" } else { "end" }, cx);
                    window.render_frame(cx);
                    let row = window.find(format!("route-{}", first + position));
                    let list = window.find("list-area").bounds();
                    assert!(row.visible());
                    if position == 0 {
                        assert_eq!(row.bounds().top(), list.top());
                    } else {
                        assert_eq!(row.bounds().bottom(), list.bottom());
                    }
                    println!(
                        "SCROLL index={position} top={:?} bottom={:?}",
                        row.bounds().top(),
                        row.bounds().bottom()
                    );
                })
                .unwrap();
        }
        handle
            .update(cx, |_, window, cx| window.press("/", cx))
            .unwrap();
        let mut samples = Vec::new();
        for n in 0usize..32 {
            let digit = (n / 2).saturating_sub(1) % 10;
            let filtered = n % 2 == 0;
            let query = if filtered {
                format!("Route {digit}")
            } else {
                String::new()
            };
            let start = if filtered {
                first + digit * 1000
            } else {
                first
            };
            let len = if filtered { 1000 } else { count };
            let now = Instant::now();
            handle
                .update(cx, |_, window, cx| {
                    let input = view.read(cx).search.clone();
                    input.update(cx, |input, cx| input.replace_all(query.clone(), window, cx));
                })
                .unwrap();
            let elapsed = handle
                .update(cx, |_, window, cx| {
                    window.render_frame(cx);
                    let elapsed = now.elapsed().as_secs_f64() * 1000.;
                    assert!(window.find(format!("route-{start}")).visible());
                    assert_eq!(window.find("search").value().unwrap_or_default(), query);
                    assert!(
                        window
                            .find("totals")
                            .label()
                            .unwrap()
                            .starts_with(&format!("{len} routes "))
                    );
                    assert!(
                        view.read(cx)
                            .ids()
                            .eq((start..start + len).map(|id| id.to_string()))
                    );
                    elapsed
                })
                .unwrap();
            if n >= 2 {
                println!(
                    "LIST sample={} matches={len} first={start} draw_ms={elapsed:.3}",
                    n - 1
                );
                samples.push(elapsed);
            }
            cx.background_executor()
                .timer(Duration::from_millis(32))
                .await;
        }
        samples.sort_by(f64::total_cmp);
        println!("LIST_P95 draw_ms={:.3}", samples[28]);
    }
    let peak = cx.update(|cx| view.read(cx).rows.peak.get());
    println!("ROWS peak={peak}");
    assert!((1..80).contains(&peak));
}
