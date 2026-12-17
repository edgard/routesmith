//! Registry for the private worker. OS adapters must install the revision, verify
//! it, and only then activate it. Date claims belong to the OS user forever,
//! independent of accounts, scheduling changes and daylight savings transitions.
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{RECOVERY, Result, SqlResult, Store, Writer, require_active};

const INVALID: &str = "The schedule has changed. Check its registration in Automation.";

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Schedule {
    pub account: String,
    pub revision: String,
    pub minute: u16,
    pub enabled: bool,
    #[serde(skip)]
    pub prepared: bool,
    #[serde(skip)]
    pub worker: Option<String>,
}

struct Binding {
    registration: Schedule,
    first_date: Option<NaiveDate>,
    profile: Vec<u8>,
}

impl Binding {
    fn load(db: &Connection) -> Result<Option<Self>> {
        let binding = db
            .query_row(
                "SELECT account, revision, minute, first_date, profile, worker, prepared FROM schedule WHERE id=1",
                [],
                |row| {
                    let first_date: Option<String> = row.get(3)?;
                    Ok((
                        Schedule {
                            account: row.get(0)?,
                            revision: row.get(1)?,
                            minute: row.get(2)?,
                            enabled: first_date.is_some(),
                            worker: row.get(5)?,
                            prepared:row.get(6)?,
                        },
                        first_date,
                        row.get::<_, Vec<u8>>(4)?,
                    ))
                },
            )
            .optional()
            .checked()?;
        let Some((registration, first_date, profile)) = binding else {
            return Ok(None);
        };
        if registration.enabled || registration.prepared {
            require_active(db, &registration.account)?;
        } else {
            super::profile(db, &registration.account)?.ok_or(RECOVERY)?;
        }
        Uuid::parse_str(&registration.revision).map_err(|_| RECOVERY)?;
        if registration.minute >= 1440 || profile.len() != 32 {
            return Err(RECOVERY.into());
        }
        let first_date = first_date
            .map(|s| s.parse().map_err(|_| RECOVERY))
            .transpose()?;
        Ok(Some(Self {
            registration,
            first_date,
            profile,
        }))
    }

    fn time(&self) -> Result<NaiveTime> {
        NaiveTime::from_num_seconds_from_midnight_opt(u32::from(self.registration.minute) * 60, 0)
            .ok_or_else(|| RECOVERY.into())
    }
}

fn next_after(
    db: &Connection,
    date: NaiveDate,
    now: NaiveDateTime,
    time: NaiveTime,
) -> Result<NaiveDateTime> {
    // A wall-clock minute can disappear at a spring transition. Repeated
    // minutes still share a single date claim at a fall transition.
    next_existing(db, date, now, time, |slot| {
        Local.from_local_datetime(&slot).earliest().is_some()
    })
}

fn next_existing(
    db: &Connection,
    mut date: NaiveDate,
    now: NaiveDateTime,
    time: NaiveTime,
    exists: impl Fn(NaiveDateTime) -> bool,
) -> Result<NaiveDateTime> {
    let mut query = db
        .prepare("SELECT EXISTS(SELECT 1 FROM claimed WHERE date=?1)")
        .checked()?;
    loop {
        if date.and_time(time) > now
            && exists(date.and_time(time))
            && !query
                .query_row([date.to_string()], |row| row.get::<_, bool>(0))
                .checked()?
        {
            return Ok(date.and_time(time));
        }
        date = date.succ_opt().ok_or(INVALID)?;
    }
}

#[test]
fn nonexistent_local_minutes_are_not_replayed_after_a_clock_jump() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE claimed(date TEXT PRIMARY KEY);INSERT INTO claimed VALUES('2026-03-30');",
    )
    .unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 3, 29).unwrap();
    let now = date.and_hms_opt(1, 30, 0).unwrap();
    let time = NaiveTime::from_hms_opt(2, 30, 0).unwrap();
    let next = next_existing(&db, date, now, time, |s| s.date() != date).unwrap();
    assert_eq!(
        next,
        NaiveDate::from_ymd_opt(2026, 3, 31).unwrap().and_time(time)
    );
}

impl Store {
    pub fn matches_schedule(&self, revision: &str, profile: &str) -> Result<bool> {
        Ok(Binding::load(&self.device(false)?)?.is_some_and(|b| {
            b.registration.revision == revision
                && b.profile.as_slice() == Sha256::digest(profile).as_slice()
        }))
    }

    pub fn scheduled_result(&self, id: &str) -> Result<Option<String>> {
        let db = self.device(false)?;
        require_active(&db, id)?;
        db.query_row(
            "SELECT message FROM scheduled_results WHERE account=?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .checked()
    }

    pub fn schedule(&self) -> Result<Option<Schedule>> {
        if self.uninitialized()? {
            return Ok(None);
        }
        Ok(Binding::load(&self.device(false)?)?.map(|binding| binding.registration))
    }

    pub fn next_run(&self, now: NaiveDateTime) -> Result<Option<NaiveDateTime>> {
        if self.uninitialized()? {
            return Ok(None);
        }
        let db = self.device(false)?;
        let Some(binding) = Binding::load(&db)? else {
            return Ok(None);
        };
        let Some(first) = binding.first_date else {
            return Ok(None);
        };
        next_after(&db, first.max(now.date()), now, binding.time()?).map(Some)
    }
}

impl Writer<'_> {
    /// Keep a disabled revision until OS cleanup is verified. No active
    /// account remains accessible after a partially completed disconnect.
    pub fn begin_disconnect(&self, id: &str) -> Result<()> {
        let mut db = self.store.device(true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        require_active(&tx, id)?;
        if tx
            .execute(
                "UPDATE permissions SET enabled=0,revision=revision+1 WHERE account=?1",
                [id],
            )
            .checked()?
            != 1
        {
            return Err(RECOVERY.into());
        }
        tx.execute_batch("UPDATE schedule SET first_date=NULL,prepared=0;UPDATE session SET active=NULL WHERE id=1;").checked()?;
        tx.commit().checked()
    }

    pub fn scheduled_result(&self, id: &str, message: &str) -> Result<()> {
        let db = self.store.device(true)?;
        require_active(&db, id)?;
        db.execute(
            "INSERT OR REPLACE INTO scheduled_results VALUES(?1,?2)",
            [id, message],
        )
        .checked()?;
        Ok(())
    }

    /// Keep the exact revision locally for verifying a cleanup retry, but
    /// invalidate it before touching any OS registration.
    pub fn suspend_schedule(&self) -> Result<()> {
        self.store
            .device(true)?
            .execute("UPDATE schedule SET first_date=NULL,prepared=0", [])
            .checked()?;
        Ok(())
    }

    /// Retire locally *before* asking the OS to unregister an old job. A late
    /// callback cannot use a new account even if removal failed.
    pub fn retire_schedule(&self) -> Result<()> {
        self.store
            .device(true)?
            .execute("DELETE FROM schedule", [])
            .checked()?;
        Ok(())
    }

    /// The caller defines a stable, secret-free profile for the effective
    /// service destinations, models and location permissions. The OS receives
    /// only the new random revision.
    pub fn prepare_schedule(&self, id: &str, profile: &str, minute: u16) -> Result<Schedule> {
        if minute >= 1440 || profile.trim().is_empty() {
            return Err(INVALID.into());
        }
        self.store.check_integrity(id)?;
        let db = self.store.device(true)?;
        require_active(&db, id)?;
        let revision = Uuid::new_v4().to_string();
        db.execute(
            "INSERT OR REPLACE INTO schedule VALUES(1, ?1, ?2, ?3, ?4, NULL,NULL,1)",
            params![id, revision, Sha256::digest(profile).as_slice(), minute],
        )
        .checked()?;
        Ok(Schedule {
            account: id.to_owned(),
            revision,
            minute,
            enabled: false,
            worker: None,
            prepared: true,
        })
    }

    pub fn bind_worker(&self, revision: &str, path: &str) -> Result<()> {
        if !std::path::Path::new(path).is_absolute() || path.chars().any(char::is_control) {
            return Err(INVALID.into());
        }
        let changed = self
            .store
            .device(true)?
            .execute(
                "UPDATE schedule SET worker=?1 WHERE revision=?2 AND prepared=1 AND worker IS NULL",
                params![path, revision],
            )
            .checked()?;
        if changed != 1 {
            return Err(INVALID.into());
        }
        Ok(())
    }

    /// Call after verifying the installed registration. A passed time or
    /// previously claimed day cannot become due through editing a schedule.
    pub fn activate_schedule(&self, revision: &str, now: NaiveDateTime) -> Result<()> {
        let db = self.store.device(true)?;
        let binding = Binding::load(&db)?.ok_or(INVALID)?;
        if binding.registration.revision != revision || binding.registration.enabled {
            return Err(INVALID.into());
        }
        let earliest = next_after(&db, now.date(), now, binding.time()?)?;
        let rows = db.execute(
            "UPDATE schedule SET first_date=?1, prepared=0 WHERE id=1 AND revision=?2 AND first_date IS NULL AND prepared=1",
            params![earliest.date().to_string(), revision],
        ).checked()?;
        if rows != 1 {
            return Err(INVALID.into());
        }
        Ok(())
    }

    /// Must succeed before contacting any provider. A crash after commit still
    /// consumes today's slot. A stale invocation never consumes a different one.
    pub fn claim_schedule(
        &self,
        revision: &str,
        profile: &str,
        now: NaiveDateTime,
    ) -> Result<bool> {
        let mut db = self.store.device(true)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .checked()?;
        let Some(binding) = Binding::load(&tx)? else {
            return Ok(false);
        };
        let Some(first_date) = binding.first_date else {
            return Ok(false);
        };
        if binding.registration.revision != revision
            || binding.profile.as_slice() != Sha256::digest(profile).as_slice()
            || first_date > now.date()
            || now.time().num_seconds_from_midnight() / 60 != u32::from(binding.registration.minute)
        {
            return Ok(false);
        }
        self.store.check_integrity(&binding.registration.account)?;
        let claimed = tx
            .execute(
                "INSERT OR IGNORE INTO claimed(date) VALUES(?1)",
                [now.date().to_string()],
            )
            .checked()?;
        tx.commit().checked()?;
        Ok(claimed == 1)
    }
}
