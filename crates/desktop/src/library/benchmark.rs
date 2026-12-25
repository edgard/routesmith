//! Filter, map and scroll timings use captured compositor frames. Launch and
//! refresh probes separately check when the library can accept input.
use super::*;
use gpui_kit::{AnyWindowHandle, AsyncApp, size, test::TestWindowExt};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod maps;
mod review;

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        * 1000.
}

pub(crate) fn phase(name: &str) {
    if matches!(
        std::env::var("ROUTESMITH_BENCH_VIEW").as_deref(),
        Ok("refresh" | "resources")
    ) {
        println!("P2 PHASE {name} {}", now());
    }
}

// Paint the capture marker alongside result rows, least-significant bit first.
pub(super) fn marker(code: usize) -> impl IntoElement {
    div()
        .absolute()
        .left(px(400.))
        .top(px(818.))
        .flex()
        .children((0..16).map(move |bit| {
            let color = match bit {
                0 => 0xff00ff,
                15 => 0x00ffff,
                _ if code & (1 << (bit - 1)) != 0 => 0xffffff,
                _ => 0,
            };
            div().size(px(8.)).bg(rgb(color))
        }))
}

fn row(window: &Window, id: usize) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    let item = window.find(format!("route-{id}"));
    assert!(item.visible(), "missing displayed row {id}");
    item.bounds()
}

pub(crate) async fn run(
    handle: AnyWindowHandle,
    view: &Entity<Library>,
    mode: &str,
    cx: &mut AsyncApp,
) {
    if mode == "review" {
        review::run(handle, view, cx).await;
        return;
    }
    if matches!(mode, "launch" | "refresh" | "resources") {
        resources(handle, view, mode, cx).await;
        return;
    }
    assert!(matches!(mode, "list" | "grid" | "map" | "cursor"));
    let size = size(px(1440.), px(940.));
    let grid = mode == "grid";
    let map = mode == "map";
    let cursor = mode == "cursor";
    handle
        .update(cx, |_, window, cx| {
            if window.viewport_size() != size {
                window.resize(size);
            }
            view.update(cx, |v, cx| {
                assert_eq!(v.ids().count(), if cursor { 1 } else { 10000 });
                v.set_grid(grid);
                v.map.open = map || cursor;
                if cursor {
                    let data = v.results.as_ref().unwrap();
                    assert_eq!(data.index.geo.track(0).len(), 50_000);
                    v.map.inspect(vec![0], &data.index.geo);
                }
                v.rows = Default::default();
                v.marker = Some(0);
                cx.notify();
            });
        })
        .unwrap();
    cx.background_executor()
        .timer(Duration::from_millis(500))
        .await;
    handle
        .update(cx, |_, window, cx| {
            let viewport = window.viewport_size();
            assert_eq!(viewport, size);
            let v = view.read(cx);
            if map || cursor {
                assert_eq!(
                    window.find("map").bounds().size,
                    gpui_kit::size(px(1120.), px(412.))
                );
                if map {
                    assert_eq!(v.map.position.stride, 96.);
                    assert_eq!(window.find("list-area").bounds().size.height, px(288.));
                    assert_eq!(
                        v.map.position.scroll.0.borrow().base_handle.max_offset().y,
                        px(959712.)
                    );
                }
            } else {
                assert_eq!(v.position.columns, if grid { 3 } else { 1 });
            }
            println!("P2 READY 1440 940 {}", window.scale_factor());
        })
        .unwrap();
    cx.background_executor()
        .timer(Duration::from_millis(1500))
        .await;
    let Some(_activation) = watch_focus(handle, view, cx) else {
        return;
    };
    if cursor {
        maps::cursors(handle, view, cx).await;
        println!("P2 DONE 1");
        return;
    }
    for position in [0, 9999, 0] {
        handle
            .update(cx, |_, window, cx| {
                window.press(if position == 0 { "home" } else { "end" }, cx);
                let area = window.find("list-area").bounds();
                let id = 100000 + position;
                let bounds = row(window, id);
                if position == 0 {
                    assert_eq!(bounds.top(), area.top());
                } else {
                    assert_eq!(
                        bounds.bottom() + px(if grid { 14. } else { 0. }),
                        area.bottom()
                    );
                }
                println!("P2 EDGE {id} {} 10000", position + 1);
            })
            .unwrap();
    }
    if map {
        maps::areas(handle, view, cx).await;
    } else {
        filters(handle, view, cx).await;
    }
    scroll(handle, view, map, cx).await;
}

async fn filters(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    handle
        .update(cx, |_, window, cx| window.press("/", cx))
        .unwrap();

    for seq in 1usize..=32 {
        let digit = seq.saturating_sub(3) / 2 % 10;
        let (query, base, count) = if seq % 2 == 1 {
            (format!("Route {digit}"), 100000 + digit * 1000, 1000)
        } else {
            (String::new(), 100000, 10000)
        };
        let clock = Instant::now();
        let start = handle
            .update(cx, |_, window, cx| {
                let input = view.read(cx).search.clone();
                let start = now();
                input.update(cx, |input, cx| input.replace_all(query.clone(), window, cx));
                start
            })
            .unwrap();
        let (checked, tenths, ascent) = view.update(cx, |v, cx| {
            let data = v.results.as_ref().unwrap();
            assert_eq!(data.matches.rows.len(), count);
            assert_eq!(v.ids().next().unwrap(), base.to_string());
            let tenths = (data.matches.totals.km * 10.).round() as u32;
            let ascent = data.matches.totals.meters.round() as u32;
            v.marker = Some(seq);
            cx.notify();
            (now(), tenths, ascent)
        });
        cx.background_executor()
            .timer(Duration::from_millis(150))
            .await;
        handle
            .update(cx, |_, window, cx| {
                let v = view.read(cx);
                let area = window.find("list-area").bounds();
                assert_eq!(row(window, base).top(), area.top());
                assert_eq!(window.find("search").value().unwrap_or_default(), query);
                let summary = &v.results.as_ref().unwrap().matches.summary;
                assert_eq!(
                    window.find("totals").label(),
                    Some(format!("{summary} · 0 selected").as_str())
                );
                assert!(v.ids().eq((base..base + count).map(|id| id.to_string())));
                let visible = (f32::from(area.size.height) / v.position.stride).ceil() as usize
                    * v.position.columns;
                for id in base..base + visible {
                    row(window, id);
                }
            })
            .unwrap();
        println!("P2 FILTER {seq} {start:.3} {checked:.3} {base} {count} {tenths} {ascent}");
        cx.background_executor()
            .timer(Duration::from_millis(200).saturating_sub(clock.elapsed()))
            .await;
    }
}

async fn scroll(handle: AnyWindowHandle, view: &Entity<Library>, map: bool, cx: &mut AsyncApp) {
    let (tx, rx) = async_channel::bounded(1);
    handle
        .update(cx, |_, window, _| {
            let view = view.clone();
            window.on_next_frame(move |window, cx| {
                Scroll {
                    view,
                    map,
                    start: now(),
                    steps: Vec::new(),
                    turned: false,
                    tx,
                }
                .advance(window, cx);
            });
        })
        .unwrap();
    rx.recv().await.unwrap();
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
    handle
        .update(cx, |_, window, cx| {
            assert_eq!(
                row(window, 100000).top(),
                window.find("list-area").bounds().top()
            );
            println!("P2 DONE {}", view.read(cx).rows.peak.get());
        })
        .unwrap();
}

struct Scroll {
    view: Entity<Library>,
    map: bool,
    start: f64,
    steps: Vec<(f64, usize)>,
    turned: bool,
    tx: async_channel::Sender<()>,
}

impl Scroll {
    fn advance(mut self, window: &mut Window, cx: &mut App) {
        let time = if self.steps.is_empty() {
            self.start
        } else {
            now()
        };
        let elapsed = time - self.start;
        // Match WebKit's initial Map hold inside the ten-second sweep.
        if self.map && self.steps.len() == 1 && elapsed < 25. {
            window.on_next_frame(move |window, cx| self.advance(window, cx));
            return;
        }
        let turn = !self.turned && elapsed >= 5000.;
        let fraction = if turn {
            1.
        } else {
            (1. - (1. - elapsed / 5000.).abs()).max(0.)
        };
        self.turned |= turn;
        let first = self.view.update(cx, |v, cx| {
            let pos = if self.map {
                &v.map.position
            } else {
                &v.position
            };
            let state = pos.scroll.0.borrow();
            let scroll = &state.base_handle;
            let offset = (f32::from(scroll.max_offset().y) * fraction as f32).round();
            scroll.set_offset(gpui_kit::point(px(0.), -px(offset)));
            let mut line = (offset / pos.stride).floor() as usize;
            if v.grid && offset % pos.stride >= pos.stride - 14. {
                line += 1;
            }
            let first = line * pos.columns;
            let data = v.results.as_ref().unwrap();
            let row = data.index.row(data.matches.rows[first]);
            assert_eq!(row.route.id, (100000 + first).to_string());
            v.marker = Some(100 + first);
            cx.notify();
            first
        });
        self.steps.push((time, first));
        window.on_next_frame(move |window, cx| {
            let area = window.find("list-area").bounds();
            let top = row(window, 100000 + first);
            assert!(top.top() <= area.top() + px(14.) && top.bottom() > area.top());
            if turn {
                assert!(row(window, 109999).bottom() >= area.bottom() - px(14.));
            }
            if elapsed < 10000. {
                self.advance(window, cx);
            } else {
                assert!(self.turned && first == 0);
                println!("P2 SCROLL {:.3} {time:.3} {}", self.start, self.steps.len());
                for (time, index) in self.steps {
                    println!("P2 STEP {time:.3} {index}");
                }
                self.tx.try_send(()).unwrap();
            }
        });
    }
}

// Background windows are throttled and macOS can reclaim much of their resident memory.
fn watch_focus(
    handle: AnyWindowHandle,
    view: &Entity<Library>,
    cx: &mut AsyncApp,
) -> Option<gpui_kit::Subscription> {
    let observer = handle
        .update(cx, |_, window, cx| {
            window.is_window_active().then(|| {
                view.update(cx, |_, cx| {
                    cx.observe_window_activation(window, |_, window, _| {
                        if !window.is_window_active() {
                            println!("P2 ERROR Benchmark preview lost focus");
                        }
                    })
                })
            })
        })
        .unwrap();
    if observer.is_none() {
        println!("P2 ERROR Benchmark preview is in the background");
    }
    observer
}

async fn resources(handle: AnyWindowHandle, view: &Entity<Library>, mode: &str, cx: &mut AsyncApp) {
    let target = size(px(1440.), px(940.));
    let (tx, rx) = async_channel::bounded(1);
    handle
        .update(cx, |_, w, _| {
            if w.viewport_size() != target {
                w.resize(target);
            }
            w.on_next_frame(move |w, _| w.on_next_frame(move |_, _| tx.try_send(()).unwrap()));
        })
        .unwrap();
    rx.recv().await.unwrap();
    let launch = mode == "launch";
    let _activation = if launch {
        None
    } else {
        let Some(observer) = watch_focus(handle, view, cx) else {
            return;
        };
        Some(observer)
    };
    let verify = |cx: &mut AsyncApp| {
        handle
            .update(cx, |_, w, cx| {
                w.render_frame(cx);
                let v = view.read(cx);
                let state = v.controller.read(cx);
                assert!(!state.busy && state.error.is_none(), "{:?}", state.error);
                assert_eq!(w.viewport_size(), target);
                let scale = w.scale_factor();
                assert!(scale == 1. || scale == 2.);
                println!("P2 SCALE {scale}");
                if launch {
                    assert!(v.ids().eq((992..=1000).rev().map(|id| id.to_string())));
                } else {
                    assert!(v.ids().eq((100000..110000).map(|id| id.to_string())));
                }
                row(w, if launch { 1000 } else { 100000 });
                let root = v.root.clone();
                w.press("/", cx);
                assert_eq!(w.find("search").focused(), Some(true));
                w.focus(&root, cx);
            })
            .unwrap();
    };
    verify(cx);
    println!("P2 INTERACTIVE {}", now());
    if !launch {
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let start = now();
        handle
            .update(cx, |_, w, cx| {
                w.click("refresh", cx);
                assert!(view.read(cx).controller.read(cx).busy);
            })
            .unwrap();
        cx.update(|cx| view.read(cx).controller.read(cx).wait_idle())
            .await;
        phase("handoff");
        verify(cx);
        println!("P2 REFRESH {start} {}", now());
    }
    if !launch {
        let cycles = if mode == "resources" { 100 } else { 0 };
        for cycle in 0..=cycles {
            for mode in ["Grid", "Map", "List"] {
                let before = now();
                let (tx, rx) = async_channel::bounded(1);
                handle
                    .update(cx, |_, w, cx| {
                        w.click(mode, cx);
                        w.on_next_frame(move |w, _| {
                            w.on_next_frame(move |_, _| tx.try_send(()).unwrap())
                        });
                    })
                    .unwrap();
                rx.recv().await.unwrap();
                cx.update(|cx| {
                    let v = view.read(cx);
                    assert_eq!(v.map.open, mode == "Map");
                    if !v.map.open {
                        assert_eq!(v.grid, mode == "Grid");
                    }
                });
                if cycle == 0 && mode == "Map" {
                    println!("P2 MAP {before} {}", now());
                }
            }
            if cycles == 0 {
                break;
            }
            if cycle == 0 || cycle == 100 {
                verify(cx);
                println!("P2 SETTLE {cycle} {}", now());
                cx.background_executor()
                    .timer(Duration::from_secs(92))
                    .await;
            }
        }
    }
    println!("P2 DONE 1");
}
