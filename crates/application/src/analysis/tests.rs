use super::*;
use crate::{Desktop, Scope};

#[derive(Default)]
struct Fixture {
    calls: Vec<[bool; 3]>,
    deferred: [bool; 3],
    waypoint: Option<routesmith_domain::Stop>,
    fail: bool,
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
        if self.fail {
            return Err("Required service unavailable.".into());
        }
        Ok(Response {
            deferred: self.deferred,
            attribution: ["Recorded route · Komoot · © OpenStreetMap contributors · Wikidata".into(), "Recorded route · Komoot".into(), "Verified point Highlight · Komoot".into()],
            title_gap: self.deferred[0].then(|| "Title · Final review scored 72/100 (minimum 80). Too generic to distinguish this route.".into()),
            suggestion: Suggestion {
                title: Some("New proposal".into()),
                description: Some("Grounded description".into()),
                stop: self.waypoint.as_ref().map(|p| p.name.clone()),
                waypoint: self.waypoint.clone(),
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
fn automatic_preparation_checks_each_changed_field_against_the_current_snapshot() {
    let (app, s) = library();
    let r = &s.inventory.routes[0];
    let mut source = Fixture {
        waypoint: evidence::attachment(r, &r.segments[0][12], "Mill"),
        ..Default::default()
    };
    let mut usage = clock(&s, 0);
    usage.id = "daily".into();
    let pending = run(&app.store, &s, &mut source, &mut usage).unwrap();
    assert_ne!(pending[0].stops, r.stops);
    let prepare = |fresh: &Snapshot| {
        mutations::prepare_automatic(&app.store, fresh, &usage, None, pending.clone(), vec![])
    };
    let before = app.snapshot().unwrap().unwrap();
    prepare(&before).unwrap();
    let mut cache: Cached = app
        .store
        .read(&s.account, Record::Evidence)
        .unwrap()
        .unwrap();
    cache.get_mut(&r.id).unwrap().checked[1] = Some(clock(&s, -MONTH).at);
    app.store
        .writer()
        .unwrap()
        .write(&s.account, Record::Evidence, &cache)
        .unwrap();
    let fresh = app.snapshot().unwrap().unwrap();
    assert!(fresh.suggestions[&r.id].waypoint.is_some());
    assert!(fresh.suggestions[&r.id].description.is_none());
    assert!(prepare(&fresh).is_err());
}

#[test]
fn incompatible_timelines_defer_only_stop_insertion() {
    for case in [
        "missing",
        "repeated",
        "highlight",
        "split",
        "start",
        "end",
        "sport",
        "visibility",
    ] {
        let (app, mut s) = library();
        let r = &mut s.inventory.routes[0];
        r.sport = "Hiking".into();
        match case {
            "sport" => r.sport = "Unknown".into(),
            "visibility" => r.visibility = "Unknown".into(),
            "missing" => r.stops[0].lat = 23.,
            "start" | "end" => {
                let samples = &mut r.segments[0];
                // Make the endpoints distinct even on a loop.
                samples[0].lat -= 0.1;
                let point = if case == "start" {
                    &samples[0]
                } else {
                    samples.last().unwrap()
                };
                r.stops[0].lat = point.lat;
                r.stops[0].lon = point.lon;
            }
            "highlight" => {
                let mut other = r.stops[0].clone();
                other.highlight = Some("42".into());
                r.stops[0].highlight = other.highlight.clone();
                let point = &r.segments[0][36];
                other.lat = point.lat;
                other.lon = point.lon;
                r.stops.push(other);
            }
            "repeated" => {
                // The original stop is at sample 24, after the proposed stop at 12.
                r.segments[0][6] = r.segments[0][24].clone();
            }
            "split" => {
                r.stops.clear();
                let rest = r.segments[0].split_off(48);
                r.segments.push(rest);
            }
            _ => unreachable!(),
        }
        let mut source = Fixture {
            waypoint: evidence::attachment(r, &r.segments[0][12], "Mill"),
            ..Default::default()
        };
        assert!(source.waypoint.is_some());
        observe_now(&app.store, &s);
        let mut daily = clock(&s, 0);
        let edits = run(&app.store, &s, &mut source, &mut daily).unwrap();
        assert_eq!(edits[0].description, "Grounded description");
        assert_eq!(edits[0].stops, s.inventory.routes[0].stops);
        assert_eq!(daily.deferred, 1);
        assert!(daily.gaps["1000"][0].contains("timeline"));
        let fresh = app.snapshot().unwrap().unwrap();
        assert!(fresh.suggestions["1000"].waypoint.is_none());
        check_automatic(&fresh, &edits).unwrap();
        run(&app.store, &s, &mut source, &mut clock(&s, 1)).unwrap();
        assert_eq!(source.calls[1], [false, false, true]);
    }
}

#[test]
fn refreshing_only_descriptions_keeps_title_credits_until_title_expiry() {
    let (app, s) = library();
    let mut source = Fixture {
        deferred: [false, true, false],
        ..Default::default()
    };
    let mut usage = clock(&s, 0);
    usage.source = "Analysis".into();
    run(&app.store, &s, &mut source, &mut usage).unwrap();
    source.deferred[1] = false;
    run(&app.store, &s, &mut source, &mut clock(&s, 0)).unwrap();
    assert_eq!(source.calls[1], [false, true, false]);
    let fresh = app.snapshot().unwrap().unwrap();
    let q = &fresh.suggestions["1000"];
    assert!(q.title.is_some() && q.description.is_some());
    assert_eq!(
        q.reason,
        "Recorded route · Komoot · © OpenStreetMap contributors · Wikidata"
    );
    let mut cache: Cached = app
        .store
        .read(&s.account, Record::Evidence)
        .unwrap()
        .unwrap();
    cache.get_mut("1000").unwrap().checked[0] = Some(clock(&s, -MONTH).at);
    app.store
        .writer()
        .unwrap()
        .write(&s.account, Record::Evidence, &cache)
        .unwrap();
    let after = app.snapshot().unwrap().unwrap();
    assert_eq!(after.suggestions["1000"].reason, "Recorded route · Komoot");
}

#[test]
fn legacy_shared_credits_cannot_verify_a_title_or_a_stop_shortlist() {
    let (app, s) = library();
    let r = &s.inventory.routes[0];
    let mut source = Fixture {
        waypoint: evidence::attachment(r, &r.segments[0][12], "Mill"),
        ..Default::default()
    };
    let mut usage = clock(&s, 0);
    usage.source = "Analysis".into();
    run(&app.store, &s, &mut source, &mut usage).unwrap();
    let mut old = app
        .store
        .read::<serde_json::Value>(&s.account, Record::Evidence)
        .unwrap()
        .unwrap();
    old["1000"].as_object_mut().unwrap().remove("attribution");
    // A descriptions-only lookup overwrote the credit for a previous map title.
    old["1000"]["proposed"]["reason"] = "Recorded route · Komoot Keeping your stop edits.".into();
    app.store
        .writer()
        .unwrap()
        .write(&s.account, Record::Evidence, &old)
        .unwrap();
    let fresh = app.snapshot().unwrap().unwrap();
    let q = &fresh.suggestions["1000"];
    assert_eq!(
        q.reason,
        "Recorded route · Komoot · Keeping your stop edits."
    );
    assert!(q.title.is_none() && q.description.is_some() && q.waypoint.is_none());
    run(&app.store, &s, &mut source, &mut clock(&s, 1)).unwrap();
    assert_eq!(source.calls[1], [false, false, true]);
    usage.at += 2;
    run(&app.store, &s, &mut source, &mut usage).unwrap();
    assert_eq!(source.calls[2], [true, false, false]);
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
fn measurement_descriptions_never_depend_on_a_stop_named_as() {
    let (_app, mut s) = library();
    let r = &s.inventory.routes[0];
    for imperial in [false, true] {
        let q = Suggestion {
            description: describe(r, imperial),
            stop: Some("Ås".into()),
            waypoint: evidence::attachment(r, &r.segments[0][12], "Ås"),
            ..Default::default()
        };
        let expected = q.description.clone().unwrap();
        s.suggestions.insert(r.id.clone(), q.clone());
        assert_eq!(
            selected(&s, &r.id, &["description".into()], false)
                .unwrap()
                .description,
            expected
        );
        assert_eq!(
            automatic_edit(r, &q, [false, true, false])
                .unwrap()
                .description,
            expected
        );
        let mut item = Assessment {
            proposed: q,
            ..Default::default()
        };
        let mut split = r.clone();
        let rest = split.segments[0].split_off(48);
        split.segments.push(rest);
        assert!(item.defer_invalid_stop(&split).is_some());
        assert_eq!(item.proposed.description, Some(expected));
    }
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
    let (status, _) = current(
        &app.store,
        &s.account,
        &s.inventory,
        &s.preferences,
        &s.organization,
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
