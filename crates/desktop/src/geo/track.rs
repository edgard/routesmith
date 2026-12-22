use super::{
    Area, Layout, XY,
    layout::{EARTH_KM, northing, wrap},
};
use routesmith_domain::{Point, Route};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

/// Fingerprints find candidates quickly. Geo also compares the source segments
/// exactly before sharing a measured track with its successor.
pub(super) fn fingerprint(route: &Route) -> u64 {
    let mut hash = DefaultHasher::new();
    for segment in &route.segments {
        segment.len().hash(&mut hash);
        for p in segment {
            p.lat.to_bits().hash(&mut hash);
            p.lon.to_bits().hash(&mut hash);
            p.ele.map(f64::to_bits).hash(&mut hash);
        }
    }
    hash.finish()
}

fn km_between(a: &Point, b: &Point) -> f64 {
    let h = ((b.lat - a.lat).to_radians() / 2.).sin().powi(2)
        + a.lat.to_radians().cos()
            * b.lat.to_radians().cos()
            * ((b.lon - a.lon).to_radians() / 2.).sin().powi(2);
    2. * EARTH_KM * h.sqrt().min(1.).asin()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub lat: f64,
    pub lon: f64,
    pub km: f64,
    pub ele: Option<f64>,
    /// Normalized profile coordinates. Unknown elevation has no ordinate.
    pub x: f64,
    pub y: Option<f64>,
}

struct Measure {
    km: f64,
    ordinate: f64,
}

struct Span {
    segment: usize,
    start: usize,
}

struct Painted {
    layout: Layout,
    paths: Arc<Vec<Vec<XY>>>,
}

pub struct Track {
    pub km: f64,
    pub(super) fingerprint: u64,
    pub(super) bounds: Option<Area>,
    samples: Vec<Measure>,
    spans: Vec<Span>,
    low: f64,
    high: f64,
    profile: Vec<Vec<XY>>,
    // At most one projected viewport per measured track. Stale frames can
    // continue borrowing their immutable paths without pinning a cache entry.
    painted: Mutex<Option<Painted>>,
}

impl Track {
    pub(super) fn measure(route: &Route, fingerprint: u64) -> Self {
        let mut track = Self {
            km: 0.,
            fingerprint,
            bounds: None,
            samples: Vec::with_capacity(route.segments.iter().map(Vec::len).sum()),
            spans: Vec::new(),
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            profile: Vec::new(),
            painted: Mutex::default(),
        };
        let mut origin = None;
        for (segment, points) in route.segments.iter().enumerate() {
            if points.len() < 2 {
                continue;
            }
            track.spans.push(Span {
                segment,
                start: track.samples.len(),
            });
            for (i, p) in points.iter().enumerate() {
                if i > 0 {
                    track.km += km_between(&points[i - 1], p);
                }
                let start = *origin.get_or_insert(p.lon);
                let world = XY {
                    x: start + wrap(p.lon - start),
                    y: northing(p.lat),
                };
                track
                    .bounds
                    .get_or_insert(Area::new(world, world))
                    .include(world);
                track.samples.push(Measure {
                    km: track.km,
                    ordinate: world.y,
                });
                if let Some(h) = p.ele {
                    track.low = track.low.min(h);
                    track.high = track.high.max(h);
                }
            }
        }
        track.profile = track.chart(route);
        track
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn nearest(&self, km: f64) -> Option<usize> {
        let last = self.samples.len().checked_sub(1)?;
        if km >= self.km {
            return Some(last);
        }
        let i = self.samples.partition_point(|s| s.km < km);
        if i > 0 && km - self.samples[i - 1].km < self.samples[i].km - km {
            Some(i - 1)
        } else {
            Some(i)
        }
    }

    fn x(&self, km: f64) -> f64 {
        if self.km == 0. { 0. } else { km / self.km }
    }

    fn y(&self, elevation: f64) -> f64 {
        if self.high == self.low {
            0.5
        } else {
            0.95 - (elevation - self.low) * 0.9 / (self.high - self.low)
        }
    }

    pub(super) fn sample(&self, route: &Route, n: usize) -> Option<Sample> {
        let km = self.samples.get(n)?.km;
        let span = &self.spans[self.spans.partition_point(|s| s.start <= n) - 1];
        let point = &route.segments[span.segment][n - span.start];
        Some(Sample {
            lat: point.lat,
            lon: point.lon,
            km,
            ele: point.ele,
            x: self.x(km),
            y: point.ele.map(|h| self.y(h)),
        })
    }

    pub fn profile(&self) -> &[Vec<XY>] {
        &self.profile
    }

    fn chart(&self, route: &Route) -> Vec<Vec<XY>> {
        let mut chart = Vec::new();
        let mut stroke = Vec::new();
        let mut finish = |stroke: &mut Vec<XY>| {
            if stroke.len() > 1 && stroke[0].x < stroke.last().unwrap().x {
                simplify(stroke, 0.0001);
                chart.push(std::mem::take(stroke));
            } else {
                stroke.clear();
            }
        };
        for span in &self.spans {
            for (j, point) in route.segments[span.segment].iter().enumerate() {
                if let Some(h) = point.ele {
                    stroke.push(XY {
                        x: self.x(self.samples[span.start + j].km),
                        y: self.y(h),
                    });
                } else {
                    finish(&mut stroke);
                }
            }
            finish(&mut stroke);
        }
        chart
    }

    fn screen_bounds(&self, layout: Layout) -> Option<Area> {
        let bounds = self.bounds?;
        Some(Area::new(
            layout.project_world(bounds.left, bounds.top),
            layout.project_world(bounds.right, bounds.bottom),
        ))
    }

    pub(super) fn crosses(&self, route: &Route, layout: Layout, area: Area) -> bool {
        let Some(bounds) = self.screen_bounds(layout) else {
            return false;
        };
        if bounds.right < area.left
            || bounds.left > area.right
            || bounds.bottom < area.top
            || bounds.top > area.bottom
        {
            return false;
        }
        if bounds.left >= area.left
            && bounds.right <= area.right
            && bounds.top >= area.top
            && bounds.bottom <= area.bottom
        {
            return true;
        }
        self.spans.iter().any(|span| {
            let points = &route.segments[span.segment];
            let project = |j: usize| {
                layout.project_world(points[j].lon, self.samples[span.start + j].ordinate)
            };
            let mut last = project(0);
            (1..points.len()).any(|j| {
                let next = project(j);
                let hit = area.intersects(last, next);
                last = next;
                hit
            })
        })
    }

    pub(super) fn hit(&self, route: &Route, layout: Layout, point: XY) -> Option<usize> {
        let mut nearest = None;
        let mut best = f64::INFINITY;
        for span in &self.spans {
            for (j, p) in route.segments[span.segment].iter().enumerate() {
                let i = span.start + j;
                let screen = layout.project_world(p.lon, self.samples[i].ordinate);
                let d = (screen.x - point.x).powi(2) + (screen.y - point.y).powi(2);
                if d < best {
                    nearest = Some(i);
                    best = d;
                }
            }
        }
        nearest
    }

    pub(super) fn paths(&self, route: &Route, layout: Layout) -> Arc<Vec<Vec<XY>>> {
        let mut cached = self.painted.lock().unwrap();
        if let Some(painted) = cached.as_ref()
            && painted.layout == layout
        {
            return painted.paths.clone();
        }
        let overview = layout.dense
            && self
                .screen_bounds(layout)
                .is_some_and(|b| (b.right - b.left).max(b.bottom - b.top) < 128.);
        let mut paths = Vec::with_capacity(self.spans.len());
        for span in &self.spans {
            let points = &route.segments[span.segment];
            let last = points.len() - 1;
            let stride = if overview { last.div_ceil(12) } else { 1 };
            let mut path = Vec::with_capacity(last.div_ceil(stride) + 1);
            for j in (0..last).step_by(stride).chain([last]) {
                path.push(
                    layout.project_world(points[j].lon, self.samples[span.start + j].ordinate),
                );
            }
            simplify(&mut path, 0.5 / layout.scale);
            paths.push(path);
        }
        let paths = Arc::new(paths);
        *cached = Some(Painted {
            layout,
            paths: paths.clone(),
        });
        paths
    }
}

/// Iterative Douglas–Peucker reduction, independently on each paint stroke.
/// Avoid recursion on large profiles. Neither the samples nor the area index
/// ever consume these reduced vertices.
fn simplify(points: &mut Vec<XY>, tolerance: f64) {
    if points.len() <= 13 {
        return;
    }
    let mut keep = vec![false; points.len()];
    let last = points.len() - 1;
    keep[0] = true;
    keep[last] = true;
    let mut stack = vec![(0, last)];
    while let Some((a, b)) = stack.pop() {
        let start = points[a];
        let dx = points[b].x - start.x;
        let dy = points[b].y - start.y;
        let length = dx * dx + dy * dy;
        let mut max = tolerance * tolerance;
        let mut pivot = None;
        for (i, point) in points.iter().enumerate().take(b).skip(a + 1) {
            let x = point.x - start.x;
            let y = point.y - start.y;
            let t = if length == 0. {
                0.
            } else {
                ((x * dx + y * dy) / length).clamp(0., 1.)
            };
            let d = (x - t * dx).powi(2) + (y - t * dy).powi(2);
            if d > max {
                max = d;
                pivot = Some(i);
            }
        }
        if let Some(i) = pivot {
            keep[i] = true;
            stack.push((a, i));
            stack.push((i, b));
        }
    }
    let mut keep = keep.into_iter();
    points.retain(|_| keep.next().unwrap());
    points.shrink_to_fit();
}
