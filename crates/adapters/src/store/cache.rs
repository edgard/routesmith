//! The writer may acquire the exclusive cache gate, never the reverse.
use super::*;
use std::{
    io::{Seek, SeekFrom, Write},
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

const GATE: &str = "downloads.lock";
const BUSY: &str = "Downloads are busy. Review the current size and try again.";
const CHANGED: &str = "Downloads changed. Review the current size and try again.";

pub struct TileBatch<'a> {
    store: &'a Store,
    account: &'a str,
    generation: u64,
}

// Field order matters: release SQLite before releasing shared access.
pub struct TileDb {
    db: Connection,
    _guard: private::WriterLock,
}
impl std::ops::Deref for TileDb {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.db
    }
}

impl Store {
    pub fn tile_batch<'a>(&'a self, account: &'a str) -> Result<TileBatch<'a>> {
        let guard = private::gate(&self.data.join(GATE), true)?;
        let generation = guard.0.metadata().map_err(|_| BUSY)?.len();
        Ok(TileBatch {
            store: self,
            account,
            generation,
        })
    }
    #[cfg(test)]
    pub(super) fn tile_cache(&self, account: &str) -> Result<TileDb> {
        self.tile_batch(account)?.open()
    }
}
impl TileBatch<'_> {
    pub fn open(&self) -> Result<TileDb> {
        let guard = private::gate(&self.store.data.join(GATE), true)?;
        if guard.0.metadata().map_err(|_| BUSY)?.len() != self.generation {
            return Err(CHANGED.into());
        }
        Ok(TileDb {
            db: self.store.open_tiles(self.account)?,
            _guard: guard,
        })
    }
}

impl Writer<'_> {
    pub fn clear_reviewed(&self, expected: u64, started: Instant) -> Result<()> {
        self.clear_with(expected, started, private::remove_cache)
    }
    fn clear_with(
        &self,
        expected: u64,
        started: Instant,
        mut remove: impl FnMut(&Path) -> Result<()>,
    ) -> Result<()> {
        let deadline = started + Duration::from_secs(2);
        let path = self.store.data.join(GATE);
        let mut gate = loop {
            if Instant::now() >= deadline {
                return Err(BUSY.into());
            }
            match private::lock(&path) {
                Ok(guard) => break guard,
                Err(e) if e == private::BUSY => std::thread::sleep(
                    Duration::from_millis(10)
                        .min(deadline.saturating_duration_since(Instant::now())),
                ),
                Err(e) => return Err(e),
            }
        };
        if Instant::now() >= deadline {
            return Err(BUSY.into());
        }
        if self.store.download_bytes()? != expected {
            return Err(CHANGED.into());
        }
        // One byte per confirmed clear. A crash cannot roll a partially written
        // numeric counter back to an old generation. This file is not a cache.
        gate.0
            .seek(SeekFrom::End(0))
            .and_then(|_| gate.0.write_all(&[0]))
            .and_then(|_| gate.0.sync_all())
            .map_err(|_| BUSY)?;
        for file in self.store.cache_paths()? {
            if remove(&file).is_err() {
                return Err(match self.store.download_bytes() {
                    Ok(bytes) => format!(
                        "Clearing incomplete. {bytes} bytes remain. Review downloads and retry."
                    ),
                    Err(_) => "Clearing incomplete. Could not verify remaining downloads.".into(),
                });
            }
        }
        Ok(())
    }
}
