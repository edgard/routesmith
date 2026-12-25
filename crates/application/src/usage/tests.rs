use super::*;
use crate::Desktop;
use std::{env, fs, process::Command};
use uuid::Uuid;

const CHILD: &str = "ROUTESMITH_USAGE_CRASH_TEST";
const ACCOUNT: &str = "7192";

fn owner() -> Desktop {
    let app = Desktop::open().unwrap();
    let writer = app.store.writer().unwrap();
    writer.bootstrap(ACCOUNT).unwrap();
    writer.set_account(Some(ACCOUNT)).unwrap();
    drop(writer);
    app
}

fn run() -> Run {
    Run {
        id: Uuid::new_v4().to_string(),
        source: "Daily".into(),
        at: chrono::Utc::now().timestamp_millis(),
        cost: Some(0.),
        ..Default::default()
    }
}

#[test]
fn pricing_evidence_survives_recovery_and_older_checkpoints_remain_readable() {
    let app = owner();
    let writer = app.store.writer().unwrap();
    let mut usage = run();
    usage.requests = 2;
    usage.cost = None;
    usage.partial_cost = Some(0.1);
    usage.missing_rates = true;
    record(&writer, ACCOUNT, &usage, false).unwrap();
    let checkpoint = load(&app.store, ACCOUNT).unwrap().unwrap();
    let mut legacy = serde_json::to_value(&checkpoint).unwrap();
    legacy.as_object_mut().unwrap().remove("missing_rates");
    assert!(
        !serde_json::from_value::<Checkpoint>(legacy)
            .unwrap()
            .missing_rates
    );
    let projected = checkpoint.project("interrupted");
    assert!(projected.missing_rates);
    assert_eq!((projected.cost, projected.partial_cost), (None, Some(0.1)));
}

#[test]
fn matching_lease_only_and_unreadable_owner() {
    let app = owner();
    let observer = app.reopen();
    let writer = app.store.writer().unwrap();
    let usage = run();
    let lease = writer.job_lease(ACCOUNT, &usage.id).unwrap();
    record(&writer, ACCOUNT, &usage, true).unwrap();
    let status = || {
        observer.snapshot().unwrap().unwrap().history[0]
            .status
            .clone()
    };
    assert_eq!(status(), "active");
    drop(lease);
    drop(writer);
    let replacement = app.store.writer().unwrap();
    let _other = replacement.job_lease(ACCOUNT, &run().id).unwrap();
    assert_eq!(status(), "interrupted");
    let mut invalid = run();
    invalid.id = "invalid-lease-identity".into();
    record(&replacement, ACCOUNT, &invalid, true).unwrap();
    assert_eq!(status(), "unknown");
    assert!(reconcile(&app.store, &replacement, ACCOUNT).is_err());
}

fn child(stage: usize, nonce: &str) {
    let root = env::current_dir().unwrap();
    let marker = root.join("usage-challenge");
    assert_eq!(fs::read_to_string(&marker).unwrap(), nonce);
    fs::remove_file(marker).unwrap();
    let store = Store::at(root.join("Data"), root.join("Cache")).unwrap();
    let writer = store.writer().unwrap();
    let mut usage = run();
    let _lease = writer.job_lease(ACCOUNT, &usage.id).unwrap();
    let crash = |n| {
        if stage == n {
            std::process::exit(81)
        }
    };
    for i in 0..2 {
        crash(4 * i);
        record(&writer, ACCOUNT, &usage, true).unwrap();
        crash(4 * i + 1);
        usage.requests += 1;
        usage.input_tokens += 10;
        usage.output_tokens += 2;
        usage.cost = Some(usage.requests as f64 * 0.25);
        crash(4 * i + 2);
        record(&writer, ACCOUNT, &usage, false).unwrap();
        crash(4 * i + 3);
    }
    usage.status = "completed".into();
    crash(8);
    writer.write(ACCOUNT, Record::Summary, &[usage]).unwrap();
    crash(9);
    crash(10);
    retire(&writer, ACCOUNT).unwrap();
    crash(11);
}

#[test]
fn crash_boundaries() {
    if let Ok(value) = env::var(CHILD) {
        let (stage, nonce) = value.split_once(':').unwrap();
        return child(stage.parse().unwrap(), nonce);
    }
    for stage in 0..12 {
        let app = owner();
        let root = app.store.data_dir().parent().unwrap().to_path_buf();
        let nonce = Uuid::new_v4().to_string();
        fs::write(root.join("usage-challenge"), &nonce).unwrap();
        let output = Command::new(env::current_exe().unwrap())
            .args(["--exact", "usage::tests::crash_boundaries", "--nocapture"])
            .current_dir(root)
            .env(CHILD, format!("{stage}:{nonce}"))
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(81),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let observer = app.reopen();
        let stamp = app.stamp().unwrap();
        let snapshot = observer.snapshot().unwrap().unwrap();
        assert_eq!(stamp, app.stamp().unwrap());
        if stage == 0 {
            assert!(snapshot.history.is_empty());
            continue;
        }
        let [row] = snapshot.history.as_slice() else {
            panic!("stage {stage}")
        };
        let count = if stage < 3 {
            0
        } else if stage < 7 {
            1
        } else {
            2
        };
        assert_eq!(
            (row.requests, row.input_tokens, row.output_tokens),
            (count, count as u64 * 10, count as u64 * 2)
        );
        assert_eq!(row.uncertain_request, matches!(stage, 1 | 2 | 5 | 6));
        assert_eq!(
            row.cost,
            (!row.uncertain_request).then_some(count as f64 * 0.25)
        );
        assert_eq!(
            row.status,
            if stage >= 9 {
                "completed"
            } else {
                "interrupted"
            }
        );
        assert!(row.changes.is_empty());
        let writer = app.store.writer().unwrap();
        for _ in 0..2 {
            reconcile(&app.store, &writer, ACCOUNT).unwrap();
        }
        assert!(load(&app.store, ACCOUNT).unwrap().is_none());
        let after = observer.snapshot().unwrap().unwrap();
        assert_eq!(after.history.len(), 1);
        assert_eq!(after.history[0].id, row.id);
        assert_eq!(after.history[0].requests, count);
        assert_eq!(after.history[0].uncertain_request, row.uncertain_request);
    }
}
