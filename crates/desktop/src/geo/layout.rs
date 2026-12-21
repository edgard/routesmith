use super::{Area, XY};
use std::f64::consts::PI;

pub(super) const EARTH_KM: f64 = 6371.0088;

pub(super) fn wrap(lon: f64) -> f64 {
    if (-180.0..180.).contains(&lon) {
        lon
    } else {
        (lon + 180.).rem_euclid(360.) - 180.
    }
}

/// Web Mercator with y increasing downwards. Continue past the tiled poles
/// along the tangent so a polar ride doesn't collapse to the tile edge.
pub(super) fn northing(lat: f64) -> f64 {
    let limit = PI.sinh().atan();
    let lat = lat.to_radians();
    let clipped = lat.clamp(-limit, limit);
    -(clipped.tan().asinh() + (lat - clipped) / limit.cos()).to_degrees()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub key: [u32; 3],
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

/// All geometry is in logical pixels relative to the same viewport origin.
/// Display scale determines tile resolution and the simplification tolerance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub px_per_km: f64,
    pub(super) dense: bool,
    center: XY,
    offset: XY,
    unit: f64,
}

impl Layout {
    pub(super) fn fit(bounds: Option<Area>, width: f64, height: f64, scale: f64) -> Self {
        let mut layout = Self {
            width,
            height,
            scale: scale.max(0.01),
            px_per_km: 0.,
            dense: false,
            center: XY::default(),
            offset: XY {
                x: width / 2.,
                y: height / 2.,
            },
            unit: 0.,
        };
        let Some(bounds) = bounds else { return layout };
        let inset = 82_f64.min(height * 0.28);
        layout.center = XY {
            x: wrap((bounds.left + bounds.right) / 2.),
            y: (bounds.top + bounds.bottom) / 2.,
        };
        let lat = layout.center.y.to_radians().clamp(-PI, PI).sinh().atan();
        let km_per_degree = EARTH_KM * lat.cos() * 1_f64.to_radians();
        let factor = |pixels: f64, degrees: f64| {
            (pixels - 2. * inset).max(1.) / (degrees * km_per_degree).max(0.001)
        };
        layout.px_per_km = factor(width, bounds.right - bounds.left)
            .min(factor(height, bounds.bottom - bounds.top));
        layout.unit = layout.px_per_km * km_per_degree;
        layout
    }

    /// The highlighted track must stay under its full-precision marker,
    /// even when the remaining library uses small overview strokes.
    pub fn detailed(mut self) -> Self {
        self.dense = false;
        self
    }

    pub fn transformed(mut self, zoom: f64, pan: XY) -> Self {
        let zoom = zoom.max(f64::EPSILON);
        self.unit *= zoom;
        self.px_per_km *= zoom;
        self.offset.x += pan.x;
        self.offset.y += pan.y;
        self
    }

    pub fn project(self, lat: f64, lon: f64) -> XY {
        self.project_world(lon, northing(lat))
    }

    pub fn unproject(self, point: XY) -> (f64, f64) {
        if self.unit == 0. {
            return (0., 0.);
        }
        let y = -(self.center.y + (point.y - self.offset.y) / self.unit).to_radians();
        let clipped = y.clamp(-PI, PI);
        let lat = clipped.sinh().atan() + (y - clipped) * PI.sinh().atan().cos();
        let lon = self.center.x + (point.x - self.offset.x) / self.unit;
        (lat.to_degrees(), wrap(lon))
    }

    pub(super) fn project_world(self, lon: f64, y: f64) -> XY {
        XY {
            x: self.offset.x + wrap(lon - self.center.x) * self.unit,
            y: self.offset.y + (y - self.center.y) * self.unit,
        }
    }

    pub fn tiles(self) -> Vec<Tile> {
        self.cells(self.scale, 24.)
    }

    pub fn street_tiles(self) -> Vec<Tile> {
        // Standard OSM tiles are 256 px. Keep labels readable on Retina screens.
        self.cells(1., 19.)
    }

    fn cells(self, scale: f64, max_zoom: f64) -> Vec<Tile> {
        let mut tiles = Vec::new();
        let world = self.unit * 360.;
        if self.width <= 0. || self.height <= 0. || world <= 0. {
            return tiles;
        }
        let left = self.offset.x - world * (0.5 + self.center.x / 360.);
        let top = self.offset.y - world * (0.5 + self.center.y / 360.);
        let mut zoom = (world * scale / 256.).log2().round().clamp(0., max_zoom) as u32;
        while zoom > 0 {
            let size = world / f64::from(1u32 << zoom);
            if (1. + (self.width / size).ceil()) * (1. + (self.height / size).ceil()) <= 64. {
                break;
            }
            zoom -= 1;
        }
        let n = 1_i64 << zoom;
        let size = world / n as f64;
        let first = ((-top / size).floor() as i64).max(0);
        let end = (((self.height - top) / size).ceil() as i64).min(n);
        for y in first..end {
            let columns = (-left / size).floor() as i64..((self.width - left) / size).ceil() as i64;
            for x in columns {
                if tiles.len() == 64 {
                    return tiles;
                }
                tiles.push(Tile {
                    key: [zoom, x.rem_euclid(n) as u32, y as u32],
                    x: left + x as f64 * size,
                    y: top + y as f64 * size,
                    size,
                });
            }
        }
        tiles
    }
}
