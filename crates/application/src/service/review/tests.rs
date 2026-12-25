use super::*;

fn scope(s: &Snapshot) -> Scope {
    Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    }
}
fn analyzed() -> (Desktop, Snapshot) {
    let app = Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    app.refresh(&scope(&app.snapshot().unwrap().unwrap()), |_| {})
        .unwrap();
    app.analyze(&scope(&app.snapshot().unwrap().unwrap()), |_| {})
        .unwrap();
    let s = app.snapshot().unwrap().unwrap();
    (app, s)
}
fn choice(s: &Snapshot, id: &str) -> ReviewChoice {
    let r = s.inventory.routes.iter().find(|r| r.id == id).unwrap();
    ReviewChoice {
        id: id.into(),
        revision: r.revision.clone(),
        proposal: s.suggestions[id].clone(),
        fields: [true, false, false],
        alternate: false,
        personal: None,
    }
}

#[test]
#[ignore = "large offline review fixtures; run in release"]
fn review_fixture_preparation() {
    for size in [1000, 10000] {
        let app = Desktop::open_fixture(&format!("review-{size}")).unwrap();
        app.connect(None, String::new(), String::new()).unwrap();
        app.refresh(&scope(&app.snapshot().unwrap().unwrap()), |_| {})
            .unwrap();
        app.analyze(&scope(&app.snapshot().unwrap().unwrap()), |_| {})
            .unwrap();
        let s = app.snapshot().unwrap().unwrap();
        assert_eq!(s.suggestions.len(), size);
        let rows = s
            .inventory
            .routes
            .iter()
            .map(|r| ReviewChoice {
                id: r.id.clone(),
                revision: r.revision.clone(),
                proposal: s.suggestions[&r.id].clone(),
                fields: [false, true, true],
                alternate: false,
                personal: None,
            })
            .collect();
        let started = std::time::Instant::now();
        let plan = app.prepare_review(scope(&s), None, rows).unwrap();
        eprintln!(
            "{size} local service-only preparation: {:?}",
            started.elapsed()
        );
        assert_eq!(plan.summary().edits, size * 2);
        assert!(plan.summary().blocked.is_empty());
        for i in 0..size {
            assert_eq!(
                plan.summary().ready[&(700_000 + i).to_string()],
                [false, true, true]
            );
        }
    }
}

#[test]
fn exact_authority_and_verified_batch_are_single_use() {
    let (app, s) = analyzed();
    let mut a = choice(&s, "1000");
    assert_eq!(a.proposal.ownership, Some(Ownership::Rider));
    let prepare = |choices| app.prepare_review(scope(&s), None, choices);
    assert!(prepare(vec![a.clone()]).is_err());
    a.personal = Some(("River meadows".into(), a.proposal.title.clone().unwrap()));
    let mut changed = a.clone();
    changed.proposal.title = Some("Unreviewed".into());
    assert!(prepare(vec![changed]).is_err());
    let mut alt = a.clone();
    alt.alternate = true;
    assert!(prepare(vec![alt]).is_err());
    assert!(prepare(vec![a.clone(), a.clone()]).is_err());
    let mut b = choice(&s, "999");
    b.fields = [false, true, false];
    let allowed = RouteUpdate {
        all_active: false,
        ids: [a.id.clone()].into(),
        fields: [false, true, true],
        automatic: false,
    };
    assert!(
        app.prepare_review(scope(&s), Some(&allowed), vec![b.clone()])
            .is_err()
    );
    assert!(
        app.prepare_review(scope(&s), Some(&allowed), vec![a.clone()])
            .is_err()
    );
    let old = prepare(vec![a.clone()]).unwrap();
    let overlapping = prepare(vec![b.clone()]).unwrap();
    let batch = prepare(vec![a, b]).unwrap();
    assert_eq!((batch.summary().edits, batch.summary().ready.len()), (2, 2));
    assert_eq!(
        app.snapshot().unwrap().unwrap().history.len(),
        s.history.len()
    );
    let preview = app.publish_review(batch).unwrap();
    assert!(app.publish_review(overlapping).is_err());
    assert!(app.reopen().publish_review(old).is_err());
    assert!(
        app.reopen()
            .confirm(&scope(&s), &preview.token, None)
            .is_err()
    );
    let id = app.confirm(&scope(&s), &preview.token, None).unwrap();
    assert!(app.confirm(&scope(&s), &preview.token, None).is_err());
    let after = app.snapshot().unwrap().unwrap();
    let run = &after.history[0];
    assert_eq!(run.id, id);
    assert_eq!(
        (run.checked, run.updated, run.deleted, run.requests),
        (2, 2, 0, 0)
    );
    assert_eq!(run.changes.len(), 2);
    assert!(
        run.changes
            .iter()
            .all(|c| c.status == "applied" && c.restorable)
    );
    assert_eq!(after.history.len(), s.history.len() + 1);
    let restore = app
        .prepare_restore(
            scope(&after),
            &id,
            vec!["1000".into()],
            vec!["title".into()],
            false,
        )
        .unwrap();
    app.confirm(&scope(&after), &restore.token, None).unwrap();
    let final_s = app.snapshot().unwrap().unwrap();
    assert_eq!(final_s.history[0].changes.len(), 1);
    assert_eq!(final_s.history[0].parent.as_ref(), Some(&id));
}

#[test]
fn a_manual_plan_cannot_cross_an_automatic_preference_change() {
    let (a, s) = analyzed();
    let mut c = choice(&s, "999");
    c.fields = [false, true, false];
    let p = a.prepare_review(scope(&s), None, vec![c]).unwrap();
    let mut preferences = s.preferences.clone();
    preferences.automatic_updates = true;
    a.preferences(&scope(&s), preferences).unwrap();
    let token = a.publish_review(p).unwrap().token;
    assert!(a.confirm(&scope(&s), &token, None).is_err());
    let after = a.snapshot().unwrap().unwrap();
    assert!(after.preferences.automatic_updates);
    assert_eq!(after.history.len(), s.history.len());
    assert_eq!(after.inventory.routes, s.inventory.routes);
    assert_eq!(after.policy, s.policy);
    assert!(a.confirm(&scope(&after), &token, None).is_err());
}

#[test]
fn stop_before_inventory_sends_no_review_edits() {
    let (app, s) = analyzed();
    let mut c = choice(&s, "999");
    c.fields = [false, true, false];
    let p = app.prepare_review(scope(&s), None, vec![c]).unwrap();
    let preview = app.publish_review(p).unwrap();
    let id = app
        .confirm_with_progress(&scope(&s), &preview.token, None, |progress| {
            if progress.phase == "Checking inventory" {
                app.stop(&progress.account, &progress.job).unwrap();
            }
        })
        .unwrap();
    let after = app.snapshot().unwrap().unwrap();
    assert_eq!(after.history[0].id, id);
    assert_eq!(after.history[0].status, "stopped");
    assert_eq!(after.history[0].updated, 0);
    assert_eq!(after.inventory.routes, s.inventory.routes);
}

#[test]
fn ready_subset_respects_chains_cycles_archived_holders_and_independent_fields() {
    let (_, mut s) = analyzed();
    let sample = s.inventory.routes[0].clone();
    s.inventory.routes.clear();
    s.suggestions.clear();
    s.organization.assignments.clear();
    for i in 0..501 {
        let mut r = sample.clone();
        r.id = (i + 1).to_string();
        r.title = format!("Original {i}");
        r.description.clear();
        s.suggestions.insert(
            r.id.clone(),
            Suggestion {
                ownership: Some(Ownership::Managed),
                title: Some(format!("New {i}")),
                description: Some("Independent".into()),
                ..Default::default()
            },
        );
        s.inventory.routes.push(r);
    }
    s.organization
        .assignments
        .entry("501".into())
        .or_default()
        .archived = true;
    let select = |s: &Snapshot, n| {
        (1..=n)
            .map(|i| choice(s, &i.to_string()))
            .collect::<Vec<_>>()
    };
    s.suggestions.get_mut("1").unwrap().title = Some("Original 500".into());
    let (desired, summary) = resolve(&s, None, select(&s, 500)).unwrap();
    assert_eq!(
        (desired.len(), summary.edits, summary.blocked.len()),
        (499, 499, 1)
    );
    s.suggestions.get_mut("2").unwrap().title = Some("Original 0".into());
    s.suggestions.get_mut("3").unwrap().title = Some("Original 1".into());
    let (_, summary) = resolve(&s, None, select(&s, 3)).unwrap();
    assert_eq!(summary.edits, 0);
    s.suggestions.get_mut("1").unwrap().title = Some("Original 2".into());
    let mut selected = select(&s, 3);
    selected[0].fields[1] = true;
    let (rows, summary) = resolve(&s, None, selected).unwrap();
    assert_eq!(
        (rows.len(), summary.edits, summary.blocked.len()),
        (1, 1, 3)
    );
    assert_eq!(rows[0].title, "Original 0");
    s.suggestions.get_mut("1").unwrap().title = Some("Free".into());
    let (rows, summary) = resolve(&s, None, select(&s, 3)).unwrap();
    assert_eq!(summary.edits, 3);
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    let q = s.suggestions.get_mut("1").unwrap();
    q.stop = Some("High point".into());
    q.description = Some("At High point".into());
    let mut selected = select(&s, 1);
    selected[0].fields[1] = true;
    let (_, summary) = resolve(&s, None, selected).unwrap();
    assert_eq!(summary.ready["1"], [true, false, false]);
    for owner in [None, Some(Ownership::Manual), Some(Ownership::Restored)] {
        s.suggestions.get_mut("1").unwrap().ownership = owner;
        assert!(resolve(&s, None, select(&s, 1)).is_err());
    }
    s.inventory.refreshed = None;
    assert!(resolve(&s, None, select(&s, 2)).is_err());
}
