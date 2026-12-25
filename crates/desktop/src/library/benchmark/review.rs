//! Offline native Review qualification. Each marker is validated against the
//! rendered controls; the recorder, not this event driver, supplies frame times.
use super::*;

async fn wait(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

pub(super) async fn run(h: AnyWindowHandle, v: &Entity<Library>, cx: &mut AsyncApp) {
    let controller = cx.update(|cx| v.read(cx).controller.clone());
    h.update(cx, |_, w, cx| {
        w.resize(size(px(1440.), px(940.)));
        assert_eq!(text_scale(cx), 1.);
        controller.update(cx, Controller::analyze);
    })
    .unwrap();
    cx.update(|cx| controller.read(cx).wait_idle()).await;
    let n = cx.update(|cx| {
        v.update(cx, |v, cx| {
            let n = v.review.len();
            assert!(matches!(n, 1000 | 10000));
            let s = &v.results.as_ref().unwrap().index.snapshot;
            assert_eq!(s.history.len(), 1);
            for (i, r) in s.inventory.routes.iter().enumerate() {
                assert_eq!(r.id, (700000 + i).to_string());
                assert!(s.suggestions.contains_key(&r.id));
            }
            v.marker = Some(0);
            cx.notify();
            n
        })
    });
    wait(cx, 900).await;
    let Some(_focus) = watch_focus(h, v, cx) else {
        return;
    };
    h.update(cx, |_, w, _| {
        assert_eq!(w.viewport_size(), size(px(1440.), px(940.)));
        println!("P2 READY 1440 940 {}", w.scale_factor());
    })
    .unwrap();
    for (base, kind) in [
        (0, "open"),
        (100, "category"),
        (200, "field"),
        (300, "detail"),
    ] {
        if base == 200 {
            h.update(cx, |_, w, cx| w.click("batch-expand-0", cx))
                .unwrap();
            wait(cx, 80).await;
        }
        if base == 300 {
            h.update(cx, |_, w, cx| w.click("batch-inspect-0", cx))
                .unwrap();
            wait(cx, 80).await;
        }
        for i in 1..=32 {
            let code = base + i;
            let start = h
                .update(cx, |_, w, cx| {
                    let start = now();
                    match kind {
                        "open" => w.click("review", cx),
                        "category" => w.click("batch-category-2", cx),
                        "field" => w.click("batch-field-1", cx),
                        _ => w.press(if i % 2 == 1 { "right" } else { "left" }, cx),
                    }
                    v.update(cx, |v, cx| {
                        v.marker = Some(code);
                        cx.notify();
                    });
                    start
                })
                .unwrap();
            wait(cx, 75).await;
            h.update(cx, |_, w, cx| {
                let view = v.read(cx);
                assert_eq!(view.review.len(), n);
                if kind == "detail" {
                    let id = (700000 + i % 2).to_string();
                    assert_eq!(view.review.route.as_ref(), Some(&id));
                    assert!(w.find("review-route").label().unwrap().ends_with(&id));
                    assert_eq!(w.find("queue").focused(), Some(true));
                } else {
                    assert!(view.review.in_batch());
                    assert_eq!(
                        w.find("batch-inspect-0").label(),
                        Some("Inspect route 700000")
                    );
                    assert_eq!(
                        w.find("batch-category-2").checked(),
                        Some(kind != "category" || i % 2 == 0)
                    );
                    if kind == "open" {
                        assert_eq!(w.find("batch-rows").focused(), Some(true));
                    }
                    if kind == "field" {
                        assert_eq!(w.find("batch-field-1").checked(), Some(i % 2 == 0));
                    }
                }
                println!("P2 INPUT {kind} {code} {start:.3}");
            })
            .unwrap();
            if kind == "field" {
                let expected = n * 2 - i % 2;
                loop {
                    if cx.update(|cx| v.read(cx).review_probe().1) == Some(expected) {
                        break;
                    }
                    assert!(now() - start < 5000., "Plan did not become ready");
                    wait(cx, 10).await;
                }
                wait(cx, 60).await;
                h.update(cx, |_, w, _| {
                    assert!(
                        w.find("batch-save")
                            .label()
                            .unwrap()
                            .starts_with(&format!("Save {expected} edits to Komoot · {n} routes"))
                    );
                    assert_ne!(w.find("batch-save").disabled(), Some(true));
                })
                .unwrap();
                println!("P2 INPUT ready {} {start:.3}", code + 1000);
            }
            if kind == "open" && i < 32 {
                h.update(cx, |_, w, cx| w.click("batch-back", cx)).unwrap();
                wait(cx, 50).await;
            }
        }
    }
    h.update(cx, |_, w, cx| w.press("escape", cx)).unwrap();
    wait(cx, 100).await;
    h.update(cx, |_, w, cx| w.click("batch-expand-0", cx))
        .unwrap();
    wait(cx, 100).await;
    let (tx, rx) = async_channel::bounded(1);
    h.update(cx, |_, w, _| {
        let v = v.clone();
        w.on_next_frame(move |w, cx| step(v, 0, n, tx, w, cx));
    })
    .unwrap();
    rx.recv().await.unwrap();
    wait(cx, 150).await;
    cx.update(|cx| {
        let view = v.read(cx);
        assert_eq!(
            view.controller.read(cx).snapshot().unwrap().history.len(),
            1
        );
        println!("P2 DONE {}", view.rows.peak.get());
    });
}

fn step(
    v: Entity<Library>,
    i: usize,
    n: usize,
    tx: async_channel::Sender<()>,
    w: &mut Window,
    cx: &mut App,
) {
    let first = (n - 20) * i / 31;
    let start = now();
    v.update(cx, |v, cx| {
        v.review_probe()
            .0
            .0
            .borrow()
            .base_handle
            .set_offset(gpui_kit::point(px(0.), -px(62. * first as f32)));
        v.marker = Some(400 + i);
        cx.notify();
    });
    w.on_next_frame(move |w, cx| {
        let row = w.find(format!("batch-inspect-{first}"));
        assert!(row.visible());
        assert_eq!(
            row.label(),
            Some(format!("Inspect route {}", 700000 + first).as_str())
        );
        assert!((row.bounds().top() - w.find("batch-rows").bounds().top()).abs() < px(24.));
        println!("P2 INPUT scroll {} {start:.3}", 400 + i);
        if i < 31 {
            step(v, i + 1, n, tx, w, cx);
        } else {
            tx.try_send(()).unwrap();
        }
    });
}
