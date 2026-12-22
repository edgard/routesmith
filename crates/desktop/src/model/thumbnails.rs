use routesmith_application::Home;
use routesmith_domain::{Point, Route};
use std::f64::consts::PI;

/// Separate normalized strokes. Trace coordinates fit a 58 by 42 cell.
/// These reduced paths are for display only, never geographic queries.
pub type Thumbnail = Vec<Vec<(f32, f32)>>;

fn segments(route: &Route) -> impl Iterator<Item = &[Point]> {
    route
        .segments
        .iter()
        .filter(|s| s.len() > 1)
        .map(Vec::as_slice)
}

fn wrap(lon: f64) -> f64 {
    (lon + 180.).rem_euclid(360.) - 180.
}

pub(super) fn near_home(route: &Route, home: &Home) -> bool {
    let cos = home.lat.to_radians().cos();
    let radius = (f64::from(home.radius) / 6371.0088).powi(2);
    let relative = |p: &Point| {
        (
            wrap(p.lon - home.lon).to_radians() * cos,
            (p.lat - home.lat).to_radians(),
        )
    };
    segments(route).any(|s| {
        s.windows(2).any(|pair| {
            let (x, y) = relative(&pair[0]);
            let (u, v) = relative(&pair[1]);
            let (dx, dy) = (u - x, v - y);
            let length = dx * dx + dy * dy;
            if length == 0. || dx.abs() >= PI * cos {
                return x * x + y * y <= radius || u * u + v * v <= radius;
            }
            let t = (-(x * dx + y * dy) / length).clamp(0., 1.);
            (x + t * dx).powi(2) + (y + t * dy).powi(2) <= radius
        })
    })
}

fn mercator(lat: f64) -> f64 {
    let limit = PI.sinh().atan();
    let lat = lat.to_radians();
    let clipped = lat.clamp(-limit, limit);
    clipped.tan().asinh() + (lat - clipped) / limit.cos()
}

fn angle(a: &Point, b: &Point) -> f64 {
    let h = ((a.lat - b.lat).to_radians() / 2.).sin().powi(2)
        + a.lat.to_radians().cos()
            * b.lat.to_radians().cos()
            * ((a.lon - b.lon).to_radians() / 2.).sin().powi(2);
    2. * h.sqrt().min(1.).asin()
}

pub(super) fn paths(route: &Route) -> (Thumbnail, Thumbnail) {
    let Some(first) = segments(route).next() else {
        return (vec![], vec![]);
    };
    let origin = first[0].lon;
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = x;
    let mut height = x;
    for p in segments(route).flatten() {
        let lon = wrap(p.lon - origin).to_radians();
        x = (x.0.min(lon), x.1.max(lon));
        y = (y.0.min(p.lat), y.1.max(p.lat));
        if let Some(h) = p.ele {
            height = (height.0.min(h), height.1.max(h));
        }
    }
    let y = (mercator(y.0), mercator(y.1));
    // Reserve four logical pixels around the trace on each side.
    let scale = 1. / ((x.1 - x.0) / 50.).max((y.1 - y.0) / 34.).max(f64::EPSILON);
    let mut trace = Vec::new();
    let mut profile = Vec::new();
    let mut covered = 0.;
    for segment in segments(route) {
        let stride = segment.len().div_ceil(128);
        let mut line = Vec::with_capacity(segment.len().div_ceil(stride) + 1);
        let mut chart = Vec::new();
        for (i, p) in segment.iter().enumerate() {
            let last = i + 1 == segment.len();
            if i % stride == 0 || last {
                let dx = wrap(p.lon - origin).to_radians() - (x.0 + x.1) / 2.;
                let dy = mercator(p.lat) - (y.0 + y.1) / 2.;
                line.push((
                    (0.5 + dx * scale / 58.) as f32,
                    (0.5 - dy * scale / 42.) as f32,
                ));
            }
            if i > 0 {
                covered += angle(&segment[i - 1], p);
            }
            if let Some(h) = p.ele
                && (chart.is_empty() || i % stride == 0 || last || segment[i + 1].ele.is_none())
            {
                let altitude = if height.0 == height.1 {
                    0.5
                } else {
                    0.95 - 0.9 * (h - height.0) / (height.1 - height.0)
                };
                chart.push((covered as f32, altitude as f32));
            }
            if last || p.ele.is_none() {
                if chart.len() >= 2 && chart[0].0 != chart[chart.len() - 1].0 {
                    profile.push(std::mem::take(&mut chart));
                } else {
                    chart.clear();
                }
            }
        }
        trace.push(line);
    }
    // Distances include all recorded edges, even between omitted samples.
    // A zero-length track never contributes a profile stroke.
    for (x, _) in profile.iter_mut().flatten() {
        *x /= covered as f32;
    }
    (trace, profile)
}
