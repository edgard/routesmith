use super::{Fit, Kind, Point, Route, Value, evidence, proximity};
use std::collections::BTreeSet;

type XY = (f64, f64);

// Use local metres for small features and individual waterway segments.
struct Shape {
    origin: XY,
    east: f64,
    edges: Vec<(XY, XY)>,
    filled: bool,
}

impl Shape {
    fn project(&self, lat: f64, lon: f64) -> XY {
        (
            (lon - self.origin.0) * self.east,
            (lat - self.origin.1) * 111_195.,
        )
    }

    fn path(&mut self, way: &Value) -> Option<(XY, XY)> {
        let coords = way["geometry"].as_array()?;
        if coords.len() < 2 || coords.len() + self.edges.len() > 4096 {
            return None;
        }
        let point = |v: &Value| {
            let lat = v["lat"].as_f64()?;
            let lon = v["lon"].as_f64()?;
            (lat.abs() <= 90. && lon.abs() <= 180.).then_some((lat, lon))
        };
        let (lat, lon) = point(&coords[0])?;
        let first = self.project(lat, lon);
        let mut last = first;
        for v in &coords[1..] {
            let (lat, lon) = point(v)?;
            if (lon - self.origin.0).abs() > 180. {
                return None;
            }
            let next = self.project(lat, lon);
            if next != last {
                self.edges.push((last, next));
            }
            last = next;
        }
        Some((first, last))
    }

    fn read(&mut self, feature: &Value) -> Option<()> {
        if feature["type"] == "way" {
            let (a, b) = self.path(feature)?;
            self.filled = a == b && feature["tags"]["area"] != "no";
        } else {
            // Split rings can arrive in either direction. Reject incomplete rings before filling.
            let mut ends = BTreeSet::new();
            let mut outer = false;
            for m in feature["members"].as_array()? {
                if m["type"] == "node" {
                    continue;
                }
                let inner = match m["role"].as_str()? {
                    "outer" | "" => false,
                    "inner" => true,
                    _ => return None,
                };
                if m["type"] != "way" {
                    return None;
                }
                outer |= !inner;
                let (a, b) = self.path(m)?;
                for (x, y) in [a, b] {
                    let end = (inner, x.to_bits(), y.to_bits());
                    if !ends.insert(end) {
                        ends.remove(&end);
                    }
                }
            }
            if !outer || !ends.is_empty() {
                return None;
            }
            self.filled = true;
        }
        (self.edges.len() >= if self.filled { 3 } else { 1 }).then_some(())
    }

    fn distance(&self, p: &Point) -> f64 {
        let (x, y) = self.project(p.lat, p.lon);
        let mut nearest = f64::INFINITY;
        let mut inside = false;
        for &((ax, ay), (bx, by)) in &self.edges {
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            let (u, v) = (x - ax - t * dx, y - ay - t * dy);
            nearest = nearest.min(u * u + v * v);
            // Even-odd crossings include separate outer rings and exclude holes.
            if self.filled && (ay > y) != (by > y) && x < ax + (y - ay) * dx / dy {
                inside = !inside;
            }
        }
        if inside { 0. } else { nearest.sqrt() }
    }
}

pub(super) fn local_fit(r: &Route, feature: &Value, turn: Option<&Point>) -> Option<(Kind, Fit)> {
    let bounds = &feature["bounds"];
    let min = Point {
        lat: bounds["minlat"].as_f64()?,
        lon: bounds["minlon"].as_f64()?,
        ele: None,
    };
    let max = Point {
        lat: bounds["maxlat"].as_f64()?,
        lon: bounds["maxlon"].as_f64()?,
        ele: None,
    };
    if min.lat < -90.
        || max.lat > 90.
        || min.lon < -180.
        || max.lon > 180.
        || min.lat > max.lat
        || min.lon > max.lon
    {
        return None;
    }
    // Bounds classify the size of a region. They cannot establish proximity.
    if evidence::metres(&min, &max) > (r.distance * 250.).clamp(750., 3000.) {
        return Some((Kind::Regional, Fit::default()));
    }
    let mut shape = Shape {
        origin: (min.lon, min.lat),
        east: 111_195. * ((min.lat + max.lat) * 0.5).to_radians().cos(),
        edges: Vec::new(),
        filled: false,
    };
    shape.read(feature)?;
    proximity(r, turn, |p| shape.distance(p)).map(|fit| (Kind::Local, fit))
}

// Waterway segments are open lines, even when a way closes on itself.
pub(super) fn line_fit(r: &Route, v: &Value) -> Option<Fit> {
    let first = &v["geometry"][0];
    let lat = first["lat"].as_f64()?;
    let lon = first["lon"].as_f64()?;
    let mut shape = Shape {
        origin: (lon, lat),
        east: 111_195. * lat.to_radians().cos(),
        edges: vec![],
        filled: false,
    };
    shape.path(v)?;
    if shape.edges.is_empty() {
        return None;
    }
    let (mut x0, mut x1, mut y0, mut y1) = (0f64, 0f64, 0f64, 0f64);
    for &(_, (x, y)) in &shape.edges {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let limit = super::NEAR_TRACK_METRES;
    proximity(r, None, |p| {
        let (x, y) = shape.project(p.lat, p.lon);
        if x < x0 - limit || x > x1 + limit || y < y0 - limit || y > y1 + limit {
            f64::INFINITY
        } else {
            shape.distance(p)
        }
    })
}
