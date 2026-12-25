use super::*;
use crate::{Desktop, Scope};

#[derive(Default)]
struct Fixture {
    calls: Vec<[bool; 3]>,
    deferred: [bool; 3],
    fail: bool,
    recording_failure: bool,
}
impl Source for Fixture {
    fn fetch(
        &mut self,
        _: &Route,
        due: [bool; 3],
        run: &mut Run,
        _: &dyn Fn() -> bool,
    ) -> Result<Response> {
        self.calls.push(due);
        if due[0] {
            run.requests += 1;
            run.input_tokens += 50;
            run.cost = Some(0.01);
        }
        if self.recording_failure {
            return Err(crate::usage::RECORDING.into());
        }
        if self.fail {
            return Err("Required service unavailable.".into());
        }
        Ok(Response {
            deferred: self.deferred,
            stop_gap: None,
            title_gap: self.deferred[0].then(|| "Title · Final review scored 72/100 (minimum 80). Too generic to distinguish this route.".into()),
            suggestion: Suggestion {
                title: Some("New proposal".into()),
                description: Some("Grounded description".into()),
                ..Default::default()
            },
        })
    }
}
fn library() -> (Desktop, Snapshot) {
    let app = Desktop::open().unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let s = app.snapshot().unwrap().unwrap();
    app.refresh(
        &Scope {
            account: s.account,
            version: s.version,
        },
        |_| {},
    )
    .unwrap();
    let mut s = app.snapshot().unwrap().unwrap();
    s.inventory.routes.truncate(1);
    s.pairs.clear();
    (app, s)
}
fn run(store: &Store, s: &Snapshot, source: &mut Fixture, usage: &mut Run) -> Result<Vec<Route>> {
    let writer = store.writer()?;
    let mut context = Context {
        store,
        writer: &writer,
        s,
        pending: &BTreeSet::new(),
        stop: &|| false,
        progress: &|_| {},
    };
    context.analyze(usage, source, None)
}
fn clock(s: &Snapshot, n: i64) -> Run {
    Run {
        source: "Daily".into(),
        at: s.inventory.refreshed.unwrap() + n,
        ..Default::default()
    }
}
fn observe_now(store: &Store, s: &Snapshot) {
    let writer = store.writer().unwrap();
    writer
        .write(&s.account, Record::Downloads, &s.inventory)
        .unwrap();
    observe(store, &writer, &s.account).unwrap();
}
#[test]
fn idle_expiry_rejects_an_open_approval_without_analysis() {
    let (app, _) = library();
    let snapshot = || app.snapshot().unwrap().unwrap();
    let scope = |s: &Snapshot| Scope {
        account: s.account.clone(),
        version: s.version.clone(),
    };
    app.analyze(&scope(&snapshot()), |_| {}).unwrap();
    let s = snapshot();
    let plan = app
        .prepare_edit(
            scope(&s),
            "1000",
            vec!["title".into(), "description".into()],
            false,
        )
        .unwrap();
    let r = s.inventory.routes.iter().find(|r| r.id == "1000").unwrap();
    let q = &s.suggestions["1000"];
    let batch = app
        .prepare_review(
            scope(&s),
            None,
            vec![crate::ReviewChoice {
                id: r.id.clone(),
                revision: r.revision.clone(),
                proposal: q.clone(),
                fields: [true, true, false],
                alternate: false,
                personal: Some((r.title.clone(), q.title.clone().unwrap())),
            }],
        )
        .unwrap();
    let mut cached: Cached = app
        .store
        .read(&s.account, Record::Evidence)
        .unwrap()
        .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    cached.get_mut("1000").unwrap().checked[0] = Some(now - MONTH);
    app.store
        .writer()
        .unwrap()
        .write(&s.account, Record::Evidence, &cached)
        .unwrap();
    let at = |time| {
        current(
            &app.store,
            &s.account,
            &s.inventory,
            &s.preferences,
            &s.organization,
            time,
        )
        .unwrap()
    };
    let (before, checked, next) = at(now - 1);
    assert_eq!(next, Some(now));
    assert!(before["1000"].title.is_some() && checked.iter().any(|id| id == "1000"));
    let (after, checked, next) = at(now);
    assert!(after["1000"].title.is_none() && !checked.iter().any(|id| id == "1000"));
    assert!(after["1000"].description.is_some());
    assert!(next.unwrap() > now);
    assert!(app.confirm(&scope(&s), &plan.token, None).is_err());
    let preview = app.publish_review(batch).unwrap();
    assert!(app.confirm(&scope(&s), &preview.token, None).is_err());
    let current = snapshot();
    assert_eq!(current.inventory.routes, s.inventory.routes);
    assert_eq!(current.history.len(), s.history.len());
    assert_eq!(current.history[0].requests, s.history[0].requests);
    let fresh = app
        .prepare_edit(scope(&current), "1000", vec!["description".into()], false)
        .unwrap();
    assert_ne!(fresh.token, plan.token);
    app.cancel(&fresh.token);
}

#[test]
fn legacy_stop_evidence_requires_planner_preflight_without_expiring_text() {
    let (_, s) = library();
    let r = &s.inventory.routes[0];
    let mut entry = Assessment {
        checked: [Some(10); 3],
        stop_preflight: true,
        ..Default::default()
    };
    entry.proposed.waypoint = Some(r.stops[0].clone());
    entry.proposed.stop = Some(r.stops[0].name.clone());
    entry.proposed.description = Some("Retain this note".into());
    assert!(!entry.due(11, 2));
    let mut old = serde_json::to_value(entry).unwrap();
    old.as_object_mut().unwrap().remove("stop_preflight");
    let mut old: Assessment = serde_json::from_value(old).unwrap();
    assert!(old.due(11, 2));
    assert!(!old.due(11, 0) && !old.due(11, 1));
    old.invalidate(2);
    assert!(old.proposed.waypoint.is_none() && old.proposed.stop.is_none());
    assert_eq!(
        old.proposed.description.as_deref(),
        Some("Retain this note")
    );
}

#[test]
fn field_clocks_are_independent_and_warm_analysis_performs_no_writes_or_fetches() {
    let (app, mut s) = library();
    let store = &app.store;
    let mut source = Fixture::default();
    s.preferences.stops = false;
    run(store, &s, &mut source, &mut clock(&s, 0)).unwrap();
    assert_eq!(source.calls, [[false, true, false]]);
    s.preferences.stops = true;
    run(store, &s, &mut source, &mut clock(&s, 1)).unwrap();
    assert_eq!(source.calls[1], [false, false, true]);
    let cache = || {
        store
            .read::<serde_json::Value>(&s.account, Record::Evidence)
            .unwrap()
    };
    let assessment = || {
        store
            .read::<serde_json::Value>(&s.account, Record::Assessment)
            .unwrap()
    };
    let before = (cache(), assessment());
    run(store, &s, &mut source, &mut clock(&s, MONTH - 1)).unwrap();
    assert_eq!(source.calls.len(), 2);
    assert_eq!(before, (cache(), assessment()));
    s.preferences.descriptions = false;
    run(store, &s, &mut source, &mut clock(&s, MONTH)).unwrap();
    assert_eq!(source.calls.len(), 2);
    s.preferences.descriptions = true;
    run(store, &s, &mut source, &mut clock(&s, MONTH)).unwrap();
    assert_eq!(source.calls[2], [false, true, false]);
    run(store, &s, &mut source, &mut clock(&s, MONTH + 1)).unwrap();
    assert_eq!(source.calls[3], [false, false, true]);
}
#[test]
fn reviewing_old_evidence_refreshes_titles_once_and_preserves_other_fields() {
    let (app, s) = library();
    let mut source = Fixture::default();
    let review = |n| Run {
        source: "Analysis".into(),
        ..clock(&s, n)
    };
    run(&app.store, &s, &mut source, &mut review(0)).unwrap();
    let mut old = app
        .store
        .read::<serde_json::Value>(&s.account, Record::Evidence)
        .unwrap()
        .unwrap();
    old["1000"]
        .as_object_mut()
        .unwrap()
        .remove("title_version")
        .unwrap();
    app.store
        .writer()
        .unwrap()
        .write(&s.account, Record::Evidence, &old)
        .unwrap();
    run(&app.store, &s, &mut source, &mut clock(&s, 1)).unwrap();
    assert_eq!(source.calls, [[true; 3]]);
    run(&app.store, &s, &mut source, &mut review(2)).unwrap();
    run(&app.store, &s, &mut source, &mut review(3)).unwrap();
    assert_eq!(source.calls, [[true; 3], [true, false, false]]);
}

#[test]
fn failed_usage_commit_cannot_yield_an_automatic_mutation_plan() {
    let (app, mut s) = library();
    let mut second = s.inventory.routes[0].clone();
    second.id = "12121".into();
    s.inventory.routes.push(second);
    let mut source = Fixture {
        recording_failure: true,
        ..Default::default()
    };
    assert_eq!(
        run(&app.store, &s, &mut source, &mut clock(&s, 1)).unwrap_err(),
        crate::usage::RECORDING
    );
    assert_eq!(source.calls.len(), 1);
    assert!(app.snapshot().unwrap().unwrap().history.is_empty());
}

#[test]
fn deferred_and_failed_requests_keep_actual_usage_and_only_retry_unchecked_fields() {
    let (app, s) = library();
    let mut fixture = Fixture {
        deferred: [true, false, true],
        ..Default::default()
    };
    let analyze = |n| Run {
        source: "Analysis".into(),
        ..clock(&s, n)
    };
    let mut first = analyze(0);
    let original = app
        .store
        .read::<serde_json::Value>(&s.account, Record::Assessment)
        .unwrap();
    assert!(
        run(&app.store, &s, &mut fixture, &mut first)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        (
            first.proposed,
            first.deferred,
            first.checked,
            first.requests
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(first.gaps["1000"].len(), 2);
    assert!(first.gaps["1000"][0].contains("Final review scored 72/100"));
    fixture.fail = true;
    let mut failed = analyze(1);
    assert!(run(&app.store, &s, &mut fixture, &mut failed).is_err());
    assert_eq!(fixture.calls[1], [true, false, true]);
    assert_eq!(
        (
            failed.deferred,
            failed.requests,
            failed.input_tokens,
            failed.cost
        ),
        (1, 1, 50, Some(0.01))
    );
    fixture.fail = false;
    fixture.deferred = [false; 3];
    let mut retried = analyze(2);
    run(&app.store, &s, &mut fixture, &mut retried).unwrap();
    assert_eq!(fixture.calls[2], [true, false, true]);
    assert_eq!(retried.deferred, 0);
    assert_eq!(
        original,
        app.store.read(&s.account, Record::Assessment).unwrap()
    );
}
#[test]
fn the_first_observation_allows_review_but_only_an_initial_blank_can_be_filled_automatically() {
    let (app, mut s) = library();
    let store = &app.store;
    let seen = || {
        store
            .read::<Seen>("990001", Record::Assessment)
            .unwrap()
            .unwrap()
            .remove("1000")
            .unwrap()
    };
    let rider = seen().title;
    assert!(rider.eligible(false) && !rider.eligible(true));
    s.inventory.routes[0].title.clear();
    observe_now(store, &s);
    assert_eq!(seen().title.owner, Ownership::Manual);
    assert!(!seen().title.eligible(false));
    s.inventory.routes[0].sport = "Hiking".into();
    observe_now(store, &s);
    assert!(seen().title.eligible(true));
    let mut fixture = Fixture {
        fail: true,
        ..Default::default()
    };
    let mut usage = clock(&s, 0);
    assert!(run(store, &s, &mut fixture, &mut usage).is_err());
    assert_eq!(fixture.calls, [[true, true, true]]);
    fixture.fail = false;
    let changed = run(store, &s, &mut fixture, &mut clock(&s, 1)).unwrap();
    assert_eq!(changed[0].title, "New proposal");
    s.inventory.routes[0].description = changed[0].description.clone();
    s.inventory.routes[0].stops[0].name = "Rider edited this".into();
    observe_now(store, &s);
    assert!(seen().manual_description && seen().manual_stops);
    s.inventory.routes[0].description.clear();
    observe_now(store, &s);
    assert!(seen().manual_description);
    s.inventory.routes[0].segments[0][1].lat += 0.1;
    observe_now(store, &s);
    assert!(!seen().manual_description && !seen().manual_stops);
}
#[test]
fn skipped_stops_block_dependent_notes_and_retained_names_cannot_collide() {
    let (_app, mut s) = library();
    let r = &s.inventory.routes[0];
    let point = &r.segments[0][12];
    let stop = evidence::attachment(r, point, "Mill").unwrap();
    let mut q = Suggestion {
        description: Some("Pass the Mill on the way home.".into()),
        title: Some("RIDE".into()),
        stop: Some("Mill".into()),
        waypoint: Some(stop),
        ..Default::default()
    };
    let reason = without_missing(&mut q, r, &BTreeSet::from(["ride".into()])).unwrap();
    assert!(reason.contains("Another route"));
    assert!(q.title.is_none());
    s.suggestions.insert("1000".into(), q);
    assert!(selected(&s, "1000", &["description".into()], false).is_err());
    assert!(selected(&s, "1000", &["description".into(), "stops".into()], false).is_ok());
}

#[test]
fn cleared_note_with_same_revision_remains_protected() {
    let (app, mut s) = library();
    s.inventory.routes[0].description = "rider note".into();
    observe_now(&app.store, &s);
    s.inventory.routes[0].description.clear();
    observe_now(&app.store, &s);
    let seen = app
        .store
        .read::<Seen>(&s.account, Record::Assessment)
        .unwrap()
        .unwrap();
    assert!(seen["1000"].manual_description);
    let mut source = Fixture::default();
    let changes = run(&app.store, &s, &mut source, &mut clock(&s, 1)).unwrap();
    assert!(source.calls.iter().all(|due| !due[1]));
    assert!(changes.iter().all(|route| route.description.is_empty()));
}

#[test]
fn unavailable_track_does_not_reset_the_riders_protection() {
    let (app, mut s) = library();
    s.inventory.routes[0].title.clear();
    s.inventory.routes[0].stops.clear();
    observe_now(&app.store, &s);
    let points = std::mem::take(&mut s.inventory.routes[0].segments);
    observe_now(&app.store, &s);
    let mut fixture = Fixture::default();
    let mut daily = clock(&s, 1);
    assert!(
        run(&app.store, &s, &mut fixture, &mut daily)
            .unwrap()
            .is_empty()
    );
    assert!(fixture.calls.is_empty());
    assert_eq!(daily.deferred, 1);
    s.inventory.routes[0].segments = points;
    observe_now(&app.store, &s);
    let saved = app
        .store
        .read::<Seen>(&s.account, Record::Assessment)
        .unwrap()
        .unwrap();
    assert!(saved["1000"].manual_stops);
    assert_eq!(saved["1000"].title.owner, Ownership::Manual);
    let (status, _, _) = current(
        &app.store,
        &s.account,
        &s.inventory,
        &s.preferences,
        &s.organization,
        chrono::Utc::now().timestamp_millis(),
    )
    .unwrap();
    assert_eq!(status["1000"].protection.as_deref(), Some("Manual title"));
}

#[test]
fn selected_evidence_only_requests_enabled_fields_and_reserves_unselected_names() {
    let (app, mut s) = library();
    let mut other = s.inventory.routes[0].clone();
    other.id = "222222".into();
    other.title = "New proposal".into();
    s.inventory.routes.push(other);
    let request = crate::RouteUpdate {
        all_active: false,
        ids: [s.inventory.routes[0].id.clone()].into(),
        fields: [true, false, false],
        automatic: false,
    };
    let writer = app.store.writer().unwrap();
    let mut ctx = Context {
        store: &app.store,
        writer: &writer,
        s: &s,
        pending: &BTreeSet::new(),
        stop: &|| false,
        progress: &|_| {},
    };
    let mut source = Fixture::default();
    let mut run = clock(&s, 1);
    run.source = "Analysis".into();
    assert!(
        ctx.analyze(&mut run, &mut source, Some(&request))
            .unwrap()
            .is_empty()
    );
    assert_eq!(source.calls, [[true, false, false]]);
    assert_eq!((run.checked, run.requests, run.proposed), (1, 1, 0));
}
