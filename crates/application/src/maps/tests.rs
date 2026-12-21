use super::*;

const PNG: &[u8] = include_bytes!("tile.png");
const NORTH: [u32; 3] = [2, 1, 0];
const SOUTH: [u32; 3] = [2, 1, 3];

fn package(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    db.execute_batch(
        "CREATE TABLE metadata(name TEXT,value TEXT);
         CREATE TABLE tiles(zoom_level INTEGER,tile_column INTEGER,tile_row INTEGER,tile_data BLOB);
         INSERT INTO metadata VALUES('format','png');
         INSERT INTO metadata VALUES('attribution','&copy; <b>Local atlas</b>');",
    )
    .unwrap();
    db.execute("INSERT INTO tiles VALUES(2,1,3,?1)", [PNG])
        .unwrap();
    db
}

fn read(path: &Path, keys: &[[u32; 3]]) -> Result<RasterBatch> {
    super::read(path, keys, Duration::ZERO)
}

#[test]
fn package_carries_attribution_and_tms_rows_without_network_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sample.mbtiles");
    let db = package(&path);
    validate(&path).unwrap();
    let map = read(&path, &[NORTH, SOUTH]).unwrap();
    assert_eq!(map.credit, "© Local atlas");
    let tile = map.images[0].as_ref().unwrap();
    assert_eq!(tile.bytes, PNG);
    assert_eq!(tile.format, RasterFormat::Png);
    assert!(map.images[1].is_none());
    assert_eq!(
        serde_json::to_value(Background::from(map)).unwrap(),
        serde_json::json!({
            "credit": "© Local atlas",
            "images": [format!("data:image/png;base64,{}", STANDARD.encode(PNG)), null],
        })
    );
    assert!(read(&path, &[]).is_err());
    assert!(read(&path, &[[25, 1, 0]]).is_err());
    assert!(read(&path, &[[1, 2, 0]]).is_err());
    assert!(read(&path, &[[1, 0, 2]]).is_err());
    assert!(read(&path, &[NORTH; 64]).is_ok());
    assert!(read(&path, &[NORTH; 65]).is_err());
    db.execute("UPDATE tiles SET tile_data=zeroblob(360)", [])
        .unwrap();
    assert!(validate(&path).is_err());
    assert!(read(&path, &[NORTH]).is_err());
    drop(db);
    std::fs::write(&path, "Invalid local file").unwrap();
    assert!(validate(&path).is_err());
    assert!(validate(Path::new("relative.mbtiles")).is_err());
}

#[test]
fn attribution_is_required_before_any_raster_bytes_are_returned() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sample.mbtiles");
    let db = package(&path);
    for value in [
        "",
        "  ",
        "<a href='local'></a>",
        "Map <broken",
        "Map\0hidden",
        &"X".repeat(2049),
        &format!("Map\0{}", "x".repeat(8192)),
    ] {
        db.execute(
            "UPDATE metadata SET value=?1 WHERE name='attribution'",
            [value],
        )
        .unwrap();
        assert!(validate(&path).is_err());
        assert!(read(&path, &[NORTH]).is_err());
    }
    db.execute("DELETE FROM metadata WHERE name='attribution'", [])
        .unwrap();
    assert!(validate(&path).is_err());
}

#[test]
fn malformed_cells_and_non_raster_metadata_do_not_cross_the_adapter() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sample.mbtiles");
    let db = package(&path);
    db.execute("UPDATE metadata SET value='pbf' WHERE name='format'", [])
        .unwrap();
    assert!(read(&path, &[NORTH]).is_err());
    db.execute("UPDATE metadata SET value='png' WHERE name='format'", [])
        .unwrap();
    for value in [
        "'text instead of image bytes'",
        "zeroblob(0)",
        "zeroblob(1024)",
    ] {
        db.execute(&format!("UPDATE tiles SET tile_data={value}"), [])
            .unwrap();
        assert!(read(&path, &[NORTH]).is_err());
        assert!(validate(&path).is_err());
    }
}

#[test]
fn compressed_limits_are_inclusive_and_applied_before_encoding() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sample.mbtiles");
    let db = package(&path);
    let mut tile = PNG.to_vec();
    tile.resize(MAX_TILE_BYTES, 0);
    db.execute("UPDATE tiles SET tile_data=?1", [&tile])
        .unwrap();
    assert!(read(&path, &[NORTH; 12]).is_ok());
    assert!(read(&path, &[NORTH; 13]).is_err());
    tile.push(0);
    db.execute("UPDATE tiles SET tile_data=?1", [&tile])
        .unwrap();
    assert!(validate(&path).is_err());
    assert!(read(&path, &[NORTH]).unwrap().images[0].is_none());
}

#[cfg(feature = "synthetic")]
#[test]
fn both_adapters_require_the_picker_and_current_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("sample.mbtiles");
    drop(package(&path));
    let app = Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let scope = || {
        let s = app.snapshot().unwrap().unwrap();
        Scope {
            account: s.account,
            version: s.version,
        }
    };
    let stale = scope();
    assert!(app.online_tiles(&stale, &[NORTH], || false).is_err());
    let mut prefs = app.snapshot().unwrap().unwrap().preferences;
    prefs.map_path = path.to_str().unwrap().into();
    assert!(app.preferences(&stale, prefs.clone()).is_err());
    assert!(app.tiles(&stale, &[NORTH]).is_err());
    assert!(app.tile_bytes(&stale, &[NORTH]).is_err());
    assert_eq!(app.select_map(&stale, &path).unwrap(), prefs.map_path);
    // Authorization belongs to the picking handle.
    assert!(app.reopen().preferences(&stale, prefs.clone()).is_err());
    app.preferences(&stale, prefs).unwrap();
    let now = scope();
    let foreign = Scope {
        account: "990002".into(),
        ..now.clone()
    };
    for bad in [&stale, &foreign] {
        assert!(app.select_map(bad, &path).is_err());
        assert!(app.tiles(bad, &[NORTH]).is_err());
        assert!(app.tile_bytes(bad, &[NORTH]).is_err());
    }
    let raw = app.tile_bytes(&now, &[NORTH, SOUTH]).unwrap();
    let old = app.tiles(&now, &[NORTH, SOUTH]).unwrap();
    assert_eq!(
        serde_json::to_value(old).unwrap(),
        serde_json::to_value(Background::from(raw)).unwrap()
    );
    std::fs::remove_file(path).unwrap();
    assert!(app.tiles(&now, &[NORTH]).is_err());
    assert!(app.tile_bytes(&now, &[NORTH]).is_err());
}
