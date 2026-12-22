//! Geometry belongs to the immutable library snapshot. A track keeps measured
//! distances, Mercator ordinates and spans into the original segments. Painting
//! can discard vertices without changing a selection or a cursor hit.
mod layout;
#[cfg(test)]
mod tests;
mod track;

use layout::wrap;
pub use layout::{Layout, Tile};
use routesmith_application::Snapshot;
use routesmith_domain::Route;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use track::fingerprint;
pub use track::{Sample, Track};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XY {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Area {
    pub fn new(a: XY, b: XY) -> Self {
        Self {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        }
    }

    fn include(&mut self, p: XY) {
        self.left = self.left.min(p.x);
        self.top = self.top.min(p.y);
        self.right = self.right.max(p.x);
        self.bottom = self.bottom.max(p.y);
    }

    pub fn moved(self, width: f64, height: f64, dx: f64, dy: f64, resize: bool) -> Self {
        let shift = |lo: f64, hi: f64, limit: f64, delta: f64| {
            let min = if resize { lo + 8. - hi } else { -lo };
            let delta = delta.max(min).min(limit - hi);
            (if resize { lo } else { lo + delta }, hi + delta)
        };
        let (left, right) = shift(self.left, self.right, width, dx);
        let (top, bottom) = shift(self.top, self.bottom, height, dy);
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Parametric segment clipping includes tangency, endpoints and stationary
    /// samples on the edge. A pair of outside vertices may still cross.
    fn intersects(self, a: XY, b: XY) -> bool {
        let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
        for (start, delta, min, max) in [
            (a.x, b.x - a.x, self.left, self.right),
            (a.y, b.y - a.y, self.top, self.bottom),
        ] {
            if delta == 0. {
                if start < min || start > max {
                    return false;
                }
                continue;
            }
            let from = (min - start) / delta;
            let to = (max - start) / delta;
            enter = enter.max(from.min(to));
            leave = leave.min(from.max(to));
            if enter > leave {
                return false;
            }
        }
        true
    }
}

pub struct Geo {
    snapshot: Arc<Snapshot>,
    tracks: Vec<Arc<Track>>,
    // Repeated cursor paints share the same fitted viewport. Compare all
    // positions because changing one member can move the geographic center.
    fitted: Mutex<Option<(Vec<usize>, Layout)>>,
}

impl Geo {
    pub fn new(snapshot: Arc<Snapshot>, previous: Option<&Self>) -> Self {
        let previous = previous.filter(|geo| geo.snapshot.account == snapshot.account);
        let mut cached = HashMap::new();
        if let Some(old) = previous {
            for (route, track) in old.snapshot.inventory.routes.iter().zip(&old.tracks) {
                cached.insert(track.fingerprint, (route, track.clone()));
            }
        }
        let tracks = snapshot
            .inventory
            .routes
            .iter()
            .map(|route| {
                let fingerprint = fingerprint(route);
                if let Some((old, track)) = cached.get(&fingerprint)
                    && old.segments == route.segments
                {
                    return Arc::clone(track);
                }
                let track = Arc::new(Track::measure(route, fingerprint));
                cached.insert(fingerprint, (route, track.clone()));
                track
            })
            .collect();
        Self {
            snapshot,
            tracks,
            fitted: Mutex::default(),
        }
    }

    fn route(&self, i: usize) -> &Route {
        &self.snapshot.inventory.routes[i]
    }

    pub fn track(&self, i: usize) -> &Track {
        &self.tracks[i]
    }

    pub fn sample(&self, i: usize, n: usize) -> Option<Sample> {
        self.track(i).sample(self.route(i), n)
    }

    pub fn layout(&self, rows: &[usize], width: f64, height: f64, scale: f64) -> Layout {
        let mut fitted = self.fitted.lock().unwrap();
        if let Some((indices, layout)) = fitted.as_ref()
            && (layout.width, layout.height, layout.scale) == (width, height, scale)
            && indices == rows
        {
            return *layout;
        }
        let mut origin = None;
        let mut envelope: Option<Area> = None;
        for &i in rows {
            let Some(bounds) = self.track(i).bounds else {
                continue;
            };
            // Shift a whole track at once, keeping the 179.99° → −179.99°
            // crossing on a single short span.
            let middle = (bounds.left + bounds.right) / 2.;
            let common = *origin.get_or_insert(middle);
            let shift = common + wrap(middle - common) - middle;
            let a = XY {
                x: bounds.left + shift,
                y: bounds.top,
            };
            let b = XY {
                x: bounds.right + shift,
                y: bounds.bottom,
            };
            let all = envelope.get_or_insert(Area::new(a, b));
            all.include(a);
            all.include(b);
        }
        let mut layout = Layout::fit(envelope, width, height, scale);
        layout.dense = rows.len() >= 1000;
        *fitted = Some((rows.to_vec(), layout));
        layout
    }

    pub fn paths(&self, i: usize, layout: Layout) -> Arc<Vec<Vec<XY>>> {
        self.track(i).paths(self.route(i), layout)
    }

    pub fn nearest(&self, i: usize, layout: Layout, point: XY) -> Option<usize> {
        self.track(i).hit(self.route(i), layout, point)
    }

    pub fn crossing(&self, rows: &[usize], layout: Layout, area: Area) -> Vec<usize> {
        rows.iter()
            .copied()
            .filter(|&i| self.track(i).crosses(self.route(i), layout, area))
            .collect()
    }
}
