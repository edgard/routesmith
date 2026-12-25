//! Offline development-only account. All data lives in a disposable sandbox.
mod fixtures;

use crate::{Snapshot, Suggestion};
use routesmith_domain::{
    Point, Route, Stop,
    library::{Assignment, Collection, Kind, Organization, fold},
};
use std::collections::{BTreeMap, BTreeSet};

pub const ID: &str = "990001";

fn track_km(track: &[Point]) -> f64 {
    track
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0], &pair[1]);
            let half_lat = (b.lat - a.lat).to_radians() / 2.0;
            let half_lon = (b.lon - a.lon).to_radians() / 2.0;
            let h = half_lat.sin().powi(2)
                + a.lat.to_radians().cos() * b.lat.to_radians().cos() * half_lon.sin().powi(2);
            2.0 * 6371.0088 * h.sqrt().asin()
        })
        .sum()
}

fn climb_m(track: &[Point]) -> f64 {
    track
        .windows(2)
        .map(|pair| (pair[1].ele.unwrap() - pair[0].ele.unwrap()).max(0.0))
        .sum()
}

fn normalize(track: &mut [Point], km: f64, ascent: f64) {
    // Rescale around the first sample. Longitude's physical distance depends on
    // latitude, so refine the scale using the actual lengths after each pass.
    let (lat, lon) = (track[0].lat, track[0].lon);
    for _ in 0..5 {
        let scale = km / track_km(track);
        for point in &mut *track {
            point.lat = lat + (point.lat - lat) * scale;
            point.lon = lon + (point.lon - lon) * scale;
        }
    }
    let vertical = ascent / climb_m(track);
    for point in track {
        point.ele = point.ele.map(|e| 210.0 + (e - 210.0) * vertical);
    }
}

pub fn inventory() -> Vec<Route> {
    let mut routes = Vec::new();
    for (i, (title, place, sport, km, ascent)) in [
        ("River meadows", "Tyniec", "Road cycling", 43.7, 319.),
        ("Limestone valley", "Ojców", "Road cycling", 58.5, 716.),
        ("Forest lanes", "Niepołomice", "Gravel", 62.6, 192.),
        ("Lakeside gravel", "Kryspinów", "Gravel", 32.1, 259.),
        ("Southern hills", "Wieliczka", "Road cycling", 48.6, 641.),
        ("Quarry circuit", "Zakrzówek", "Road cycling", 19.8, 129.),
        ("Meadows short list", "Tyniec", "Road cycling", 43.7, 319.),
        ("Woodland ridge", "Bielany", "Gravel", 36.1, 498.),
        ("Orchard roads", "Lanckorona", "Road cycling", 81.2, 1019.),
        ("Mountain pass", "Tatry", "Hiking", 18.1, 940.),
        ("Old town loop", "Kraków", "Road cycling", 14.7, 101.),
    ]
    .into_iter()
    .enumerate()
    {
        let k = if i == 6 { 0. } else { i as f64 };
        let mut track: Vec<_> = (0..=96)
            .map(|p| {
                let t = std::f64::consts::TAU * p as f64 / 96.;
                let s = km / 550.;
                Point {
                    lat: 50.051 + k * 0.015 + s * (t.cos() + 0.28 * (t * (k + 3.)).sin()),
                    lon: 19.90 - k * 0.017 + s * (1.9 * t.sin() + 0.36 * (t * 5. + k).cos()),
                    ele: Some(
                        210. + ascent
                            * (0.24
                                + 0.12 * (t + k).sin()
                                + 0.08 * (t * 5. + k).cos()
                                + 0.02 * (t * 12.).sin()),
                    ),
                }
            })
            .collect();
        normalize(&mut track, km, ascent);
        routes.push(Route {
            id: (1000 - i).to_string(),
            revision: "1".into(),
            title: title.into(),
            place: place.into(),
            sport: sport.into(),
            distance: km,
            ascent,
            visibility: ["Private", "Public", "Friends only"][i % 3].into(),
            description: String::new(),
            stops: vec![Stop {
                highlight: None,
                name: place.into(),
                lat: track[24].lat,
                lon: track[24].lon,
            }],
            segments: vec![track],
            elevation_fingerprint: None,
        });
    }
    routes
}

pub fn organization() -> Organization {
    let mut org = Organization::default();
    for (id, name, kind) in [
        ("city", "Kraków", Kind::Folder),
        ("trips", "Day trips", Kind::Folder),
        ("scenic", "Scenic", Kind::Tag),
        ("effort", "Training", Kind::Tag),
        ("coffee", "Café stop", Kind::Tag),
    ] {
        org.collections.push(Collection {
            id: id.into(),
            name: name.into(),
            kind,
            query: None,
        });
    }
    for i in 0..11 {
        org.assignments.insert(
            (1000 - i).to_string(),
            Assignment {
                folder: match i {
                    0 | 3 | 5 | 7 => Some("city".into()),
                    1 | 2 | 4 => Some("trips".into()),
                    _ => None,
                },
                tags: match i {
                    0 | 2 => Some("scenic"),
                    3 | 5 => Some("coffee"),
                    1 | 4 | 7 => Some("effort"),
                    _ => None,
                }
                .map(str::to_string)
                .into_iter()
                .collect(),
                favorite: matches!(i, 0 | 2 | 5),
                archived: i >= 9,
            },
        );
    }
    org
}

/// Seeded examples for the offline Review UI only. These decisions never
/// establish title ownership or produce a plan for a remote operation.
pub fn suggestions(s: &Snapshot) -> BTreeMap<String, Suggestion> {
    let mut result = BTreeMap::new();
    if !s.synthetic || s.account != ID || s.inventory.refreshed.is_none() {
        return result;
    }
    let mut reserved: BTreeSet<_> = s.inventory.routes.iter().map(|r| fold(&r.title)).collect();
    for r in &s.inventory.routes {
        if s.organization
            .assignments
            .get(&r.id)
            .is_some_and(|a| a.archived)
            || s.pairs.iter().any(|pair| pair.copy == r.id)
        {
            continue;
        }
        let suggestion = match r.id.as_str() {
            "995" | "993" => {
                let label = if r.id == "995" {
                    "Manual title"
                } else {
                    "Restored title"
                };
                Suggestion {
                    ownership: None,
                    title: None,
                    alternate: None,
                    description: None,
                    stop: None,
                    waypoint: None,
                    protection: Some(label.into()),
                    reason: format!(
                        "Offline example · {label}. This simulated protection keeps the current name until the track or sport changes."
                    ),
                }
            }
            id if matches!(id, "1000" | "999" | "998" | "997" | "996")
                || id
                    .parse::<usize>()
                    .is_ok_and(|n| (700_000..710_000).contains(&n)) =>
            {
                let Some(draft) = sample_draft(r, s.preferences.imperial, &mut reserved) else {
                    continue;
                };
                draft
            }
            // The older copy has a separate duplicate decision. The remaining
            // samples illustrate a clean review and locally archived routes.
            _ => continue,
        };
        result.insert(r.id.clone(), suggestion);
    }
    result
}

pub(crate) fn sample_draft(
    r: &Route,
    imperial: bool,
    reserved: &mut BTreeSet<String>,
) -> Option<Suggestion> {
    let [track] = r.segments.as_slice() else {
        return None;
    };
    if track.len() < 3
        || track.iter().any(|p| {
            !(p.lat.abs() <= 90. && p.lon.abs() <= 180.) || !p.ele.is_some_and(f64::is_finite)
        })
    {
        return None;
    }
    let stop = r.stops.first()?;
    let place = stop.name.trim();
    let name = r.title.trim();
    if place.is_empty()
        || name.is_empty()
        || place.chars().chain(name.chars()).any(char::is_control)
    {
        return None;
    }
    // Both the existing stop and preview waypoint must have one unambiguous
    // interior sample. Never infer a new place from a nearby coordinate.
    let interior = |lat, lon| {
        let mut matches = track
            .iter()
            .enumerate()
            .filter(|(_, p)| p.lat == lat && p.lon == lon);
        let (i, _) = matches.next()?;
        (i > 0 && i + 1 < track.len() && matches.next().is_none()).then_some(i)
    };
    let at = interior(stop.lat, stop.lon)?;
    let distance = |km: f64| {
        if imperial {
            format!("{:.1} mi", km / 1.609344)
        } else {
            format!("{km:.1} km")
        }
    };
    let elevation = |m: f64| {
        if imperial {
            format!("{:.0} ft", m / 0.3048)
        } else {
            format!("{m:.0} m")
        }
    };
    let length = distance(track_km(track));
    let gain = elevation(climb_m(track));
    let offset = distance(track_km(&track[..=at]));
    let highest = track
        .iter()
        .max_by(|a, b| a.ele.partial_cmp(&b.ele).unwrap())?;
    let waypoint = interior(highest.lat, highest.lon)
        .filter(|_| {
            !r.stops
                .iter()
                .any(|p| p.lat == highest.lat && p.lon == highest.lon)
        })
        .map(|_| format!("High point · {}", elevation(highest.ele.unwrap())))
        .filter(|label| label.chars().count() <= 30);
    let briefing =
        format!("{length} with {gain} of climbing. The {place} stop is {offset} from the start.");
    let mut names = [
        format!("{place} · {name}"),
        format!("{name} via {place}"),
        format!("{place} · {length} with {gain} ascent"),
    ]
    .into_iter()
    .filter(|title| title.chars().count() <= 50 && reserved.insert(fold(title)));
    let title = names.next();
    let alternate = names.next();
    let description =
        (r.description.trim().is_empty() && briefing.chars().count() <= 250).then_some(briefing);
    if title.is_none() && description.is_none() && waypoint.is_none() {
        return None;
    }
    Some(Suggestion {
        ownership: None,
        title,
        alternate,
        description,
        waypoint: waypoint.as_ref().map(|name| Stop {
            highlight: None,
            name: name.clone(),
            lat: highest.lat,
            lon: highest.lon,
        }),
        stop: waypoint,
        protection: None,
        reason: format!(
            "Offline sample · Simulated suggestions from {} track points and the {place} stop at {offset}. No provider requests.",
            track.len()
        ),
    })
}

#[test]
fn displayed_metrics_and_stops_match_the_recorded_samples() {
    let routes = inventory();
    for route in &routes {
        let measured: f64 = route.segments.iter().map(|points| track_km(points)).sum();
        let gain: f64 = route.segments.iter().map(|points| climb_m(points)).sum();
        assert!(
            (route.distance - measured).abs() < 0.000001,
            "{}",
            route.title
        );
        assert!((route.ascent - gain).abs() < 0.001, "{}", route.title);
        for stop in &route.stops {
            assert!(
                route
                    .segments
                    .iter()
                    .flatten()
                    .any(|point| { point.lat == stop.lat && point.lon == stop.lon })
            );
        }
    }
    assert_eq!(routes[0].segments, routes[6].segments);
}

#[cfg(test)]
fn sample() -> Snapshot {
    let app = crate::Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let mut snapshot = app.snapshot().unwrap().unwrap();
    snapshot.inventory = crate::Inventory {
        routes: inventory(),
        refreshed: Some(1),
    };
    snapshot.pairs =
        routesmith_domain::policy::exact_pairs(&snapshot.inventory.routes, &snapshot.organization);
    snapshot
}

#[test]
fn sample_review_distinguishes_protections_and_reserves_all_titles() {
    let mut s = sample();
    // Both an archived title and a simultaneous alternative are unavailable.
    let first = suggestions(&s);
    let conflict = first["1000"].title.as_deref().unwrap().to_uppercase();
    s.inventory.routes.last_mut().unwrap().title = conflict;
    let mut reserved: BTreeSet<_> = s.inventory.routes.iter().map(|r| fold(&r.title)).collect();
    let decisions = suggestions(&s);
    for (id, d) in &decisions {
        assert!(d.reason.contains("simulated") || d.reason.contains("Simulated"));
        if matches!(id.as_str(), "995" | "993") {
            assert!(d.protection.is_some());
            assert!(
                d.title.is_none()
                    && d.alternate.is_none()
                    && d.description.is_none()
                    && d.stop.is_none()
            );
            continue;
        }
        assert!(d.protection.is_none());
        for name in [d.title.as_ref().unwrap(), d.alternate.as_ref().unwrap()] {
            assert!(name.chars().count() <= 50 && reserved.insert(fold(name)));
        }
        assert!(d.description.as_ref().unwrap().chars().count() <= 250);
        assert!(d.stop.as_ref().unwrap().chars().count() <= 30);
    }
    assert!(decisions.contains_key(&s.pairs[0].keeper));
    assert!(!decisions.contains_key(&s.pairs[0].copy));
    assert!(!decisions.contains_key("992"));
    s.organization.assignments.get_mut("999").unwrap().archived = true;
    assert!(!suggestions(&s).contains_key("999"));
    s.synthetic = false;
    assert!(suggestions(&s).is_empty());
}

#[test]
fn preview_follows_current_samples_units_and_existing_notes() {
    let mut s = sample();
    s.inventory.routes[0].distance = 12345.;
    s.inventory.routes[0].stops[0].name = "River bend".into();
    let d = suggestions(&s).remove("1000").unwrap();
    let description = d.description.unwrap();
    assert!(
        description.contains("43.7 km")
            && description.contains("319 m")
            && description.contains("River bend")
    );
    s.preferences.imperial = true;
    let d = suggestions(&s).remove("1000").unwrap();
    assert!(d.description.unwrap().contains("27.2 mi"));
    assert!(d.stop.unwrap().ends_with(" ft"));
    s.inventory.routes[0].description = "Existing notes".into();
    assert!(suggestions(&s)["1000"].description.is_none());
    s.inventory.routes[0].segments[0][10].ele = None;
    assert!(!suggestions(&s).contains_key("1000"));
    s.inventory.routes[1].stops[0].lat = 0.;
    assert!(!suggestions(&s).contains_key("999"));
}
