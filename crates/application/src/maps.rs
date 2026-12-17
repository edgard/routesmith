//! Offline raster MBTiles. Only a native picker may change the saved path.
//! Never forward the file path or coordinates to a tile server.
use crate::{Desktop, Scope};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::path::Path;
type Result<T> = std::result::Result<T, String>;
const INVALID: &str = "Choose a valid raster MBTiles package with readable attribution.";
fn open(path: &Path) -> Result<(Connection, String)> {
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
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| INVALID)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;PRAGMA temp_store=MEMORY;")
        .map_err(|_| INVALID)?;
    let get = |name: &str| {
        db.query_row(
            "SELECT value FROM metadata WHERE name=?1 AND length(value)<=2048",
            [name],
            |r| r.get::<_, String>(0),
        )
        .map_err(|_| INVALID)
    };
    let credit = get("attribution")?;
    if credit.trim().is_empty()
        || !matches!(get("format")?.as_str(), "png" | "jpeg" | "jpg" | "webp")
    {
        return Err(INVALID.into());
    }
    let mut html = false;
    let mut text = String::new();
    for c in credit.chars() {
        match c {
            '<' => html = true,
            '>' => html = false,
            _ if !html => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("&copy;", "©").replace("&amp;", "&");
    if text.trim().is_empty() {
        return Err(INVALID.into());
    }
    Ok((db, text))
}
fn raster(bytes: &[u8]) -> Result<String> {
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        "png"
    } else if bytes.starts_with(&[255, 216, 255]) {
        "jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err(INVALID.into());
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}
pub(crate) fn validate(path: &Path) -> Result<()> {
    let (db, _) = open(path)?;
    let sample:Vec<u8>=db.query_row("SELECT tile_data FROM tiles WHERE zoom_level BETWEEN 0 AND 24 AND length(tile_data) BETWEEN 24 AND 1048576 LIMIT 1",[],|row|row.get(0)).map_err(|_|INVALID)?;
    raster(&sample).map(|_| ())
}
#[derive(Serialize)]
pub struct Background {
    credit: String,
    images: Vec<Option<String>>,
}
fn read(path: &Path, keys: &[[u32; 3]]) -> Result<Background> {
    if keys.is_empty() || keys.len() > 64 {
        return Err(INVALID.into());
    }
    let (db, credit) = open(path)?;
    let mut stmt=db.prepare("SELECT tile_data FROM tiles WHERE zoom_level=?1 AND tile_column=?2 AND tile_row=?3 AND length(tile_data)<=1048576").map_err(|_|INVALID)?;
    let mut images = vec![];
    let mut remaining = 12 * 1024 * 1024usize;
    for &[z, x, y] in keys {
        if z > 24 || x >= 1 << z || y >= 1 << z {
            return Err(INVALID.into());
        }
        let bytes = stmt
            .query_row(params![z, x, (1u32 << z) - 1 - y], |row| {
                row.get::<_, Vec<u8>>(0)
            })
            .optional()
            .map_err(|_| INVALID)?;
        images.push(if let Some(bytes) = bytes {
            remaining = remaining.checked_sub(bytes.len()).ok_or(INVALID)?;
            Some(raster(&bytes)?)
        } else {
            None
        })
    }
    Ok(Background { credit, images })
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
        let s = self.checked(scope)?;
        read(Path::new(&s.preferences.map_path), keys)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_carries_attribution_and_tms_rows_without_network_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sample.mbtiles");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE metadata(name TEXT,value TEXT);
       CREATE TABLE tiles(zoom_level INTEGER,tile_column INTEGER,tile_row INTEGER,tile_data BLOB);
       INSERT INTO metadata VALUES('format','png');",
        )
        .unwrap();
        let png = include_bytes!("../../../src-tauri/icons/32x32.png");
        db.execute("INSERT INTO tiles VALUES(2,1,3,?1)", [png.as_slice()])
            .unwrap();
        assert!(validate(&path).is_err());
        db.execute(
            "INSERT INTO metadata VALUES('attribution','&copy; <b>Local atlas</b>')",
            [],
        )
        .unwrap();
        validate(&path).unwrap();
        let map = read(&path, &[[2, 1, 0], [2, 1, 3]]).unwrap();
        assert_eq!(map.credit, "© Local atlas");
        assert_eq!(map.images, vec![Some(raster(png).unwrap()), None]);
        assert!(read(&path, &[[25, 1, 0]]).is_err());
        assert!(read(&path, &[[1, 2, 0]]).is_err());
        assert!(read(&path, &[[2, 1, 0]; 65]).is_err());
        db.execute("UPDATE tiles SET tile_data=zeroblob(360)", [])
            .unwrap();
        assert!(validate(&path).is_err());
        assert!(read(&path, &[[2, 1, 0]]).is_err());
        drop(db);
        std::fs::write(&path, "Invalid local file").unwrap();
        assert!(validate(&path).is_err());
        assert!(validate(Path::new("relative.mbtiles")).is_err());
    }
}
