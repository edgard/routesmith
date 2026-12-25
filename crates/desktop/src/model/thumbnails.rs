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

#[derive(Clone, Copy)]
struct Vector(f64, f64, f64);

impl Vector {
    fn unit(lat: f64, lon: f64) -> Self {
        let (z, r) = lat.to_radians().sin_cos();
        let (y, x) = lon.to_radians().sin_cos();
        Self(r * x, r * y, z)
    }
    fn dot(self, b: Self) -> f64 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: Self) -> Self {
        Self(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
}

pub(super) fn near_home(route: &Route, home: &Home) -> bool {
    let h = Vector::unit(home.lat, home.lon);
    let radius = f64::from(home.radius) / 6371.0088 + 8. * f64::EPSILON;
    let (sin, cos) = radius.sin_cos();
    let degrees = radius.to_degrees();
    segments(route).any(|s| {
        s.windows(2).any(|pair| {
            let (p, q) = (&pair[0], &pair[1]);
            let delta = (p.lon - q.lon).abs();
            let lon = delta.min(360. - delta);
            // A path along a meridian then a parallel bounds the shorter arc from above.
            if (home.lat - p.lat).abs() > degrees + (q.lat - p.lat).abs() + lon {
                return false;
            }
            let a = Vector::unit(p.lat, p.lon);
            let b = Vector::unit(q.lat, q.lon);
            if h.dot(a) >= cos || h.dot(b) >= cos {
                return true;
            }
            if (p.lat == q.lat && (lon == 0. || p.lat.abs() == 90.))
                || (p.lat == -q.lat && (lon == 180. || p.lat.abs() == 90.))
            {
                return false;
            }
            // Normal to the great circle. For nearly opposite vectors use the
            // deviation from the antipode in local east/north coordinates.
            let n = if a.dot(b) < -0.999999 {
                let d = if p.lon < q.lon {
                    delta - 180.
                } else {
                    180. - delta
                }
                .to_radians();
                let (sl, cl) = p.lon.to_radians().sin_cos();
                let (sp, cp) = p.lat.to_radians().sin_cos();
                let cq = q.lat.to_radians().cos();
                let east = -cq * d.sin();
                let north =
                    (q.lat + p.lat).to_radians().sin() - 2. * sp * cq * (d / 2.).sin().powi(2);
                Vector(
                    sl * north - sp * cl * east,
                    -cl * north - sp * sl * east,
                    cp * east,
                )
            } else {
                a.cross(b)
            };
            // Cross-track distance, then the two end planes of the finite arc.
            h.dot(n).powi(2) <= sin * sin * n.dot(n)
                && n.cross(a).dot(h) > 0.
                && b.cross(n).dot(h) > 0.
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
