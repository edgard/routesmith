//! Only connected, interactive maps can request visible XYZ cells.
use super::*;
use std::io::Read;

const UNAVAILABLE: &str = "OpenStreetMap unavailable";
const WEEK: i64 = 7 * 86400;

fn load(
    batch: &routesmith_adapters::store::TileBatch<'_>,
    keys: &[[u32; 3]],
    now: i64,
    mut fetch: impl FnMut([u32; 3]) -> Result<Vec<u8>>,
) -> Result<Vec<Option<RasterTile>>> {
    if keys.is_empty()
        || keys.len() > MAX_TILES
        || keys
            .iter()
            .any(|&[z, x, y]| z > 19 || x >= 1 << z || y >= 1 << z)
    {
        return Err(INVALID.into());
    }
    let mut db = batch.open()?;
    db.execute("DELETE FROM tiles WHERE saved < ?1", [now - WEEK])
        .map_err(|_| UNAVAILABLE)?;
    let mut budget = MAX_BATCH_BYTES;
    let mut images = Vec::with_capacity(keys.len());
    for &[z, x, y] in keys {
        let cached: Option<Vec<u8>> = db
            .query_row(
                "SELECT image FROM tiles WHERE z=?1 AND x=?2 AND y=?3 AND length(image)<=?4",
                params![z, x, y, MAX_TILE_BYTES],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| UNAVAILABLE)?;
        let tile = match cached {
            Some(data) => raster(data)?,
            None => {
                drop(db);
                let bytes = fetch([z, x, y])?;
                if bytes.len() > MAX_TILE_BYTES {
                    return Err(INVALID.into());
                }
                let tile = raster(bytes)?;
                if !matches!(tile.format, RasterFormat::Png) {
                    return Err(INVALID.into());
                }
                db = batch.open()?;
                db.execute(
                    "INSERT OR REPLACE INTO tiles VALUES (?1,?2,?3,?4,?5)",
                    params![z, x, y, now, &tile.bytes],
                )
                .map_err(|_| UNAVAILABLE)?;
                tile
            }
        };
        budget = budget.checked_sub(tile.bytes.len()).ok_or(INVALID)?;
        images.push(Some(tile));
    }
    Ok(images)
}

impl Desktop {
    pub fn online_tiles(
        &self,
        scope: &Scope,
        keys: &[[u32; 3]],
        cancelled: impl Fn() -> bool,
    ) -> Result<RasterBatch> {
        if cfg!(feature = "synthetic") || cancelled() {
            return Err(UNAVAILABLE.into());
        }
        let start = Instant::now();
        let db = self.store.tile_batch(&scope.account)?;
        let s = self.checked(scope)?;
        if s.synthetic || s.preferences.disable_online_map || !s.preferences.map_path.is_empty() {
            return Err(UNAVAILABLE.into());
        }
        let scope_validation = start.elapsed();
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!(
                "RoutesmithDesktop/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/edgard/routesmith)"
            ))
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let images = load(&db, keys, chrono::Utc::now().timestamp(), |[z, x, y]| {
            if cancelled() || self.store.stamp(&scope.account)? != s.stamp {
                return Err(UNAVAILABLE.into());
            }
            let response = client
                .get(format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png"))
                .send()
                .map_err(|_| UNAVAILABLE)?;
            if response.status() != reqwest::StatusCode::OK {
                return Err(UNAVAILABLE.into());
            }
            let mut bytes = Vec::new();
            response
                .take(MAX_TILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| UNAVAILABLE)?;
            if cancelled() || self.store.stamp(&scope.account)? != s.stamp {
                return Err(UNAVAILABLE.into());
            }
            Ok(bytes)
        })?;
        Ok(RasterBatch {
            source: RasterSource::OpenStreetMap,
            images,
            credit: "© OpenStreetMap contributors".into(),
            scope_validation,
        })
    }
}

#[test]
fn delayed_network_reply_cannot_repopulate_cleared_cache() {
    use routesmith_adapters::store::Store;
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::at(tmp.path().join("data"), tmp.path().join("cache")).unwrap();
    {
        let writer = store.writer().unwrap();
        writer.bootstrap("123").unwrap();
        writer.set_account(Some("123")).unwrap();
    }
    let batch = store.tile_batch("123").unwrap();
    let result = load(&batch, &[[1, 0, 0]], 100, |_| {
        let size = store.download_bytes().unwrap();
        store
            .writer()
            .unwrap()
            .clear_reviewed(size, Instant::now())
            .unwrap();
        Ok(include_bytes!("tile.png").to_vec())
    });
    assert!(result.is_err_and(|e| e.contains("changed")));
    assert_eq!(store.download_bytes().unwrap(), 0);
}

#[test]
fn only_visible_valid_cells_are_fetched_and_reused_for_seven_days() {
    use routesmith_adapters::store::Store;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("Data"), dir.path().join("Cache")).unwrap();
    let writer = store.writer().unwrap();
    writer.bootstrap("123").unwrap();
    writer.set_account(Some("123")).unwrap();
    drop(writer);
    let db = store.tile_batch("123").unwrap();
    let keys = [[2, 1, 1], [2, 1, 2]];
    let mut calls = vec![];
    let mut fetch = |k| {
        calls.push(k);
        Ok(include_bytes!("tile.png").to_vec())
    };
    assert_eq!(load(&db, &keys, 100, &mut fetch).unwrap().len(), 2);
    load(&db, &keys, WEEK + 100, |_| panic!("cache miss")).unwrap();
    load(&db, &keys[..1], WEEK + 101, &mut fetch).unwrap();
    assert_eq!(calls, [keys[0], keys[1], keys[0]]);
    for invalid in [
        vec![],
        vec![[20, 0, 0]],
        vec![[2, 4, 0]],
        vec![keys[0]; MAX_TILES + 1],
    ] {
        assert!(load(&db, &invalid, 0, |_| panic!("invalid request")).is_err());
    }
    assert!(load(&db, &keys[1..], WEEK + 102, |_| Ok(b"invalid".to_vec())).is_err());
    assert!(
        load(&db, &keys[1..], WEEK + 102, |_| Ok(vec![
            0;
            MAX_TILE_BYTES + 1
        ]))
        .is_err()
    );
}

#[cfg(all(test, not(feature = "synthetic")))]
#[test]
fn connected_tiles_honor_cancellation_scope_and_the_account_off_switch() {
    use routesmith_adapters::store::Store;
    let dir = tempfile::tempdir().unwrap();
    let mut app = Desktop::open().unwrap();
    app.store = Store::at(dir.path().join("Data"), dir.path().join("Cache")).unwrap();
    let writer = app.store.writer().unwrap();
    writer.bootstrap("123").unwrap();
    writer.set_account(Some("123")).unwrap();
    drop(writer);
    let s = app.snapshot().unwrap().unwrap();
    let scope = Scope {
        account: s.account,
        version: s.version,
    };
    let keys = [[1, 0, 0]];
    let db = app.store.tile_batch("123").unwrap();
    load(&db, &keys, chrono::Utc::now().timestamp(), |_| {
        Ok(include_bytes!("tile.png").to_vec())
    })
    .unwrap();
    let batch = app.online_tiles(&scope, &keys, || false).unwrap();
    assert_eq!(batch.credit, "© OpenStreetMap contributors");
    assert_eq!(
        batch.images[0].as_ref().unwrap().bytes,
        include_bytes!("tile.png")
    );
    assert!(app.online_tiles(&scope, &keys, || true).is_err());
    let mut p = s.preferences;
    p.disable_online_map = true;
    app.preferences(&scope, p).unwrap();
    assert!(app.online_tiles(&scope, &keys, || false).is_err());
    let now = app.snapshot().unwrap().unwrap();
    assert!(
        app.online_tiles(
            &Scope {
                account: now.account,
                version: now.version
            },
            &keys,
            || false
        )
        .is_err()
    );
}
