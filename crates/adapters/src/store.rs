//! Per-user desktop state. All durable data is scoped by a verified account ID.
//! Opening a reader never creates databases, repairs records or acquires the
//! application writer. Recovery and local changes both require a writer guard.
mod cache;
pub use cache::{TileBatch, TileDb};
mod private;
mod progress;
pub use private::write_private_output;
mod schedule;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Component, Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub use schedule::Schedule;

type Result<T> = std::result::Result<T, String>;
const RECOVERY: &str = "Private desktop records are missing or damaged. Restore trusted desktop state before making changes.";
const ACCOUNT: &str = "This account is unavailable. Reconnect Komoot before continuing.";
const PERMISSION: &str =
    "Automatic deletion is off or its permission has changed. Check Automation.";
const DEVICE: &str = "device.sqlite";
const LOCK: &str = "writer.lock";

trait SqlResult<T> {
    fn checked(self) -> Result<T>;
}

impl<T> SqlResult<T> for rusqlite::Result<T> {
    fn checked(self) -> Result<T> {
        self.map_err(|error| {
            match error.sqlite_error_code() {
                Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                    private::BUSY
                }
                _ => RECOVERY,
            }
            .to_owned()
        })
    }
}

/// The durable stores are created together once. Downloads and Evidence are disposable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Record {
    Organization,
    Preferences,
    Downloads,
    Summary,
    Usage,
    Journal,
    Assessment,
    Pacing,
    Evidence,
}

const DURABLE: [Record; 6] = [
    Record::Organization,
    Record::Preferences,
    Record::Journal,
    Record::Summary,
    Record::Assessment,
    Record::Pacing,
];

impl Record {
    fn disposable(self) -> bool {
        matches!(self, Self::Downloads | Self::Evidence)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Organization => "organization",
            Self::Preferences => "preferences",
            Self::Downloads => "downloads",
            Self::Journal => "journal",
            Self::Summary => "summary",
            Self::Usage => "usage",
            Self::Assessment => "assessment",
            Self::Pacing => "pacing",
            Self::Evidence => "evidence",
        }
    }

    fn database(self) -> &'static str {
        if self == Self::Usage {
            "summary"
        } else if self == Self::Preferences {
            "organization"
        } else {
            self.name()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub enabled: bool,
    pub revision: u64,
}

#[derive(Clone)]
pub struct Store {
    data: PathBuf,
    cache: PathBuf,
    progress: std::sync::Arc<std::sync::Mutex<Option<progress::Publisher>>>,
}

/// The lock is held for the lifetime of this guard, not a SQLite transaction.
/// Thus long network operations never prevent withdrawal of a deletion grant.
/// The identity is part of the private path, not inferred from writer contention.
pub struct JobLease {
    path: PathBuf,
    lock: Option<private::WriterLock>,
}

impl Drop for JobLease {
    fn drop(&mut self) {
        drop(self.lock.take());
        let _ = fs::remove_file(&self.path);
    }
}

pub struct Writer<'a> {
    store: &'a Store,
    _lock: private::WriterLock,
}

impl Store {
    #[cfg(unix)]
    pub fn registration_dir() -> Result<PathBuf> {
        #[cfg(target_os = "macos")]
        let directory = dirs::home_dir().map(|home| home.join("Library/LaunchAgents"));
        #[cfg(target_os = "linux")]
        let directory = dirs::config_dir().map(|config| config.join("systemd/user"));
        directory
            .filter(|p| p.is_absolute())
            .ok_or_else(|| "The user scheduling directory is unavailable.".to_string())
    }
    pub fn desktop() -> Result<Self> {
        const MISSING: &str = "The user's desktop storage location is unavailable.";
        #[cfg(target_os = "macos")]
        let (data, cache) = (
            dirs::data_dir().ok_or(MISSING)?.join("Routesmith Desktop"),
            dirs::cache_dir().ok_or(MISSING)?.join("Routesmith Desktop"),
        );
        #[cfg(target_os = "windows")]
        let (data, cache) = {
            let root = dirs::data_local_dir()
                .ok_or(MISSING)?
                .join("Routesmith Desktop");
            (root.join("Data"), root.join("Cache"))
        };
        #[cfg(target_os = "linux")]
        let (data, cache) = (
            dirs::state_dir().ok_or(MISSING)?.join("routesmith-desktop"),
            dirs::cache_dir().ok_or(MISSING)?.join("routesmith-desktop"),
        );
        Self::at(data, cache)
    }

    pub fn at(data: PathBuf, cache: PathBuf) -> Result<Self> {
        if [&data, &cache].iter().any(|root| {
            !root.is_absolute()
                || root.parent().is_none()
                || root
                    .components()
                    .any(|part| matches!(part, Component::ParentDir))
        }) || data.starts_with(&cache)
            || cache.starts_with(&data)
        {
            return Err("Invalid private desktop storage locations.".into());
        }
        Ok(Self {
            data,
            cache,
            progress: Default::default(),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }

    fn device(&self, writable: bool) -> Result<Connection> {
        private::open(&self.data.join(DEVICE), writable)
    }

    /// The catalog must never be recreated over established account files.
    fn uninitialized(&self) -> Result<bool> {
        if !private::directory_exists(&self.data)? {
            return Ok(true);
        }
        if private::size(&self.data.join(DEVICE))?.is_some() {
            return Ok(false);
        }
        for item in fs::read_dir(&self.data).map_err(|_| RECOVERY)? {
            let entry = item.map_err(|_| RECOVERY)?;
            if entry.file_name() != LOCK {
                return Err(RECOVERY.into());
            }
        }
        Ok(true)
    }

    pub fn writer(&self) -> Result<Writer<'_>> {
        private::ensure_dir(&self.data)?;
        let lock = private::lock(&self.data.join(LOCK))?;
        if self.uninitialized()? {
            private::create(&self.data.join(DEVICE))?
                .execute_batch(
                    "BEGIN IMMEDIATE;
                 CREATE TABLE profiles(account TEXT PRIMARY KEY, token TEXT NOT NULL UNIQUE) STRICT;
                 CREATE TABLE session(
                    id INTEGER PRIMARY KEY CHECK(id=1), active TEXT REFERENCES profiles(account)
                 ) STRICT;
                 INSERT INTO session VALUES(1, NULL);
                 CREATE TABLE permissions(
                    account TEXT PRIMARY KEY REFERENCES profiles(account),
                    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
                    revision INTEGER NOT NULL CHECK(revision>=0)
                 ) STRICT;
                 CREATE TABLE schedule(
                    id INTEGER PRIMARY KEY CHECK(id=1),
                    account TEXT NOT NULL REFERENCES profiles(account),
                    revision TEXT NOT NULL,
                    profile BLOB NOT NULL,
                    minute INTEGER NOT NULL CHECK(minute>=0 AND minute<1440),
                    first_date TEXT,
                    worker TEXT,
                    prepared INTEGER NOT NULL CHECK(prepared IN (0,1))
                 ) STRICT;
                 CREATE TABLE claimed(date TEXT PRIMARY KEY) STRICT;
                 CREATE TABLE scheduled_results(
                    account TEXT PRIMARY KEY REFERENCES profiles(account),
                    message TEXT NOT NULL
                 ) STRICT;
                 COMMIT;",
                )
                .checked()?;
        }
        self.begin_progress()?;
        Ok(Writer {
            store: self,
            _lock: lock,
        })
    }

    pub fn read_account(&self) -> Result<Option<String>> {
        if self.uninitialized()? {
            return Ok(None);
        }
        let db = self.device(false)?;
        let account: Option<String> = db
            .query_row("SELECT active FROM session WHERE id=1", [], |row| {
                row.get(0)
            })
            .checked()?;
        if let Some(id) = account.as_ref() {
            profile(&db, id)?.ok_or(RECOVERY)?;
        }
        Ok(account)
    }

    fn token(&self, id: &str) -> Result<Uuid> {
        profile(&self.device(false)?, id)?.ok_or_else(|| ACCOUNT.into())
    }

    fn lease_path(&self, account: &str, job: &str) -> Result<PathBuf> {
        let job = Uuid::parse_str(job).map_err(|_| RECOVERY)?;
        Ok(self
            .data
            .join(format!("{}.{job}.lease", self.token(account)?)))
    }

    pub fn job_active(&self, account: &str, job: &str) -> Result<bool> {
        let path = self.lease_path(account, job)?;
        if private::size(&path)?.is_none() {
            return Ok(false);
        }
        let file = fs::File::open(path).map_err(|_| RECOVERY)?;
        match fs2::FileExt::try_lock_shared(&file) {
            Ok(()) => Ok(false),
            Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => Ok(true),
            Err(_) => Err(RECOVERY.into()),
        }
    }

    fn path(&self, token: Uuid, record: Record) -> PathBuf {
        let root = if record.disposable() {
            &self.cache
        } else {
            &self.data
        };
        root.join(format!("{}.{}.sqlite", token, record.database()))
    }

    /// Cheap invalidation hint for other windows. Approval always rechecks
    /// authoritative records and route evidence, never this timestamp digest.
    pub fn stamp(&self, id: &str) -> Result<String> {
        let token = self.token(id)?;
        let mut h = Sha256::new();
        h.update(token.as_bytes());
        let databases = [
            Record::Organization,
            Record::Summary,
            Record::Downloads,
            Record::Evidence,
            Record::Journal,
        ];
        for path in
            std::iter::once(self.data.join(DEVICE)).chain(databases.map(|r| self.path(token, r)))
        {
            match fs::symlink_metadata(path) {
                Ok(meta) if meta.is_file() => {
                    let modified = meta
                        .modified()
                        .map_err(|_| RECOVERY)?
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default();
                    h.update(modified.as_nanos().to_le_bytes());
                    h.update(meta.len().to_le_bytes());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => h.update([0]),
                _ => return Err(RECOVERY.into()),
            }
        }
        Ok(format!("{:x}", h.finalize()))
    }

    pub fn read<T: DeserializeOwned>(&self, id: &str, record: Record) -> Result<Option<T>> {
        let token = self.token(id)?;
        let path = self.path(token, record);
        let read = || -> Result<Option<T>> {
            let db = private::open(&path, false)?;
            payload(&db, id, token, record)?
                .map(|raw| serde_json::from_slice(&raw).map_err(|_| RECOVERY.to_owned()))
                .transpose()
        };
        match read() {
            Err(why) if record.disposable() && why == RECOVERY => Ok(None),
            result => result,
        }
    }

    /// Validate every required row as well as SQLite integrity. A valid but
    /// empty replacement database or a journal for a different account fails.
    pub fn check_integrity(&self, id: &str) -> Result<()> {
        let db = self.device(false)?;
        private::check(&db)?;
        let token = profile(&db, id)?.ok_or(ACCOUNT)?;
        policy(&db, id)?;
        for record in DURABLE {
            let db = private::open(&self.path(token, record), false)?;
            private::check(&db)?;
            payload(&db, id, token, record)?;
            if record == Record::Summary {
                payload(&db, id, token, Record::Usage)?;
            }
        }
        Ok(())
    }

    pub fn policy(&self, id: &str) -> Result<Policy> {
        policy(&self.device(false)?, id)
    }

    /// This path deliberately does not require the global writer lock.
    pub fn revoke(&self, id: &str) -> Result<Policy> {
        self.update_policy(id, None)
    }

    fn update_policy(&self, id: &str, expected: Option<u64>) -> Result<Policy> {
        let mut db = self.device(true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        require_active(&tx, id)?;
        let enabled = expected.is_some();
        if let Some(revision) = expected {
            let current = policy(&tx, id)?;
            if current.revision != revision || current.enabled {
                return Err(PERMISSION.into());
            }
        }
        let result = tx
            .execute(
                "UPDATE permissions SET enabled=?1, revision=revision+1 WHERE account=?2",
                params![enabled, id],
            )
            .checked()?;
        if result != 1 {
            return Err(RECOVERY.into());
        }
        let value = policy(&tx, id)?;
        tx.commit().checked()?;
        Ok(value)
    }

    /// Disposable map imagery stays out of the library change stamp.
    fn open_tiles(&self, id: &str) -> Result<Connection> {
        if self.read_account()?.as_deref() != Some(id) {
            return Err(ACCOUNT.into());
        }
        let path = self.cache.join(format!("{}.osm.sqlite", self.token(id)?));
        private::ensure_dir(&self.cache)?;
        if private::size(&path)?.is_some() {
            return private::open(&path, true);
        }
        let db = private::create(&path)?;
        db.execute_batch(
            "CREATE TABLE tiles(
            z INTEGER, x INTEGER, y INTEGER, saved INTEGER NOT NULL, image BLOB NOT NULL,
            PRIMARY KEY(z,x,y)) STRICT, WITHOUT ROWID;",
        )
        .checked()?;
        Ok(db)
    }

    fn cache_paths(&self) -> Result<Vec<PathBuf>> {
        if self.uninitialized()? || !private::directory_exists(&self.cache)? {
            return Ok(Vec::new());
        }
        let db = self.device(false)?;
        let mut stmt = db.prepare("SELECT token FROM profiles").checked()?;
        let tokens = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .checked()?;
        let mut paths = Vec::new();
        for result in tokens {
            let token = Uuid::parse_str(&result.checked()?).map_err(|_| RECOVERY)?;
            paths.extend([Record::Downloads, Record::Evidence].map(|r| self.path(token, r)));
            paths.push(self.cache.join(format!("{token}.osm.sqlite")));
        }
        Ok(paths)
    }

    pub fn download_bytes(&self) -> Result<u64> {
        let mut total = 0u64;
        for path in self.cache_paths()? {
            for part in private::parts(&path) {
                total = total
                    .checked_add(private::size(&part)?.unwrap_or(0))
                    .ok_or(RECOVERY)?;
            }
        }
        Ok(total)
    }
}

fn valid_id(id: &str) -> Result<()> {
    if !id.bytes().all(|c| c.is_ascii_digit()) || id.starts_with('0') || id.parse::<u64>().is_err()
    {
        return Err(ACCOUNT.into());
    }
    Ok(())
}

fn profile(db: &Connection, id: &str) -> Result<Option<Uuid>> {
    valid_id(id)?;
    let token: Option<String> = db
        .query_row("SELECT token FROM profiles WHERE account=?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .checked()?;
    token
        .map(|s| Uuid::parse_str(&s).map_err(|_| RECOVERY.into()))
        .transpose()
}

fn require_active(db: &Connection, id: &str) -> Result<()> {
    valid_id(id)?;
    let current: Option<String> = db
        .query_row("SELECT active FROM session WHERE id=1", [], |row| {
            row.get(0)
        })
        .checked()?;
    if current.as_deref() != Some(id) {
        return Err(ACCOUNT.into());
    }
    Ok(())
}

fn policy(db: &Connection, id: &str) -> Result<Policy> {
    valid_id(id)?;
    db.query_row(
        "SELECT enabled, revision FROM permissions WHERE account=?1",
        [id],
        |row| {
            Ok(Policy {
                enabled: row.get(0)?,
                revision: row.get(1)?,
            })
        },
    )
    .checked()
}

fn checksum(id: &str, token: Uuid, record: Record, bytes: Option<&[u8]>) -> [u8; 32] {
    Sha256::new()
        .chain_update(token.as_bytes())
        .chain_update(id.as_bytes())
        .chain_update(record.name())
        .chain_update(bytes.unwrap_or_default())
        .finalize()
        .into()
}

fn payload(db: &Connection, id: &str, token: Uuid, record: Record) -> Result<Option<Vec<u8>>> {
    let row: Option<(Option<Vec<u8>>, Vec<u8>)> = db
        .query_row(
            "SELECT data, checksum FROM records WHERE name=?1",
            [record.name()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .checked()?;
    // Older profiles have no usage row. Never create it during inspection.
    let Some((data, digest)) = row else {
        return if record == Record::Usage {
            Ok(None)
        } else {
            Err(RECOVERY.into())
        };
    };
    if checksum(id, token, record, data.as_deref()) != digest.as_slice() {
        return Err(RECOVERY.into());
    }
    Ok(data)
}

fn initialize(path: &Path, id: &str, token: Uuid, records: &[Record]) -> Result<Connection> {
    let mut db = private::create(path)?;
    let tx = db.transaction().checked()?;
    tx.execute_batch(
        "CREATE TABLE records(
            name TEXT PRIMARY KEY, data BLOB, checksum BLOB NOT NULL
         ) STRICT;",
    )
    .checked()?;
    for &record in records {
        tx.execute(
            "INSERT INTO records VALUES(?1, NULL, ?2)",
            params![record.name(), checksum(id, token, record, None)],
        )
        .checked()?;
    }
    tx.commit().checked()?;
    Ok(db)
}

impl Writer<'_> {
    pub fn job_lease(&self, account: &str, job: &str) -> Result<JobLease> {
        let path = self.store.lease_path(account, job)?;
        let lock = Some(private::lock(&path)?);
        Ok(JobLease { path, lock })
    }

    pub fn bootstrap(&self, id: &str) -> Result<()> {
        let mut db = self.store.device(true)?;
        if profile(&db, id)?.is_some() {
            return self.store.check_integrity(id);
        }

        // Publish the account marker only after creating its complete, unique
        // set of databases. No connection is active until set_account succeeds.
        let token = Uuid::new_v4();
        for records in [
            &[Record::Organization, Record::Preferences][..],
            &[Record::Journal],
            &[Record::Summary],
            &[Record::Assessment],
            &[Record::Pacing],
        ] {
            initialize(&self.store.path(token, records[0]), id, token, records)?;
        }
        let tx = db.transaction().checked()?;
        tx.execute(
            "INSERT INTO profiles VALUES(?1, ?2)",
            params![id, token.to_string()],
        )
        .checked()?;
        tx.execute("INSERT INTO permissions VALUES(?1, 0, 0)", [id])
            .checked()?;
        tx.commit().checked()?;
        Ok(())
    }

    /// Call only after verifying the destination account and handling the
    /// previous OS registration. An identity change invalidates both opt-ins.
    pub fn set_account(&self, account: Option<&str>) -> Result<()> {
        if let Some(id) = account {
            self.store.check_integrity(id)?;
        }
        let mut db = self.store.device(true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        let old: Option<String> = tx
            .query_row("SELECT active FROM session WHERE id=1", [], |r| r.get(0))
            .checked()?;
        if old.as_deref() != account {
            tx.execute_batch("DELETE FROM schedule").checked()?;
            tx.execute(
                "UPDATE permissions SET enabled=0, revision=revision+1 WHERE account=?1 OR account=?2",
                params![old, account],
            ).checked()?;
            tx.execute("UPDATE session SET active=?1 WHERE id=1", [account])
                .checked()?;
        }
        tx.commit().checked()?;
        Ok(())
    }

    pub fn write<T: Serialize + ?Sized>(&self, id: &str, record: Record, value: &T) -> Result<()> {
        let token = self.store.token(id)?;
        let path = self.store.path(token, record);
        let data = serde_json::to_vec(value).map_err(|_| "Could not encode the desktop record.")?;
        let existing = || -> Result<_> {
            let db = private::open(&path, true)?;
            let previous = payload(&db, id, token, record)?;
            Ok((db, previous))
        };
        let (db, previous) = match existing() {
            Err(why) if record.disposable() && why == RECOVERY => {
                private::ensure_dir(&self.store.cache)?;
                private::remove_cache(&path)?;
                (initialize(&path, id, token, &[record])?, None)
            }
            result => result?,
        };
        if previous.as_deref() != Some(&data) {
            let digest = checksum(id, token, record, Some(&data));
            if record == Record::Usage && previous.is_none() {
                db.execute(
                    "INSERT INTO records(name,data,checksum) VALUES(?1,?2,?3)",
                    params![record.name(), data, digest],
                )
                .checked()?;
                return Ok(());
            }
            let changed = db
                .execute(
                    "UPDATE records SET data=?1, checksum=?2 WHERE name=?3",
                    params![data, digest, record.name()],
                )
                .checked()?;
            if changed != 1 {
                return Err(RECOVERY.into());
            }
        }
        Ok(())
    }

    #[cfg(test)]
    fn grant(&self, id: &str) -> Result<Policy> {
        self.grant_if_current(id, self.store.policy(id)?.revision)
    }

    pub fn grant_if_current(&self, id: &str, expected_revision: u64) -> Result<Policy> {
        self.store.check_integrity(id)?;
        self.store.update_policy(id, Some(expected_revision))
    }

    /// Compare the revision captured *before* the run to the current grant,
    /// serializing withdrawal with the final handoff to the transport. Never
    /// wait for a remote response inside this closure.
    pub fn with_permission<T>(
        &self,
        id: &str,
        revision: u64,
        dispatch: impl FnOnce() -> T,
    ) -> Result<T> {
        self.store.check_integrity(id)?;
        let mut db = self.store.device(true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        require_active(&tx, id)?;
        let current = policy(&tx, id)?;
        if !current.enabled || current.revision != revision {
            return Err(PERMISSION.into());
        }
        let sent = dispatch();
        drop(tx);
        Ok(sent)
    }

    #[cfg(test)]
    fn clear_downloads(&self) -> Result<()> {
        self.clear_reviewed(self.store.download_bytes()?, std::time::Instant::now())
    }
}
