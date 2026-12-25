use super::*;
use routesmith_application::{Desktop, Home, Scope};
use routesmith_domain::Point;

mod filters;
mod saved;

pub(super) fn fixture(name: &str) -> Snapshot {
    let app = Desktop::open_fixture(name).unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let fresh = app.snapshot().unwrap().unwrap();
    app.refresh(
        &Scope {
            account: fresh.account,
            version: fresh.version,
        },
        |_| {},
    )
    .unwrap();
    app.snapshot().unwrap().unwrap()
}

#[test]
#[ignore = "release index benchmark"]
fn mixed_home_rebuild() {
    let mut s = fixture("mixed");
    s.preferences.home = Some(Home {
        name: "Home".into(),
        lat: 50.,
        lon: 20.,
        radius: 5,
    });
    let s = Arc::new(s);
    let rebuild = || {
        let start = std::time::Instant::now();
        let index = LibraryIndex::new(s.clone());
        std::hint::black_box(&index);
        start.elapsed().as_secs_f64() * 1000.
    };
    rebuild();
    let mut times = [0.; 10];
    for t in &mut times {
        *t = rebuild();
    }
    times.sort_by(f64::total_cmp);
    eprintln!(
        "mixed index median {:.2} ms: {times:?}",
        (times[4] + times[5]) / 2.
    );
}

fn point(lon: f64) -> Point {
    Point {
        lon,
        lat: 50.,
        ele: None,
    }
}

fn route(id: usize) -> Route {
    Route {
        id: id.to_string(),
        revision: "1".into(),
        title: format!("Ride {id}"),
        place: "Kraków".into(),
        sport: "Gravel".into(),
        visibility: "private".into(),
        distance: 25.,
        ascent: 200.,
        segments: vec![vec![point(19.8), point(20.2)]],
        ..Default::default()
    }
}

fn snapshot(routes: Vec<Route>) -> Snapshot {
    let mut snapshot = fixture("standard");
    snapshot.inventory.routes = routes;
    snapshot.organization = Default::default();
    snapshot.suggestions.clear();
    snapshot.analyzed.clear();
    snapshot.pairs.clear();
    snapshot.preferences.home = Some(Home {
        name: "Home".into(),
        lat: 50.,
        lon: 20.,
        radius: 5,
    });
    snapshot
}

#[test]
fn decision_titles_disambiguate_only_missing_and_repeated_names() {
    let mut routes: Vec<_> = (0..5).map(route).collect();
    routes[1].title = "RIDE 0".into();
    routes[2].title = "Ride 0".into();
    routes[3].title.clear();
    let index = LibraryIndex::new(Arc::new(snapshot(routes)));
    for i in 0..3 {
        assert!(index.decision_title(i).ends_with(&format!(" · Route {i}")));
    }
    assert_eq!(index.decision_title(3), "Route 3");
    assert_eq!(index.decision_title(4), "Ride 4");
}

fn ids(index: &LibraryIndex, query: &Query, sort: usize) -> Vec<String> {
    index
        .filter(query, sort)
        .rows
        .into_iter()
        .map(|i| index.row(i).route.id.clone())
        .collect()
}

#[test]
fn select_all_then_narrow_after_reordering_ten_thousand_routes() {
    // ID 0 exists in memory only.
    let routes: Vec<_> = (0..10_000)
        .map(|i| Route {
            title: format!("Route {}", i % 8),
            sport: if i % 2 == 0 { "Gravel" } else { "Road" }.into(),
            distance: (i % 100) as f64,
            ascent: 500.,
            ..route(i)
        })
        .collect();
    let mut refreshed = routes[1..].to_vec();
    refreshed.reverse();
    refreshed.push(route(10000));
    let query = Query {
        search: "krakow".into(),
        near: true,
        sport: "Gravel".into(),
        distance: "lt50".into(),
        ..blank("all")
    };
    let mut selection = Selection::default();
    let before = Arc::new(LibraryIndex::new(Arc::new(snapshot(routes))));
    let first = selection.query(before, &query, 3);
    assert!(selection.select_all(&first, true));
    assert_eq!(first.matches.rows.len(), 2500);
    assert_eq!(selection.ids().len(), 2500);
    assert!(selection.ids().contains("9948"));
    assert!(selection.ids().contains("0"));
    assert_eq!(first.matches.totals.km, 60_000.);
    assert_eq!(first.matches.totals.meters, 1_250_000.);
    assert_eq!(
        selection.summary(&first),
        "2500 selected   ·   60000.0 km   ·   1,250,000 m ascent"
    );

    let mut next = snapshot(refreshed);
    next.version = "refreshed".into();
    let after = Arc::new(LibraryIndex::new(Arc::new(next)));
    let narrow = Query {
        distance: "lt30".into(),
        ..query.clone()
    };
    let second = selection.query(after.clone(), &narrow, 2);
    assert_eq!(second.matches.rows.len(), 1500);
    assert_eq!(second.matches.totals.km, 21_025.);
    assert_eq!(second.matches.totals.meters, 749_700.);
    assert_eq!(selection.ids().len(), 1499);
    assert_eq!(
        selection.summary(&second),
        "1499 selected   ·   21000.0 km   ·   749,500 m ascent"
    );
    assert!(selection.ids().contains("9928"));
    for excluded in ["0", "10000", "9930"] {
        assert!(!selection.ids().contains(excluded));
    }
    // Widening neither reselects filtered IDs nor selects the new route.
    let wider = selection.query(after, &query, 0);
    assert_eq!(selection.ids().len(), 1499);
    assert!(!selection.select_all(&first, false));
    assert!(!selection.toggle(&second, "9928"));
    assert!(selection.select_all(&wider, false));
    assert!(selection.ids().is_empty());
}

#[test]
fn standard_sidebar_counts_and_order() {
    let index = LibraryIndex::new(Arc::new(fixture("standard")));
    assert_eq!(
        index
            .shelves
            .iter()
            .map(|s| (s.id.as_str(), s.count))
            .collect::<Vec<_>>(),
        [
            ("all", 9),
            ("favorites", 3),
            ("archive", 2),
            ("near", 0),
            ("unfiled", 2),
            ("city", 4),
            ("trips", 3),
            ("scenic", 2),
            ("effort", 3),
            ("coffee", 2),
        ]
    );
    assert_eq!(
        index.search("all", "").summary,
        "9 routes   ·   426.3 km   ·   4,092 m ascent"
    );
    assert_eq!(index.search("archive", "").rows, [9, 10]);
    assert_eq!(index.search("favorites", "").rows, [0, 2, 5]);
    assert_eq!(index.search("unfiled", "").rows, [6, 8]);
    assert_eq!(index.shelf("trips").label, "Day trips");
    assert_eq!(index.shelf("unfiled").group, Group::Smart);
}

#[test]
fn search_folds_places_and_labels_without_changing_collection_membership() {
    let snapshot = Arc::new(fixture("standard"));
    let index = LibraryIndex::new(snapshot.clone());
    assert_eq!(index.search("all", "  NIEPOLOMICE ").rows, [2]);
    assert_eq!(index.search("all", "krakow").rows, [0, 3, 5, 7]);
    assert_eq!(index.search("city", "cafe").rows, [3, 5]);
    assert!(index.search("trips", "Café").rows.is_empty());
    assert_eq!(index.search("favorites", "river").rows, [0]);
    assert_eq!(
        index.search("all", "OJCÓW").summary,
        "1 route   ·   58.5 km   ·   716 m ascent"
    );
    assert_eq!(index.shelf("city").count, 4);
    let row = index.row(2);
    assert!(std::ptr::eq(row.route, &snapshot.inventory.routes[2]));
    assert_eq!(row.title, "Forest lanes");
    assert_eq!(row.subtitle, "Gravel · Niepołomice");
    assert_eq!(row.distance, "62.6 km");
    assert_eq!(row.ascent, "192 m");
    assert!(row.favorite);
    assert_eq!(row.tag, "Scenic");
    assert_eq!(row.trace.len(), 1);
    assert_eq!(row.profile.len(), 1);
}

#[test]
fn archived_members_leave_active_shelves_but_keep_their_data() {
    let mut snapshot = fixture("standard");
    snapshot
        .organization
        .assignments
        .get_mut("1000")
        .unwrap()
        .archived = true;
    let index = LibraryIndex::new(Arc::new(snapshot));
    for (id, count) in [("all", 8), ("favorites", 2), ("city", 3), ("scenic", 1)] {
        assert_eq!(index.shelf(id).count, count);
        assert!(index.search(id, "river").rows.is_empty());
    }
    assert_eq!(index.search("archive", "scenic").rows, [0]);
    assert!(index.row(0).favorite);
}

#[test]
fn overview_keeps_order_and_totals_across_the_whole_inventory() {
    let index = LibraryIndex::new(Arc::new(fixture("overview")));
    let all = index.search("all", "");
    assert_eq!(
        all.summary,
        "10000 routes   ·   417365.6 km   ·   4,666,216 m ascent"
    );
    assert_eq!(all.rows.len(), 10_000);
    for prefix in 0..10 {
        let matches = index.search("all", &format!("Route {prefix}"));
        assert!(
            matches
                .rows
                .into_iter()
                .eq(prefix * 1000..(prefix + 1) * 1000)
        );
    }
    assert_eq!(index.row(all.rows[9999]).route.id, "109999");
    assert_eq!(all.rows, index.search("all", "").rows);
}

#[test]
fn thumbnails_and_near_home_respect_breaks_and_missing_elevation() {
    let sample = |lon, ele| Point { lon, lat: 0., ele };
    let mut route = Route {
        segments: vec![
            vec![
                sample(-0.4, Some(1.)),
                sample(-0.3, Some(2.)),
                sample(-0.2, None),
                sample(-0.15, Some(4.)),
                sample(-0.1, Some(2.)),
            ],
            vec![sample(0., Some(100.))],
            vec![sample(0.1, Some(1.)), sample(0.4, Some(2.))],
        ],
        ..Default::default()
    };
    let home = Home {
        name: "Home".into(),
        lat: 0.,
        lon: 0.,
        radius: 5,
    };
    assert!(!thumbnails::near_home(&route, &home));
    let (trace, profile) = thumbnails::paths(&route);
    assert_eq!(trace.len(), 2);
    assert_eq!(profile.len(), 3);
    assert_eq!(profile[1][1].0, 0.5);
    assert_eq!(profile[2][0].0, 0.5);
    route.segments = vec![vec![sample(-0.1, None), sample(0.1, None)]];
    assert!(thumbnails::near_home(&route, &home));
    assert!(thumbnails::paths(&route).1.is_empty());
    route.segments.clear();
    assert_eq!(thumbnails::paths(&route), (vec![], vec![]));
}
