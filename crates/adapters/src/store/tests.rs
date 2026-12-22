use super::*;
use chrono::{NaiveDate, NaiveDateTime, Timelike};
use serde_json::{Value, json};
use tempfile::TempDir;

const RIDER: &str = "1257";
const OTHER: &str = "8091";
const SERVICE: &str = "model A at example.org";

fn setup() -> (TempDir, Store) {
    let dir = TempDir::new().unwrap();
    let store = Store::at(dir.path().join("Data"), dir.path().join("Cache")).unwrap();
    (dir, store)
}

fn connect(store: &Store, id: &str) {
    let writer = store.writer().unwrap();
    writer.bootstrap(id).unwrap();
    writer.set_account(Some(id)).unwrap();
}

fn path(store: &Store, id: &str, record: Record) -> PathBuf {
    store.path(store.token(id).unwrap(), record)
}

#[test]
fn fresh_inspection_is_side_effect_free_and_never_looks_outside_roots() {
    let (dir, store) = setup();
    let sibling = dir.path().join("Unrelated");
    fs::create_dir(&sibling).unwrap();
    fs::write(sibling.join("device.sqlite"), b"not ours").unwrap();
    assert_eq!(store.read_account().unwrap(), None);
    assert_eq!(store.schedule().unwrap(), None);
    assert_eq!(store.download_bytes().unwrap(), 0);
    assert!(!store.data_dir().exists());
    assert!(!store.cache_dir().exists());
    connect(&store, RIDER);
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    for record in DURABLE.into_iter().chain([Record::Downloads]) {
        assert_eq!(store.read::<Value>(RIDER, record).unwrap(), None);
    }
    assert!(!store.cache_dir().exists());
    assert!(!store.policy(RIDER).unwrap().enabled);
    assert!(store.writer().unwrap().bootstrap("../Unrelated").is_err());
    assert_eq!(
        fs::read(sibling.join("device.sqlite")).unwrap(),
        b"not ours"
    );
}

#[test]
fn account_order_ownership_and_grants_are_isolated_across_restarts() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let organization = json!({"91":{"favorite": true, "tag":"Forest"}});
    let journal = json!({"pending":[12],"protected":[78]});
    let revision = {
        let w = store.writer().unwrap();
        w.write(RIDER, Record::Organization, &organization).unwrap();
        w.write(RIDER, Record::Journal, &journal).unwrap();
        w.grant(RIDER).unwrap().revision
    };
    let other = Store::at(store.data.clone(), store.cache.clone()).unwrap();
    connect(&other, OTHER);
    assert!(
        other
            .read::<Value>(OTHER, Record::Organization)
            .unwrap()
            .is_none()
    );
    assert!(!other.policy(OTHER).unwrap().enabled);
    let writer = other.writer().unwrap();
    assert!(writer.grant(RIDER).is_err());
    assert!(
        writer
            .with_permission(RIDER, revision, || panic!("stale grant"))
            .is_err()
    );
    writer
        .write(
            OTHER,
            Record::Organization,
            &json!({"91":{"favorite":false}}),
        )
        .unwrap();
    writer.set_account(None).unwrap();
    assert_eq!(store.read_account().unwrap(), None);
    writer.set_account(Some(RIDER)).unwrap();
    assert_eq!(
        store.read::<Value>(RIDER, Record::Organization).unwrap(),
        Some(organization)
    );
    assert_eq!(
        store.read::<Value>(RIDER, Record::Journal).unwrap(),
        Some(journal)
    );
    assert!(!store.policy(RIDER).unwrap().enabled);
    assert!(store.policy(RIDER).unwrap().revision > revision);
}

#[test]
fn missing_corrupt_or_swapped_journal_is_never_reinitialized() {
    for case in ["deleted", "broken", "swapped", "missing row", "damaged row"] {
        let (_dir, store) = setup();
        connect(&store, OTHER);
        connect(&store, RIDER);
        let writer = store.writer().unwrap();
        let rev = writer.grant(RIDER).unwrap().revision;
        let journal = path(&store, RIDER, Record::Journal);
        match case {
            "deleted" => fs::remove_file(&journal).unwrap(),
            "broken" => fs::write(&journal, b"not SQLite").unwrap(),
            "swapped" => {
                fs::copy(path(&store, OTHER, Record::Journal), &journal).unwrap();
            }
            "missing row" => private::open(&journal, true)
                .unwrap()
                .execute_batch("DELETE FROM records")
                .unwrap(),
            _ => private::open(&journal, true)
                .unwrap()
                .execute_batch("UPDATE records SET data=X'7B7D'")
                .unwrap(),
        }
        let bytes = fs::read(&journal).ok();
        assert!(store.check_integrity(RIDER).is_err());
        assert!(writer.bootstrap(RIDER).is_err());
        assert!(writer.write(RIDER, Record::Journal, "replacement").is_err());
        assert!(
            writer
                .with_permission(RIDER, rev, || panic!("would send"))
                .is_err()
        );
        assert_eq!(fs::read(&journal).ok(), bytes);
        assert!(!store.revoke(RIDER).unwrap().enabled);
    }
}

fn interrupt_sqlite(dir: &TempDir, action: &str) {
    let nonce = Uuid::new_v4().to_string();
    fs::write(dir.path().join("sqlite-test"), &nonce).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "store::tests::sqlite_crash_probe", "--nocapture"])
        .env("ROUTESMITH_PROBE_ROOT", dir.path())
        .env("ROUTESMITH_SQLITE_TEST", nonce)
        .env("ROUTESMITH_TEST_ACTION", action)
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(42), "{child:?}");
}

#[test]
fn sqlite_crash_probe() {
    let Ok(nonce) = std::env::var("ROUTESMITH_SQLITE_TEST") else {
        return;
    };
    let root = PathBuf::from(std::env::var_os("ROUTESMITH_PROBE_ROOT").unwrap());
    assert_eq!(fs::read_to_string(root.join("sqlite-test")).unwrap(), nonce);
    let store = Store::at(root.join("Data"), root.join("Cache")).unwrap();
    private::ensure_dir(&store.data).unwrap();
    let _lock = private::lock(&store.data.join(LOCK)).unwrap();
    let (db, change) = match std::env::var("ROUTESMITH_TEST_ACTION").unwrap().as_str() {
        "stage" => (
            private::create(&store.data.join(STAGING)).unwrap(),
            "CREATE TABLE session(id INTEGER)",
        ),
        "catalog" => (store.device(true).unwrap(), "DELETE FROM session"),
        "account" => (
            private::open(&path(&store, RIDER, Record::Organization), true).unwrap(),
            "DELETE FROM records",
        ),
        _ => panic!("unexpected probe"),
    };
    // Force dirty pages to disk, then exit without closing the transaction.
    db.execute_batch("PRAGMA cache_size=4; BEGIN IMMEDIATE;")
        .unwrap();
    db.execute_batch(change).unwrap();
    db.execute_batch("CREATE TABLE spill(data BLOB); INSERT INTO spill VALUES(zeroblob(524288));")
        .unwrap();
    std::process::exit(42);
}

#[test]
fn first_launch_retries_an_interrupted_unpublished_catalog() {
    let (dir, store) = setup();
    interrupt_sqlite(&dir, "stage");
    assert!(!store.data.join(DEVICE).exists());
    assert!(store.data.join(STAGING).is_file());
    assert!(store.read_account().unwrap().is_none());
    connect(&store, RIDER);
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    assert!(private::parts(&store.data.join(STAGING)).all(|p| !p.exists()));
}

#[test]
fn hot_journals_recover_under_writer_exclusion_then_reopen_read_only() {
    let (dir, store) = setup();
    connect(&store, RIDER);
    store
        .writer()
        .unwrap()
        .write(RIDER, Record::Organization, "saved")
        .unwrap();
    interrupt_sqlite(&dir, "catalog");
    let db = store.data.join(DEVICE);
    assert!(private::open(&db, false).is_err());
    let competing = private::lock(&store.data.join(LOCK)).unwrap();
    assert_eq!(store.read_account().unwrap_err(), private::BUSY);
    drop(competing);
    assert_eq!(store.read_account().unwrap().as_deref(), Some(RIDER));
    assert!(store.device(false).unwrap().is_readonly("main").unwrap());

    interrupt_sqlite(&dir, "account");
    assert!(private::open(&path(&store, RIDER, Record::Organization), false).is_err());
    let _writer = store.writer().unwrap();
    assert_eq!(
        store
            .read::<String>(RIDER, Record::Organization)
            .unwrap()
            .as_deref(),
        Some("saved")
    );
    store.check_integrity(RIDER).unwrap();
}

#[test]
fn lost_catalog_does_not_create_new_profile_over_existing_records() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    fs::remove_file(store.data.join(DEVICE)).unwrap();
    assert!(store.read_account().is_err());
    assert!(store.writer().is_err());
    assert!(!store.data.join(DEVICE).exists());
}

#[test]
fn disposable_cache_can_be_lost_damaged_rebuilt_and_cleared_across_accounts() {
    let (_dir, store) = setup();
    let stable = json!({"pacing": 34, "undo": 17, "favorite": [8]});
    for id in [OTHER, RIDER] {
        connect(&store, id);
        let writer = store.writer().unwrap();
        for record in DURABLE {
            writer.write(id, record, &stable).unwrap();
        }
        writer.write(id, Record::Downloads, "track").unwrap();
        writer.write(id, Record::Evidence, "map evidence").unwrap();
    }
    let writer = store.writer().unwrap();
    let grant = writer.grant(RIDER).unwrap();
    let original_bytes = store.download_bytes().unwrap();
    let one_db = path(&store, RIDER, Record::Downloads);
    assert!(original_bytes > fs::metadata(&one_db).unwrap().len());
    fs::write(&one_db, b"broken inventory").unwrap();
    assert_eq!(store.read::<Value>(RIDER, Record::Downloads).unwrap(), None);
    assert_eq!(fs::read(&one_db).unwrap(), b"broken inventory");
    writer.bootstrap(RIDER).unwrap();
    writer.write(RIDER, Record::Downloads, "recovered").unwrap();
    assert_eq!(
        store
            .read::<String>(RIDER, Record::Downloads)
            .unwrap()
            .unwrap(),
        "recovered"
    );
    let keep = [
        "map.mbtiles",
        "route.gpx",
        "backup.json",
        "other.downloads.sqlite",
    ];
    for name in keep {
        fs::write(store.cache.join(name), name).unwrap();
    }
    writer.clear_downloads().unwrap();
    assert_eq!(store.download_bytes().unwrap(), 0);
    assert_eq!(store.policy(RIDER).unwrap(), grant);
    for id in [RIDER, OTHER] {
        assert!(
            store
                .read::<String>(id, Record::Evidence)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .read::<Value>(id, Record::Downloads)
                .unwrap()
                .is_none()
        );
        for record in DURABLE {
            assert_eq!(store.read::<Value>(id, record).unwrap().unwrap(), stable);
        }
    }
    for name in keep {
        assert_eq!(fs::read_to_string(store.cache.join(name)).unwrap(), name);
    }
    writer.write(RIDER, Record::Downloads, "refetched").unwrap();
    assert!(store.download_bytes().unwrap() > 0);
}

#[cfg(unix)]
#[test]
fn a_duplicate_descriptor_cannot_extend_a_writer_lease() {
    let (_dir, store) = setup();
    let writer = store.writer().unwrap();
    // Model a descriptor inherited between fork and exec by a concurrent spawn.
    let inherited = writer._lock.0.try_clone().unwrap();
    assert_eq!(store.writer().err().as_deref(), Some(private::BUSY));
    drop(writer);
    let next = store.writer().unwrap();
    drop(inherited);
    assert_eq!(store.writer().err().as_deref(), Some(private::BUSY));
    drop(next);
    assert!(store.writer().is_ok());
}

#[test]
fn withdrawal_during_an_active_job_never_authorizes_a_second_removal() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let writer = store.writer().unwrap();
    let original = writer.grant(RIDER).unwrap();
    let mut dispatched = 0;
    writer
        .with_permission(RIDER, original.revision, || dispatched += 1)
        .unwrap();
    let off = std::thread::scope(|s| s.spawn(|| store.revoke(RIDER).unwrap()).join().unwrap());
    assert!(!off.enabled && off.revision > original.revision);
    assert!(writer.grant_if_current(RIDER, original.revision).is_err());
    assert_eq!(store.policy(RIDER).unwrap(), off);
    assert!(
        writer
            .with_permission(RIDER, original.revision, || dispatched += 1)
            .is_err()
    );
    let fresh = writer.grant(RIDER).unwrap();
    assert!(fresh.enabled && fresh.revision > off.revision);
    assert!(
        writer
            .with_permission(RIDER, original.revision, || dispatched += 1)
            .is_err()
    );
    assert!(
        writer
            .with_permission(RIDER, off.revision, || dispatched += 1)
            .is_err()
    );
    assert_eq!(dispatched, 1);
}

#[test]
fn conflicting_worker_does_not_modify_inspected_records() {
    let (dir, store) = setup();
    connect(&store, RIDER);
    let writer = store.writer().unwrap();
    writer
        .write(RIDER, Record::Journal, &json!({"pending":1}))
        .unwrap();
    let journal = path(&store, RIDER, Record::Journal);
    let mtime = || fs::metadata(&journal).unwrap().modified().unwrap();
    let before = mtime();
    let competing = Store::at(store.data.clone(), store.cache.clone()).unwrap();
    assert_eq!(competing.writer().err().as_deref(), Some(private::BUSY));
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "store::tests::worker_probe", "--nocapture"])
        .env("ROUTESMITH_PROBE_ROOT", dir.path())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(String::from_utf8_lossy(&child.stdout).contains("writer was busy"));
    writer
        .write(RIDER, Record::Journal, &json!({"pending":1}))
        .unwrap();
    assert_eq!(before, mtime());
    drop(writer);
    assert!(competing.writer().is_ok());
}

#[test]
fn worker_probe() {
    let Some(root) = std::env::var_os("ROUTESMITH_PROBE_ROOT").map(PathBuf::from) else {
        return;
    };
    let store = Store::at(root.join("Data"), root.join("Cache")).unwrap();
    assert_eq!(store.writer().err().as_deref(), Some(private::BUSY));
    let record: Value = store.read(RIDER, Record::Journal).unwrap().unwrap();
    assert_eq!(record["pending"], 1);
    println!("writer was busy");
}

fn event(sequence: u64) -> Value {
    json!({"account": RIDER, "job":"daily", "phase":"Analysis", "sequence": sequence})
}

#[test]
fn idle_progress_polls_never_initialize_storage_or_create_signals() {
    let (_dir, store) = setup();
    for initialized in [false, true] {
        if initialized {
            connect(&store, RIDER);
        }
        assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), None);
        assert!(store.publish_progress(RIDER, &event(0)).is_err());
        assert!(store.stop_job(RIDER, "daily").is_err());
        assert!(!store.stopped(RIDER, "daily"));
        assert_eq!(store.data.exists(), initialized);
        assert!(!store.cache.exists());
        assert!(!store.data.join("progress.sqlite").exists());
    }
}

#[test]
fn incomplete_progress_is_ignored_until_writer_repairs_it_and_idle_writers_leave_it_alone() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let path = store.data.join("progress.sqlite");
    drop(private::create(&path).unwrap());
    for incomplete in [true, false] {
        if !incomplete {
            fs::write(&path, b"incomplete progress").unwrap();
        }
        let before = fs::read(&path).unwrap();
        assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), None);
        assert!(store.stop_job(RIDER, "daily").is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let writer = store.writer().unwrap();
        store.publish_progress(RIDER, &event(0)).unwrap();
        assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), Some(event(0)));
        drop(writer);
        let mtime = || fs::metadata(&path).unwrap().modified().unwrap();
        let before = mtime();
        drop(store.writer().unwrap());
        assert_eq!(mtime(), before);
    }
}

#[test]
fn live_progress_is_scoped_monotonic_and_reuses_one_file() {
    let (_dir, store) = setup();
    connect(&store, OTHER);
    connect(&store, RIDER);
    let remote = Store::at(store.data.clone(), store.cache.clone()).unwrap();
    let count = || fs::read_dir(&store.data).unwrap().count();
    let initial = count();
    let writer = store.writer().unwrap();
    let mut invalid = event(0);
    invalid["account"] = json!(OTHER);
    assert!(store.publish_progress(RIDER, &invalid).is_err());
    assert!(store.publish_progress(OTHER, &invalid).is_err());
    assert!(remote.publish_progress(RIDER, &event(0)).is_err());
    store.clone().publish_progress(RIDER, &event(1)).unwrap();
    assert_eq!(remote.job_progress::<Value>(RIDER).unwrap(), Some(event(1)));
    assert_eq!(remote.job_progress::<Value>(OTHER).unwrap(), None);
    assert!(remote.stop_job(OTHER, "daily").is_err());
    assert!(remote.stop_job(RIDER, "manual").is_err());
    assert!(!store.stopped(RIDER, "daily"));
    remote.stop_job(RIDER, "daily").unwrap();
    for i in 2..100 {
        store.publish_progress(RIDER, &event(i)).unwrap();
        assert!(store.stopped(RIDER, "daily"));
    }
    assert!(store.publish_progress(RIDER, &event(78)).is_err());
    assert_eq!(
        remote.job_progress::<Value>(RIDER).unwrap(),
        Some(event(99))
    );
    assert!(!store.stopped(OTHER, "daily"));
    assert!(!store.stopped(RIDER, "manual"));
    let mut finished = event(100);
    finished["finished"] = json!(true);
    store.publish_progress(RIDER, &finished).unwrap();
    assert!(remote.stop_job(RIDER, "daily").is_err());
    assert!(store.publish_progress(RIDER, &event(101)).is_err());
    assert_eq!(count(), initial + 1);
    drop(writer);
    assert_eq!(remote.job_progress::<Value>(RIDER).unwrap(), None);
    assert!(!store.stopped(RIDER, "daily"));
    let _next = remote.writer().unwrap();
    remote.publish_progress(RIDER, &event(0)).unwrap();
    assert!(!remote.stopped(RIDER, "daily"));
    assert_eq!(count(), initial + 1);
}

#[test]
fn process_can_stop_another_writer_and_a_crash_leaves_no_live_job() {
    let (dir, store) = setup();
    connect(&store, RIDER);
    let nonce = Uuid::new_v4().to_string();
    fs::write(dir.path().join("progress-test"), &nonce).unwrap();
    let probe = |action| {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::tests::progress_probe", "--nocapture"])
            .env("ROUTESMITH_PROBE_ROOT", dir.path())
            .env("ROUTESMITH_PROGRESS_TEST", &nonce)
            .env("ROUTESMITH_TEST_ACTION", action)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
    };
    let writer = store.writer().unwrap();
    store.publish_progress(RIDER, &event(0)).unwrap();
    probe("stop");
    assert!(store.stopped(RIDER, "daily"));
    drop(writer);
    probe("crash");
    let path = store.data.join("progress.sqlite");
    let before = fs::read(&path).unwrap();
    assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), None);
    assert!(store.stop_job(RIDER, "daily").is_err());
    assert!(!store.stopped(RIDER, "daily"));
    assert_eq!(fs::read(&path).unwrap(), before);
    let _next = store.writer().unwrap();
    assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), None);
    store.publish_progress(RIDER, &event(0)).unwrap();
    assert!(!store.stopped(RIDER, "daily"));
}

#[test]
fn progress_probe() {
    let Ok(nonce) = std::env::var("ROUTESMITH_PROGRESS_TEST") else {
        return;
    };
    let root = PathBuf::from(std::env::var_os("ROUTESMITH_PROBE_ROOT").unwrap());
    assert_eq!(
        fs::read_to_string(root.join("progress-test")).unwrap(),
        nonce
    );
    let store = Store::at(root.join("Data"), root.join("Cache")).unwrap();
    match std::env::var("ROUTESMITH_TEST_ACTION").unwrap().as_str() {
        "stop" => {
            assert_eq!(store.job_progress::<Value>(RIDER).unwrap(), Some(event(0)));
            store.stop_job(RIDER, "daily").unwrap();
        }
        "crash" => {
            let _writer = store.writer().unwrap();
            store.publish_progress(RIDER, &event(4)).unwrap();
            store.stop_job(RIDER, "daily").unwrap();
            // Deliberately skip Writer::drop, leaving a row after the OS releases its lock.
            std::process::exit(0);
        }
        _ => panic!("unexpected probe"),
    }
}

#[cfg(unix)]
#[test]
fn owner_only_files_rollback_sidecars_and_memory_temporaries() {
    use std::os::unix::fs::MetadataExt;
    let (_dir, store) = setup();
    connect(&store, RIDER);
    store
        .writer()
        .unwrap()
        .write(RIDER, Record::Downloads, "sample")
        .unwrap();
    let db = private::open(&path(&store, RIDER, Record::Journal), true).unwrap();
    db.execute_batch("BEGIN IMMEDIATE; DELETE FROM records;")
        .unwrap();
    assert_eq!(
        db.query_row("PRAGMA temp_store", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        2
    );
    let mut found_journal = false;
    for dir in [store.data_dir(), store.cache_dir()] {
        assert_eq!(fs::metadata(dir).unwrap().mode() & 0o777, 0o700);
        for file in fs::read_dir(dir).unwrap() {
            let entry = file.unwrap();
            assert_eq!(entry.metadata().unwrap().mode() & 0o777, 0o600);
            found_journal |= entry.file_name().to_string_lossy().ends_with("-journal");
        }
    }
    assert!(found_journal);
    db.execute_batch("ROLLBACK;").unwrap();
}

#[cfg(unix)]
#[test]
fn cache_redirection_cannot_clear_an_export() {
    use std::os::unix::fs::symlink;
    let (dir, store) = setup();
    connect(&store, RIDER);
    let writer = store.writer().unwrap();
    writer.write(RIDER, Record::Downloads, "track").unwrap();
    let download = path(&store, RIDER, Record::Downloads);
    let export = dir.path().join("my.gpx");
    fs::write(&export, "keep").unwrap();
    fs::remove_file(&download).unwrap();
    symlink(&export, &download).unwrap();
    assert!(writer.clear_downloads().is_err());
    assert!(writer.write(RIDER, Record::Downloads, "overwrite").is_err());
    assert_eq!(fs::read_to_string(export).unwrap(), "keep");
}

fn local(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 10, day)
        .unwrap()
        .and_hms_opt(hour, minute, 30)
        .unwrap()
}

#[test]
fn only_the_verified_due_binding_can_consume_a_slot() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let w = store.writer().unwrap();
    let time = local(25, 8, 0);
    assert!(w.prepare_schedule(RIDER, SERVICE, 1440).is_err());
    let first = w.prepare_schedule(RIDER, SERVICE, 480).unwrap();
    assert!(!w.claim_schedule(&first.revision, SERVICE, time).unwrap());
    assert!(store.next_run(local(25, 7, 30)).unwrap().is_none());
    w.activate_schedule(&first.revision, local(25, 7, 30))
        .unwrap();
    assert_eq!(
        store.next_run(local(25, 7, 30)).unwrap(),
        Some(local(25, 8, 0).with_second(0).unwrap())
    );
    let changed = w.prepare_schedule(RIDER, SERVICE, 480).unwrap();
    assert!(
        w.activate_schedule(&first.revision, local(25, 7, 45))
            .is_err()
    );
    w.activate_schedule(&changed.revision, local(25, 7, 45))
        .unwrap();
    assert!(!w.claim_schedule(&first.revision, SERVICE, time).unwrap());
    assert!(
        !w.claim_schedule(&changed.revision, "new profile", time)
            .unwrap()
    );
    assert!(
        !w.claim_schedule(&changed.revision, SERVICE, local(25, 7, 59))
            .unwrap()
    );
    assert!(
        !w.claim_schedule(&changed.revision, SERVICE, local(25, 8, 1))
            .unwrap()
    );
    assert!(w.claim_schedule(&changed.revision, SERVICE, time).unwrap());
    assert!(!w.claim_schedule(&changed.revision, SERVICE, time).unwrap());
    w.retire_schedule().unwrap();
    assert!(
        !w.claim_schedule(&changed.revision, SERVICE, local(26, 8, 0))
            .unwrap()
    );
}

#[test]
fn daily_claim_survives_worker_exit_clock_repetition_and_rebinding() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let old = {
        let w = store.writer().unwrap();
        let original = w.prepare_schedule(RIDER, SERVICE, 150).unwrap();
        w.activate_schedule(&original.revision, local(23, 3, 0))
            .unwrap();
        assert!(
            !w.claim_schedule(&original.revision, SERVICE, local(23, 2, 30))
                .unwrap()
        );
        // The worker never ran on the 24th. No catch-up is attempted.
        assert!(
            w.claim_schedule(&original.revision, SERVICE, local(25, 2, 30))
                .unwrap()
        );
        original
    };
    let reopened = Store::at(store.data.clone(), store.cache.clone()).unwrap();
    assert!(
        !reopened
            .writer()
            .unwrap()
            .claim_schedule(&old.revision, SERVICE, local(25, 2, 30))
            .unwrap()
    );
    connect(&reopened, OTHER);
    assert!(reopened.schedule().unwrap().is_none());
    let writer = reopened.writer().unwrap();
    let new = writer.prepare_schedule(OTHER, SERVICE, 600).unwrap();
    writer
        .activate_schedule(&new.revision, local(25, 4, 0))
        .unwrap();
    assert_eq!(
        reopened.next_run(local(25, 5, 0)).unwrap(),
        Some(local(26, 10, 0).with_second(0).unwrap())
    );
    assert!(
        !writer
            .claim_schedule(&new.revision, SERVICE, local(25, 10, 0))
            .unwrap()
    );
    assert!(
        !writer
            .claim_schedule(&old.revision, SERVICE, local(26, 10, 0))
            .unwrap()
    );
    assert!(
        writer
            .claim_schedule(&new.revision, SERVICE, local(26, 10, 0))
            .unwrap()
    );
}

#[test]
fn tile_cache_is_private_disposable_and_does_not_change_library_authority() {
    let (_dir, store) = setup();
    connect(&store, RIDER);
    let stamp = store.stamp(RIDER).unwrap();
    let before = store.download_bytes().unwrap();
    let db = store.tile_cache(RIDER).unwrap();
    db.execute("INSERT INTO tiles VALUES(1,0,1,1,x'01')", [])
        .unwrap();
    drop(db);
    assert_eq!(stamp, store.stamp(RIDER).unwrap());
    assert!(store.download_bytes().unwrap() > before);
    connect(&store, OTHER);
    assert!(store.tile_cache(RIDER).is_err());
    let db = store.tile_cache(OTHER).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM tiles", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        0
    );
    drop(db);
    store.writer().unwrap().clear_downloads().unwrap();
    assert_eq!(store.download_bytes().unwrap(), 0);
}
