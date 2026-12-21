use super::*;
use routesmith_application::{Desktop, Scope};
use routesmith_domain::Point;

fn point(lon: f64, lat: f64) -> Point {
    Point {
        lon,
        lat,
        ele: Some(10.),
    }
}

fn route(segments: Vec<Vec<Point>>) -> Route {
    Route {
        id: "1".into(),
        revision: "a".into(),
        segments,
        ..Default::default()
    }
}

fn base() -> Snapshot {
    let app = Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    app.snapshot().unwrap().unwrap()
}

fn geometry(routes: Vec<Route>) -> Geo {
    let mut snapshot = base();
    snapshot.inventory.routes = routes;
    Geo::new(Arc::new(snapshot), None)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
}

#[test]
fn clipping_keeps_edges_tangents_and_reversed_segments() {
    let area = Area::new(XY { x: 8., y: 8. }, XY { x: 4., y: 4. });
    let hit = |x, y, u, v| area.intersects(XY { x, y }, XY { x: u, y: v });
    assert!(hit(10., 6., 2., 6.));
    assert!(hit(8., 0., 8., 9.));
    assert!(hit(0., 8., 8., 0.));
    assert!(hit(5., 5., 5., 5.));
    assert!(hit(0., 0., 9., 9.));
    assert!(!hit(0., 7., 7., 0.));
    assert!(!hit(0., 6., 2., 6.));
    assert!(!hit(9., 6., 12., 6.));
}

#[test]
fn rectangle_uses_original_edges_without_joining_disconnected_segments() {
    let line = |a, b| vec![point(a, 6.), point(b, 6.)];
    let geo = geometry(vec![
        route(vec![line(10., 2.)]),
        route(vec![line(0., 2.), line(9., 12.)]),
        route(vec![vec![point(8., 0.), point(8., 9.)]]),
        route(vec![vec![point(5., 5.)]]),
    ]);
    let rows = [3, 2, 1, 0];
    let layout = geo.layout(&rows, 1120., 412., 1.);
    let area = Area::new(layout.project(4., 4.), layout.project(8., 8.));
    assert_eq!(geo.crossing(&rows, layout, area), [2, 0]);
    let moved = Area::new(layout.project(5., 1.), layout.project(7., 1.5));
    assert_eq!(geo.crossing(&rows, layout, moved), [1]);
    assert_eq!(geo.paths(1, layout).len(), 2);
    assert_eq!(geo.sample(1, 1).unwrap().km, geo.sample(1, 2).unwrap().km);
    assert_eq!(geo.track(3).len(), 0);
    assert!(geo.track(3).nearest(0.).is_none());
    assert!(geo.sample(3, 0).is_none());
    assert!(geo.layout(&[3], 500., 300., 2.).tiles().is_empty());
}

#[test]
fn keyboard_movement_bounds_and_minimum_size() {
    let a = Area::new(XY { x: 3., y: 7. }, XY { x: 25., y: 19. });
    assert_eq!(
        a.moved(30., 30., 8., 0., false),
        Area {
            left: 8.,
            right: 30.,
            ..a
        }
    );
    assert_eq!(
        a.moved(30., 30., 0., -8., false),
        Area {
            top: 0.,
            bottom: 12.,
            ..a
        }
    );
    assert_eq!(a.moved(30., 30., 0., -8., true), Area { bottom: 15., ..a });
}

#[test]
fn short_span_projection_and_xyz_tiles_share_one_transform() {
    let points = vec![point(179.99, 51.), point(-179.99, 51.01)];
    let geo = geometry(vec![route(vec![points.clone()])]);
    for (width, height, scale, zoom, pan) in [
        (1440., 412., 1., 1., XY::default()),
        (7680., 4320., 2., 1., XY::default()),
        (1024., 295.2, 1.5, 1.25, XY { x: 39., y: -12. }),
        (1120., 412., 2., 1.4, XY { x: -13., y: 17. }),
    ] {
        let layout = geo
            .layout(&[0], width, height, scale)
            .transformed(zoom, pan);
        assert!(layout.street_tiles().iter().all(|tile| tile.key[0] <= 19));
        for cells in [layout.tiles(), layout.street_tiles()] {
            assert!((1..=64).contains(&cells.len()));
            for p in &points {
                let screen = layout.project(p.lat, p.lon);
                let (lat, lon) = layout.unproject(screen);
                close(lat, p.lat);
                close(lon, p.lon);
                let cell = cells
                    .iter()
                    .find(|c| {
                        screen.x >= c.x
                            && screen.x < c.x + c.size
                            && screen.y >= c.y
                            && screen.y < c.y + c.size
                    })
                    .unwrap();
                let [z, x, y] = cell.key;
                let n = f64::from(1u32 << z);
                // Independent XYZ control point inside this cell, in logical px.
                let u = (p.lon + 180.) * n / 360.;
                let v = (1. - p.lat.to_radians().tan().asinh() / std::f64::consts::PI) * n / 2.;
                close(cell.x + (u - f64::from(x)) * cell.size, screen.x);
                close(cell.y + (v - f64::from(y)) * cell.size, screen.y);
            }
        }
    }
}

#[test]
fn date_line_shortest_fit_and_singleton_exclusion() {
    let geo = geometry(vec![route(vec![
        vec![point(0., 80.)],
        vec![point(179.99, 0.), point(-179.99, 0.)],
    ])]);
    let layout = geo.layout(&[0], 800., 400., 1.);
    close(layout.project(0., 179.99).x, 82.);
    close(layout.project(0., -179.99).x, 718.);
    assert_eq!(geo.track(0).len(), 2);
    assert_eq!(geo.sample(0, 0).unwrap().lon, 179.99);
    assert!((geo.track(0).km - 2.224).abs() < 0.001);
    for latitude in [-89., -85., 85., 89.] {
        let (lat, lon) = layout.unproject(layout.project(latitude, 180.));
        close(lat, latitude);
        close(lon, -180.);
    }
}

#[test]
fn common_scale_is_uniform_and_replacing_equal_length_scopes_refits() {
    let geo = geometry(vec![
        route(vec![vec![point(-0.2, 0.), point(0., 0.2)]]),
        route(vec![vec![point(0., 0.2), point(0., -0.2)]]),
        route(vec![vec![point(35., 0.), point(35., 0.2)]]),
    ]);
    for (width, height) in [(1120., 412.), (1024., 295.2), (1512., 920.)] {
        let layout = geo.layout(&[0, 1], width, height, 1.);
        let west = layout.project(0., -0.2);
        let north = layout.project(0.2, 0.);
        let south = layout.project(-0.2, 0.);
        close(west.y, height / 2.);
        close(north.y, 82.);
        close(south.y, height - 82.);
        assert!(((north.x - west.x) - (west.y - north.y)).abs() < 0.001);
        assert_eq!(layout, geo.layout(&[0, 1], width, height, 1.));
        assert_ne!(layout, geo.layout(&[0, 2], width, height, 1.));
    }
}

#[test]
fn unavailable_profiles_do_not_invent_lines_or_altitudes() {
    let mut unknown = point(0.5, 0.);
    unknown.ele = None;
    let geo = geometry(vec![
        route(vec![vec![point(0., 0.), unknown.clone()]]),
        route(vec![vec![unknown.clone(), unknown]]),
        route(vec![vec![point(0., 0.), point(0., 0.)]]),
    ]);
    for i in 0..3 {
        assert!(geo.track(i).profile().is_empty());
        assert_eq!(geo.track(i).len(), 2);
    }
    assert_eq!(geo.sample(1, 0).unwrap().y, None);
    assert_eq!(geo.sample(2, 1).unwrap().x, 0.);
}

#[test]
fn irregular_distance_cursor_and_missing_elevation_use_the_original_sample() {
    let p = |lon| point(lon, 0.);
    let mut gap = p(0.002);
    gap.ele = None;
    let geo = geometry(vec![route(vec![
        vec![p(0.), p(0.001), gap, p(0.003), p(0.01)],
        vec![p(1.)],
        vec![p(3.), p(3.02)],
    ])]);
    let track = geo.track(0);
    assert_eq!(track.len(), 7);
    assert!((track.km - 3.336).abs() < 0.001);
    assert_eq!(track.profile().len(), 3);
    assert_eq!(track.nearest(0.), Some(0));
    assert_eq!(track.nearest(track.km * 0.9), Some(6));
    assert_eq!(track.nearest(track.km), Some(6));
    let found = geo.sample(0, 2).unwrap();
    close(found.x, 2. / 30.);
    assert_eq!(found.y, None);
    assert_eq!(found.ele, None);
    assert_eq!(track.nearest(found.x * track.km), Some(2));
    let left = geo.sample(0, 4).unwrap();
    let right = geo.sample(0, 5).unwrap();
    assert_eq!(left.km, right.km);
    assert_eq!(left.y, Some(0.5));
    assert_eq!(track.nearest(left.km), Some(4));
    for (w, h) in [(1120., 412.), (1024., 295.2), (1512., 920.)] {
        let layout = geo.layout(&[0], w, h, 2.);
        for (i, p) in [(2, found), (4, left), (5, right)] {
            assert_eq!(
                geo.nearest(0, layout, layout.project(p.lat, p.lon)),
                Some(i)
            );
        }
    }
}

#[test]
fn reduced_paint_does_not_change_hit_testing_or_area_filtering() {
    let mut points = (0..1001)
        .map(|i| point(i as f64 / 1000., 0.))
        .collect::<Vec<_>>();
    points[501].lat = 0.0001;
    let geo = geometry(vec![route(vec![points])]);
    let layout = geo.layout(&[0], 1120., 412., 1.);
    assert_eq!(geo.paths(0, layout)[0].len(), 2);
    let selected = layout.project(0.0001, 0.501);
    assert_eq!(geo.nearest(0, layout, selected), Some(501));
    assert_eq!(
        geo.crossing(&[0], layout, Area::new(selected, selected)),
        [0]
    );
}

#[test]
fn cache_respects_account_geometry_elevation_breaks_and_display_scale() {
    let old = geometry(vec![route(vec![vec![
        point(0., 0.),
        point(1., 0.),
        point(2., 0.),
        point(3., 0.),
    ]])]);
    let layout = old.layout(&[0], 1120., 412., 1.);
    let a = old.paths(0, layout);
    assert!(Arc::ptr_eq(&a, &old.paths(0, layout)));
    let rebuild = |mutate: fn(&mut Snapshot)| {
        let mut copied = base();
        copied
            .inventory
            .routes
            .clone_from(&old.snapshot.inventory.routes);
        mutate(&mut copied);
        Geo::new(Arc::new(copied), Some(&old))
    };
    let same = rebuild(|s| s.inventory.routes[0].title = "Renamed".into());
    assert!(Arc::ptr_eq(&a, &same.paths(0, layout)));
    for changed in [
        rebuild(|s| s.account = "another".into()),
        rebuild(|s| s.inventory.routes[0].segments[0][1].lat = 1.),
        rebuild(|s| s.inventory.routes[0].segments[0][1].ele = None),
        rebuild(|s| {
            let parts = &mut s.inventory.routes[0].segments;
            let end = parts[0].split_off(2);
            parts.push(end);
        }),
    ] {
        assert!(!Arc::ptr_eq(&old.tracks[0], &changed.tracks[0]));
        assert!(!Arc::ptr_eq(&a, &changed.paths(0, layout)));
    }
    for variant in [
        old.layout(&[0], 1120., 412., 2.),
        old.layout(&[0], 1024., 295.2, 1.),
        layout.transformed(1., XY { x: 2., y: 3. }),
        layout.transformed(2., XY::default()),
    ] {
        assert!(!Arc::ptr_eq(&a, &old.paths(0, variant)));
    }
}

#[test]
fn identical_tracks_retain_both_identities_after_metadata_edits() {
    let first = route(vec![vec![point(0., 0.), point(1., 0.)]]);
    let mut second = first.clone();
    second.id = "2".into();
    let geo = geometry(vec![first, second]);
    let mut changed = base();
    changed
        .inventory
        .routes
        .clone_from(&geo.snapshot.inventory.routes);
    changed.inventory.routes[1].title = "Renamed".into();
    let next = Geo::new(Arc::new(changed), Some(&geo));
    assert!(std::ptr::eq(next.track(0), geo.track(0)));
    assert!(std::ptr::eq(next.track(1), geo.track(1)));
}

fn fixture(name: &str) -> Geo {
    let app = Desktop::open_fixture(name).unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let s = app.snapshot().unwrap().unwrap();
    app.refresh(
        &Scope {
            account: s.account,
            version: s.version,
        },
        |_| {},
    )
    .unwrap();
    Geo::new(Arc::new(app.snapshot().unwrap().unwrap()), None)
}

#[test]
fn long_profile_hits_all_thirty_original_targets() {
    let geo = fixture("long");
    let track = geo.track(0);
    assert_eq!(track.len(), 50_000);
    assert!(track.profile()[0].len() < 1000);
    close(track.km, 45.612294);
    for j in 0..30 {
        let n = j * 49_999 / 29;
        let sample = geo.sample(0, n).unwrap();
        assert_eq!(track.nearest(sample.x * track.km), Some(n));
        if n == 12068 {
            close(sample.km, 10.590919);
            assert_eq!(sample.ele, Some(234.111));
        }
        if n == 49999 {
            assert_eq!(sample.ele, Some(165.));
        }
    }
}

#[test]
#[ignore = "release synthetic fixtures, including 1,118,000-point database refresh"]
fn overview_and_mixed_area_match_every_expected_id_and_total() {
    for (name, expected) in [
        ("overview", (4693, 1_955_317, 2_189_185)),
        ("mixed", (4695, 1_956_124, 2_190_317)),
    ] {
        let geo = fixture(name);
        let rows = (0..10_000).collect::<Vec<_>>();
        let layout = geo.layout(&rows, 1120., 412., 2.);
        let area = Area::new(layout.project(49., 19.), layout.project(51., 20.75));
        let selected = geo.crossing(&rows, layout, area);
        // All other edges contain every point on these fixtures.
        let expected_ids = rows.iter().copied().filter(|&i| {
            geo.route(i)
                .segments
                .iter()
                .flatten()
                .any(|p| p.lon <= 20.75)
        });
        assert!(selected.iter().copied().eq(expected_ids));
        let km: f64 = selected.iter().map(|&i| geo.route(i).distance).sum();
        let m: f64 = selected.iter().map(|&i| geo.route(i).ascent).sum();
        assert_eq!(
            (selected.len(), (km * 10.).round() as u32, m.round() as u32),
            expected
        );
    }
}

#[test]
fn active_trace_retains_a_tight_bend_dropped_from_a_dense_overview() {
    let mut points = (0..1001)
        .map(|i| point(i as f64 / 1000., 0.))
        .collect::<Vec<_>>();
    points[21].lat = 0.1;
    let geo = geometry(vec![
        route(vec![points]),
        route(vec![vec![point(0., 0.), point(12., 0.)]]),
    ]);
    let rows = (0..1000).map(|i| i % 2).collect::<Vec<_>>();
    let l = geo.layout(&rows, 1120., 412., 2.);
    let marker = l.project(0.1, 0.021);
    assert!(
        geo.paths(0, l)[0]
            .iter()
            .all(|p| (p.y - marker.y).abs() > 1.)
    );
    assert!(geo.paths(0, l.detailed())[0].contains(&marker));
    assert_eq!(geo.nearest(0, l, marker), Some(21));
}
