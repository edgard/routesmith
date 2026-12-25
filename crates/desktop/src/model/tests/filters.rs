use super::*;
use routesmith_application::Suggestion;
use routesmith_domain::policy::Pair;

#[test]
fn all_filters_observe_physical_boundaries_before_unit_conversion() {
    let mut s = snapshot((1..=5).map(route).collect());
    let rides = &mut s.inventory.routes;
    rides[0].distance = 29.99;
    rides[0].ascent = 499.;
    rides[1].distance = 30.;
    rides[1].ascent = 500.;
    rides[2].distance = 50.;
    rides[2].ascent = 500.;
    rides[3].distance = 49.99;
    rides[3].ascent = 600.;
    rides[3].segments.clear();
    rides[4].sport = "Road".into();
    rides[4].ascent = 500.;
    s.pairs = vec![Pair {
        keeper: "1".into(),
        copy: "2".into(),
    }];
    s.suggestions.insert("1".into(), Suggestion::default());
    s.suggestions.insert(
        "2".into(),
        Suggestion {
            protection: Some("Manual title".into()),
            ..Default::default()
        },
    );
    s.analyzed = vec!["1".into(), "2".into()];
    let mut s = Arc::new(s);
    for imperial in [false, true] {
        Arc::get_mut(&mut s).unwrap().preferences.imperial = imperial;
        let index = LibraryIndex::new(s.clone());
        let matches = |q| ids(&index, &q, 0);
        let distance = |d: &str| {
            matches(Query {
                distance: d.into(),
                ..blank("all")
            })
        };
        let ascent = |a: &str| {
            matches(Query {
                ascent: a.into(),
                ..blank("all")
            })
        };
        let status = |s: &str| {
            matches(Query {
                status: s.into(),
                ..blank("all")
            })
        };
        assert_eq!(index.sports, ["Gravel", "Road"]);
        assert_eq!(distance("lt30"), ["1", "5"]);
        assert_eq!(distance("lt50"), ["1", "2", "4", "5"]);
        assert_eq!(distance("ge50"), ["3"]);
        assert_eq!(ascent("lt500"), ["1"]);
        assert_eq!(ascent("ge500"), ["2", "3", "4", "5"]);
        assert_eq!(status("duplicate"), ["1", "2"]);
        assert_eq!(status("suggestion"), ["1"]);
        assert_eq!(status("protected"), ["2"]);
        assert_eq!(status("unanalyzed"), ["3", "4", "5"]);
        assert_eq!(
            matches(Query {
                sport: "Gravel".into(),
                distance: "lt50".into(),
                ..blank("all")
            }),
            ["1", "2", "4"]
        );
        assert_eq!(
            matches(Query {
                search: "krakow".into(),
                sport: "Gravel".into(),
                distance: "lt50".into(),
                ascent: "ge500".into(),
                near: true,
                status: "duplicate".into(),
                ..blank("all")
            }),
            ["2"]
        );
        assert_eq!(
            index.row(2).distance,
            if imperial { "31.1 mi" } else { "50.0 km" }
        );
        assert_eq!(
            index.row(2).ascent,
            if imperial { "1,640 ft" } else { "500 m" }
        );
        if imperial {
            assert_eq!(
                index.search("all", "Ride 3").summary,
                "1 route   ·   31.1 mi   ·   1,640 ft ascent"
            );
        }
    }
}

#[test]
fn protected_titles_can_still_have_deferred_suggestions() {
    let mut s = snapshot(vec![route(1), route(2)]);
    s.pairs = vec![Pair {
        keeper: "1".into(),
        copy: "2".into(),
    }];
    s.suggestions.insert(
        "1".into(),
        Suggestion {
            protection: Some("Manual title".into()),
            description: Some("Recorded climb".into()),
            ..Default::default()
        },
    );
    let index = LibraryIndex::new(Arc::new(s));
    assert_eq!(
        index.review_status(0),
        "Protected title · Suggestion available · Exact copy pair · Not analyzed"
    );
    for status in ["protected", "suggestion", "duplicate", "unanalyzed"] {
        let query = Query {
            status: status.into(),
            ..blank("all")
        };
        assert!(index.filter(&query, 0).rows.contains(&0), "{status}");
    }
}

#[test]
fn all_sort_ties_use_numeric_ids_without_changing_default_order() {
    let routes = [
        (10, "B", 20., 500.),
        (8, "C", 40., 100.),
        (2, "B", 20., 500.),
        (6, "A", 10., 300.),
        (9, "D", 15., 200.),
    ]
    .into_iter()
    .map(|(id, title, distance, ascent)| Route {
        title: title.into(),
        distance,
        ascent,
        ..route(id)
    })
    .collect();
    let index = LibraryIndex::new(Arc::new(snapshot(routes)));
    let sorted = |sort| ids(&index, &blank("all"), sort);
    assert_eq!(sorted(1), ["6", "2", "10", "8", "9"]);
    assert_eq!(sorted(2), ["6", "9", "2", "10", "8"]);
    assert_eq!(sorted(3), ["8", "2", "10", "9", "6"]);
    assert_eq!(sorted(4), ["2", "10", "6", "9", "8"]);
    assert_eq!(sorted(5), ["8", "9", "6", "2", "10"]);
    assert_eq!(sorted(0), ["10", "8", "2", "6", "9"]);
}

#[test]
fn spherical_limits_and_shorter_arcs() {
    let edge = |lat, lon, a, b| {
        let home = Home {
            name: "Home".into(),
            lat,
            lon,
            radius: 50,
        };
        let mut r = route(1);
        r.segments = vec![vec![a, b]];
        thumbnails::near_home(&r, &home)
    };
    let at = |lat, lon| Point {
        lat,
        lon,
        ele: None,
    };
    assert!(edge(89.8, 0., at(89.8, 150.), at(89.8, 151.)));
    for (km, expected) in [(50., true), (50.001, false)] {
        let lat = (km / 6371.0088_f64).to_degrees();
        assert_eq!(edge(lat, 0., at(0., -2.), at(0., 2.)), expected);
        assert_eq!(edge(lat, 0., at(0., 0.), at(0., 0.)), expected);
    }
    assert!(!edge(0., 90., at(0., 0.), at(0., 180.)));
    assert!(!edge(0., 90., at(90., 30.), at(-90., 20.)));
    assert!(edge(0., 90., at(0., 0.), at(0., 179.999999999)));
    assert!(!edge(0., -90., at(0., 0.), at(0., 179.999999999)));
    assert!(edge(90., 0., at(20., 0.), at(-19.999999999, 180.)));
}

#[test]
fn near_home_uses_real_edges_only_and_the_short_antimeridian_crossing() {
    let mut home = snapshot(vec![]).preferences.home.unwrap();
    let within = |segments| {
        thumbnails::near_home(
            &Route {
                segments,
                ..route(1)
            },
            &home,
        )
    };
    assert!(within(vec![vec![point(19.8), point(20.2)]]));
    assert!(!within(vec![
        vec![point(19.8), point(19.9)],
        vec![point(20.1), point(20.2)]
    ]));
    assert!(!within(vec![vec![point(19.8), point(19.8)]]));
    assert!(!within(vec![vec![point(20.)]]));
    assert!(!within(vec![]));
    let crossing = Route {
        segments: vec![vec![point(179.8), point(-179.8)]],
        ..route(1)
    };
    home.lon = 180.;
    assert!(thumbnails::near_home(&crossing, &home));
    home.lon = 0.;
    assert!(!thumbnails::near_home(&crossing, &home));
}

#[test]
fn radius_filters_and_shelves_agree_in_both_unit_systems() {
    let mut s = Arc::new(snapshot(vec![route(1), route(2)]));
    for radius in [5, 10, 20, 30, 50] {
        for imperial in [false, true] {
            let sample = Arc::get_mut(&mut s).unwrap();
            sample.preferences.imperial = imperial;
            let home = sample.preferences.home.as_mut().unwrap();
            home.radius = radius;
            for (route, offset) in sample.inventory.routes.iter_mut().zip([-0.1, 0.1]) {
                for p in &mut route.segments[0] {
                    p.lat = home.lat + (f64::from(radius) + offset) / 111.195;
                }
            }
            let index = LibraryIndex::new(s.clone());
            assert_eq!(ids(&index, &blank("near"), 0), ["1"]);
            assert_eq!(
                ids(
                    &index,
                    &Query {
                        near: true,
                        ..blank("all")
                    },
                    0
                ),
                ["1"]
            );
        }
    }
}
