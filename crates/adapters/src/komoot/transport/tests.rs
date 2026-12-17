use super::*;
use crate::komoot::planner::{Leg, Moment};

pub(super) fn evidence(id: &str) -> Evidence {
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
    let document = json!({"id":id.parse::<u64>().unwrap(),"type":"tour_planned","status":"private","changed_at":"one","name":"Valley","description":"Keep this",
    "sport":"hike", "distance":0,"elevation_up":0,"potential_route_update":false,
    "_links":{"self":{"href":"/private"}},
    "summary":{"name":"keep","count":42},"_embedded":{
        "creator":{"username":"42"},
        "coordinates":{"items":coordinates},
        "surfaces":{"items":[{"element":"trail","from":0,"to":4}]},
        "way_types":{"items":[]},
        "directions":{"items":[{"type":"follow","index":1}]},
        "timeline":{"page":{"number":0,"totalPages":1,"totalElements":3},"_embedded":{"items":[
            {"index":0,"type":"point","_embedded":{"reference":{"location":{"lat":-14.,"lng":-4.}}}},
            {"index":1,"type":"highlight","_embedded":{"reference":{"type":"highlight_point","id":742,"name":"Lake","mid_point":{"lat":-13.,"lng":-4.}}}},
            {"index":4,"type":"point","_embedded":{"reference":{"location":{"lat":-10.,"lng":-4.}}}}
        ]}}
    },
    "segments":planner.segments(),"path":[
        {"index":0,"location":{"lat":-14.,"lng":-4.}},
        {"index":1,"name":"Lake","location":{"lat":-13.,"lng":-4.},
            "reference":"hlp:742","referenceKey":"hlp","metadata":{"provider":"original"}},
        {"index":4,"location":{"lat":-10.,"lng":-4.}}
    ]});
    let planner = document::capture(&document, &route, "42").unwrap();
    Evidence {
        export: route.segments.clone(),
        route,
        document,
        planner: Some(planner),
    }
}

const TOUR_URL: &str = "https://api.komoot.de/v007/tours/7";

fn wire(request: &Request, method: Method) -> Option<Value> {
    let client = write_client().unwrap();
    let account = Session::from_token("42", "fixture".into()).unwrap();
    let req = request.build(&client, &account).unwrap();
    assert_eq!(*req.method(), method);
    assert_eq!(req.url().as_str(), TOUR_URL);
    assert_eq!(
        req.headers()[reqwest::header::ACCEPT],
        "application/hal+json"
    );
    assert!(req.headers()[reqwest::header::AUTHORIZATION].is_sensitive());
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
            assert_eq!(request.url().as_str(), TOUR_URL);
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
    assert_eq!(items[2]["reference"], "hlp:903");
    assert_eq!(items[2]["referenceKey"], "hlp");
    assert!(items[2].get("name").is_none());
    assert_eq!(items[2]["location"]["alt"], 20.);
    assert_eq!(body["summary"], original.document["summary"]);
    assert_eq!(body["status"], original.document["status"]);
    assert_eq!(body["id"], 7);
    for key in [
        "replan",
        "publish",
        "_links",
        "changed_at",
        "potential_route_update",
    ] {
        assert!(body.get(key).is_none());
    }
    assert_eq!(body["_embedded"].as_object().unwrap().len(), 4);
    for key in ["coordinates", "way_types", "directions", "surfaces"] {
        assert_eq!(body["_embedded"][key], original.document["_embedded"][key]);
    }
    let mut document = original.document.clone();
    document["path"] = body["path"].clone();
    document["segments"] = body["segments"].clone();
    document["changed_at"] = json!("two");
    let timeline = &mut document["_embedded"]["timeline"];
    timeline["page"]["totalElements"] = json!(4);
    timeline["_embedded"]["items"].as_array_mut().unwrap().insert(2,json!({
        "index":2,"type":"highlight","_embedded":{"reference":{
            "type":"highlight_point","id":903,"name":"Peak","mid_point":{"lat":-12.,"lng":-4.}
        }}
    }));
    let mut actual = desired.clone();
    actual.revision = "two".into();
    assert_eq!(crate::komoot::itinerary(&document).unwrap(), desired.stops);
    let mut saved = Evidence {
        planner: Some(document::capture(&document, &actual, "42").unwrap()),
        route: actual,
        document,
        export: original.export.clone(),
    };
    let check = req.readback();
    check.verify(&saved, &desired).unwrap();
    let mut restored = original.route.clone();
    restored.revision.clone_from(&saved.route.revision);
    let undo = Request::edit("42", &saved, &restored, original.planner.as_ref()).unwrap();
    let restored_body = wire(&undo, Method::PUT).unwrap();
    assert_eq!(restored_body["path"], original.document["path"]);
    assert_eq!(restored_body["segments"], original.document["segments"]);
    let mut drift = saved.document.clone();
    drift["_embedded"]["directions"]["items"][0]["type"] = json!("turn");
    let expected = saved.planner.clone();
    saved.planner = Some(document::capture(&drift, &saved.route, "42").unwrap());
    assert!(check.verify(&saved, &desired).is_err());
    saved.planner = expected;
    saved.export[0][0].ele = None;
    assert!(check.verify(&saved, &desired).is_err());
    saved.export = original.export.clone();
    saved.planner.as_mut().unwrap().timeline[0][1] = Moment::Milliseconds(1001);
    assert!(check.verify(&saved, &desired).is_err());
    original.document["path"][1]["reference"] = json!({"type":"highlight","id":"987"});
    assert!(Request::edit("42", &original, &desired, None).is_err());
}

fn with_lookout(source: &Route) -> Route {
    let mut desired = source.clone();
    desired.stops.push(Stop {
        name: "Lookout".into(),
        lat: -12.,
        lon: -4.,
        highlight: None,
    });
    desired
}

#[test]
fn connected_replacement_rejects_malformed_annotations_before_put() {
    for (section, rows) in [
        ("surfaces", json!([{"element":"sb#gravel"}])),
        ("surfaces", json!([{"from":0,"to":5,"element":"trail"}])),
        ("surfaces", json!([{"from":2,"to":2,"element":"trail"}])),
        (
            "surfaces",
            json!([{"from":1,"to":3,"element":"trail"},{"from":2,"to":4,"element":"path"}]),
        ),
        ("way_types", json!([{"from":0,"to":3}])),
        ("way_types", json!([{"from":0,"to":3,"element":" "}])),
        (
            "way_types",
            json!([{"from":3,"to":1,"element":"wt#cycleway"}]),
        ),
        ("way_types", json!([{"from":0.5,"to":2,"element":"wt#way"}])),
        ("directions", json!([{"type":"straight"}])),
        ("directions", json!([{"index":1,"type":null}])),
        ("directions", json!([{"index":-1,"type":"turn"}])),
        ("directions", json!([{"index":5,"type":"follow"}])),
    ] {
        let mut source = evidence("7");
        source.document["_embedded"][section]["items"] = rows;
        // Simulate a fresh read by computing the evidence from the modified document.
        let captured = document::capture(&source.document, &source.route, "42");
        assert!(captured.is_err(), "{section}");
        source.planner = Planner::from_document(&source.document, &source.route).ok();
        let desired = with_lookout(&source.route);
        assert!(Request::edit("42", &source, &desired, None).is_err());
        let mut text = source.route.clone();
        text.description = "Check map".into();
        let patch = Request::edit("42", &source, &text, None).unwrap();
        assert_eq!(
            wire(&patch, Method::PATCH),
            Some(json!({"description":"Check map"}))
        );
    }
}

#[test]
fn connected_replacement_preserves_valid_annotation_variants() {
    let mut source = evidence("7");
    let embedded = &mut source.document["_embedded"];
    embedded["surfaces"]["items"] = json!([]);
    embedded["way_types"]["items"] = json!([
        {"from":0,"to":2,"element":"wt#cycleway"},
        {"from":2,"to":4,"element":"unfamiliar","opaque":{"speed":10}}
    ]);
    embedded["directions"]["items"] = json!([
        {"index":0,"type":"start"},
        {"index":2,"type":"turn","extra":"preserve"},
        {"index":2,"type":"unfamiliar"},
        {"index":4,"type":"finish"}
    ]);
    source.planner = Some(document::capture(&source.document, &source.route, "42").unwrap());
    let desired = with_lookout(&source.route);
    let body = wire(
        &Request::edit("42", &source, &desired, None).unwrap(),
        Method::PUT,
    )
    .unwrap();
    for key in ["surfaces", "way_types", "directions"] {
        assert_eq!(body["_embedded"][key], source.document["_embedded"][key]);
    }
}

#[test]
fn connected_replacement_avoids_lossy_millisecond_round_trips_without_blocking_text() {
    for (index, ms, allowed) in [
        (1, 1_001_u64, false),
        (4, 4_001, true),
        (4, 1_035_570, false),
        (4, 8_286_309, false),
        (4, 1 << 53, false),
        (4, u64::MAX, false),
    ] {
        let mut source = evidence("7");
        source.document["_embedded"]["coordinates"]["items"][index]["t"] = json!(ms);
        source.planner = Some(document::capture(&source.document, &source.route, "42").unwrap());
        let desired = with_lookout(&source.route);
        let put = Request::edit("42", &source, &desired, None);
        assert_eq!(put.is_ok(), allowed, "{ms}");
        let mut text = source.route.clone();
        text.title = "Trail".into();
        let patch = Request::edit("42", &source, &text, None).unwrap();
        assert_eq!(wire(&patch, Method::PATCH), Some(json!({"name":"Trail"})));
        assert_eq!(patch.expected_planner(), source.planner.as_ref());
    }
}

#[test]
fn connected_replacement_refuses_incomplete_unknown_or_conflicting_fields() {
    let source = evidence("7");
    assert!(source.has_complete_planner());
    let mut partial = evidence("7");
    partial.planner = Planner::from_document(&partial.document, &partial.route).ok();
    assert!(partial.planner.is_some());
    assert!(!partial.has_complete_planner());
    let desired = with_lookout(&source.route);
    let edit = Request::edit("42", &source, &desired, None).unwrap();
    let body = wire(&edit, Method::PUT).unwrap();
    assert_eq!(
        body["path"][2],
        json!({
            "name":"Lookout", "reference":"cnw:1", "referenceKey":"cnw", "category":27,
            "index":2, "location":{"lat":-12.,"lng":-4.,"alt":20.}
        })
    );
    assert!(Request::edit("8", &source, &desired, None).is_err());
    for (field, invalid) in [
        ("/id", json!("7")),
        ("/potential_route_update", json!(true)),
        ("/path/1/referenceKey", json!("cnw")),
        ("/_embedded/creator/username", json!(43)),
        ("/_embedded/timeline/page/totalElements", json!(1)),
        (
            "/_embedded/timeline/_embedded/items/1/_embedded/reference/id",
            json!(55),
        ),
        (
            "/_embedded/timeline/_embedded/items/1/_embedded/reference/mid_point/lat",
            json!(-13.1),
        ),
        ("/_embedded/timeline/_embedded/items/1/index", json!(2)),
        ("/_embedded/surfaces/items", json!([{}])),
        ("/_embedded/coordinates/items/0/t", json!(1)),
    ] {
        let mut bad = evidence("7");
        *bad.document.pointer_mut(field).unwrap() = invalid;
        assert!(
            document::capture(&bad.document, &bad.route, "42").is_err(),
            "{field}"
        );
        assert!(
            Request::edit("42", &bad, &desired, None).is_err(),
            "{field}"
        );
    }
    for key in [
        "coordinates",
        "surfaces",
        "directions",
        "way_types",
        "timeline",
    ] {
        let mut bad = evidence("7");
        bad.document["_embedded"][key]["_links"] = json!({"next":{"href":"/more"}});
        assert!(Request::edit("42", &bad, &desired, None).is_err());
        bad.document["_embedded"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(Request::edit("42", &bad, &desired, None).is_err());
    }
    let mut undocumented = evidence("7");
    undocumented.document["new_field"] = json!(false);
    assert!(Request::edit("42", &undocumented, &desired, None).is_err());
    let mut edited_before_send = evidence("7");
    edited_before_send.document["summary"]["new_field"] = json!(true);
    assert!(Request::edit("42", &edited_before_send, &desired, None).is_err());

    let mut text = source.route.clone();
    text.title = "Hill".into();
    let local = Request::fixture_edit("42", &source, &text, None).unwrap();
    let account = Session::from_token("42", "fixture".into()).unwrap();
    assert!(local.build(&write_client().unwrap(), &account).is_err());
}

#[test]
fn narrow_readback_checks_all_unedited_metadata_without_requiring_a_complete_planner() {
    for partial in [true, false] {
        let mut source = evidence("7");
        source.document["potential_route_update"] = json!(true);
        source.planner =
            partial.then(|| Planner::from_document(&source.document, &source.route).unwrap());
        assert!(!source.has_complete_planner());
        let mut desired = source.route.clone();
        desired.title = "Hilltop".into();
        desired.description = "Check map".into();
        let patch = Request::edit("42", &source, &desired, None).unwrap();
        assert_eq!(
            wire(&patch, Method::PATCH),
            Some(json!({"name":"Hilltop","description":"Check map"}))
        );
        let check = patch.readback();
        source.route = desired.clone();
        source.route.revision = "two".into();
        source.document["changed_at"] = json!("two");
        source.document["name"] = json!("Hilltop");
        source.document["description"] = json!("Check map");
        source.document["map_image_preview"] = json!({"src":"new generated URL"});
        source.document["_embedded"]["creator"]["display_name"] = json!("Updated profile");
        source.document["_embedded"]["timeline"]["_links"] = json!({"self":{"href":"/rotated"}});
        source.document["_embedded"]["timeline"]["_embedded"]["items"][1]["_links"] =
            json!({"self":{"href":"/different"}});
        if partial {
            source.planner = Some(Planner::from_document(&source.document, &source.route).unwrap());
        }
        check.verify(&source, &desired).unwrap();
        for (field, change) in [
            ("/path/1/metadata/provider", json!("different")),
            ("/path/1/name", json!("renamed")),
            ("/_embedded/coordinates/items/1/t", json!(1001)),
            ("/_embedded/timeline/_embedded/items/1/index", json!(2)),
            (
                "/_embedded/way_types/items",
                json!([{"from":0,"to":4,"element":"road"}]),
            ),
            ("/_embedded/directions/items/0/type", json!("turn")),
            ("/_embedded/surfaces/items/0/element", json!("sand")),
            ("/summary/count", json!(7)),
            ("/potential_route_update", json!(false)),
        ] {
            let item = source.document.pointer_mut(field).unwrap();
            let previous = std::mem::replace(item, change);
            assert!(check.verify(&source, &desired).is_err(), "{field}");
            *source.document.pointer_mut(field).unwrap() = previous;
        }
        source.document["_embedded"]["timeline"]["_links"]["next"] = json!({"href":"/more"});
        assert!(check.verify(&source, &desired).is_err());
    }
}
