mod atlas;
use super::*;
use crate::{geo::XY, model::LibraryIndex};
use gpui_kit::{AppContext, Entity, TestAppContext};
use image::RgbaImage;
use routesmith_application::maps::{RasterFormat, RasterTile};
use std::{collections::BTreeSet, path::Path};

fn session(cx: &mut TestAppContext) -> (Entity<Controller>, Arc<LibraryIndex>, Vec<usize>) {
    let controller = cx.new(|cx| Controller::for_fixture("standard", cx));
    cx.run_until_parked();
    let index = cx.read(|cx| controller.read(cx).index.as_ref().unwrap().clone());
    let rows = index
        .snapshot
        .inventory
        .routes
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            !index
                .snapshot
                .organization
                .assignments
                .get(&r.id)
                .is_some_and(|a| a.archived)
        })
        .map(|(i, _)| i)
        .collect();
    (controller, index, rows)
}

fn settled(controller: &Entity<Controller>, layout: Layout, cx: &mut TestAppContext) -> Raster {
    let request = |state: &mut Controller, cx: &mut Context<Controller>| state.raster(layout, cx);
    let _ = controller.update(cx, request);
    cx.run_until_parked();
    controller.update(cx, request)
}

#[gpui_kit::test]
fn undecodable_street_tiles_finish_in_tracks_only_mode(cx: &mut TestAppContext) {
    let (controller, index, rows) = session(cx);
    let layout = index.geo.layout(&rows, 860., 280., 1.);
    let visible = layout.street_tiles();
    assert!(!visible.is_empty());
    controller.update(cx, |c, cx| {
        let desktop = Arc::new(Desktop::open().unwrap());
        let scope = routesmith_application::Scope {
            account: index.snapshot.account.clone(),
            version: index.snapshot.version.clone(),
        };
        let tiles = &mut c.tiles;
        tiles.layout = Some(layout);
        tiles.online = Some(Arc::new(()));
        tiles.visible = visible;
        for tile in &tiles.visible {
            tiles.cache.put(tile.key, None, cx, &mut tiles.stats);
        }
        let raster = tiles.show(layout, true, desktop, scope, cx);
        assert_eq!(
            raster.credit.as_deref(),
            Some("Map unavailable · Tracks only")
        );
        assert_eq!(tiles.stats.tile_reads, 0);
    });
}

#[gpui_kit::test]
fn calibrated_atlas(cx: &mut TestAppContext) {
    let (controller, index, rows) = session(cx);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("calibration.mbtiles");
    let points = rows
        .iter()
        .filter_map(|&i| {
            index.snapshot.inventory.routes[i]
                .segments
                .iter()
                .flatten()
                .next()
        })
        .map(|p| (p.lat, p.lon))
        .collect::<Vec<_>>();
    let mut layouts = Vec::new();
    for scale in [1., 2.] {
        let view = index.geo.layout(&rows, 1120., 412., scale);
        layouts.push(view);
        layouts.push(view.transformed(1., XY { x: 27., y: -18. }));
        layouts.push(view.transformed(1.5, XY::default()));
        layouts.push(index.geo.layout(&rows, 1016., 328., scale));
    }
    let keys: BTreeSet<_> = layouts
        .iter()
        .flat_map(|l| l.tiles())
        .map(|tile| tile.key)
        .collect();
    atlas::create(&path, keys, &points);
    if std::env::var("ROUTESMITH_GENERATE_ATLAS").as_deref() == Ok("1") {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/window-check");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&path, dir.join("calibration.mbtiles")).unwrap();
    }
    controller.update(cx, Controller::choose_map);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.multiple && !options.directories);
        Some(vec![path.clone()])
    });
    cx.run_until_parked();
    let mut worst = 0_f64;
    let mut count = 0;
    for layout in layouts {
        let raster = settled(&controller, layout, cx);
        assert_eq!(
            raster.credit.as_deref(),
            Some("© Routesmith calibration grid")
        );
        assert_eq!(raster.images.len(), layout.tiles().len());
        let bounds = Bounds::new(
            point(px(320.), px(168.)),
            size(px(layout.width as f32), px(layout.height as f32)),
        );
        let mut on_screen = 0;
        for &(lat, lon) in &points {
            let xy = layout.project(lat, lon);
            if xy.x < 0. || xy.x > layout.width || xy.y < 0. || xy.y > layout.height {
                continue;
            }
            let (key, u, v) = atlas::marker(lat, lon, raster.images[0].0.key[0]);
            let (tile, image) = raster.images.iter().find(|(t, _)| t.key == key).unwrap();
            let start = ((v * atlas::SIDE + u) * 4) as usize;
            let [r, g, b, a] = atlas::MARKER;
            assert_eq!(image.as_bytes(0).unwrap()[start..start + 4], [b, g, r, a]);
            let rect = placement(*tile, bounds);
            let world = |origin: Pixels, pixel: u32| {
                f64::from(f32::from(origin))
                    + (f64::from(pixel) + 0.5) * f64::from(f32::from(rect.size.width))
                        / f64::from(atlas::SIDE)
            };
            let dx = world(rect.left(), u) - 320. - xy.x;
            let dy = world(rect.top(), v) - 168. - xy.y;
            worst = worst.max(dx.hypot(dy));
            count += 1;
            on_screen += 1;
        }
        assert!(on_screen > 0);
        let before = cx.read(|cx| controller.read(cx).tile_stats());
        for _ in 0..50 {
            let _ = controller.update(cx, |state, cx| state.raster(layout, cx));
        }
        cx.run_until_parked();
        assert_eq!(before, cx.read(|cx| controller.read(cx).tile_stats()));
    }
    eprintln!(
        "Calibrated {count} points, max {worst:.4} logical px. {:?}",
        cx.read(|cx| controller.read(cx).tile_stats())
    );
    assert!(worst <= 1.);
}

#[gpui_kit::test]
fn partial_coverage_and_no_idle_retry_or_network_fallback(cx: &mut TestAppContext) {
    let (controller, index, rows) = session(cx);
    let layout = index.geo.layout(&rows, 1120., 412., 1.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("partial.mbtiles");
    atlas::create(&path, [layout.tiles()[0].key], &[]);
    let db = rusqlite::Connection::open(&path).unwrap();
    let oversized = atlas::png(&RgbaImage::new(2049, 2));
    for (tile, bytes) in layout
        .tiles()
        .iter()
        .skip(1)
        .zip([&oversized[..], &oversized[..24]])
    {
        let [z, x, y] = tile.key;
        db.execute(
            "INSERT INTO tiles VALUES(?1,?2,?3,?4)",
            rusqlite::params![z, x, (1u32 << z) - 1 - y, bytes],
        )
        .unwrap();
    }
    drop(db);
    controller.update(cx, |c, cx| c.use_test_map(path.clone(), cx));
    cx.run_until_parked();
    for _ in 0..10 {
        let _ = controller.update(cx, |c, cx| c.raster(layout, cx));
    }
    cx.run_until_parked();
    let partial = settled(&controller, layout, cx);
    assert_eq!(partial.images.len(), 1);
    assert_eq!(
        partial.credit.as_deref(),
        Some("Partial map · © Routesmith calibration grid")
    );
    assert_eq!(
        cx.read(|cx| controller.read(cx).tile_stats().snapshot_reads),
        1
    );
    std::fs::remove_file(path).unwrap();
    let other = layout.transformed(2., XY::default());
    let missing = settled(&controller, other, cx);
    assert!(missing.images.is_empty());
    assert!(missing.credit.as_ref().unwrap().contains("Tracks only"));
    let _ = settled(&controller, other, cx);
    assert_eq!(
        cx.read(|cx| controller.read(cx).tile_stats().snapshot_reads),
        2
    );
    controller.update(cx, Controller::clear_map);
    cx.run_until_parked();
    assert!(settled(&controller, other, cx).credit.is_none());
}

#[gpui_kit::test]
fn cancelled_stale_and_rejected_picks_never_replace_a_valid_path(cx: &mut TestAppContext) {
    let (controller, index, rows) = session(cx);
    let layout = index.geo.layout(&rows, 1120., 412., 1.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("valid.mbtiles");
    atlas::create(&path, [layout.tiles()[0].key], &[]);
    controller.update(cx, Controller::choose_map);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(settled(&controller, layout, cx).credit.is_none());
    controller.update(cx, Controller::choose_map);
    controller.update(cx, Controller::refresh);
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    cx.run_until_parked();
    assert!(settled(&controller, layout, cx).credit.is_none());
    controller.update(cx, |c, cx| c.use_test_map(path.clone(), cx));
    cx.run_until_parked();
    assert_eq!(settled(&controller, layout, cx).images.len(), 1);
    let corrupt = tmp.path().join("invalid.mbtiles");
    std::fs::write(&corrupt, b"invalid package").unwrap();
    controller.update(cx, |c, cx| c.use_test_map(corrupt, cx));
    cx.run_until_parked();
    assert!(settled(&controller, layout, cx).images.is_empty());
    cx.read(|cx| {
        let c = controller.read(cx);
        assert!(c.error.is_some());
        assert_eq!(
            c.snapshot().unwrap().preferences.map_path,
            path.to_str().unwrap()
        );
        assert_eq!(c.tile_stats().decoded_bytes, 0);
    });
}

#[test]
fn each_supported_codec_produces_a_single_bgra_frame() {
    for (format, codec) in [
        (RasterFormat::Png, image::ImageFormat::Png),
        (RasterFormat::Jpeg, image::ImageFormat::Jpeg),
        (RasterFormat::WebP, image::ImageFormat::WebP),
    ] {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2)
            .write_to(&mut bytes, codec)
            .unwrap();
        let mut budget = 16;
        let frame = decode::decode(
            RasterTile {
                format,
                bytes: bytes.into_inner(),
            },
            &mut budget,
        )
        .unwrap();
        assert_eq!(frame.frame_count(), 1);
        assert_eq!(frame.as_bytes(0).unwrap().len(), 16);
        assert_eq!(budget, 0);
    }
}

#[gpui_kit::test]
fn viewport_and_source_changes_discard_late_batches(cx: &mut TestAppContext) {
    let (controller, index, rows) = session(cx);
    let layout = index.geo.layout(&rows, 1120., 412., 1.);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("local.mbtiles");
    atlas::create(&path, [layout.tiles()[0].key], &[]);
    controller.update(cx, |c, cx| c.use_test_map(path.clone(), cx));
    cx.run_until_parked();
    controller.update(cx, |c, cx| {
        let _ = c.raster(layout, cx);
        let _ = c.raster(layout.transformed(1., XY { x: 4., y: 0. }), cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let stats = controller.read(cx).tile_stats();
        assert_eq!(stats.discarded, 1);
        assert_eq!(stats.decoded_bytes, 0);
    });
    let replacement = tmp.path().join("other.mbtiles");
    atlas::create(&replacement, [layout.tiles()[1].key], &[]);
    controller.update(cx, |c, cx| {
        let _ = c.raster(layout, cx);
        c.use_test_map(replacement, cx);
    });
    cx.run_until_parked();
    let raster = settled(&controller, layout, cx);
    assert_eq!(raster.images.len(), 1);
    assert_eq!(raster.images[0].0.key, layout.tiles()[1].key);
    assert_eq!(cx.read(|cx| controller.read(cx).tile_stats().discarded), 2);
}

#[test]
fn decoding_checks_dimensions_and_cost_before_allocating_a_frame() {
    let tile = |w, h| RasterTile {
        format: RasterFormat::Png,
        bytes: atlas::png(&RgbaImage::new(w, h)),
    };
    let mut remaining = 255;
    assert!(decode::decode(tile(8, 8), &mut remaining).is_none());
    assert_eq!(remaining, 255);
    let mut remaining = 256;
    assert!(decode::decode(tile(8, 8), &mut remaining).is_some());
    assert_eq!(remaining, 0);
    let mut remaining = BUDGET;
    assert!(decode::decode(tile(2049, 2), &mut remaining).is_none());
    assert!(decode::decode(tile(2, 2049), &mut remaining).is_none());
    let mut corrupt = tile(2, 2);
    corrupt.bytes.truncate(24);
    assert!(decode::decode(corrupt, &mut remaining).is_none());
    assert_eq!(remaining, BUDGET);
}

#[gpui_kit::test]
fn lru_evicts_the_cold_texture_and_bounds_negative_cells(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut cache = Cache::default();
        let mut stats = TileStats::default();
        let tile = || {
            Arc::new(RenderImage::new([image::Frame::new(RgbaImage::new(
                2048, 2048,
            ))]))
        };
        let first = tile();
        let second = tile();
        let stale = Arc::downgrade(&second);
        cache.put([3, 0, 0], Some(first), cx, &mut stats);
        cache.put([3, 1, 0], Some(second), cx, &mut stats);
        cache.put([3, 2, 0], Some(tile()), cx, &mut stats);
        cache.put([3, 3, 0], Some(tile()), cx, &mut stats);
        assert_eq!(stats.decoded_bytes, BUDGET);
        assert!(cache.get([3, 0, 0]).is_some());
        cache.put([3, 4, 0], Some(tile()), cx, &mut stats);
        assert!(stale.upgrade().is_none());
        assert_eq!(stats.evictions, 1);
        for x in 0..513 {
            cache.put([10, x, 0], None, cx, &mut stats);
        }
        assert!(cache.get([10, 0, 0]).is_none());
        assert_eq!(stats.decoded_bytes, 0);
        assert_eq!(stats.evictions, 5);
    });
}
