//! Generate a wholly local coordinate grid. The marker locations come from
//! the XYZ formulas, independently of Layout's projection and placement.
use super::*;
use image::{ImageFormat, Rgba, RgbaImage};
use rusqlite::{Connection, params};
use std::io::Cursor;

pub(super) const SIDE: u32 = 256;
pub(super) const MARKER: [u8; 4] = [224, 75, 38, 255];
const GRID: Rgba<u8> = Rgba([198, 211, 194, 255]);

pub(super) fn marker(lat: f64, lon: f64, z: u32) -> (Key, u32, u32) {
    let n = f64::from(1u32 << z);
    let x = (lon + 180.) * n / 360.;
    let phi = lat.to_radians();
    let y = (1. - (phi.tan() + phi.cos().recip()).ln() / std::f64::consts::PI) * n / 2.;
    let pixel = |coord: f64| (coord.fract() * f64::from(SIDE)) as u32;
    ([z, x.floor() as u32, y.floor() as u32], pixel(x), pixel(y))
}

pub(super) fn png(image: &RgbaImage) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image.write_to(&mut buffer, ImageFormat::Png).unwrap();
    buffer.into_inner()
}

pub(super) fn create(path: &Path, keys: impl IntoIterator<Item = Key>, controls: &[(f64, f64)]) {
    let mut db = Connection::open(path).unwrap();
    let transaction = db.transaction().unwrap();
    transaction
        .execute_batch(
            "CREATE TABLE metadata(name TEXT, value TEXT);
         CREATE TABLE tiles(zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER,
             tile_data BLOB, PRIMARY KEY (zoom_level,tile_column,tile_row));
         INSERT INTO metadata VALUES('attribution','&copy; <b>Routesmith</b> calibration grid');
         INSERT INTO metadata VALUES('format','png');",
        )
        .unwrap();
    let base = RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        if x % 32 == 0 || y % 32 == 0 {
            GRID
        } else {
            Rgba([235, 240, 230, 255])
        }
    });
    let blank = png(&base);
    for [z, x, y] in keys {
        let mut marked = None;
        for &(lat, lon) in controls {
            let (key, u, v) = marker(lat, lon, z);
            if key != [z, x, y] {
                continue;
            }
            let tile = marked.get_or_insert_with(|| base.clone());
            for n in u.saturating_sub(6)..=(u + 6).min(SIDE - 1) {
                tile.put_pixel(n, v, Rgba(MARKER));
            }
            for n in v.saturating_sub(6)..=(v + 6).min(SIDE - 1) {
                tile.put_pixel(u, n, Rgba(MARKER));
            }
        }
        let bytes = marked.as_ref().map(png);
        transaction
            .execute(
                "INSERT INTO tiles VALUES(?1,?2,?3,?4)",
                params![z, x, (1u32 << z) - 1 - y, bytes.as_ref().unwrap_or(&blank)],
            )
            .unwrap();
    }
    transaction.commit().unwrap();
}
