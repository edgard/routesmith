//! P3 actions share the panel's real cursor lookup, area preview and commit.
//! Timed updates publish a marker in the same frame. Check the completed
//! GPUI scene and hash every displayed ID before issuing the next action.
use super::*;
use crate::geo::{Area, Layout};
use sha2::{Digest, Sha256};

async fn settle(cx: &mut AsyncApp, clock: Instant, milliseconds: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(milliseconds).saturating_sub(clock.elapsed()))
        .await;
}

pub(super) async fn cursors(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    for seq in 1usize..=32 {
        let target = match seq {
            1 => 25_000,
            2 => 49_999,
            _ => (seq - 3) * 49_999 / 29,
        };
        let (dispatch, checked, sample, marker) = view.update(cx, |v, cx| {
            let geo = &v.results.as_ref().unwrap().index.geo;
            let km = geo.sample(0, target).unwrap().km;
            let panel = v.map.current_mut();
            let dispatch = now();
            panel.inspect_km(geo, km);
            let (index, sample) = panel.cursor(geo).unwrap();
            assert_eq!(index, target);
            let marker = panel.layout.unwrap().project(sample.lat, sample.lon);
            v.marker = Some(seq);
            cx.notify();
            (dispatch, now(), sample, marker)
        });
        let clock = Instant::now();
        settle(cx, clock, 150).await;
        let elevation = sample.ele.unwrap();
        handle
            .update(cx, |_, window, _| {
                let label = format!("{:.1} km · {} m", sample.km, elevation.round());
                assert_eq!(window.find("profile-readout").label(), Some(label.as_str()));
                let slider = format!("Elevation · sample {} of 50000 · {label}", target + 1);
                assert_eq!(window.find("elevation").label(), Some(slider.as_str()));
                let origin = window.find("map").bounds().origin;
                let dot = window.find("marker").bounds().center();
                assert!((f64::from(f32::from(dot.x - origin.x)) - marker.x).abs() <= 1.);
                assert!((f64::from(f32::from(dot.y - origin.y)) - marker.y).abs() <= 1.);
            })
            .unwrap();
        println!(
            "P2 CURSOR {seq} {dispatch:.3} {checked:.3} {target} {} {} {} {}",
            (sample.km * 1e6).round() as i64,
            (elevation * 1e3).round() as i64,
            (sample.lat * 1e7).round() as i64,
            (sample.lon * 1e7).round() as i64,
        );
        settle(cx, clock, 200).await;
    }
}

fn rectangle(layout: Layout) -> Area {
    Area::new(layout.project(49., 19.), layout.project(51., 20.75))
}

fn check_box(window: &Window, area: Area) {
    // The east edge alone cuts these fixtures. The remaining three edges
    // extend beyond the viewport and may be clipped by the window.
    let left = window.find("map").bounds().left();
    let right = window.find("rectangle").bounds().right() - left;
    assert!((f64::from(f32::from(right)) - area.right).abs() <= 1.);
}

async fn preview(
    handle: AnyWindowHandle,
    view: &Entity<Library>,
    seq: usize,
    cx: &mut AsyncApp,
) -> Vec<usize> {
    let (dispatch, checked) = view.update(cx, |v, cx| {
        let panel = &mut v.map.panel;
        let geo = &v.results.as_ref().unwrap().index.geo;
        let dispatch = now();
        panel.preview(geo, rectangle(panel.layout.unwrap()));
        assert!(panel.draft.is_some());
        v.marker = Some(50 + seq);
        cx.notify();
        (dispatch, now())
    });
    let clock = Instant::now();
    settle(cx, clock, 150).await;
    let matches = handle
        .update(cx, |_, window, cx| {
            let panel = &view.read(cx).map.panel;
            let (area, rows) = panel.draft.as_ref().unwrap();
            assert_eq!(*area, rectangle(panel.layout.unwrap()));
            check_box(window, *area);
            let label = format!("Apply area · {} tracks", rows.len());
            assert_eq!(window.find("area").label(), Some(label.as_str()));
            rows.clone()
        })
        .unwrap();
    println!("P2 PREVIEW {seq} {dispatch:.3} {checked:.3}");
    settle(cx, clock, 500).await;
    matches
}

pub(super) async fn areas(handle: AnyWindowHandle, view: &Entity<Library>, cx: &mut AsyncApp) {
    for seq in 1usize..=32 {
        let apply = seq % 2 == 1;
        let draft = if apply {
            Some(preview(handle, view, seq, cx).await)
        } else {
            None
        };
        let (dispatch, checked) = view.update(cx, |v, cx| {
            let geo = &v.results.as_ref().unwrap().index.geo;
            let panel = &mut v.map.panel;
            let dispatch = now();
            if apply {
                panel.apply(geo);
            } else {
                panel.clear(geo);
            }
            assert_eq!(panel.shown.len(), draft.as_ref().map_or(10_000, Vec::len));
            v.marker = Some(seq);
            cx.notify();
            (dispatch, now())
        });
        let clock = Instant::now();
        settle(cx, clock, 150).await;
        handle
            .update(cx, |_, window, cx| {
                let v = view.read(cx);
                let data = v.results.as_ref().unwrap();
                let panel = &v.map.panel;
                let rows = &data.matches.rows;
                let count = panel.shown.len();
                let label = format!("{count} of 10000 tracks shown");
                assert_eq!(window.find("shown").label(), Some(label.as_str()));
                let layout = panel.layout.unwrap();
                if apply {
                    assert!(panel.rect(layout).is_some());
                    check_box(window, rectangle(layout));
                    assert_eq!(window.find("area").label(), Some("Clear area"));
                } else {
                    assert!(panel.rect(layout).is_none());
                    assert!(window.try_find("rectangle").is_none());
                }
                let bounds = window.find("list-area").bounds();
                for (n, &i) in rows.iter().take(3).enumerate() {
                    let id = 100000 + n;
                    assert_eq!(row(window, id).top(), bounds.top() + px(96. * n as f32));
                    assert_eq!(
                        window.find(format!("visible-{id}")).checked(),
                        Some(panel.shown.contains(&i))
                    );
                }
                let selected = rows.iter().copied().filter(|i| panel.shown.contains(i));
                assert!(
                    selected
                        .clone()
                        .eq(draft.as_ref().unwrap_or(rows).iter().copied())
                );
                let mut tenths = 0u32;
                let mut ascent = 0u32;
                let ids: Vec<_> = selected
                    .map(|i| {
                        let route = &data.index.snapshot.inventory.routes[i];
                        tenths += (route.distance * 10.).round() as u32;
                        ascent += route.ascent.round() as u32;
                        &route.id
                    })
                    .collect();
                assert_eq!(ids.len(), count);
                let hash = hex::encode(Sha256::digest(serde_json::to_vec(&ids).unwrap()));
                println!(
                    "P2 AREA {seq} {dispatch:.3} {checked:.3} {count} {tenths} {ascent} {hash}"
                );
            })
            .unwrap();
        settle(cx, clock, if apply { 500 } else { 800 }).await;
    }
}
