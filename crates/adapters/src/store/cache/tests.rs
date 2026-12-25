use super::*;
use std::{
    env,
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
};

fn setup() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::at(tmp.path().join("data"), tmp.path().join("cache")).unwrap();
    for id in ["1", "2"] {
        let writer = store.writer().unwrap();
        writer.bootstrap(id).unwrap();
        writer.set_account(Some(id)).unwrap();
        writer.write(id, Record::Downloads, &id).unwrap();
    }
    (tmp, store)
}

#[test]
fn exact_totals_and_partial_failure_across_profiles() {
    let (_tmp, store) = setup();
    let export = store.cache_dir().join("keep.gpx");
    fs::write(&export, "keep").unwrap();
    let initial = store.download_bytes().unwrap();
    drop(store.tile_batch("2").unwrap().open().unwrap());
    let writer = store.writer().unwrap();
    assert_eq!(
        writer.clear_reviewed(initial, Instant::now()).unwrap_err(),
        CHANGED
    );
    let reviewed = store.download_bytes().unwrap();
    assert!(reviewed > initial);
    let mut first = true;
    let reason = writer
        .clear_with(reviewed, Instant::now(), |path| {
            if !first {
                return Err("I/O error".into());
            }
            first = false;
            private::remove_cache(path)
        })
        .unwrap_err();
    let remaining = store.download_bytes().unwrap();
    assert!(remaining > 0 && remaining < reviewed);
    assert!(reason.contains(&format!("{remaining} bytes remain")));
    writer.clear_reviewed(remaining, Instant::now()).unwrap();
    assert_eq!(store.download_bytes().unwrap(), 0);
    assert_eq!(fs::read_to_string(export).unwrap(), "keep");
    for account in ["1", "2"] {
        store.check_integrity(account).unwrap();
    }
}

#[test]
fn cross_process_timeout() {
    const CHILD: &str = "ROUTESMITH_CACHE_TEST_CHILD";
    if let Ok(nonce) = env::var(CHILD) {
        assert_eq!(fs::read_to_string("challenge").unwrap(), nonce);
        let dir = env::current_dir().unwrap();
        let store = Store::at(dir.join("data"), dir.join("cache")).unwrap();
        let _held = store.tile_batch("2").unwrap().open().unwrap();
        println!("\nlocked");
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read_exact(&mut [0]);
        return;
    }
    let (tmp, store) = setup();
    let nonce = Uuid::new_v4().to_string();
    fs::write(tmp.path().join("challenge"), &nonce).unwrap();
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "store::cache::tests::cross_process_timeout",
            "--nocapture",
        ])
        .current_dir(tmp.path())
        .env(CHILD, nonce)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.unwrap() == "locked"));
    let bytes = store.download_bytes().unwrap();
    let start = Instant::now();
    let result = store.writer().unwrap().clear_reviewed(bytes, start);
    let elapsed = start.elapsed();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert_eq!(result.unwrap_err(), BUSY);
    assert!(elapsed >= Duration::from_secs(2) && elapsed < Duration::from_millis(2200));
    assert_eq!(store.download_bytes().unwrap(), bytes);
    store
        .writer()
        .unwrap()
        .clear_reviewed(bytes, Instant::now())
        .unwrap();
    assert_eq!(store.download_bytes().unwrap(), 0);
}
