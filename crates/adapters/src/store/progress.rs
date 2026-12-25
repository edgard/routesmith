//! Short-lived progress is advisory. Keep it separate from grants and the
//! durable journal so a burst of events cannot block a withdrawal or a save.
use super::{
    Connection, LOCK, RECOVERY, Result, SqlResult, Store, Writer, private, require_active,
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs::File, sync::MutexGuard};

const LIVE: &str = "progress.sqlite";
const STALE: &str = "That operation is no longer active.";

#[derive(Default)]
pub(super) struct Publisher {
    connection: Option<Connection>,
}

#[derive(Deserialize)]
struct Event {
    account: String,
    job: String,
    #[serde(default)]
    sequence: u64,
    #[serde(default)]
    finished: bool,
}

fn writable(db: Connection) -> Result<Connection> {
    // Nothing here is authoritative after losing the writer lock.
    db.execute_batch("PRAGMA journal_mode=MEMORY; PRAGMA synchronous=OFF;")
        .checked()?;
    Ok(db)
}

impl Store {
    fn publisher(&self) -> MutexGuard<'_, Option<Publisher>> {
        self.progress.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn begin_progress(&self) -> Result<()> {
        let path = self.data.join(LIVE);
        if private::size(&path)?.is_some() {
            let clear = || -> Result<()> {
                let db = private::open(&path, true)?;
                let stale: bool = db
                    .query_row("SELECT EXISTS(SELECT 1 FROM live)", [], |r| r.get(0))
                    .checked()?;
                if stale {
                    writable(db)?.execute("DELETE FROM live", []).checked()?;
                }
                Ok(())
            };
            if let Err(why) = clear() {
                if why != RECOVERY {
                    return Err(why);
                }
                private::remove_cache(&path)?;
            }
        }
        *self.publisher() = Some(Publisher::default());
        Ok(())
    }

    // Probe only when a live row exists. Never acquire the writer or create
    // roots from a poll of a fresh or idle library.
    pub fn writing(&self) -> Result<bool> {
        let path = self.data.join(LOCK);
        if private::size(&path)?.is_none() {
            return Ok(false);
        }
        let lock = File::open(path).map_err(|_| STALE)?;
        match fs2::FileExt::try_lock_shared(&lock) {
            Ok(()) => {
                fs2::FileExt::unlock(&lock).map_err(|_| STALE)?;
                Ok(false)
            }
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                Ok(true)
            }
            Err(_) => Err(STALE.into()),
        }
    }

    fn live(&self) -> Result<Option<Connection>> {
        let path = self.data.join(LIVE);
        if !private::directory_exists(&self.data)? || private::size(&path)?.is_none() {
            return Ok(None);
        }
        match private::open(&path, false) {
            Err(why) if why == RECOVERY => Ok(None),
            result => result.map(Some),
        }
    }

    pub fn job_progress<T: DeserializeOwned>(&self, account: &str) -> Result<Option<T>> {
        let Some(db) = self.live()? else {
            return Ok(None);
        };
        let row: Result<Option<Vec<u8>>> = db
            .query_row("SELECT data FROM live WHERE account=?1", [account], |r| {
                r.get(0)
            })
            .optional()
            .checked();
        let bytes = match row {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(None),
            // A poll can race the first schema creation, including a process
            // exit before CREATE TABLE. Only a writer may repair the file.
            Err(error) if error == RECOVERY => return Ok(None),
            Err(error) => return Err(error),
        };
        if !self.writing()? || self.read_account()?.as_deref() != Some(account) {
            return Ok(None);
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| STALE.into())
    }

    pub fn publish_progress(&self, account: &str, progress: &impl Serialize) -> Result<()> {
        let bytes = serde_json::to_vec(progress).map_err(|_| STALE)?;
        let e: Event = serde_json::from_slice(&bytes).map_err(|_| STALE)?;
        if e.account != account || e.job.trim().is_empty() {
            return Err(STALE.into());
        }
        let mut guard = self.publisher();
        let owner = guard.as_mut().ok_or(STALE)?;
        if owner.connection.is_none() {
            require_active(&self.device(false)?, account)?;
            let path = self.data.join(LIVE);
            let db = if private::size(&path)?.is_some() {
                writable(private::open(&path, true)?)?
            } else {
                let db = writable(private::create(&path)?)?;
                db.execute_batch(
                    "CREATE TABLE live(
                        id INTEGER PRIMARY KEY CHECK(id=1), account TEXT NOT NULL, job TEXT NOT NULL,
                        sequence INTEGER NOT NULL, finished INTEGER NOT NULL,
                        cancelled INTEGER NOT NULL, data BLOB NOT NULL
                    ) STRICT;",
                )
                .checked()?;
                db
            };
            owner.connection = Some(db);
        }
        let db = owner.connection.as_ref().ok_or(STALE)?;
        let written = db
            .prepare_cached(
                "INSERT INTO live VALUES(1,?1,?2,?3,?4,0,?5)
                 ON CONFLICT(id) DO UPDATE SET data=excluded.data,
                    sequence=excluded.sequence, finished=excluded.finished
                 WHERE live.job=excluded.job AND live.account=excluded.account
                    AND live.finished=0 AND live.sequence<=excluded.sequence",
            )
            .checked()?
            .execute(params![account, e.job, e.sequence, e.finished, bytes])
            .checked()?;
        if written != 1 {
            return Err(STALE.into());
        }
        Ok(())
    }

    /// Order only the first transport poll against cross-process Stop. Never
    /// keep the transaction open while awaiting headers or response bytes.
    pub(crate) fn discovery_poll<T>(
        &self,
        account: &str,
        job: &str,
        poll: impl FnOnce() -> T,
    ) -> Result<T> {
        let mut guard = self.publisher();
        let db = guard
            .as_mut()
            .and_then(|owner| owner.connection.as_mut())
            .ok_or(STALE)?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .checked()?;
        let allowed: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM live WHERE account=?1 AND job=?2 AND finished=0 AND cancelled=0)",params![account,job],|r| r.get(0)).checked()?;
        if !allowed {
            return Err("Discovery stopped. The previous library was kept.".into());
        }
        let result = poll();
        tx.commit().checked()?;
        Ok(result)
    }

    pub fn stop_job(&self, account: &str, job: &str) -> Result<()> {
        if self.live()?.is_none()
            || !self.writing()?
            || self.read_account()?.as_deref() != Some(account)
        {
            return Err(STALE.into());
        }
        let db = writable(private::open(&self.data.join(LIVE), true)?)?;
        let updated = db
            .execute(
                "UPDATE live SET cancelled=1 WHERE account=?1 AND job=?2 AND finished=0",
                params![account, job],
            )
            .checked()?;
        if updated != 1 {
            return Err(STALE.into());
        }
        Ok(())
    }

    pub fn stopped(&self, account: &str, job: &str) -> bool {
        let read = |db: &Connection| {
            db.prepare_cached("SELECT cancelled FROM live WHERE account=?1 AND job=?2")?
                .query_row(params![account, job], |r| r.get::<_, bool>(0))
                .optional()
        };
        let owner = self.publisher();
        if let Some(db) = owner.as_ref().and_then(|owner| owner.connection.as_ref()) {
            return read(db).map(|v| v.unwrap_or(false)).unwrap_or(true);
        }
        self.live()
            .ok()
            .flatten()
            .is_some_and(|db| read(&db) == Ok(Some(true)) && self.writing().unwrap_or(false))
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        if let Some(owner) = self.store.publisher().take()
            && let Some(db) = owner.connection
        {
            // Still under the exclusive lock. If cleanup is interrupted, readers
            // ignore the row and the next writer clears it before publishing.
            let _ = db.execute("DELETE FROM live", []);
        }
    }
}
