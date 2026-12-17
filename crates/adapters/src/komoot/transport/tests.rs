use super::*;
use crate::komoot::planner::{Leg, Moment};

fn evidence(id: &str) -> Evidence {
    let route = Route {
        id: id.into(),
        revision: "one".into(),
        title: "Valley".into(),
        sport: "Hiking".into(),
        visibility: "Private".into(),
        description: "Keep this".into(),
        segments: vec![
            (0..5)
                .map(|p| Point {
                    lat: -14. + p as f64,
                    lon: -4.,
                    ele: Some(20.),
                })
                .collect(),
        ],
        stops: vec![Stop {
            name: "Lake".into(),
            lat: -13.,
            lon: -4.,
            highlight: Some("742".into()),
        }],
        ..Default::default()
    };
    let planner = Planner {
        legs: [(0, 1), (1, 4)]
            .into_iter()
            .map(|(first, last)| Leg {
                first,
                last,
                segment: 0,
                kind: "Routed".into(),
                attributes: Default::default(),
            })
            .collect(),
        timeline: vec![(0..5).map(|p| Moment::Milliseconds(p * 1000)).collect()],
        attributes: Default::default(),
    };
    let coordinates: Vec<_> = route.segments[0]
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"t":1000*i,"lat":p.lat,"lng":p.lon,"alt":p.ele}))
        .collect();
    let document = json!({"id":id,"type":"tour_planned","status":"private","changed_at":"one","name":"Valley","description":"Keep this",
    "unrelated":{"name":"keep","count":42},"_embedded":{"coordinates":{"items":coordinates}},
    "segments":planner.segments(),"path":[
        {"index":0,"location":{"lat":-14.,"lng":-4.}},
        {"index":1,"name":"Lake","location":{"lat":-13.,"lng":-4.},
            "_links":{"highlight":{"href":"/v007/highlights/742"}},"metadata":{"provider":"original"}},
        {"index":4,"location":{"lat":-10.,"lng":-4.}}
    ]});
    Evidence {
        export: route.segments.clone(),
        route,
        document,
        planner: Some(planner),
    }
}

fn expected_url(method: &Method) -> &'static str {
    if *method == Method::PATCH {
        "https://www.komoot.com/api/v007/tours/7?hl=en"
    } else {
        "https://api.komoot.de/v007/tours/7"
    }
}

fn wire(request: &Request, method: Method) -> Option<Value> {
    let client = write_client().unwrap();
    let account = Session::from_token("42", "fixture".into()).unwrap();
    let req = request.build(&client, &account).unwrap();
    assert_eq!(*req.method(), method);
    assert_eq!(req.url().as_str(), expected_url(&method));
    assert!(
        request
            .build(
                &client,
                &Session::from_token("8", "different".into()).unwrap()
            )
            .is_err()
    );
    req.body()
        .map(|b| serde_json::from_slice(b.as_bytes().unwrap()).unwrap())
}

#[test]
fn original_id_partial_text_and_one_delete_have_no_replanning_or_live_dispatch() {
    let original = evidence("7");
    let mut desired = original.route.clone();
    desired.title = "New".into();
    let patch = Request::edit("42", &original, &desired, None).unwrap();
    assert_eq!(wire(&patch, Method::PATCH), Some(json!({"name":"New"})));
    let mut keeper = evidence("9");
    let removal = Request::remove("42", &original, &keeper).unwrap();
    assert!(wire(&removal, Method::DELETE).is_none());
    keeper.export[0].reverse();
    assert!(Request::remove("42", &original, &keeper).is_err());
}

#[test]
fn text_patch_keeps_planner_evidence_for_readback_and_recovery() {
    let before = evidence("7");
    let mut desired = before.route.clone();
    desired.description = "Riverside walk".into();
    let request = Request::edit("42", &before, &desired, None).unwrap();
    assert_eq!(
        wire(&request, Method::PATCH),
        Some(json!({"description":desired.description}))
    );
    // The journal uses this same expectation to reconcile an interrupted send.
    assert_eq!(request.expected_planner(), before.planner.as_ref());
    let check = request.readback();
    let mut saved = evidence("7");
    saved.route.description.clone_from(&desired.description);
    saved.route.revision = "two".into();
    check.verify(&saved, &desired).unwrap();
    saved.planner.as_mut().unwrap().legs[0].kind = "OffGrid".into();
    assert!(check.verify(&saved, &desired).is_err());
    saved.planner.clone_from(&before.planner);
    saved.planner.as_mut().unwrap().timeline[0][1] = Moment::Milliseconds(1001);
    assert!(check.verify(&saved, &desired).is_err());
    saved.planner = None;
    assert!(check.verify(&saved, &desired).is_err());
}

#[test]
fn text_patch_without_initial_planner_still_requires_matching_independent_gpx() {
    let mut before = evidence("7");
    before.planner = None;
    let mut desired = before.route.clone();
    desired.title = "Hilltop".into();
    let request = Request::edit("42", &before, &desired, None).unwrap();
    assert!(request.expected_planner().is_none());
    let check = request.readback();
    let mut saved = before;
    saved.route.title.clone_from(&desired.title);
    saved.route.revision = "two".into();
    check.verify(&saved, &desired).unwrap();
    saved.export[0][1].ele = Some(21.);
    assert!(check.verify(&saved, &desired).is_err());
}

#[test]
fn each_platform_must_accept_the_same_full_revision() {
    let sha = Some("abcdef0123456789abcdef0123456789abcdef01");
    let different = Some("abcdef0123456789abcdef0123456789abcdef02");
    assert!(matrix_passed(sha, [sha; 3]));
    for bad in [
        None,
        Some(""),
        Some("abc"),
        Some("0000000000000000000000000000000000000000"),
        Some("ABCDEFGH12345678ABCDEFGH12345678ABCDEFGH"),
    ] {
        assert!(!matrix_passed(bad, [bad; 3]));
    }
    for job in 0..3 {
        for missing in [None, different] {
            let mut reports = [sha; 3];
            reports[job] = missing;
            assert!(!matrix_passed(sha, reports));
        }
    }
}

#[test]
#[ignore = "CI explicitly runs this with the four accepted build revisions"]
fn enabled_acceptance_requires_connected_transport() {
    let revision = std::env::var("ROUTESMITH_BUILD_SHA").expect("missing acceptance revision");
    assert_eq!(option_env!("ROUTESMITH_BUILD_SHA"), Some(revision.as_str()));
    assert!(
        std::hint::black_box(CONNECTED_ACCEPTED),
        "connected transport was compiled disabled"
    );
    compiled_dispatch_only_uses_the_controlled_sender_and_never_retries();
}

#[test]
fn compiled_dispatch_only_uses_the_controlled_sender_and_never_retries() {
    let session = Session::from_token("42", "fixture".into()).unwrap();
    let before = evidence("7");
    let mut desired = before.route.clone();
    desired.title = "Updated".into();
    let patch = Request::edit("42", &before, &desired, None).unwrap();
    desired.stops.push(Stop {
        name: "Lake outlet".into(),
        lat: -12.,
        lon: -4.,
        highlight: Some("903".into()),
    });
    let planner = Request::edit("42", &before, &desired, None).unwrap();
    let remove = Request::remove("42", &before, &evidence("9")).unwrap();
    for (req, reply, expected) in [
        (patch, Some(StatusCode::OK), Receipt::Sent),
        (
            planner,
            Some(StatusCode::PRECONDITION_FAILED),
            Receipt::Rejected,
        ),
        (remove, None, Receipt::Uncertain),
    ] {
        let method = req.method.clone();
        let body = wire(&req, method.clone());
        let (sender, captured) = std::sync::mpsc::channel();
        let result = req.prepare_with(&session, move |_client, request| async move {
            sender.send(request).unwrap();
            reply
        });
        assert!(captured.try_recv().is_err());
        if CONNECTED_ACCEPTED {
            assert_eq!(result.unwrap().submit().unwrap().wait(), expected);
            // Assert on the caller thread: a transport panic is itself an
            // uncertain receipt and must never make this fixture pass.
            let request = captured.try_recv().unwrap();
            assert_eq!(request.method(), method);
            assert_eq!(request.url().as_str(), expected_url(&method));
            assert!(request.headers()[reqwest::header::AUTHORIZATION].is_sensitive());
            assert_eq!(
                request
                    .body()
                    .map(|b| serde_json::from_slice::<Value>(b.as_bytes().unwrap()).unwrap()),
                body
            );
        } else {
            assert_eq!(result.err().unwrap(), LOCKED);
        }
        assert!(captured.try_recv().is_err());
    }
}

#[test]
fn withdrawal_serializes_with_first_transport_poll_and_never_waits_for_the_response() {
    let outer = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let runtime_thread = std::thread::current().id();
    outer.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let blocking_thread = std::thread::current().id();
            let dir = tempfile::tempdir().unwrap();
            let store =
                crate::store::Store::at(dir.path().join("Data"), dir.path().join("Cache")).unwrap();
            let writer = store.writer().unwrap();
            writer.bootstrap("42").unwrap();
            writer.set_account(Some("42")).unwrap();
            let revision = writer
                .grant_if_current("42", store.policy("42").unwrap().revision)
                .unwrap()
                .revision;

            let (polled, started) = std::sync::mpsc::channel();
            let (release, response) = std::sync::mpsc::channel();
            let ready = Prepared::stage(move || async move {
                polled.send(std::thread::current().id()).unwrap();
                tokio::task::yield_now().await;
                response.recv_timeout(Duration::from_secs(5)).unwrap();
                Some(StatusCode::OK)
            })
            .unwrap();
            assert!(started.try_recv().is_err());
            let issued = writer
                .with_permission("42", revision, || {
                    let ticket = ready.submit().unwrap();
                    // The authorization lock still belongs to this caller.
                    let transport_thread = started.try_recv().unwrap();
                    assert_ne!(transport_thread, runtime_thread);
                    assert_ne!(transport_thread, blocking_thread);
                    ticket
                })
                .unwrap();
            store.revoke("42").unwrap();
            release.send(()).unwrap();
            assert_eq!(issued.wait(), Receipt::Sent);

            let (unwanted, forbidden) = std::sync::mpsc::channel();
            let staged = Prepared::stage(move || async move {
                unwanted.send(()).unwrap();
                Some(StatusCode::OK)
            })
            .unwrap();
            assert!(
                writer
                    .with_permission("42", revision, || staged.submit())
                    .is_err()
            );
            assert_eq!(
                forbidden.recv_timeout(Duration::from_secs(5)),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            );
            let interrupted = Prepared::stage(|| async {
                panic!("worker interrupted after accepting the request")
            })
            .unwrap()
            .submit()
            .unwrap();
            assert_eq!(interrupted.wait(), Receipt::Uncertain);
        })
        .await
        .unwrap()
    })
}

#[test]
fn planner_body_retains_link_metadata_and_checks_exact_independent_readback() {
    let mut original = evidence("7");
    let mut desired = original.route.clone();
    desired.stops.push(Stop {
        name: "Peak".into(),
        lat: -12.,
        lon: -4.,
        highlight: Some("903".into()),
    });
    let req = Request::edit("42", &original, &desired, None).unwrap();
    let body = wire(&req, Method::PUT).unwrap();
    let items = &body["path"];
    assert_eq!(items[1], original.document["path"][1]);
    assert_eq!(items[2]["reference"]["id"], "903");
    assert_eq!(body["unrelated"], original.document["unrelated"]);
    assert_eq!(body["status"], original.document["status"]);
    assert!(body.get("replan").is_none() && body.get("publish").is_none());
    let mut saved = Evidence {
        route: desired.clone(),
        document: body,
        planner: req.expected_planner().cloned(),
        export: original.export.clone(),
    };
    saved.route.revision = "two".into();
    let check = req.readback();
    check.verify(&saved, &desired).unwrap();
    saved.export[0][0].ele = None;
    assert!(check.verify(&saved, &desired).is_err());
    saved.export = original.export.clone();
    saved.planner.as_mut().unwrap().timeline[0][1] = Moment::Milliseconds(1001);
    assert!(check.verify(&saved, &desired).is_err());
    original.document["path"][1]["reference"] = json!({"type":"highlight","id":"987"});
    assert!(Request::edit("42", &original, &desired, None).is_err());
}
