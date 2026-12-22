use super::Result;
use routesmith_adapters::komoot::planner;
use routesmith_domain::{Point, Route, Stop};

pub(super) const VISIT_RADIUS_METRES: f64 = 10.0000001;

pub(super) fn metres(a: &Point, b: &Point) -> f64 {
    let x = ((a.lat - b.lat) * 0.5).to_radians().sin();
    let y = ((a.lon - b.lon) * 0.5).to_radians().sin();
    12_742_017.6
        * (x * x + a.lat.to_radians().cos() * b.lat.to_radians().cos() * y * y)
            .sqrt()
            .min(1.)
            .asin()
}

// A visit can contain several adjacent samples. Multiple separate passes or
// ties that would choose a different split point are never silently resolved.
fn visit(r: &Route, p: &Point) -> Option<usize> {
    let mut best = None;
    let mut previous = false;
    let mut count = 0;
    let mut total = 0;
    let mut min = VISIT_RADIUS_METRES;
    for segment in &r.segments {
        for (i, sample) in segment.iter().enumerate() {
            let d = metres(sample, p);
            let close = d <= 10.;
            if close && !previous {
                count += 1;
            }
            if close {
                if i == 0 || i + 1 == segment.len() {
                    return None;
                }
                if d < min {
                    min = d;
                    best = Some(total)
                } else if d == min {
                    best = None
                }
            }
            previous = close;
            total += 1;
        }
        previous = false;
    }
    if count == 1 { best } else { None }
}
fn original_stop(r: &Route, p: &Stop) -> bool {
    if p.name.trim().is_empty()
        || p.name.chars().count() > 30
        || p.name.chars().any(char::is_control)
    {
        return false;
    }
    let point = Point {
        lat: p.lat,
        lon: p.lon,
        ele: None,
    };
    visit(r, &point)
        .and_then(|i| r.segments.iter().flatten().nth(i))
        .is_some_and(|s| s.lat == p.lat && s.lon == p.lon)
}
pub(super) fn insertion_slot(r: &Route, stop: &Stop) -> Result<usize> {
    // Mirror the requirements for a full Komoot planner replacement.
    if r.sport == "Unknown" || r.visibility == "Unknown" {
        return Err("The stop timeline requires a known sport and visibility.".into());
    }
    if r.segments.len() != 1 {
        return Err("The stop timeline requires a single track segment.".into());
    }
    if !original_stop(r, stop) {
        return Err("The proposed stop no longer has a unique interior visit.".into());
    }
    let (_, at) = planner::position(r, stop)?;
    let mut prior = None;
    let mut slot = 0;
    let mut highlights = std::collections::BTreeSet::from_iter(stop.highlight.iter());
    for p in &r.stops {
        let (_, i) =
            planner::position(r, p).map_err(|_| "The existing stop timeline is ambiguous.")?;
        if prior.is_some_and(|n| i <= n)
            || i == at
            || p.highlight
                .as_ref()
                .is_some_and(|id| !highlights.insert(id))
        {
            return Err("The proposed stop conflicts with the original timeline.".into());
        }
        prior = Some(i);
        if i < at {
            slot += 1;
        }
    }
    Ok(slot)
}

pub(super) fn insert_stop(r: &mut Route, stop: Stop) -> Result<()> {
    let slot = insertion_slot(r, &stop)?;
    r.stops.insert(slot, stop);
    Ok(())
}

#[cfg(any(not(feature = "synthetic"), test))]
pub(super) fn attachment(r: &Route, point: &Point, name: &str) -> Option<Stop> {
    let at = visit(r, point)?;
    let x = r.segments.iter().flatten().nth(at)?;
    if r.stops.iter().any(|s| {
        metres(
            x,
            &Point {
                lat: s.lat,
                lon: s.lon,
                ele: None,
            },
        ) < 10.
    }) {
        return None;
    }
    let stop = Stop {
        highlight: None,
        name: name.into(),
        lat: x.lat,
        lon: x.lon,
    };
    original_stop(r, &stop).then_some(stop)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn point(lat: f64) -> Point {
        Point {
            lat,
            lon: -1.,
            ele: Some(232.),
        }
    }
    #[test]
    fn attach_only_at_one_interior_original_visit_and_keep_the_existing_sequence() {
        let mut r = Route {
            segments: vec![vec![
                point(0.),
                point(0.001),
                point(0.002),
                point(0.003),
                point(0.004),
            ]],
            ..Default::default()
        };
        assert!(attachment(&r, &point(0.), "Start").is_none());
        assert!(attachment(&r, &point(0.004), "End").is_none());
        assert!(attachment(&r, &point(0.0021), "Too far").is_none());
        assert!(attachment(&r, &point(0.002), &"a".repeat(31)).is_none());
        let a = attachment(&r, &point(0.001), "Abbey").unwrap();
        let mut c = attachment(&r, &point(0.003), "Church").unwrap();
        c.highlight = Some("88".into());
        r.stops = vec![a.clone(), c.clone()];
        let b = attachment(&r, &point(0.00208), "Brook").unwrap();
        assert_eq!(b.lat, 0.002);
        insert_stop(&mut r, b.clone()).unwrap();
        assert_eq!(r.stops, vec![a, b.clone(), c]);
        assert!(insert_stop(&mut r, b.clone()).is_err());
        r.segments[0].extend([point(0.002), point(0.005)]);
        assert!(!original_stop(&r, &b));
        r.segments = vec![vec![point(0.), point(0.002), point(0.002), point(0.003)]];
        assert!(!original_stop(&r, &b));
    }
}
