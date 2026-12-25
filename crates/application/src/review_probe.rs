//! Test-thread-local counters at the synthetic provider and journal boundaries.
//! No environment knobs or production hooks, and no inferred HTTP counts.
use crate::{Desktop, ReviewChoice, Scope, Snapshot};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

#[derive(Default, Debug)]
struct Probe {
    inventories: usize,
    details: usize,
    submissions: usize,
    readbacks: usize,
    journals: usize,
    fail_readback: Option<usize>,
    reject: Option<usize>,
    delay: Duration,
}
thread_local! {static PROBE:RefCell<Probe>=RefCell::default();}
pub fn inventory(readback: bool) -> Result<(), String> {
    PROBE.with_borrow_mut(|p| {
        p.inventories += 1;
        if !p.delay.is_zero() {
            std::thread::sleep(p.delay);
        }
        if readback {
            p.readbacks += 1;
            if p.fail_readback == Some(p.readbacks) {
                return Err("Injected independent readback failure".into());
            }
        }
        Ok(())
    })
}
pub fn journal() {
    PROBE.with_borrow_mut(|p| p.journals += 1);
}
pub fn detail() {
    PROBE.with_borrow_mut(|p| p.details += 1);
}
pub fn reject_submission() -> bool {
    PROBE.with_borrow_mut(|p| {
        p.submissions += 1;
        p.reject == Some(p.submissions)
    })
}
fn state(a: &Desktop) -> Snapshot {
    a.snapshot().unwrap().unwrap()
}
fn scope(s: &Snapshot) -> Scope {
    Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    }
}
fn fixture() -> Desktop {
    let a = Desktop::open_fixture("review-1000").unwrap();
    a.connect(None, String::new(), String::new()).unwrap();
    a.refresh(&scope(&state(&a)), |_| {}).unwrap();
    a.analyze(&scope(&state(&a)), |_| {}).unwrap();
    a
}
fn approve(a: &Desktop, s: &Snapshot, ids: &[usize]) -> String {
    let choices = ids
        .iter()
        .map(|&i| {
            let r = &s.inventory.routes[i];
            ReviewChoice {
                id: r.id.clone(),
                revision: r.revision.clone(),
                proposal: s.suggestions[&r.id].clone(),
                fields: [false, true, false],
                alternate: false,
                personal: None,
            }
        })
        .collect();
    let p = a.prepare_review(scope(s), None, choices).unwrap();
    assert_eq!(
        (p.summary().ready.len(), p.summary().edits),
        (ids.len(), ids.len())
    );
    a.publish_review(p).unwrap().token
}

#[test]
fn review_readback_failure_stops_the_batch_and_reopen_never_replays() {
    let a = fixture();
    let s = state(&a);
    let token = approve(&a, &s, &[0, 1, 2]);
    PROBE.set(Probe {
        fail_readback: Some(2),
        ..Default::default()
    });
    let seen = Cell::new(false);
    let id = a
        .confirm_with_progress(&scope(&s), &token, None, |p| {
            if let Some(c) = p.review {
                assert_eq!(p.total, 3);
                assert_eq!(
                    c.verified + c.skipped + c.failed + c.in_flight + c.waiting + c.unresolved,
                    3
                );
                if c.unresolved == 1 {
                    assert_eq!((c.verified, c.waiting), (1, 1));
                    seen.set(true);
                }
            }
        })
        .unwrap();
    assert!(seen.get());
    let pending = state(&a);
    assert_eq!(pending.history[0].status, "unresolved");
    assert_eq!(pending.history[0].updated, 1);
    let reopened = a.reopen();
    assert!(reopened.confirm(&scope(&s), &token, None).is_err());
    assert!(
        reopened
            .prepare_review(scope(&pending), None, vec![])
            .is_err()
    );
    let resolved = reopened.resolve(&scope(&pending), &id, false).unwrap();
    assert_eq!(resolved.updated, 2);
    assert_eq!(
        resolved
            .changes
            .iter()
            .filter(|c| c.status == "applied")
            .count(),
        2
    );
    assert_eq!(PROBE.take().submissions, 2);
    let after = state(&a);
    assert_eq!(after.history.len(), 2);
    assert_eq!(after.inventory.routes[2], s.inventory.routes[2]);
}

#[test]
fn rejected_rename_skips_dependents_but_preserves_verified_fields() {
    use crate::{Run, mutations};
    let a = fixture();
    let s = state(&a);
    let mut desired = s.inventory.routes[..4].to_vec();
    desired[0].title = "New title".into();
    desired[0].description = "New description".into();
    desired[1].description = "Other description".into();
    desired[3].title = desired[2].title.clone();
    desired[2].title = "Free this name".into();
    let plan = mutations::prepare_review(&a.store, &s, desired).unwrap();
    PROBE.set(Probe {
        reject: Some(3),
        ..Default::default()
    });
    let run = mutations::execute_with_events(
        &a.store,
        &a.store.writer().unwrap(),
        &s,
        plan,
        || false,
        |_, _, _| {},
        &Run::default(),
    )
    .unwrap();
    assert_eq!(PROBE.take().submissions, 3);
    assert_eq!((run.checked, run.updated, run.requests), (4, 2, 0));
    assert_eq!(run.changes.len(), 5);
    assert_eq!(
        run.changes
            .iter()
            .filter(|c| c.status == "applied" && c.restorable)
            .count(),
        3
    );
    for (id, status) in [("700002", "failed"), ("700003", "skipped")] {
        let c = run.changes.iter().find(|c| c.id == id).unwrap();
        assert_eq!(c.status, status);
        assert!(!c.restorable);
    }
    let reopened = a.reopen();
    let after = state(&reopened);
    assert_eq!(after.history[0].id, run.id);
    assert_eq!(after.history.len(), s.history.len() + 1);
    let restore = reopened
        .prepare_restore(
            scope(&after),
            &run.id,
            vec!["700000".into()],
            vec!["title".into()],
            false,
        )
        .unwrap();
    reopened
        .confirm(&scope(&after), &restore.token, None)
        .unwrap();
    let restored = state(&reopened);
    assert_eq!(
        restored.inventory.routes[0].title,
        s.inventory.routes[0].title
    );
    assert_eq!(restored.inventory.routes[0].description, "New description");
    assert_eq!(
        restored.inventory.routes[1].description,
        "Other description"
    );
    assert_eq!(restored.history[0].changes.len(), 1);
}

#[test]
fn review_stop_during_readback_confirms_only_the_sent_route() {
    let a = fixture();
    let s = state(&a);
    let token = approve(&a, &s, &[0, 1, 2]);
    PROBE.set(Probe {
        delay: Duration::from_millis(10),
        ..Default::default()
    });
    let stopped = Cell::new(false);
    let id = a
        .confirm_with_progress(&scope(&s), &token, None, |p| {
            if let Some(c) = p.review
                && c.in_flight == 1
                && !stopped.replace(true)
            {
                assert_eq!((c.verified, c.waiting), (0, 2));
                a.stop(&p.account, &p.job).unwrap();
            }
        })
        .unwrap();
    let after = state(&a);
    let run = &after.history[0];
    assert_eq!(run.id, id);
    assert_eq!(run.status, "stopped");
    assert_eq!(run.updated, 1);
    assert_eq!(
        run.changes.iter().filter(|c| c.status == "skipped").count(),
        2
    );
    let probe = PROBE.take();
    assert_eq!((probe.submissions, probe.readbacks), (1, 1));
}

#[test]
#[ignore = "offline execution measurements; deliberately runs 1,101 individual approvals"]
fn review_execution_costs() {
    for count in [1, 100, 1000] {
        let ids = (0..count).collect::<Vec<_>>();
        for individual in [false, true] {
            let a = fixture();
            let mut s = state(&a);
            PROBE.set(Probe::default());
            let start = Instant::now();
            for group in ids.chunks(if individual { 1 } else { count }) {
                let token = approve(&a, &s, group);
                let id = a.confirm(&scope(&s), &token, None).unwrap();
                s = state(&a);
                let run = &s.history[0];
                assert_eq!(run.id, id);
                assert_eq!(
                    (run.updated, run.deleted, run.requests),
                    (group.len(), 0, 0)
                );
                assert_eq!(run.changes.len(), group.len());
                assert!(
                    run.changes
                        .iter()
                        .all(|c| c.status == "applied" && c.field == "description")
                );
            }
            let elapsed = start.elapsed();
            let p = PROBE.take();
            assert_eq!((p.submissions, p.readbacks), (count, count));
            eprintln!("{count} individual={individual} {elapsed:?} {p:?}");
        }
        for delay in [0, 20] {
            let a = fixture();
            let s = state(&a);
            let token = approve(&a, &s, &ids);
            PROBE.set(Probe {
                delay: Duration::from_millis(delay),
                ..Default::default()
            });
            let requested = Cell::new(None);
            let ack = Cell::new(None);
            let start = Instant::now();
            a.confirm_with_progress(&scope(&s), &token, None, |progress| {
                if progress.phase == "Verification"
                    && progress.completed == 1
                    && requested.get().is_none()
                {
                    requested.set(Some(Instant::now()));
                    a.stop(&progress.account, &progress.job).unwrap();
                    ack.set(Some(requested.get().unwrap().elapsed()));
                }
            })
            .unwrap();
            let terminal = requested.get().unwrap().elapsed();
            let p = PROBE.take();
            assert_eq!((p.submissions, p.readbacks), (1, 1));
            eprintln!(
                "{count} mid-save Stop ack={:?} terminal={terminal:?} elapsed={:?} {p:?}",
                ack.get().unwrap(),
                start.elapsed()
            );
        }
    }
}
