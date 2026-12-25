//! Offline desktop fixtures for repeatable workflow and performance checks.
use super::{ID, climb_m, organization, track_km};
use crate::{Desktop, maintenance::Journal};
use routesmith_adapters::store::Record;
use routesmith_domain::{Point, Route, library::Assignment};

impl Desktop {
    /// Only explicit preview launches consult the environment. Ordinary tests,
    /// the smoke harness and production all keep using `Desktop::open`.
    pub fn open_preview() -> Result<Self, String> {
        match std::env::var("ROUTESMITH_PREVIEW_FIXTURE") {
            Ok(name) => Self::open_fixture(&name),
            Err(std::env::VarError::NotPresent) => Self::open(),
            Err(_) => Err("Invalid preview fixture name.".into()),
        }
    }

    /// Return a fresh disconnected sandbox. Seed the simulated provider once,
    /// so refresh, readback and reopening use the usual account-scoped paths.
    pub fn open_fixture(name: &str) -> Result<Self, String> {
        let routes: Vec<Route> = match name {
            "standard" => return Self::open(),
            "pairs" => {
                let mut routes = super::inventory();
                let mut copy = routes[1].clone();
                copy.id = "980".into();
                copy.title = "Earlier copy".into();
                routes.push(copy);
                routes
            }
            "organization" => (0..35).map(|i| route(i, 13)).collect(),
            "review-1" | "review-100" | "review-421" | "review-1000" | "review-10000" => {
                let size = name
                    .strip_prefix("review-")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                (0..size).map(review_route).collect()
            }
            "overview" => (0..10_000).map(|i| route(i, 13)).collect(),
            "mixed" => (0..10_000)
                .map(|i| route(i, if i % 10 == 0 { 1001 } else { 13 }))
                .collect(),
            "touring" => (0..10_000)
                .map(|i| {
                    let mut ride = route(i, [23, 45, 97, 135, 301, 1001, 75, 31, 9, 65][i % 10]);
                    if i % 7 == 0 && ride.segments.len() == 1 {
                        let mid = ride.segments[0].len() / 2;
                        let second = ride.segments[0].split_off(mid);
                        ride.segments[0].pop();
                        ride.segments.push(second);
                    }
                    if i % 11 == 0 {
                        for point in ride.segments.iter_mut().flatten().step_by(5) {
                            point.ele = None;
                        }
                    }
                    ride.visibility = if i % 3 == 0 { "Private" } else { "Public" }.into();
                    ride
                })
                .collect(),
            "long" => {
                let mut long = route(0, 50_000);
                let points = &long.segments[0];
                long.distance = (track_km(points) * 1e6).round() / 1e6;
                long.ascent = (climb_m(points) * 1000.).round() / 1000.;
                vec![long]
            }
            _ => {
                return Err(
                    "Choose standard, overview, mixed, touring or long as the preview fixture."
                        .into(),
                );
            }
        };
        let app = Self::open()?;
        let writer = app.store.writer()?;
        writer.bootstrap(ID)?;
        let mut org = organization();
        org.assignments = routes
            .iter()
            .map(|r| (r.id.clone(), Assignment::default()))
            .collect();
        if name == "organization" {
            for (i, a) in org.assignments.values_mut().enumerate() {
                a.tags.insert("coffee".into());
                if i % 2 == 0 {
                    a.tags.insert("scenic".into());
                }
            }
        }
        writer.write(ID, Record::Organization, &org)?;
        let mut journal = Journal::new(ID);
        journal.provider = Some(routes);
        journal.persist(&writer)?;
        drop(writer);
        Ok(app)
    }
}

// Each route has a unique personal name, one existing interior stop and a
// distinct high point. All three are independently reproducible from the ID.
fn review_route(i: usize) -> Route {
    let mut r = route(i, 13);
    r.id = (700_000 + i).to_string();
    let track = &mut r.segments[0];
    track[7].ele = Some(550.);
    r.stops.push(routesmith_domain::Stop {
        name: r.place.clone(),
        lat: track[3].lat,
        lon: track[3].lon,
        highlight: None,
    });
    r.distance = track_km(track);
    r.ascent = climb_m(track);
    r
}

// The large fixture takes every fifth point
// of a 61-sample track. Quantize after applying the longitude offset so
// platform-specific last bits of trigonometry cannot change the fixture.
fn route(i: usize, count: usize) -> Route {
    let templates = [
        ("Tyniec", 43.7, 319.),
        ("Ojców", 58.5, 716.),
        ("Niepołomice", 62.6, 192.),
        ("Kryspinów", 32.1, 259.),
        ("Wieliczka", 48.6, 641.),
        ("Zakrzówek", 19.8, 129.),
        ("Tyniec", 43.7, 319.),
        ("Bielany", 36.1, 498.),
        ("Lanckorona", 81.2, 1019.),
        ("Kraków", 14.7, 101.),
        ("Tatry", 18.1, 940.),
    ];
    let base = i % templates.len();
    let (place, distance, ascent) = templates[base];
    let k = if base == 6 { 0. } else { base as f64 };
    let detailed = count == 1001;
    let sample = |p: usize| {
        // Alternate short and long steps. Skip a real interval between the
        // two segments, independently of the missing elevation samples.
        let phase = if detailed {
            (p as f64 + (p % 2) as f64 * 0.25 + if p >= 500 { 50. } else { 0. }) / 1050.
        } else {
            p as f64 / (count - 1) as f64
        };
        let t = phase * std::f64::consts::TAU;
        let lat = 50.05 + 0.05 * t.cos() + 0.01 * ((3. + k) * t).sin() + k * 0.021;
        let lon = 19.92 + 0.1 * t.sin() + 0.02 * (4. * t + k).cos() + i as f64 / 5000.;
        let ele = 150. + 80. * (5. * t + k).sin() + 15. * (9. * t).cos();
        Point {
            lat: (lat * 1e7).round() / 1e7,
            lon: (lon * 1e7).round() / 1e7,
            ele: (!(detailed && p % 97 == 48)).then(|| (ele * 1000.).round() / 1000.),
        }
    };
    let mut track: Vec<_> = (0..count).map(sample).collect();
    let segments = if detailed {
        let second = track.split_off(500);
        vec![track, second]
    } else {
        vec![track]
    };
    Route {
        id: (100_000 + i).to_string(),
        revision: "1".into(),
        title: format!("Route {i:04}"),
        sport: if matches!(base, 2 | 3 | 7) {
            "Gravel"
        } else {
            "Road cycling"
        }
        .into(),
        place: place.into(),
        visibility: "Private".into(),
        distance,
        ascent,
        segments,
        ..Default::default()
    }
}
