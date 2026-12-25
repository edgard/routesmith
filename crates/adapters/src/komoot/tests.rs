use super::*;
use serde_json::json;
use std::{cell::RefCell, collections::VecDeque};

const EMAIL: &str = "rider+test@example.invalid";
const INPUT: &str = "synthetic input";
const ACCOUNT: &str = "42";
const ISSUED: &str = "synthetic issued session";
const GPX: &str = r#"<?xml version="1.0"?>
<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1">
  <trk>
    <name>Orchard</name>
    <trkseg>
      <trkpt lat="-15.5" lon="-78.4"><ele>342</ele></trkpt>
      <trkpt lat="-15.4" lon="-78.3"/>
    </trkseg>
    <trkseg>
      <trkpt lat="-15.2" lon="-78.1"><ele>144</ele></trkpt>
      <trkpt lat="-15.4" lon="-78.4"></trkpt>
    </trkseg>
  </trk>
</gpx>"#;

fn session() -> Session {
    Session::from_token(ACCOUNT, ISSUED.into()).unwrap()
}

fn tour(id: u64) -> Value {
    json!({
        "id": id, "type": "tour_planned", "name": "Orchard",
        "sport": "gravel_cycling", "status": "private",
        "changed_at": "2026-03-04T15:00:29Z",
        "distance": 9850, "elevation_up": 456.7,
        "_embedded": { "creator": { "username": 42 } },
        "start_point": { "name": "South valley" }
    })
}

fn detail(id: u64) -> Value {
    let mut tour = tour(id);
    tour["_embedded"]["coordinates"] = json!({"items":[
        {"lat":-15.5,"lng":-78.4,"alt":342},
        {"lat":-15.4,"lng":-78.3,"alt":null},
        {"lat":-15.2,"lng":-78.1},
        {"lat":-15.4,"lng":-78.4,"alt":144.5}
    ]});
    tour["path"] = json!([
        {"index":0,"location":{"lat":-15.5,"lng":-78.4}},
        {"index":2,"name":"View","location":{"lat":-15.2,"lng":-78.1}},
        {"index":3,"location":{"lat":-15.4,"lng":-78.4}}
    ]);
    tour
}

fn page(number: usize, total: usize, tours: &[Value]) -> Value {
    json!({
        "_links": {"self": {"href": "/v007/users/42/tours/"}},
        "_embedded": {"tours": tours},
        "page": {"number": number, "size":2, "totalElements":total, "totalPages":total.div_ceil(2)}
    })
}

fn response(body: Value) -> Option<Vec<u8>> {
    Some(serde_json::to_vec(&body).unwrap())
}

struct Fake {
    responses: RefCell<VecDeque<Option<Vec<u8>>>>,
    calls: RefCell<Vec<Url>>,
}

impl Fake {
    fn new(responses: impl IntoIterator<Item = Option<Vec<u8>>>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().collect()),
            calls: RefCell::default(),
        }
    }

    fn inventory(pages: impl IntoIterator<Item = Value>) -> Self {
        Self::new(pages.into_iter().map(response))
    }
}

impl Reader for Fake {
    fn get(
        &self,
        resource: Resource,
        url: Url,
        user: &str,
        secret: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        assert_eq!(url.origin().ascii_serialization(), API);
        assert!(!url.as_str().contains(secret));
        if resource == Resource::Login {
            assert_eq!(user, EMAIL);
            assert_eq!(secret, INPUT);
            assert_eq!(
                url.path(),
                "/v006/account/email/rider+test@example.invalid/"
            );
        } else {
            assert_eq!(user, ACCOUNT);
            assert_eq!(secret, ISSUED);
            if resource == Resource::Inventory {
                assert_eq!(url.path(), "/v007/users/42/tours/");
                assert!(
                    url.query_pairs()
                        .any(|(k, v)| k == "type" && v == "tour_planned")
                );
                assert!(!url.query_pairs().any(|(k, _)| k == "status"));
            }
        }
        self.calls.borrow_mut().push(url);
        self.responses
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| OFFLINE.into())
    }
}

#[test]
fn fresh_login_retains_only_the_issued_session() {
    let reply = json!({"username":ACCOUNT, "password":ISSUED, "email":EMAIL});
    let pending = Fake::inventory([reply.clone(), page(0, 0, &[])]);
    let account = authenticate(&pending, EMAIL, INPUT).unwrap();
    assert_eq!(account.account, ACCOUNT);
    assert_eq!(pending.calls.borrow().len(), 1);
    list(&pending, &account).unwrap();
    for (field, invalid) in [
        ("email", "other@example.invalid"),
        ("password", INPUT),
        ("password", " synthetic input "),
        ("username", ".."),
        ("password", ""),
    ] {
        let mut bad = reply.clone();
        bad[field] = json!(invalid);
        let error = authenticate(&Fake::inventory([bad]), EMAIL, INPUT)
            .err()
            .unwrap();
        assert_eq!(error, SIGN_IN);
        assert!(!error.contains(EMAIL) && !error.contains(ISSUED) && !error.contains(INPUT));
    }
    let fake = Fake::new([]);
    assert!(authenticate(&fake, "other/@domain.test", INPUT).is_err());
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn transport_rejects_redirects_diagnostics_and_oversized_login_bodies() {
    let diagnostics = format!("{EMAIL} {INPUT} {ISSUED}");
    for (resource, status, expected) in [
        (Resource::Login, StatusCode::NOT_FOUND, SIGN_IN),
        (Resource::Inventory, StatusCode::NOT_FOUND, CHANGED),
        (Resource::Inventory, StatusCode::FORBIDDEN, SIGN_IN),
        (Resource::Gpx, StatusCode::UNAUTHORIZED, SIGN_IN),
        (Resource::Detail, StatusCode::TEMPORARY_REDIRECT, OFFLINE),
        (Resource::Login, StatusCode::BAD_GATEWAY, OFFLINE),
    ] {
        assert_eq!(
            response_body(resource, status, diagnostics.as_bytes()).unwrap_err(),
            expected
        );
    }
    for resource in [Resource::Detail, Resource::Gpx] {
        assert!(
            response_body(resource, StatusCode::FORBIDDEN, diagnostics.as_bytes())
                .unwrap()
                .is_none()
        );
    }
    let too_large = std::io::repeat(0);
    assert_eq!(
        response_body(Resource::Login, StatusCode::OK, too_large).unwrap_err(),
        INCOMPLETE
    );
}

#[test]
fn an_empty_hal_collection_needs_coherent_account_scope_and_two_successful_reads() {
    let mut empty = page(0, 0, &[]);
    empty.as_object_mut().unwrap().remove("_embedded");
    let verified = Fake::inventory([empty.clone(), empty.clone()]);
    assert!(
        discover(&verified, &session(), |_, _| {})
            .unwrap()
            .is_empty()
    );
    assert_eq!(verified.calls.borrow().len(), 2);
    let interrupted = Fake::inventory([empty.clone()]);
    assert_eq!(
        discover(&interrupted, &session(), |_, _| {}).unwrap_err(),
        OFFLINE
    );
    for href in ["?page=2", "?status=public", "?type=tour_recorded", ""] {
        let mut filtered = empty.clone();
        filtered["_links"]["self"]["href"] = json!(href);
        assert!(list(&Fake::inventory([filtered]), &session()).is_err());
    }
    empty.as_object_mut().unwrap().remove("_links");
    assert!(list(&Fake::inventory([empty]), &session()).is_err());
}

#[test]
fn locked_track_keeps_known_itinerary_without_authorizing_an_export() {
    let listing = page(0, 1, &[tour(7)]);
    let mut route = detail(7);
    route["description"] = json!("Rider description");
    for locked in [true, false] {
        let mut fixtures = vec![response(listing.clone())];
        if locked {
            fixtures.extend([response(route.clone()), None]);
        } else {
            route["_embedded"]
                .as_object_mut()
                .unwrap()
                .remove("coordinates");
            fixtures.push(response(route.clone()));
        }
        fixtures.push(response(listing.clone()));
        let fake = Fake::new(fixtures);
        let loaded = discover(&fake, &session(), |_, _| {}).unwrap();
        assert_eq!(loaded[0].description, "Rider description");
        assert_eq!(loaded[0].stops[0].name, "View");
        assert!(loaded[0].segments.is_empty());
        assert_eq!(
            track::verify(&fake, &session(), &loaded[0]).unwrap_err(),
            UNVERIFIED
        );
        assert_eq!(fake.calls.borrow().len(), if locked { 4 } else { 3 });
    }
}

#[test]
fn every_page_counts_but_only_owned_plans_reach_the_library() {
    let mut friends = tour(8);
    friends["status"] = json!("friends");
    let mut different = tour(9);
    different["_embedded"]["creator"]["username"] = json!("1234");
    let mut recorded = tour(10);
    recorded["type"] = json!("tour_recorded");
    let mut public = tour(11);
    public["status"] = json!("public");
    public["sport"] = json!("unexpected_value");
    let mut first = page(0, 5, &[tour(7), friends]);
    first["_links"]["next"] = json!({"href":"https://external.invalid/tours/"});
    let fake = Fake::inventory([
        first,
        page(1, 5, &[different, recorded]),
        page(2, 5, &[public]),
    ]);
    let routes = list(&fake, &session()).unwrap();
    assert_eq!(routes.len(), 3);
    assert_eq!(
        routes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["7", "8", "11"]
    );
    assert_eq!(routes[0].visibility, "Private");
    assert_eq!(routes[0].distance, 9.85);
    assert_eq!(routes[0].ascent, 456.7);
    assert_eq!(routes[0].sport, "Gravel");
    assert_eq!(routes[1].visibility, "Friends only");
    assert_eq!(routes[2].visibility, "Public");
    assert_eq!(routes[2].sport, "Unknown");
    assert_eq!(fake.calls.borrow().len(), 3);
    for (i, u) in fake.calls.borrow().iter().enumerate() {
        assert!(
            u.query_pairs()
                .any(|(k, v)| k == "page" && v == i.to_string())
        );
    }
}

#[test]
fn page_errors_never_return_partial_or_empty_success() {
    let first = page(0, 3, &[tour(7), tour(8)]);
    for replies in [
        vec![first.clone()], // Missing final page.
        vec![first.clone(), page(2, 3, &[tour(9)])],
        vec![first.clone(), page(1, 3, &[tour(8)])],
        vec![first, page(1, 4, &[tour(9), tour(10)])],
        vec![page(0, 2, &[tour(7)])],
        vec![page(0, 1, &[])],
        vec![json!({"page":{"number":0,"totalElements":0}})],
    ] {
        assert!(list(&Fake::inventory(replies), &session()).is_err());
    }
}

#[test]
fn ownership_and_account_drift_and_missing_metrics_are_not_absence() {
    for key in [
        "id",
        "type",
        "changed_at",
        "distance",
        "elevation_up",
        "_embedded",
    ] {
        let mut row = tour(7);
        row.as_object_mut().unwrap().remove(key);
        assert!(list(&Fake::inventory([page(0, 1, &[row])]), &session()).is_err());
    }
    let mut row = tour(7);
    row["_links"] =
        json!({"creator":{"href":"https://api.komoot.de/v007/users/43/profile_embedded"}});
    assert!(list(&Fake::inventory([page(0, 1, &[row])]), &session()).is_err());
    let mut wrong_account = page(0, 0, &[]);
    wrong_account["_links"]["self"]["href"] = json!("/v007/users/43/tours/");
    assert_eq!(
        list(&Fake::inventory([wrong_account]), &session()).unwrap_err(),
        CHANGED
    );
}

#[test]
fn refresh_preserves_signed_points_exact_segments_and_missing_elevation() {
    let start = page(0, 1, &[tour(7)]);
    let fake = Fake::new([
        response(start.clone()),
        response(detail(7)),
        Some(GPX.into()),
        response(start),
    ]);
    let mut progress = Vec::new();
    let results = discover(&fake, &session(), |n, total| progress.push((n, total))).unwrap();
    assert_eq!(progress, [(0, 1), (1, 1)]);
    let route = &results[0];
    assert_eq!(route.segments.len(), 2);
    assert_eq!(
        route.segments[0][0],
        Point {
            lat: -15.5,
            lon: -78.4,
            ele: Some(342.0)
        }
    );
    assert_eq!(route.segments[0][1].ele, None);
    assert_eq!(route.segments[1][0].ele, Some(144.0));
    assert_eq!(route.segments[1][1].ele, Some(144.5));
    assert_eq!(route.stops[0].name, "View");
    let fresh = Fake::new([
        response(detail(7)),
        Some(format!("{GPX}\r\n").into_bytes()),
        response(detail(7)),
    ]);
    assert_eq!(
        track::verify(&fresh, &session(), route).unwrap(),
        route.segments
    );
    let mut stale = detail(7);
    stale["changed_at"] = json!("later");
    let stale = Fake::new([response(detail(7)), Some(GPX.into()), response(stale)]);
    assert_eq!(
        track::verify(&stale, &session(), route).unwrap_err(),
        CHANGED
    );
    let mut inconsistent = detail(7);
    inconsistent["_embedded"]["coordinates"]["items"][0]["lat"] = json!(-15.50001);
    let changed = Fake::new([
        response(detail(7)),
        Some(GPX.into()),
        response(inconsistent),
    ]);
    assert_eq!(
        track::verify(&changed, &session(), route).unwrap_err(),
        CHANGED
    );
}

#[test]
fn refresh_rechecks_membership_after_retrieving_evidence() {
    let initial = page(0, 1, &[tour(7)]);
    let mut changed = tour(7);
    changed["changed_at"] = json!("later");
    for final_page in [
        page(0, 0, &[]),
        page(0, 1, &[tour(8)]),
        page(0, 1, &[changed]),
    ] {
        let fake = Fake::new([response(initial.clone()), None, response(final_page)]);
        assert_eq!(discover(&fake, &session(), |_, _| {}).unwrap_err(), CHANGED);
    }
    let fake = Fake::new([response(initial.clone()), None, response(initial)]);
    let visible = discover(&fake, &session(), |_, _| {}).unwrap();
    assert!(visible[0].segments.is_empty());
    assert_eq!(visible[0].distance, 9.85);
    let none = Fake::inventory([page(0, 0, &[]), page(0, 0, &[])]);
    assert!(discover(&none, &session(), |_, _| {}).unwrap().is_empty());
}

#[test]
fn listing_note_presence_survives_cache_checks_and_both_passes() {
    let omitted = page(0, 1, &[tour(7)]);
    let mut old = detail(7);
    old["description"] = json!("rider note");
    let cold = Fake::new([
        response(omitted.clone()),
        response(old.clone()),
        Some(GPX.into()),
        response(omitted.clone()),
    ]);
    let cache = discover(&cold, &session(), |_, _| {}).unwrap();
    let listing = |note: Value| {
        let mut r = tour(7);
        r["description"] = note;
        page(0, 1, &[r])
    };
    for list in [omitted.clone(), listing(json!("rider note"))] {
        let fake = Fake::inventory([list.clone(), list]);
        assert_eq!(
            discover_cached(&fake, &session(), &cache, |_, _| {}).unwrap(),
            cache
        );
        assert_eq!(fake.calls.borrow().len(), 2);
    }
    let mut clear = detail(7);
    clear["description"] = json!("");
    for (note, details, expected) in [
        (json!(""), clear.clone(), Some("")),
        (Value::Null, old.clone(), Some("rider note")),
        (json!(""), old, None),
        (Value::Null, detail(7), None),
        (json!(""), detail(7), None),
    ] {
        let page = listing(note);
        let fake = Fake::new([
            response(page.clone()),
            response(details),
            Some(GPX.into()),
            response(page),
        ]);
        let result = discover_cached(&fake, &session(), &cache, |_, _| {});
        if let Some(text) = expected {
            assert_eq!(result.unwrap()[0].description, text);
        } else {
            assert_eq!(result.unwrap_err(), CHANGED);
        }
    }
    for note in [Value::Null, json!("")] {
        let offline = Fake::inventory([listing(note)]);
        assert_eq!(
            discover_cached(&offline, &session(), &cache, |done, _| assert_eq!(done, 0))
                .unwrap_err(),
            OFFLINE
        );
    }
    let drift = Fake::inventory([omitted, listing(json!(""))]);
    assert_eq!(
        discover_cached(&drift, &session(), &cache, |_, _| {}).unwrap_err(),
        CHANGED
    );
    assert_eq!(cache[0].description, "rider note");
}

#[test]
fn warm_reads_recheck_ownership_and_membership_without_touching_unchanged_tours() {
    let listing = page(0, 1, &[tour(7)]);
    let cold = Fake::new([
        response(listing.clone()),
        response(detail(7)),
        Some(GPX.into()),
        response(listing.clone()),
    ]);
    let existing = discover(&cold, &session(), |_, _| {}).unwrap();
    let warm = Fake::inventory([listing.clone(), listing.clone()]);
    assert_eq!(
        discover_cached(&warm, &session(), &existing, |_, _| {}).unwrap(),
        existing
    );
    assert_eq!(warm.calls.borrow().len(), 2);
    for mode in 0..5 {
        let mut stale = existing.clone();
        match mode {
            0 => stale[0].revision = "older".into(),
            1 => stale[0].segments.clear(),
            2 => stale[0].title = "Renamed".into(),
            3 => stale[0].sport = "Hiking".into(),
            _ => stale[0].elevation_fingerprint = None,
        }
        let changed = Fake::new([
            response(listing.clone()),
            response(detail(7)),
            Some(GPX.into()),
            response(listing.clone()),
        ]);
        assert_eq!(
            discover_cached(&changed, &session(), &stale, |_, _| {}).unwrap(),
            existing
        );
        assert_eq!(changed.calls.borrow().len(), 4);
    }
    let drift = Fake::inventory([listing, page(0, 0, &[])]);
    assert_eq!(
        discover_cached(&drift, &session(), &existing, |_, _| {}).unwrap_err(),
        CHANGED
    );
}

#[test]
fn mutation_inventory_keeps_locked_names_and_refetches_the_target_and_keeper() {
    let first = page(0, 3, &[tour(7), tour(8)]);
    let second = page(1, 3, &[tour(9)]);
    let cold = Fake::new([
        response(first.clone()),
        response(second.clone()),
        response(detail(7)),
        Some(GPX.into()),
        None, // A visible, locked, unrelated tour.
        response(detail(9)),
        Some(GPX.into()),
        response(first.clone()),
        response(second.clone()),
    ]);
    let existing = discover(&cold, &session(), |_, _| {}).unwrap();
    assert!(existing[1].segments.is_empty());
    let warm = Fake::new([
        response(first.clone()),
        response(second.clone()),
        None,
        response(first.clone()),
        response(second.clone()),
    ]);
    assert_eq!(
        discover_with(&warm, &session(), &existing, Some(&[]), |_, _| {}).unwrap(),
        existing
    );
    assert_eq!(warm.calls.borrow().len(), 5);
    assert_eq!(warm.calls.borrow()[2].path(), "/v007/tours/8");
    let mut renamed = detail(7);
    renamed["description"] = json!("Edited elsewhere");
    let readback = Fake::new([
        response(first.clone()),
        response(second.clone()),
        response(renamed),
        Some(GPX.into()),
        None,
        response(detail(9)),
        Some(GPX.into()),
        response(first.clone()),
        response(second.clone()),
    ]);
    let observed = discover_with(
        &readback,
        &session(),
        &existing,
        Some(&["7", "9"]),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(observed[0].description, "Edited elsewhere");
    assert_eq!(observed[1..], existing[1..]);
    let calls = readback.calls.borrow();
    assert_eq!(calls.len(), 9);
    assert_eq!(calls[2].path(), "/v007/tours/7");
    assert_eq!(calls[3].path(), "/v007/tours/7.gpx");
    assert_eq!(calls[4].path(), "/v007/tours/8");
    assert_eq!(calls[5].path(), "/v007/tours/9");
    assert_eq!(calls[6].path(), "/v007/tours/9.gpx");
    let drift = Fake::new([
        response(first.clone()),
        response(second),
        None,
        response(first),
        response(page(1, 3, &[tour(10)])),
    ]);
    assert_eq!(
        discover_with(&drift, &session(), &existing, Some(&[]), |_, _| {}).unwrap_err(),
        CHANGED
    );
}

#[test]
fn malformed_first_coordinate_page_cannot_be_replaced_by_a_valid_linked_timeline() {
    let route = route(&tour(7), ACCOUNT).unwrap().unwrap();
    let mut partial = detail(7);
    partial["path"][1]["reference"] = json!("hlp:123");
    partial["path"][1]["name"] = Value::Null;
    partial["_embedded"]["coordinates"]["_links"] = json!({"next":{"href":"/more"}});
    let fake = Fake::new([
        response(partial.clone()),
        response(detail(7)),
        Some(GPX.into()),
    ]);
    assert!(track::inspect(&fake, &session(), &route).is_err());
    assert_eq!(fake.calls.borrow().len(), 1);
    let listing = page(0, 1, &[tour(7)]);
    let refresh = Fake::inventory([
        listing.clone(),
        partial.clone(),
        partial.clone(),
        listing.clone(),
    ]);
    let visible = discover(&refresh, &session(), |_, _| {}).unwrap();
    assert_eq!(visible.len(), 1);
    assert!(visible[0].segments.is_empty());
    partial["_embedded"]["creator"]["username"] = json!(999);
    let changed = Fake::inventory([listing, partial]);
    assert_eq!(
        discover(&changed, &session(), |_, _| {}).unwrap_err(),
        CHANGED
    );
}

#[test]
fn preflight_rechecks_unavailable_cache_even_for_an_unselected_route() {
    let listing = page(0, 1, &[tour(7)]);
    let cached = route(&tour(7), ACCOUNT).unwrap().unwrap();
    let fake = Fake::new([
        response(listing.clone()),
        response(detail(7)),
        Some(b"broken".to_vec()),
        response(listing),
    ]);
    assert_eq!(
        discover_with(&fake, &session(), &[cached], Some(&[]), |_, _| {}).unwrap_err(),
        UNVERIFIED
    );
    assert_eq!(fake.calls.borrow().len(), 3);
}

#[test]
fn wrong_owner_wrong_revision_or_changed_id_invalidates_refresh() {
    for path in ["/_embedded/creator/username", "/changed_at", "/id"] {
        let mut stale = detail(7);
        *stale.pointer_mut(path).unwrap() = json!("888");
        let fake = Fake::inventory([page(0, 1, &[tour(7)]), stale]);
        assert_eq!(discover(&fake, &session(), |_, _| {}).unwrap_err(), CHANGED);
    }
}

#[test]
fn mismatched_download_still_blocks_mutation_and_readback() {
    for bad in [
        GPX.replace("-15.2", "-15.200001"),
        GPX.replace("342", "NaN"),
        GPX.replace("trkseg", "route"),
        GPX.replace("gpx", "unknown"),
        GPX.replace("</gpx>", "<rte><rtept lat=\"0\" lon=\"0\"/></rte></gpx>"),
        GPX.replace("</trkseg>\n    <trkseg>", "</trkseg></trk><trk><trkseg>"),
        format!("{GPX}<gpx/>"),
        GPX.replace("<trkpt lat=\"-15.4\" lon=\"-78.3\"/>", ""),
        "".to_owned(),
    ] {
        for targets in [&[][..], &["7"][..]] {
            let fake = Fake::new([
                response(page(0, 1, &[tour(7)])),
                response(detail(7)),
                Some(bad.as_bytes().to_vec()),
            ]);
            assert_eq!(
                discover_with(&fake, &session(), &[], Some(targets), |_, _| {}).unwrap_err(),
                UNVERIFIED
            );
            assert_eq!(fake.calls.borrow().len(), 3);
        }
    }
}

#[test]
fn stop_serializes_with_first_poll_and_prevents_later_discovery_reads() {
    use crate::store::Store;
    use std::sync::Barrier;
    struct Gated<'a> {
        reader: discovery::Discovery<'a>,
        fake: Fake,
        limit: usize,
        actor: &'a Store,
    }
    impl Reader for Gated<'_> {
        fn get(
            &self,
            resource: Resource,
            url: Url,
            user: &str,
            secret: &str,
        ) -> Result<Option<Vec<u8>>, String> {
            self.reader
                .runtime
                .block_on(
                    self.reader
                        .handoff(user, async { self.fake.get(resource, url, user, secret) }),
                )?
                .inspect(|_| {
                    if self.fake.calls.borrow().len() == self.limit {
                        self.actor.stop_job(ACCOUNT, "job").unwrap();
                    }
                })
        }
    }
    for external in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::at(tmp.path().join("data"), tmp.path().join("cache")).unwrap();
        let store = open();
        let actor = if external { open() } else { store.clone() };
        let publish = |job: &str| {
            store
                .publish_progress(ACCOUNT, &json!({"job":job,"account":ACCOUNT}))
                .unwrap()
        };
        {
            let writer = store.writer().unwrap();
            writer.bootstrap(ACCOUNT).unwrap();
            writer.set_account(Some(ACCOUNT)).unwrap();
        }
        for limit in 0..=8 {
            let _writer = store.writer().unwrap();
            publish("job");
            let mut recorded = tour(9);
            recorded["type"] = json!("tour_recorded");
            let mut first = page(0, 3, &[tour(7), recorded]);
            first["_links"]["next"] = json!({"href":"https://external.invalid/tours/"});
            let fake = Fake::new([
                response(first),
                response(page(1, 3, &[tour(8)])),
                response(detail(7)),
                Some(GPX.replace("-15.2", "-15.200001").into_bytes()),
                response(detail(7)),
                Some(GPX.into()),
                response(detail(8)),
                Some(GPX.into()),
            ]);
            let gated = Gated {
                reader: discovery::Discovery::new(&store, "job").unwrap(),
                fake,
                limit,
                actor: &actor,
            };
            if limit == 0 {
                actor.stop_job(ACCOUNT, "job").unwrap();
            }
            let error = discover(&gated, &session(), |_, _| {}).unwrap_err();
            assert!(error.contains("stopped"), "{error} at {limit}");
            assert_eq!(gated.fake.calls.borrow().len(), limit);
        }
        for stop_first in [true, false] {
            let _writer = store.writer().unwrap();
            publish("replacement");
            assert!(actor.stop_job(ACCOUNT, "job").is_err());
            let reader = discovery::Discovery::new(&store, "replacement").unwrap();
            let barrier = Barrier::new(2);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    barrier.wait();
                    actor.stop_job(ACCOUNT, "replacement").unwrap();
                    barrier.wait();
                });
                let mut polled = false;
                if stop_first {
                    barrier.wait();
                    barrier.wait();
                }
                let result = reader.runtime.block_on(reader.handoff(ACCOUNT, async {
                    polled = true;
                    barrier.wait();
                    tokio::task::yield_now().await;
                    barrier.wait();
                }));
                assert_eq!(result.is_ok(), !stop_first);
                assert_eq!(polled, !stop_first);
            });
        }
    }
}

#[test]
fn transient_gpx_disagreement_reloads_only_that_plan_before_publishing_progress() {
    let listing = page(0, 2, &[tour(7), tour(8)]);
    let fake = Fake::new([
        response(listing.clone()),
        response(detail(7)),
        Some(GPX.into()),
        response(detail(8)),
        Some(GPX.replace("-15.2", "-15.200001").into_bytes()),
        response(detail(8)),
        Some(GPX.into()),
        response(listing),
    ]);
    let mut progress = vec![];
    let routes = discover(&fake, &session(), |done, total| {
        progress.push((done, total))
    })
    .unwrap();
    assert_eq!(progress, [(0, 2), (1, 2), (2, 2)]);
    assert!(
        routes
            .iter()
            .all(|r| r.segments.len() == 2 && r.elevation_fingerprint.is_some())
    );
    assert_eq!(fake.calls.borrow()[5].path(), "/v007/tours/8");
    assert_eq!(fake.calls.borrow()[6].path(), "/v007/tours/8.gpx");
    assert!(fake.responses.borrow().is_empty());
}

#[test]
fn persistent_bad_track_keeps_known_facts_and_healthy_siblings_until_the_next_refresh() {
    let listing = page(0, 2, &[tour(7), tour(8)]);
    let mut doc = detail(7);
    doc["description"] = json!("Known note");
    let bad = GPX.replace("-15.2", "-15.200001");
    let fake = Fake::new([
        response(listing.clone()),
        response(doc.clone()),
        Some(bad.as_bytes().to_vec()),
        response(doc.clone()),
        Some(bad.into_bytes()),
        response(detail(8)),
        Some(GPX.into()),
        response(listing.clone()),
    ]);
    let routes = discover(&fake, &session(), |_, _| {}).unwrap();
    assert_eq!(routes.len(), 2);
    assert_eq!(routes[0].id, "7");
    assert_eq!(routes[0].distance, 9.85);
    assert_eq!(routes[0].description, "Known note");
    assert_eq!(routes[0].stops[0].name, "View");
    assert!(routes[0].segments.is_empty() && routes[0].elevation_fingerprint.is_none());
    assert_eq!(routes[1].segments.len(), 2);
    assert!(routesmith_domain::policy::exact_pairs(&routes, &Default::default()).is_empty());
    assert_eq!(
        track::verify(&fake, &session(), &routes[0]).unwrap_err(),
        UNVERIFIED
    );
    assert_eq!(fake.calls.borrow().len(), 8);
    let retry = Fake::new([
        response(listing.clone()),
        response(doc),
        Some(GPX.into()),
        response(listing),
    ]);
    let recovered = discover_cached(&retry, &session(), &routes, |_, _| {}).unwrap();
    assert_eq!(recovered[0].segments.len(), 2);
    assert_eq!(recovered[1], routes[1]);
    assert_eq!(retry.calls.borrow().len(), 4);
}

#[test]
fn a_retry_cannot_hide_revision_drift_transport_failure_or_an_incomplete_inventory() {
    let first = page(0, 1, &[tour(7)]);
    let start = [
        response(first.clone()),
        response(detail(7)),
        Some(b"broken".to_vec()),
    ];
    let mut changed = detail(7);
    changed["changed_at"] = json!("changed");
    for (tail, expected) in [
        (vec![response(changed)], CHANGED),
        (vec![], OFFLINE),
        (
            vec![
                response(detail(7)),
                Some(b"broken".to_vec()),
                response(page(0, 0, &[])),
            ],
            CHANGED,
        ),
        (
            vec![
                response(detail(7)),
                Some(b"broken".to_vec()),
                response(page(0, 2, &[tour(7)])),
            ],
            INCOMPLETE,
        ),
    ] {
        let fake = Fake::new(start.clone().into_iter().chain(tail));
        assert_eq!(
            discover(&fake, &session(), |_, _| {}).unwrap_err(),
            expected
        );
    }
}

#[test]
fn independent_elevation_profiles_must_each_remain_stable_even_on_a_reused_revision() {
    let start = page(0, 1, &[tour(7)]);
    let gpx = GPX.replace("342", "339.75");
    let fake = Fake::new([
        response(start.clone()),
        response(detail(7)),
        Some(gpx.clone().into_bytes()),
        response(start),
    ]);
    let route = discover(&fake, &session(), |_, _| {}).unwrap().remove(0);
    assert_eq!(route.segments[0][0].ele, Some(342.0));
    let verify = |doc: Value, file: &str| {
        let fake = Fake::new([response(doc.clone()), Some(file.into()), response(doc)]);
        track::verify(&fake, &session(), &route)
    };
    assert_eq!(verify(detail(7), &gpx).unwrap(), route.segments);
    for changed in [
        gpx.replace("339.75", "339.7501"),
        gpx.replace("<ele>339.75</ele>", ""),
        GPX.to_owned(),
    ] {
        assert_eq!(verify(detail(7), &changed).unwrap_err(), CHANGED);
    }
    let mut changed = detail(7);
    // The displayed value stays 144, but its source changed.
    changed["_embedded"]["coordinates"]["items"][2]["alt"] = json!(144);
    assert_eq!(verify(changed, &gpx).unwrap_err(), CHANGED);
}

#[test]
fn mutation_evidence_preserves_the_planner_height_source_even_if_gpx_fills_the_gap() {
    let listing = page(0, 1, &[tour(7)]);
    // Sample 0 has different planner and GPX heights. Sample 2 only has GPX.
    let gpx = GPX.replace("342", "339.75").into_bytes();
    let fake = Fake::new([
        response(listing.clone()),
        response(detail(7)),
        Some(gpx.clone()),
        response(listing),
    ]);
    let route = discover(&fake, &session(), |_, _| {}).unwrap().remove(0);
    let inspect = |document| {
        let reader = Fake::new([
            response(document),
            response(detail(7)),
            Some(gpx.clone()),
            response(detail(7)),
        ]);
        transport::Evidence::read_with(&reader, &session(), &route)
    };
    assert_eq!(inspect(detail(7)).unwrap().export, route.segments);
    for (index, replacement) in [
        (0, None),
        (0, Some(Value::Null)),
        (0, Some(json!(339.75))),
        (0, Some(json!(342.000001))),
        (1, None),
        (2, Some(json!(144))),
        (2, Some(Value::Null)),
    ] {
        let mut document = detail(7);
        let point = &mut document["_embedded"]["coordinates"]["items"][index];
        if let Some(value) = replacement {
            point["alt"] = value;
        } else {
            point.as_object_mut().unwrap().remove("alt");
        }
        assert!(
            inspect(document).is_err(),
            "unexpected planner height at {index}"
        );
    }
}

#[test]
fn coordinate_pages_must_cover_the_whole_track_even_when_the_gpx_agrees() {
    let route = route(&tour(7), ACCOUNT).unwrap().unwrap();
    let mut complete = detail(7);
    complete["_embedded"]["coordinates"]["page"] =
        json!({"number":0,"totalPages":1,"totalElements":4});
    for (field, bad) in [
        ("number", json!(1)),
        ("totalElements", json!(5)),
        ("totalPages", json!(2)),
        ("number", json!(null)),
    ] {
        let mut partial = complete.clone();
        partial["_embedded"]["coordinates"]["page"][field] = bad;
        let fake = Fake::new([response(partial), Some(GPX.into())]);
        assert!(track::inspect(&fake, &session(), &route).is_err());
        assert_eq!(fake.calls.borrow().len(), 1);
    }
    let mut next = complete.clone();
    next["_embedded"]["coordinates"]["_links"] = json!({"next":{"href":"/more"}});
    let fake = Fake::new([response(next), Some(GPX.into())]);
    assert!(track::inspect(&fake, &session(), &route).is_err());
    let fake = Fake::new([response(complete), Some(GPX.into())]);
    assert!(track::inspect(&fake, &session(), &route).unwrap().is_some());
}

#[test]
fn readback_requires_an_independent_not_found_before_counting_disappearance() {
    let listing = page(0, 0, &[]);
    let trial = |middle| {
        let reader = Fake::new([response(listing.clone()), middle, response(listing.clone())]);
        let result = discover_with(&reader, &session(), &[], Some(&["7", "7"]), |_, _| {});
        assert_eq!(reader.calls.borrow()[1].path(), "/v007/tours/7");
        result
    };
    assert!(trial(response(detail(7))).is_err());
    assert!(trial(None).unwrap().is_empty());
    let reader = Fake::inventory([listing.clone(), listing]);
    assert!(discover_with(&reader, &session(), &[], Some(&["7"]), |_, _| {}).is_err());
    assert!(
        response_body(Resource::Absence, StatusCode::NOT_FOUND, std::io::empty())
            .unwrap()
            .is_none()
    );
    for status in [
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::GONE,
        StatusCode::TEMPORARY_REDIRECT,
        StatusCode::SERVICE_UNAVAILABLE,
    ] {
        assert!(response_body(Resource::Absence, status, std::io::empty()).is_err());
    }
}

#[test]
fn mutation_detail_requests_all_sections_and_rejects_reused_revision_geometry_drift() {
    let source = Fake::new([
        response(page(0, 1, &[tour(7)])),
        response(detail(7)),
        Some(GPX.into()),
        response(page(0, 1, &[tour(7)])),
    ]);
    let current = discover(&source, &session(), |_, _| {}).unwrap();
    let reader = Fake::inventory([detail(7)]);
    assert!(
        track::mutation_detail(&reader, &session(), &current[0])
            .unwrap()
            .is_some()
    );
    let calls = reader.calls.borrow();
    assert_eq!(calls[0].path(), "/v007/tours/7");
    let query: HashMap<_, _> = calls[0].query_pairs().collect();
    assert_eq!(
        query["_embedded"],
        "coordinates,way_types,surfaces,directions,timeline"
    );
    assert_eq!(query["directions"], "v2");
    let mut changed = detail(7);
    changed["_embedded"]["coordinates"]["items"][3]["lat"] = json!(0);
    assert!(track::mutation_detail(&Fake::inventory([changed]), &session(), &current[0]).is_err());
}

#[test]
fn full_detail_must_survive_the_gpx_read_even_on_a_reused_revision() {
    let source = Fake::new([
        response(page(0, 1, &[tour(7)])),
        response(detail(7)),
        Some(GPX.into()),
        response(page(0, 1, &[tour(7)])),
    ]);
    let route = discover(&source, &session(), |_, _| {}).unwrap().remove(0);
    let mut doc = detail(7);
    doc["_embedded"]["surfaces"] = json!({"items":[{"element":"sb#gravel","from":0,"to":2}]});
    doc["_embedded"]["directions"] = json!({"items":[{"type":"straight","index":1}]});
    doc["_embedded"]["timeline"] = json!({"_embedded":{"items":[{"index":2}]}});
    let check = |last: Value| {
        let reader = Fake::new([
            response(doc.clone()),
            response(detail(7)),
            Some(GPX.into()),
            response(last),
        ]);
        let proof = transport::Evidence::read_with(&reader, &session(), &route);
        let calls = reader.calls.borrow();
        assert_eq!(calls.len(), 4);
        (proof, calls[0] == calls[3])
    };
    for (field, changed) in [
        ("/_embedded/surfaces/items/0/element", json!("sb#paved")),
        ("/_embedded/directions/items/0/index", json!(2)),
        ("/_embedded/timeline/_embedded/items/0/index", json!(1)),
        ("/path/1/name", json!("Other")),
    ] {
        let mut stale = doc.clone();
        *stale.pointer_mut(field).unwrap() = changed;
        assert!(check(stale).0.is_err(), "{field}");
    }
    let mut changed = doc.clone();
    changed["description"] = json!("Another editor");
    assert!(check(changed).0.is_err());
    let mut same = doc.clone();
    same["_embedded"]["timeline"]["_links"] = json!({"self":{"href":"/new-url"}});
    let (observed, repeated_full_request) = check(same);
    assert!(observed.is_ok() && repeated_full_request);
}
