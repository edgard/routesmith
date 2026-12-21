//! Offline MBTiles and visible XYZ tiles for interactive maps.
//! Only the native picker can select an atlas. Local maps never fall back to the network.
mod osm;
use crate::{Desktop, Scope};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::{
    path::Path,
    time::{Duration, Instant, SystemTime},
};
type Result<T> = std::result::Result<T, String>;
const INVALID: &str = "Choose a valid raster MBTiles package with readable attribution.";
pub const MAX_TILES: usize = 64;
pub const MAX_TILE_BYTES: usize = 1024 * 1024;
pub const MAX_BATCH_BYTES: usize = 12 * MAX_TILE_BYTES;

/// File identity within the selected account and path. This is only a cache
/// invalidation hint. Every read still requires the current account scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RasterSource {
    OpenStreetMap,
    Local {
        length: u64,
        modified: Option<SystemTime>,
        #[cfg(unix)]
        file: (u64, u64),
    },
}

fn source(path: &Path) -> Result<RasterSource> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let meta = path.symlink_metadata().map_err(|_| INVALID)?;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.len() == 0
        || path
            .extension()
            .is_none_or(|x| !x.eq_ignore_ascii_case("mbtiles"))
    {
        return Err(INVALID.into());
    }
    Ok(RasterSource::Local {
        length: meta.len(),
        modified: meta.modified().ok(),
        #[cfg(unix)]
        file: (meta.dev(), meta.ino()),
    })
}

fn open(path: &Path) -> Result<(Connection, String, RasterSource)> {
    let identity = source(path)?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| INVALID)?;
    // Keep metadata and all requested cells on the same read snapshot.
    db.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY; BEGIN;",
    )
    .map_err(|_| INVALID)?;
    let get = |name: &str| {
        db.query_row(
            "SELECT value FROM metadata WHERE name=?1 AND typeof(value)='text'
             AND length(CAST(value AS BLOB))<=8192 AND length(value)<=2048",
            [name],
            |r| r.get::<_, String>(0),
        )
        .map_err(|_| INVALID)
    };
    let credit = get("attribution")?;
    if credit.chars().any(|c| c.is_control() && !c.is_whitespace())
        || !matches!(get("format")?.as_str(), "png" | "jpeg" | "jpg" | "webp")
    {
        return Err(INVALID.into());
    }
    let mut html = false;
    let mut text = String::new();
    for c in credit.chars() {
        match c {
            '<' if !html => html = true,
            '>' if html => html = false,
            '<' | '>' => return Err(INVALID.into()),
            _ if !html => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("&copy;", "©").replace("&amp;", "&");
    if html || text.trim().is_empty() {
        return Err(INVALID.into());
    }
    Ok((db, text, identity))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterFormat {
    Png,
    Jpeg,
    WebP,
}

pub struct RasterTile {
    pub format: RasterFormat,
    pub bytes: Vec<u8>,
}

pub struct RasterBatch {
    pub credit: String,
    pub images: Vec<Option<RasterTile>>,
    pub source: RasterSource,
    pub scope_validation: Duration,
}

fn raster(bytes: Vec<u8>) -> Result<RasterTile> {
    let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        RasterFormat::Png
    } else if bytes.starts_with(&[255, 216, 255]) {
        RasterFormat::Jpeg
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        RasterFormat::WebP
    } else {
        return Err(INVALID.into());
    };
    Ok(RasterTile { format, bytes })
}

pub(crate) fn validate(path: &Path) -> Result<()> {
    let (db, _, _) = open(path)?;
    let sample = db
        .query_row(
            "SELECT tile_data FROM tiles WHERE zoom_level BETWEEN 0 AND 24
             AND typeof(tile_data)='blob' AND length(tile_data) BETWEEN 24 AND ?1 LIMIT 1",
            [MAX_TILE_BYTES],
            |row| row.get(0),
        )
        .map_err(|_| INVALID)?;
    raster(sample).map(|_| ())
}

#[derive(Serialize)]
pub struct Background {
    credit: String,
    images: Vec<Option<String>>,
}

impl From<RasterBatch> for Background {
    fn from(batch: RasterBatch) -> Self {
        let url = |tile: RasterTile| {
            let mime = match tile.format {
                RasterFormat::Png => "png",
                RasterFormat::Jpeg => "jpeg",
                RasterFormat::WebP => "webp",
            };
            format!("data:image/{mime};base64,{}", STANDARD.encode(tile.bytes))
        };
        Self {
            credit: batch.credit,
            images: batch.images.into_iter().map(|tile| tile.map(url)).collect(),
        }
    }
}

fn read(path: &Path, keys: &[[u32; 3]], scope_validation: Duration) -> Result<RasterBatch> {
    if keys.is_empty() || keys.len() > MAX_TILES {
        return Err(INVALID.into());
    }
    let (db, credit, identity) = open(path)?;
    // Fail an over-budget batch without copying the offending BLOB into Rust.
    // As before, individual oversized cells are treated as unavailable.
    let mut stmt = db
        .prepare(
            "SELECT CASE WHEN typeof(tile_data)='blob' AND length(tile_data)<=?4 THEN tile_data END
             FROM tiles WHERE zoom_level=?1 AND tile_column=?2 AND tile_row=?3 AND length(tile_data)<=?5",
        )
        .map_err(|_| INVALID)?;
    let mut images = Vec::with_capacity(keys.len());
    let mut remaining = MAX_BATCH_BYTES;
    for &[z, x, y] in keys {
        if z > 24 || x >= 1 << z || y >= 1 << z {
            return Err(INVALID.into());
        }
        let bytes = stmt
            .query_row(
                params![z, x, (1u32 << z) - 1 - y, remaining, MAX_TILE_BYTES],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()
            .map_err(|_| INVALID)?;
        images.push(if let Some(bytes) = bytes {
            remaining = remaining.checked_sub(bytes.len()).ok_or(INVALID)?;
            Some(raster(bytes)?)
        } else {
            None
        })
    }
    if source(path)? != identity {
        return Err(INVALID.into());
    }
    Ok(RasterBatch {
        credit,
        images,
        source: identity,
        scope_validation,
    })
}
impl Desktop {
    pub fn select_map(&self, scope: &Scope, path: &Path) -> Result<String> {
        self.checked(scope)?;
        validate(path)?;
        let value = path.to_str().ok_or(INVALID)?.to_string();
        *self.picker.lock().unwrap() = Some((scope.clone(), value.clone()));
        Ok(value)
    }
    pub fn tiles(&self, scope: &Scope, keys: &[[u32; 3]]) -> Result<Background> {
        self.tile_bytes(scope, keys).map(Background::from)
    }

    /// Ordered XYZ keys, with one scoped snapshot validation per local batch.
    pub fn tile_bytes(&self, scope: &Scope, keys: &[[u32; 3]]) -> Result<RasterBatch> {
        let start = Instant::now();
        let s = self.checked(scope)?;
        read(Path::new(&s.preferences.map_path), keys, start.elapsed())
    }
}
#[cfg(test)]
mod tests;
