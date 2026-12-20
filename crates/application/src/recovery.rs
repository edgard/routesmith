//! Engine integration tests compiled only into the synthetic libtest binary.
//! Neither a storage override nor an interruption switch exists in a preview.
use crate::{
    Desktop, Preferences, Scope, Snapshot,
    maintenance::{Field, Intent, Journal, State, changes},
    synthetic::ID,
};
use routesmith_adapters::store::Store;
use routesmith_domain::Route;
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
};

mod authority;
mod process;

type Test = Result<(), Box<dyn std::error::Error>>;

// Keep the simulated provider independent of the application's own SQLite
// checkpoint. Count requests, including rejected ones, at Sandbox::submit.
// Successful responses contain the actual interpreted request, never a copy
// of the desired operation from the journal.
pub(crate) struct Provider(PathBuf);

impl Provider {
    fn path(store: &Store) -> PathBuf {
        store.data_dir().with_file_name("test-provider")
    }

    pub(crate) fn open(store: &Store) -> Option<Self> {
        let path = Self::path(store);
        path.is_dir().then_some(Self(path))
    }

    pub(crate) fn record(&self, method: &str, id: &str) {
        let mut file = OpenOptions::new()
            .append(true)
            .open(self.0.join("requests"))
            .unwrap();
        writeln!(file, "{method} {id}").unwrap();
        file.sync_all().unwrap();
    }

    fn requests(&self) -> String {
        fs::read_to_string(self.0.join("requests")).unwrap()
    }

    fn save(&self, routes: &[Route]) {
        let mut file = File::create(self.0.join("routes")).unwrap();
        serde_json::to_writer(&mut file, routes).unwrap();
        file.sync_all().unwrap();
    }

    pub(crate) fn accepted(&self, routes: &[Route]) {
        self.save(routes);
        if self.0.join("interrupt").exists() {
            std::process::exit(process::ACCEPTED);
        }
    }

    pub(crate) fn readback(&self) -> Result<Vec<Route>, String> {
        if self.0.join("unavailable").exists() {
            return Err("Simulated unavailable readback".into());
        }
        let stale = self.0.join("delayed");
        let path = if stale.exists() {
            stale
        } else {
            self.0.join("routes")
        };
        Ok(serde_json::from_slice(&fs::read(path).unwrap()).unwrap())
    }
}

fn snapshot(app: &Desktop) -> Snapshot {
    let s = app.snapshot().unwrap().unwrap();
    assert!(s.synthetic);
    s
}

fn scope(s: &Snapshot) -> Scope {
    Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    }
}

fn setup() -> (Desktop, Provider) {
    let app = Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    app.refresh(&scope(&snapshot(&app)), |_| {}).unwrap();
    let provider = Provider(Provider::path(&app.store));
    fs::create_dir(&provider.0).unwrap();
    File::create(provider.0.join("requests")).unwrap();
    provider.save(&snapshot(&app).inventory.routes);
    (app, provider)
}

fn configure(app: &Desktop, descriptions: bool) {
    let s = snapshot(app);
    app.preferences(
        &scope(&s),
        Preferences {
            titles: false,
            descriptions,
            stops: false,
            ..s.preferences
        },
    )
    .unwrap();
    let s = snapshot(app);
    assert!(!s.policy.enabled && !s.schedule.enabled && s.history.is_empty());
}

fn assert_opening(app: &Desktop, state: State) -> String {
    let s = snapshot(app);
    assert_eq!(s.account, ID);
    assert_eq!(s.history.len(), 1);
    let run = &s.history[0];
    assert_eq!(run.source, "Full Auto");
    assert_eq!(run.status, "unresolved");
    assert_eq!((run.updated, run.deleted, run.changes.len()), (0, 0, 5));
    assert!(
        run.changes
            .iter()
            .all(|c| c.status == "prepared" && c.field == "description")
    );
    let journal = Journal::load(&app.store, ID).unwrap();
    assert_eq!(journal.ops.len(), 5);
    let mut ids = BTreeSet::from(["1000", "999", "998", "997", "996"]);
    for op in journal.ops.values() {
        assert_eq!(op.run, run.id);
        assert!(ids.remove(op.before.id.as_str()));
        let Intent::Edit {
            desired,
            inverse_of: None,
        } = &op.intent
        else {
            panic!("Expected forward edit")
        };
        assert_eq!(changes(&op.before, desired), [Field::Description].into());
        assert!(op.before_evidence.is_some());
        assert_eq!(
            op.state,
            if op.before.id == "1000" {
                state
            } else {
                State::Prepared
            }
        );
    }
    run.id.clone()
}

fn check_status(app: &Desktop, run: &str, status: &str, updated: usize) {
    for _ in 0..2 {
        let result = app.resolve(&scope(&snapshot(app)), run, false).unwrap();
        assert_eq!(result.id, run);
        assert_eq!(result.status, status);
        assert_eq!((result.updated, result.deleted), (updated, 0));
        let s = snapshot(app);
        assert_eq!(s.history.len(), 1);
        assert_eq!(s.history[0].id, run);
        assert_eq!(s.history[0].changes, result.changes);
        assert_eq!(result.changes.len(), 5);
        for c in &result.changes {
            let expected = match (c.id.as_str(), status) {
                ("1000", "unresolved") => "pending",
                ("1000", "completed") => "applied",
                _ => "skipped",
            };
            assert_eq!(c.field, "description");
            assert_eq!(c.status, expected);
            assert_eq!(c.restorable, expected == "applied");
        }
    }
}

#[test]
fn failed_pending_and_applied_writes_leave_one_recoverable_batch() -> Test {
    for (boundary, stored, updated) in [
        ("Pending", State::Prepared, 0),
        ("Applied", State::Pending, 1),
    ] {
        let (owner, provider) = setup();
        configure(&owner, true);
        let db_path = fs::read_dir(owner.store.data_dir())?
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_string_lossy().ends_with(".journal.sqlite"))
            .unwrap();
        let db = rusqlite::Connection::open(db_path)?;
        db.execute_batch(&format!(
            "CREATE TRIGGER interrupt BEFORE UPDATE ON records
             WHEN EXISTS (SELECT 1 FROM json_each(CAST(NEW.data AS TEXT), '$.ops')
                          WHERE json_extract(value, '$.state') = '{boundary}')
             BEGIN SELECT RAISE(ABORT, 'simulated journal failure'); END;"
        ))?;
        let failed = owner.auto(&scope(&snapshot(&owner)), |_| {})?;
        assert!(failed.message.contains("Check status"));
        db.execute_batch("DROP TRIGGER interrupt")?;
        drop(db);
        installed_reopen(&owner, boundary)?;
        let reopened = owner.reopen();
        let run = assert_opening(&reopened, stored);
        assert_eq!(run, failed.id);
        let requests = "PATCH 1000\n".repeat(updated);
        assert_eq!(provider.requests(), requests);
        check_status(
            &reopened,
            &run,
            if updated == 0 {
                "unchanged"
            } else {
                "completed"
            },
            updated,
        );
        assert_eq!(provider.requests(), requests);
        assert_eq!(snapshot(&reopened).inventory.routes, provider.readback()?);
    }
    Ok(())
}

// Only libtest can lend the interrupted engine's disposable files to the
// installed native app. No application accepts a path or a test-provider switch.
fn installed_reopen(owner: &Desktop, phase: &str) -> Test {
    if std::env::var_os("ROUTESMITH_TEST_NATIVE_REOPEN").is_none() {
        return Ok(());
    }
    let root = owner.store.data_dir().parent().unwrap();
    let home = root.join("shell");
    let data = home.join("Library/Application Support/Routesmith Desktop");
    let cache = home.join("Library/Caches/Routesmith Desktop");
    fs::create_dir_all(data.parent().unwrap())?;
    fs::create_dir_all(cache.parent().unwrap())?;
    fs::rename(owner.store.data_dir(), &data)?;
    fs::rename(owner.store.cache_dir(), &cache)?;
    let result = std::process::Command::new("python3")
        .arg("-B")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../prototypes/gpui/bench/candidate.py"
        ))
        .arg("--handoff")
        .arg(&home)
        .arg(phase)
        .status();
    fs::rename(data, owner.store.data_dir())?;
    fs::rename(cache, owner.store.cache_dir())?;
    assert!(result?.success(), "installed reopen failed at {phase}");
    Ok(())
}
