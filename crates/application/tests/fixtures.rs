//! Compare the actual refreshed library against the frozen fixture oracles.
#![cfg(feature = "synthetic")]
use routesmith_application::{Desktop, Scope, Snapshot};
use routesmith_domain::Route;
use sha2::{Digest, Sha256};
use std::time::Instant;

fn refreshed(name: &str) -> Snapshot {
    let start = Instant::now();
    let app = Desktop::open_fixture(name).unwrap();
    assert!(app.snapshot().unwrap().is_none());
    app.connect(None, String::new(), String::new()).unwrap();
    let before = app.snapshot().unwrap().unwrap();
    assert!(before.inventory.routes.is_empty());
    let scope = Scope {
        account: before.account,
        version: before.version,
    };
    let refresh = Instant::now();
    app.refresh(&scope, |_| {}).unwrap();
    let read = Instant::now();
    let snapshot = app.reopen().snapshot().unwrap().unwrap();
    eprintln!(
        "{name} service only, setup {:?}, refresh {:?}, reopened snapshot {:?}",
        refresh - start,
        read - refresh,
        read.elapsed()
    );
    assert!(snapshot.synthetic && !snapshot.schedule.enabled && !snapshot.policy.enabled);
    snapshot
}

fn hash(value: impl serde::Serialize) -> String {
    let mut sha = digest_io::IoWrapper(Sha256::new());
    serde_json::to_writer(&mut sha, &value).unwrap();
    hex::encode(sha.0.finalize())
}

fn totals<'a>(routes: impl Iterator<Item = &'a Route>) -> (u32, u32) {
    routes.fold((0, 0), |(tenths, ascent), r| {
        (
            tenths + (r.distance * 10.).round() as u32,
            ascent + r.ascent as u32,
        )
    })
}

#[test]
fn standard_and_unknown_inputs() {
    assert!(Desktop::open_fixture("typo").is_err());
    let mut s = refreshed("standard");
    assert_eq!(s.inventory.routes.len(), 11);
    assert!(s.inventory.routes.iter().all(|r| r.segments[0].len() == 97));
    assert_eq!(s.pairs.len(), 1);
    // Normalize only this test's copy. The original fixture retains full precision.
    let coordinate = |x: f64| (x * 1e7).round() / 1e7;
    for r in &mut s.inventory.routes {
        for p in r.segments.iter_mut().flatten() {
            p.lat = coordinate(p.lat);
            p.lon = coordinate(p.lon);
            p.ele = p.ele.map(|e| (e * 1000.).round() / 1000.);
        }
        for stop in &mut r.stops {
            stop.lat = coordinate(stop.lat);
            stop.lon = coordinate(stop.lon);
        }
    }
    assert_eq!(
        hash((&s.inventory.routes, &s.organization)),
        "95bfde788ef43bacf336526f7f15255fe7119a10058f9b38089834a1e366d1b0"
    );
}

#[test]
fn long_route_and_thirty_cursor_samples() {
    let s = refreshed("long");
    let routes = &s.inventory.routes;
    assert_eq!(routes.len(), 1);
    assert_eq!(
        hash((routes, &s.organization)),
        "5ef8b545eb05aea42978aeabe0880ffc0642692e2d737147beb0a922c26d93aa"
    );
    let track = &routes[0].segments[0];
    assert_eq!(track.len(), 50_000);
    let samples: Vec<_> = (0..30)
        .map(|j| {
            let index = j * 49_999 / 29;
            let p = &track[index];
            (index, p.lat, p.lon, p.ele)
        })
        .collect();
    assert_eq!(
        hash(samples),
        "caf0ac86244d64bf657ae3b8e983c4fafb6402451038dfadd2d970c7c14d3886"
    );
}

// Keep the full database round trips out of ordinary debug test runs.
#[test]
#[ignore = "release comparison fixtures, see crates/desktop/fixtures.md"]
fn large_libraries() {
    for (name, points, expected, area, ids) in [
        (
            "overview",
            130_000,
            "e324a1b71f213c91b55fbb14c6d7d2f4d5a45cc08f1c330fa17f98ce242c5f31",
            (4693, 1_955_317, 2_189_185),
            "0ddd8337c3cce2f716395609a317658213ae5fbbff1c9e7ffd2a17b7932b479b",
        ),
        (
            "mixed",
            1_118_000,
            "47a4397df5be9dca18b4cb55c67788540fb5ae21ea0f0bcdbea5375058f1a7c8",
            (4695, 1_956_124, 2_190_317),
            "16105439029502027c85833ef91ccd9e76b540d9be93424510eedd0924eee45d",
        ),
    ] {
        let s = refreshed(name);
        let routes = &s.inventory.routes;
        assert_eq!(routes.len(), 10_000);
        assert_eq!(hash((routes, &s.organization)), expected, "{name}");
        assert!(s.pairs.is_empty());
        assert_eq!(totals(routes.iter()), (4_173_656, 4_666_216));
        let prefixes: Vec<_> = routes
            .chunks(1000)
            .map(|chunk| totals(chunk.iter()))
            .collect();
        assert_eq!(
            prefixes,
            [
                (417600, 466163),
                (417634, 467002),
                (416969, 466084),
                (417420, 466605),
                (417344, 466784),
                (417583, 466974),
                (417295, 466462),
                (417460, 466844),
                (417155, 466911),
                (417196, 466387)
            ]
        );
        let mut count = 0;
        for (i, r) in routes.iter().enumerate() {
            assert_eq!(r.title, format!("Route {i:04}"));
            assert_eq!(r.id, (100_000 + i).to_string());
            if name == "mixed" && i % 10 == 0 {
                assert_eq!((r.segments[0].len(), r.segments[1].len()), (500, 501));
                assert!(r.segments[0][48].ele.is_none());
            } else {
                assert_eq!(r.segments[0].len(), 13);
            }
            count += r.segments.iter().map(Vec::len).sum::<usize>();
        }
        assert_eq!(count, points);
        // The entire library lies inside the other three edges of this
        // rectangle. Only its east edge can exclude a track.
        let selected: Vec<_> = routes
            .iter()
            .filter(|r| r.segments.iter().flatten().any(|p| p.lon <= 20.75))
            .collect();
        let (km, m) = totals(selected.iter().copied());
        assert_eq!((selected.len(), km, m), area);
        assert_eq!(
            hash(selected.iter().map(|r| &r.id).collect::<Vec<_>>()),
            ids
        );
    }
}

#[test]
#[ignore = "large fixture"]
fn touring() {
    let s = refreshed("touring");
    let routes = &s.inventory.routes;
    assert!(
        routes.iter().map(|r| &r.id).eq((100000..110000)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .iter())
    );
    assert_eq!(routes.iter().filter(|r| r.segments.len() > 1).count(), 2286);
    assert_eq!(
        routes
            .iter()
            .flat_map(|r| &r.segments)
            .map(Vec::len)
            .sum::<usize>(),
        1_780_714
    );
    assert_eq!(
        hash((routes, &s.organization)),
        "3b22f5600e4697a53ec2c15161ca2cb5575d06a41864306a6714fb61a756117e"
    );
}
