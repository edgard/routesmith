use super::*;
use crate::Home;
fn point(lat: f64) -> Point {
    Point {
        lat,
        lon: -1.012345,
        ele: Some(625.),
    }
}
fn track() -> Route {
    Route {
        id: "1908504".into(),
        title: "Rider secret".into(),
        sport: "Road cycling".into(),
        place: "private label".into(),
        description: "Existing warning".into(),
        visibility: "Private".into(),
        distance: 12.45,
        ascent: 67.,
        stops: vec![Stop {
            name: "home label".into(),
            lat: 23.,
            lon: 12.,
            highlight: None,
        }],
        segments: vec![vec![
            point(-51.012345),
            point(-51.011111),
            point(-51.010001),
            point(-51.012222),
        ]],
        ..Default::default()
    }
}
fn home() -> Home {
    Home {
        name: "home label".into(),
        lat: -51.012345,
        lon: -1.012345,
        radius: 5,
    }
}
#[test]
fn equivalent_home_points_never_reach_reverse_requests() {
    fn transport(request: RequestBuilder) -> Result<Reply> {
        let request = request.build().unwrap();
        let coords: Vec<f64> = request
            .url()
            .query_pairs()
            .take(2)
            .map(|(_, v)| v.parse().unwrap())
            .collect();
        assert!(coords == [43.00002, -180.] || coords == [43., -179.99998]);
        json_reply(json!({}))
    }
    for private_points in [false, true] {
        for (lat, lon, candidates) in [
            (
                43.,
                180.,
                vec![
                    (43., -180.),
                    (43.000009, -179.999991),
                    (43.00001, -179.99999),
                    (43.00001, 180.),
                    (43., 179.99999),
                ],
            ),
            (90., 10., vec![(90., -100.)]),
            (-90., -50., vec![(-90., 80.)]),
        ] {
            let p = Preferences {
                private_points,
                geocoder: "https://geocode.example/reverse".into(),
                home: Some(Home { lat, lon, ..home() }),
                ..Default::default()
            };
            exercise(&p, transport, |service, _| {
                let mut r = track();
                let mut sent = 0;
                for (lat, lon) in candidates
                    .into_iter()
                    .chain([(43.00002, -180.), (43., -179.99998)])
                {
                    let candidate = Point {
                        lat,
                        lon,
                        ele: None,
                    };
                    r.segments = vec![vec![candidate.clone(), candidate]];
                    for point in geocode_points(&r, &p, true, 1) {
                        (service.transport)(service.reverse_request(point)).unwrap();
                        sent += 1;
                    }
                }
                assert_eq!(sent, if private_points { 2 } else { 0 });
            });
        }
    }
}

#[test]
fn reverse_coordinates_are_endpoint_and_consent_specific() {
    let mut p = Preferences::default();
    let mut r = track();
    assert!(geocode_points(&r, &p, true, 1).is_empty());
    p.geocoder = "https://nominatim.openstreetmap.org./reverse".into();
    p.private_points = true;
    assert!(p.validate().is_err());
    assert!(geocode_points(&r, &p, true, 1).is_empty());
    p.private_points = false;
    r.visibility = "Public".into();
    assert!(geocode_points(&r, &p, false, 1).is_empty());
    assert!(geocode_points(&r, &p, true, 0).is_empty());
    assert!(geocode_points(&r, &p, true, 6).is_empty());
    assert_eq!(geocode_points(&r, &p, true, 5).len(), 3);
    r.visibility = "Friends".into();
    p.geocoder = "https://geocode.example/reverse".into();
    assert!(geocode_points(&r, &p, true, 2).is_empty());
    p.private_points = true;
    p.home = Some(home());
    let points = geocode_points(&r, &p, false, 15);
    assert_eq!(points.len(), 2);
    assert!(points.iter().all(|p| p.lat != home().lat));
    assert!(p.validate().is_ok());
}
#[test]
fn facts_exclude_private_text_and_precise_locations_and_rating_is_required_at_every_stage() {
    let r = track();
    assert!(matches!(
        titles(&facts(&r, &[]), |_, _, _| panic!("No places to send")).unwrap(),
        TitleDecision::Reject(reason) if reason.contains("No AI request")
    ));
    let names = vec!["Tyniec".to_owned()];
    let f = facts(&r, &names);
    let public = json!(f);
    assert_eq!(
        public,
        json!({"sport":"road cycling","places":["Tyniec"],"kilometres":12.5,"ascent_metres":67.})
    );
    for bad in 0..=3 {
        let mut count = 0;
        let result = titles(&f, |_, payload, analyst| {
            assert_eq!(analyst, count == 0);
            let wire = payload.to_string();
            for secret in [
                "secret",
                "private",
                "warning",
                "home",
                "1908504",
                "-51",
                "-1.012345",
            ] {
                assert!(!wire.contains(secret))
            }
            let score = if count == bad { 79 } else { 80 };
            count += 1;
            Ok(Answer {
                score,
                place: "Tyniec".into(),
                title: "Tyniec".into(),
                alternate: "Via Atlantis".into(),
                reason: Some("generic".into()),
                ..Default::default()
            })
        })
        .unwrap();
        match result {
            TitleDecision::Suggest(title, alt) => {
                assert_eq!(bad, 3);
                assert_eq!(title, "Tyniec");
                assert!(alt.is_none());
            }
            TitleDecision::Reject(reason) => {
                assert!(reason.contains(["Place selection", "Draft", "Final review"][bad]));
                assert!(reason.contains("79/100 (minimum 80)"));
                assert!(reason.contains("Too generic"));
            }
        }
        assert_eq!(count, (bad + 1).min(3));
    }
    for title in [
        "Tyniec Loop",
        "Tyniec Atlantis",
        "Tyniec 42",
        "<Tyniec>",
        "Tyniec\nLoop",
        &("Tyniec ".to_owned() + &"loop ".repeat(10)),
    ] {
        assert!(title_problem(title, &names).is_some());
    }
    assert!(
        Answer {
            score: 101,
            ..Default::default()
        }
        .rejection("Draft")
        .is_some()
    );
}

#[test]
fn paired_titles_require_two_distinct_verified_names() {
    let places = ["North Hill".into(), "Lake".into()];
    assert_eq!(title_problem("North Hill & Lake", &places), None);
    for title in [
        "North Hill & Hill",
        "Lake & Lake",
        "Lake & Atlantis",
        "Lake & North Hill & Lake",
    ] {
        assert!(title_problem(title, &places).is_some());
    }
}

#[test]
fn reversing_the_same_pair_is_not_an_alternate() {
    let places = ["Lake".into(), "Hill".into()];
    let result = titles(&facts(&track(), &places), |_, payload, _| {
        assert!(payload["alternate"].is_null());
        Ok(Answer {
            score: 95,
            alternate_score: Some(95),
            place: "Lake".into(),
            title: "Lake & Hill".into(),
            alternate: "Hill & Lake".into(),
            ..Default::default()
        })
    })
    .unwrap();
    assert!(matches!(result, TitleDecision::Suggest(_, None)));
}

#[test]
fn final_review_keeps_only_individually_approved_titles_and_redacts_unknown_reasons() {
    let places = ["Tyniec".into(), "Lake".into()];
    for (score, alternate_score) in [(85, Some(79)), (85, None), (80, Some(80)), (75, Some(90))] {
        let mut call = 0;
        let result = titles(&facts(&track(), &places), |_, _, _| {
            call += 1;
            Ok(Answer {
                place: "Tyniec".into(),
                title: "Tyniec & Lake".into(),
                alternate: "Tyniec".into(),
                score: if call == 3 { score } else { 90 },
                alternate_score,
                reason: Some("private untrusted provider response".into()),
            })
        })
        .unwrap();
        assert_eq!(call, 3);
        match result {
            TitleDecision::Suggest(title, alt) => {
                assert_eq!(title, "Tyniec & Lake");
                assert!(score >= 80);
                assert_eq!(alt.is_some(), alternate_score == Some(80));
            }
            TitleDecision::Reject(reason) => {
                assert_eq!(score, 75);
                assert!(reason.contains("Final review scored 75/100"));
                assert!(!reason.contains("private"));
            }
        }
    }
}

#[test]
fn high_quality_verified_highlights_only_and_no_unrelated_place_claims() {
    let r = track();
    let h = Highlight {
        id: "435".into(),
        label: "Brook".into(),
        sport: r.sport.clone(),
        point: point(-51.011111),
        quality: 80,
        complete: true,
        expires: 1001,
    };
    let linked = existing_highlight(&r, std::slice::from_ref(&h), 1000).unwrap();
    assert_eq!(linked.highlight.as_deref(), Some("435"));
    for other in [
        Highlight {
            quality: 79,
            ..h.clone()
        },
        Highlight {
            expires: 1000,
            ..h.clone()
        },
        Highlight {
            sport: "Hike".into(),
            ..h.clone()
        },
        Highlight {
            complete: false,
            ..h.clone()
        },
        Highlight {
            point: point(-51.015678),
            ..h.clone()
        },
    ] {
        assert!(existing_highlight(&r, &[other], 1000).is_none());
    }
    assert!(existing_highlight(&r, &[h.clone(), h.clone()], 1000).is_none());
    assert!(existing_highlight(&r, &vec![h; 5], 1000).is_none());
    let land = json!({"elements":[{"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Brook","wikidata":"Q2"}}]});
    let nodes = landmarks(&r, &land).unwrap();
    assert!(
        verified_names(
            nodes.clone(),
            &json!({"entities":{"Q2":{"labels":{"en":{"value":"Other"}}}}})
        )
        .is_empty()
    );
    let names = verified_names(
        nodes,
        &json!({"entities":{"Q2":{"labels":{"en":{"value":"Brook"}}}}}),
    );
    assert_eq!(candidate(&r, &names).unwrap().name, "Brook");
    assert!(landmarks(&r, &json!({"elements":[],"remark":"timeout"})).is_err());
    assert!(landmarks(&r, &json!({"elements":vec![json!({});NODE_LIMIT+1]})).is_err());
}
fn exercise(p: &Preferences, transport: Transport, test: impl FnOnce(&mut Remote<'_>, &Store)) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::at(temp.path().join("data"), temp.path().join("cache")).unwrap();
    let writer = store.writer().unwrap();
    writer.bootstrap("710").unwrap();
    let mut service = Remote {
        transport,
        checkpoint: crate::usage::record,
        recording_failed: false,
        client: provider_client(p).unwrap(),
        prefs: p,
        library: BTreeMap::new(),
        routes: &[],
        writer: &writer,
        account: "710",
        pace: BTreeMap::new(),
        selected: 1,
        ai: Some("private-key".into()),
        fallback: |_| Ok("https://api.nextgis.com/personal/overpass".into()),
        highlights: |_, _| Ok(vec![]),
        check_stop: |_, before, desired| {
            assert_eq!(before.stops.len() + 1, desired.stops.len());
            assert_eq!(before.segments, desired.segments);
            Ok(())
        },
    };
    test(&mut service, &store)
}
#[test]
fn sampling_follows_distance_instead_of_point_density_or_gaps() {
    let mut r = track();
    r.segments = vec![
        (0..=120).map(|i| point(0.01 + i as f64 * 0.001)).collect(),
        (0..=6).map(|i| point(5.01 + i as f64 * 0.02)).collect(),
    ];
    let cells = nearby_cells(&r);
    assert_eq!(cells.len(), 6);
    assert_eq!(cells.iter().filter(|(y, _)| *y < 10).count(), 3);
    assert_eq!(cells.iter().filter(|(y, _)| *y >= 250).count(), 3);
    r.sport = "Touring bicycle".into();
    assert_eq!(facts(&r, &[]).sport, "cycling");
}

#[test]
fn titles_cover_separate_areas_while_minor_sights_can_still_be_stops() {
    let mut r = track();
    r.segments[0].push(point(-51.11));
    let nodes = json!({"elements":[
        {"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Crypt","historic":"tomb","wikidata":"Q1"}},
        {"type":"node","lat":-51.0115,"lon":-1.012345,"tags":{"name":"Village","place":"village","wikidata":"Q2"}},
        {"type":"node","lat":-51.013,"lon":-1.012345,"tags":{"name":"Park","leisure":"park","wikidata":"Q3"}},
        {"type":"node","lat":-51.112,"lon":-1.012345,"tags":{"name":"Summit","natural":"peak","wikidata":"Q4"}},
        {"type":"node","lat":-51.14,"lon":-1.012345,"tags":{"name":"Far","place":"town","wikidata":"Q5"}}
    ]});
    let places: Vec<_> = landmarks(&r, &nodes)
        .unwrap()
        .into_iter()
        .map(|(_, mut p)| {
            p.languages.push("en".into());
            p
        })
        .collect();
    assert_eq!(candidate(&r, &places).unwrap().name, "Crypt");
    assert_eq!(
        title_names(&r, places, &BTreeMap::new(), false),
        ["Park", "Summit"]
    );
}

#[test]
fn landscapes_outrank_towns_and_never_supply_stops() {
    let mut r = track();
    r.distance = 140.;
    let full = query(&r, true);
    assert!(full.contains("wr[") && full.contains("is_in(") && full.contains("out tags"));
    assert!(!query(&r, false).contains("wr["));
    let data = json!({"elements":[
        {"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Town","wikidata":"Q1","place":"town"}},
        {"type":"way","tags":{"name":"River","wikidata":"Q2","waterway":"river"}},
        {"type":"relation","tags":{"name":"River","wikidata":"Q2","waterway":"river"}},
        {"type":"area","tags":{"name":"Park","wikidata":"Q3","boundary":"national_park"}},
        {"type":"relation","tags":{"name":"Range","wikidata":"Q4","natural":"mountain_range"}},
        {"type":"relation","tags":{"name":"Road","wikidata":"Q5","highway":"primary"}},
        {"type":"relation","tags":{"name":"Mismatch","wikidata":"Q6","boundary":"protected_area","protect_class":"2"}}
    ]});
    let points = landmarks(&r, &data).unwrap();
    assert_eq!(points.len(), 5);
    let places = verified_names(
        points,
        &json!({"entities":{
            "Q1":{"labels":{"en":{"value":"Town"}}},
            "Q2":{"labels":{"en":{"value":"River"}}},
            "Q3":{"labels":{"en":{"value":"Park"}}},
            "Q4":{"labels":{"en":{"value":"Range"}}},
            "Q6":{"labels":{"en":{"value":"Other"}}}
        }}),
    );
    assert_eq!(candidate(&r, &places).unwrap().name, "Town");
    assert!(candidate(&r, &places[1..]).is_none());
    assert_eq!(
        title_names(&r, places[..2].to_vec(), &BTreeMap::new(), false),
        ["River", "Town"]
    );
    assert_eq!(
        title_names(&r, places, &BTreeMap::new(), false),
        ["Park", "Range", "River"]
    );
    assert!(
        landmarks(
            &r,
            &json!({"elements":vec![data["elements"][1].clone();CELL_LIMIT+1]})
        )
        .is_err()
    );
}

#[test]
fn separate_cells_reward_coverage_without_counting_duplicate_river_segments() {
    let mut r = track();
    r.distance = 65.;
    let river = json!({"type":"way","tags":{"name":"Brook","waterway":"river","wikidata":"Q1"}});
    let park =
        json!({"type":"area","tags":{"name":"Park","boundary":"national_park","wikidata":"Q2"}});
    let end = json!({"type":"count"});
    let elements = json!({"elements":[park,river,river,end,end,river,end]});
    let points = landmarks(&r, &elements).unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!((&*points[0].0, points[0].1.coverage), ("Q1", 2));
    assert_eq!(points[1].1.coverage, 1);
    let places = points
        .into_iter()
        .map(|(_, mut p)| {
            p.languages.push("en".into());
            p
        })
        .collect::<Vec<_>>();
    let mut library = BTreeMap::from([
        (r.id.clone(), title_words("Brook")),
        ("2".into(), title_words("Brookside")),
    ]);
    assert_eq!(
        title_names(&r, places.clone(), &library, false),
        ["Brook", "Park"]
    );
    library.insert("3".into(), title_words("North & BROOK"));
    library.insert("4".into(), title_words("Brook – West"));
    assert_eq!(title_names(&r, places, &library, false), ["Park", "Brook"]);
}

#[test]
fn short_rides_prefer_a_local_park_and_titles_use_one_verified_language() {
    let mut r = track();
    let data = json!({"elements":[
        {"type":"relation","tags":{"name":"Western Range","wikidata":"Q1","natural":"mountain_range"}},
        {"type":"way","tags":{"name":"Rzeka","wikidata":"Q2","waterway":"river"}},
        {"type":"way","geometry":[{"lat":-51.012,"lon":-1.014},{"lat":-51.011,"lon":-1.011}],"bounds":{"minlat":-51.012,"maxlat":-51.010,"minlon":-1.014,"maxlon":-1.011},"tags":{"name":"Park Miejski","wikidata":"Q3","leisure":"park"}},
        {"type":"area","tags":{"name":"Góry","wikidata":"Q4","natural":"mountain_range"}}
    ]});
    let mut places = verified_names(
        landmarks(&r, &data).unwrap(),
        &json!({"entities":{
            "Q1":{"labels":{"en":{"value":"Western Range"},"pl":{"value":"Góry Zachodnie"}}},
            "Q2":{"labels":{"pl":{"value":"Rzeka"},"en":{"value":"Rzeka"}}},
            "Q3":{"labels":{"pl":{"value":"Park Miejski"}}},
            "Q4":{"labels":{"pl":{"value":"Góry"}}}
        }}),
    );
    let library = BTreeMap::new();
    places
        .iter_mut()
        .find(|p| p.name == "Rzeka")
        .unwrap()
        .articles = 6;
    let mut unlabelled = places.clone();
    for p in &mut unlabelled {
        p.languages.clear();
    }
    assert_eq!(
        title_names(&r, unlabelled, &library, false),
        ["Park Miejski"]
    );
    assert_eq!(
        title_names(&r, places.clone(), &library, false),
        ["Park Miejski", "Rzeka"]
    );
    r.distance = 160.;
    let names = title_names(&r, places, &library, false);
    assert_eq!(names, ["Rzeka", "Góry", "Park Miejski"]);
    assert!(title_problem("Rzeka & Western Range", &names).is_some());
    assert!(title_problem("Rzeka Ride", &names).is_some());
    assert!(title_problem("Rzeka & Góry", &names).is_none());
}

#[test]
fn short_titles_prefer_nearby_features_to_enclosing_regions() {
    let mut r = track();
    assert!(query(&r, true).contains("out geom 24"));
    assert!(query(&r, true).contains("village_green"));
    assert!(query(&r, true).contains("neighbourhood"));
    assert!(!query(&r, false).contains("out tags"));
    let park = json!({"type":"relation","bounds":{"minlat":-51.1,"maxlat":-51.0,"minlon":-1.1,"maxlon":-1.0},
        "tags":{"name":"Regional Park","wikidata":"Q1","leisure":"nature_reserve"}});
    let bridge = json!({"type":"way","geometry":[{"lat":-51.012,"lon":-1.014},{"lat":-51.011,"lon":-1.011}],"bounds":{"minlat":-51.012,"maxlat":-51.011,"minlon":-1.014,"maxlon":-1.011},
        "tags":{"name":"Stone Bridge","wikidata":"Q2","man_made":"bridge"}});
    let mut other = bridge.clone();
    other["tags"]["name"] = json!("Far Bridge");
    other["tags"]["wikidata"] = json!("Q3");
    other["bounds"]["minlat"] = json!(-51.006);
    other["bounds"]["maxlat"] = json!(-51.005);
    other["geometry"] = json!([{"lat":-51.006,"lon":-1.014},{"lat":-51.005,"lon":-1.011}]);
    let mut reversed = other.clone();
    reversed["bounds"]["maxlat"] = json!(-51.008);
    let end = json!({"type":"count"});
    let features = landmarks(
        &r,
        &json!({"elements":[park,end,park,end,park,bridge,other,reversed,end]}),
    )
    .unwrap();
    assert_eq!(features.len(), 2);
    let mut reply = json!({"entities":{
        "Q1":{"labels":{"en":{"value":"Regional Park"}}},
        "Q2":{"labels":{"en":{"value":"Stone Bridge"}}}
    }});
    let places = verified_names(features.clone(), &reply);
    assert!(candidate(&r, &places).is_none());
    assert_eq!(
        title_names(&r, places, &BTreeMap::new(), false),
        ["Stone Bridge"]
    );
    reply["entities"]["Q2"] = Value::Null;
    assert_eq!(
        title_names(
            &r,
            verified_names(features, &reply),
            &BTreeMap::new(),
            false
        ),
        ["Regional Park"]
    );
    r.distance = 30.;
    assert!(!query(&r, true).contains("out tags bb"));
    assert!(!query(&r, true).contains("neighbourhood"));
}

#[test]
fn verified_names_keep_their_priority_across_the_short_ride_cutoff() {
    let mut r = track();
    let places = verified_names(
        landmarks(
            &r,
            &json!({"elements":[
                {"type":"way","tags":{"name":"West","waterway":"river","wikidata":"Q1"}},
                {"type":"way","tags":{"name":"East","waterway":"river","wikidata":"Q2"}}
            ]}),
        )
        .unwrap(),
        &json!({"entities":{
            "Q1":{"labels":{"en":{"value":"West"}}},
            "Q2":{"labels":{"en":{"value":"East"}}}
        }}),
    );
    r.title = "Eastern Coast".into();
    assert_eq!(
        title_names(&r, places.clone(), &BTreeMap::new(), false),
        ["West", "East"]
    );
    r.title = "East & Coast".into();
    assert_eq!(
        title_names(&r, places.clone(), &BTreeMap::new(), false),
        ["East", "West"]
    );
    r.distance = 30.;
    assert_eq!(
        title_names(&r, places, &BTreeMap::new(), false),
        ["East", "West"]
    );
}

#[test]
fn prominent_range_can_outweigh_repeated_river_cells_on_long_tours() {
    let mut r = track();
    r.distance = 180.;
    let river = json!({"type":"way","tags":{"name":"Brook","waterway":"river","wikidata":"Q1"}});
    let range =
        json!({"type":"area","tags":{"name":"Alps","natural":"mountain_range","wikidata":"Q2"}});
    let end = json!({"type":"count"});
    let features = landmarks(
        &r,
        &json!({"elements":[river,range,end,river,end,river,end]}),
    )
    .unwrap();
    let mut reply = json!({"entities":{
        "Q1":{"labels":{"en":{"value":"Brook"}},"sitelinks":{"commonswiki":{"title":"Brook"},"enwiki":{"title":""}}},
        "Q2":{"labels":{"en":{"value":"Alps"}}}
    }});
    let library = BTreeMap::new();
    let places = verified_names(features.clone(), &reply);
    assert_eq!(places[0].articles, 0);
    assert_eq!(title_names(&r, places, &library, false), ["Brook", "Alps"]);
    for site in WIKIPEDIAS.split('|') {
        reply["entities"]["Q2"]["sitelinks"][site] = json!({"title":"Alps"});
    }
    let places = verified_names(features.clone(), &reply);
    assert_eq!(
        title_names(&r, places.clone(), &library, false),
        ["Alps", "Brook"]
    );
    r.distance = 14.;
    assert_eq!(title_names(&r, places, &library, false), ["Brook"]);
    reply["entities"]["Q2"]["labels"]["en"]["value"] = json!("Other");
    assert_eq!(verified_names(features, &reply).len(), 1);
}

#[test]
fn approximate_cells_fallback_only_after_opt_in_and_explicit_primary_failure() {
    for unsafe_url in [
        "https://nextgis.com.example/path",
        "http://nextgis.com/p",
        "https://u@nextgis.com/p",
        "https://nextgis.com/",
    ] {
        assert!(fallback_url(unsafe_url).is_err());
    }
    for nextgis in [false, true] {
        let p = Preferences {
            nextgis,
            ..Default::default()
        };
        exercise(
            &p,
            |req| {
                let r = req.build().unwrap();
                let query = std::str::from_utf8(r.body().unwrap().as_bytes().unwrap()).unwrap();
                assert!(
                    !query.contains("012345")
                        && !query.contains("rider")
                        && !query.contains("1908504")
                );
                assert!(query.contains("wikidata"));
                let body = match r.url().host_str().unwrap() {
                    "overpass-api.de" => {
                        return Ok(Reply {
                            status: 403,
                            retry: None,
                            body: vec![],
                        });
                    }
                    "api.nextgis.com" => json!({"elements":[]}),
                    _ => panic!(),
                };
                Ok(Reply {
                    status: 200,
                    retry: None,
                    body: body.to_string().into_bytes(),
                })
            },
            |service, _| {
                let result = service.places(&track(), [true, false, false], &|| false);
                assert_eq!(result.is_ok(), nextgis);
                if let Ok(Lookup {
                    places: names,
                    fallback,
                    ..
                }) = result
                {
                    assert!(names.is_empty() && fallback);
                }
                assert_eq!(service.pace.contains_key("NextGIS"), nextgis);
            },
        )
    }
}
fn json_reply(value: Value) -> Result<Reply> {
    Ok(Reply {
        status: 200,
        retry: None,
        body: value.to_string().into_bytes(),
    })
}

#[test]
fn capped_overpass_and_nextgis_samples_keep_verified_names_without_suggesting_stops() {
    fn reply(req: RequestBuilder, fail_primary: bool) -> Result<Reply> {
        let request = req.build().unwrap();
        match request.url().host_str().unwrap() {
            "overpass-api.de" if fail_primary => Ok(Reply {
                status: 502,
                retry: None,
                body: vec![],
            }),
            "overpass-api.de" | "api.nextgis.com" => {
                let mut nodes = (1..NODE_LIMIT)
                    .map(|n| {
                        json!({
                            "type":"node", "lat":-51.018, "lon":-1.018,
                            "tags":{"name":"Hill","wikidata":format!("Q{n}")}
                        })
                    })
                    .collect::<Vec<_>>();
                nodes.push(json!({
                    "type":"node", "lat":-51.011111, "lon":-1.012345,
                    "tags":{"name":"Brook","wikidata":"Q999"}
                }));
                json_reply(json!({"elements":nodes}))
            }
            "www.wikidata.org" => {
                let params = request.url().query_pairs().collect::<BTreeMap<_, _>>();
                assert_eq!(params["props"], "labels|aliases|sitelinks");
                assert_eq!(params["sitefilter"], WIKIPEDIAS);
                let ids = request
                    .url()
                    .query_pairs()
                    .find(|(k, _)| k == "ids")
                    .unwrap()
                    .1;
                assert_eq!(ids.split('|').count(), 40);
                assert!(ids.starts_with("Q999|"));
                json_reply(json!({"entities":{"Q999":{"labels":{"en":{"value":"Brook"}}}}}))
            }
            _ => panic!(),
        }
    }
    let prefs = Preferences {
        nextgis: true,
        ..Default::default()
    };
    for (transport, expected_fallback) in [
        ((|req| reply(req, false)) as Transport, false),
        (|req| reply(req, true), true),
    ] {
        exercise(&prefs, transport, |service, _| {
            let Lookup {
                places: names,
                fallback,
                ..
            } = service
                .places(&track(), [true, false, false], &|| false)
                .unwrap();
            assert!(service.pace.contains_key("Overpass"));
            assert_eq!(fallback, expected_fallback);
            assert_eq!(service.pace.contains_key("NextGIS"), expected_fallback);
            assert_eq!(names.len(), 1);
            assert_eq!(names[0].name, "Brook");
            assert!(candidate(&track(), &names).is_none());
        });
    }
}

#[test]
fn overpass_timeout_in_successful_json_uses_nextgis_but_empty_results_do_not() {
    let prefs = Preferences {
        nextgis: true,
        ..Default::default()
    };
    for (transport, expected) in [
        (
            (|req| match req.build().unwrap().url().host_str().unwrap() {
                "overpass-api.de" => {
                    json_reply(json!({"elements": [], "remark": "Query timed out"}))
                }
                "api.nextgis.com" => json_reply(json!({"elements": []})),
                _ => panic!(),
            }) as Transport,
            true,
        ),
        (|_| json_reply(json!({"elements": []})), false),
    ] {
        exercise(&prefs, transport, |service, _| {
            let Lookup {
                places: names,
                fallback,
                ..
            } = service
                .places(&track(), [true, false, false], &|| false)
                .unwrap();
            assert!(names.is_empty());
            assert_eq!(fallback, expected);
            assert_eq!(service.pace.contains_key("NextGIS"), expected);
        });
    }
}

fn count_row(n: usize) -> Value {
    json!({"type":"count","tags":{"nodes":n.to_string(),"total":n.to_string(),"ways":"0","relations":"0"}})
}

fn counted(mut map: Value, total: usize) -> Value {
    let rows = map["elements"].as_array_mut().unwrap();
    for (i, node) in rows
        .iter_mut()
        .take_while(|v| v["type"] == "node")
        .enumerate()
    {
        node["id"] = json!(i + 1);
    }
    rows.insert(0, count_row(total));
    map
}

fn dense_nodes(n: usize) -> Value {
    let mut nodes = vec![
        json!({"type":"node","lat":-51.018,"lon":-1.018,"tags":{"name":"Hill","wikidata":"Q5"}});
        n.min(STOP_NODE_LIMIT)
    ];
    *nodes.last_mut().unwrap() = json!({"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Brook","wikidata":"Q1"}});
    counted(json!({"elements":nodes}), n)
}

#[test]
fn dense_stop_search_requires_complete_distinct_nodes_in_the_same_cells() {
    let r = track();
    for titles in [true, false] {
        assert_eq!(
            map_query(&r, titles, true),
            query(&r, titles).replace("out body 65;", "out count;out body 256;")
        );
    }
    for n in [65, 126, STOP_NODE_LIMIT, STOP_NODE_LIMIT + 1] {
        let map = dense_nodes(n);
        let d = map_results(&r, &map, true).unwrap();
        assert_eq!(d.capped, n > STOP_NODE_LIMIT);
        assert_eq!(d.points.len(), VERIFY_LIMIT);
        let names = verified_names(
            d.points,
            &json!({"entities":{"Q1":{"labels":{"en":{"value":"Brook"}}}}}),
        );
        assert_eq!(candidate(&r, &names).is_some(), n <= STOP_NODE_LIMIT);
    }
    let mut bad = dense_nodes(100);
    bad["elements"][0] = count_row(101);
    assert!(map_results(&r, &bad, true).is_err());
    bad["elements"][0] = count_row(100);
    bad["elements"][1]["id"] = json!(2);
    assert!(map_results(&r, &bad, true).is_err());
    bad["elements"].as_array_mut().unwrap().remove(0);
    assert!(map_results(&r, &bad, true).is_err());
    let mut clustered = dense_nodes(VERIFY_LIMIT + 1);
    for row in clustered["elements"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .skip(1)
    {
        row["lat"] = json!(-51.011111);
        row["lon"] = json!(-1.012345);
    }
    let d = map_results(&r, &clustered, true).unwrap();
    assert!(d.capped && d.points.iter().all(|(_, p)| p.point.is_none()));
}

#[test]
fn exact_stop_alias_requires_the_same_entity_and_language_and_never_supplies_a_title() {
    let r = track();
    let map = dense_nodes(1);
    let points = map_results(&r, &map, true).unwrap().points;
    let wiki = json!({"entities":{"Q1":{"id":"Q1","type":"item","labels":{"en":{"language":"en","value":"Town Brook"}},"aliases":{"en":[{"language":"en","value":"Brook"}]}}}});
    assert!(verified_names(points.clone(), &wiki).is_empty());
    assert_eq!(
        candidate(&r, &verified_places(points.clone(), &wiki, true))
            .unwrap()
            .name,
        "Brook"
    );
    for (path, value) in [
        ("/entities/Q1/id", "Q2"),
        ("/entities/Q1/aliases/en/0/language", "fr"),
        ("/entities/Q1/labels/en/language", "fr"),
        ("/entities/Q1/aliases/en/0/value", "Bróok"),
        ("/entities/Q1/aliases/en/0/value", "Brook Road"),
    ] {
        let mut bad = wiki.clone();
        *bad.pointer_mut(path).unwrap() = json!(value);
        assert!(verified_places(points.clone(), &bad, true).is_empty());
    }
    exercise(
        &Preferences::default(),
        |req| {
            if req.build().unwrap().method() == reqwest::Method::POST {
                json_reply(dense_nodes(100))
            } else {
                json_reply(
                    json!({"entities":{"Q1":{"id":"Q1","type":"item","labels":{"en":{"language":"en","value":"Town Brook"}},"aliases":{"en":[{"language":"en","value":"Brook"}]}}}}),
                )
            }
        },
        |service, _| {
            let result = service.places(&r, [true, false, true], &|| false).unwrap();
            assert!(result.places.is_empty());
            assert_eq!(result.waypoint.unwrap().name, "Brook");
        },
    );
}

#[test]
fn counted_fallback_rejects_a_short_primary_and_accepts_a_verified_interior_stop() {
    let mut r = track();
    r.stops.clear();
    let prefs = Preferences {
        nextgis: true,
        ..Default::default()
    };
    exercise(
        &prefs,
        |req| {
            let request = req.build().unwrap();
            match request.url().host_str().unwrap() {
                "overpass-api.de" => {
                    let mut map = dense_nodes(100);
                    map["elements"][0] = count_row(120);
                    json_reply(map)
                }
                "api.nextgis.com" => json_reply(dense_nodes(100)),
                "www.wikidata.org" => {
                    assert!(
                        request
                            .url()
                            .query_pairs()
                            .any(|(k, v)| k == "props" && v == "labels|aliases")
                    );
                    json_reply(
                        json!({"entities":{"Q1":{"id":"Q1","type":"item","labels":{"en":{"language":"en","value":"Town Brook"}},"aliases":{"en":[{"language":"en","value":"Brook"}]}}}}),
                    )
                }
                _ => panic!(),
            }
        },
        |service, _| {
            let mut run = Run::default();
            let response = service
                .fetch(&r, [false, false, true], &mut run, &|| false)
                .unwrap();
            assert_eq!(run.requests, 0);
            assert_eq!(response.suggestion.stop.as_deref(), Some("Brook"));
            assert!(
                response.suggestion.reason.contains("NextGIS")
                    && response.suggestion.reason.contains("Wikidata")
            );
            assert!(!response.deferred[2]);
        },
    );
}

#[test]
fn planner_refusal_defers_only_the_stop_before_review() {
    let mut r = track();
    r.stops.clear();
    r.description.clear();
    exercise(
        &Preferences::default(),
        |req| {
            if req.build().unwrap().method() == reqwest::Method::POST {
                json_reply(dense_nodes(1))
            } else {
                json_reply(json!({"entities":{"Q1":{"labels":{"en":{"value":"Brook"}}}}}))
            }
        },
        |service, _| {
            service.check_stop = |_, _, _| Err("Incomplete planner.".into());
            let mut run = Run::default();
            let res = service
                .fetch(&r, [false, true, true], &mut run, &|| false)
                .unwrap();
            assert_eq!(res.deferred, [false, false, true]);
            assert_eq!(res.stop_gap.as_deref(), Some("Stops · Incomplete planner."));
            assert!(res.suggestion.waypoint.is_none() && res.suggestion.stop.is_none());
            assert!(res.suggestion.description.is_some());
            assert_eq!(run.requests, 0);
        },
    );
}

#[test]
fn stop_coverage_and_name_checks_are_independent_of_titles() {
    fn nodes() -> Result<Reply> {
        json_reply(dense_nodes(1))
    }
    for (transport, expected) in [
        (
            (|_| json_reply(counted(json!({"elements":[]}), 0))) as Transport,
            NO_VISIT,
        ),
        (|_| json_reply(dense_nodes(STOP_NODE_LIMIT + 1)), CAPPED),
        (
            |_| {
                Ok(Reply {
                    status: 403,
                    retry: None,
                    body: vec![],
                })
            },
            MAP_FAILED,
        ),
        (
            |req| {
                if req.build().unwrap().method() == reqwest::Method::POST {
                    nodes()
                } else {
                    json_reply(json!({"error":{"code":"busy"}}))
                }
            },
            WIKI_FAILED,
        ),
        (
            |req| {
                if req.build().unwrap().method() == reqwest::Method::POST {
                    nodes()
                } else {
                    json_reply(json!({"entities":{"Q1":{"labels":{"en":{"value":"Other"}}}}}))
                }
            },
            UNVERIFIED,
        ),
    ] {
        exercise(&Preferences::default(), transport, |service, _| {
            let mut run = Run::default();
            let response = service
                .fetch(&track(), [false, false, true], &mut run, &|| false)
                .unwrap();
            assert!(response.stop_gap.as_deref().unwrap().contains(expected));
            assert_eq!(response.deferred, [false, false, true]);
            assert_eq!(run.requests, 0);
            assert_eq!(
                service.pace.contains_key("Wikidata"),
                matches!(expected, WIKI_FAILED | UNVERIFIED)
            );
        });
    }
}

#[test]
fn stop_provider_failures_are_actionable_and_redacted() {
    let prefs = Preferences {
        nextgis: true,
        ..Default::default()
    };
    for expected in [FALLBACK_ACCESS, FALLBACK_FAILED] {
        exercise(
            &prefs,
            |_| {
                Ok(Reply {
                    status: 403,
                    retry: None,
                    body: vec![],
                })
            },
            |service, _| {
                if expected == FALLBACK_ACCESS {
                    service.fallback = |_| Err("private link".into());
                }
                service.highlights = |_, _| Err("private details".into());
                let response = service
                    .fetch(&track(), [false, false, true], &mut Run::default(), &|| {
                        false
                    })
                    .unwrap();
                assert_eq!(
                    response.stop_gap,
                    Some(format!("Stops · {expected} Komoot Highlights unavailable."))
                );
                assert!(response.deferred[2] && response.suggestion.waypoint.is_none());
            },
        );
    }
}

#[test]
fn an_existing_stop_name_does_not_hide_the_next_verified_visit() {
    let mut r = track();
    r.segments[0].push(point(-51.009));
    exercise(
        &Preferences::default(),
        |req| {
            if req.build().unwrap().method() == reqwest::Method::POST {
                json_reply(counted(
                    json!({"elements":[
                        {"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Home Label","wikidata":"Q1"}},
                        {"type":"node","lat":-51.010001,"lon":-1.012345,"tags":{"name":"Brook","wikidata":"Q2"}}
                    ]}),
                    2,
                ))
            } else {
                json_reply(
                    json!({"entities":{"Q1":{"labels":{"en":{"value":"Home Label"}}},"Q2":{"labels":{"en":{"value":"Brook"}}}}}),
                )
            }
        },
        |service, _| {
            service.highlights = |_, _| Err("unavailable".into());
            let blocked = service
                .fetch(&r, [false, false, true], &mut Run::default(), &|| false)
                .unwrap();
            assert!(blocked.deferred[2] && blocked.suggestion.waypoint.is_none());
            assert!(blocked.stop_gap.unwrap().contains("stop order"));
            r.stops[0].lat = r.segments[0][0].lat;
            r.stops[0].lon = r.segments[0][0].lon;
            service.pace.clear();
            let response = service
                .fetch(&r, [false, false, true], &mut Run::default(), &|| false)
                .unwrap();
            assert_eq!(response.suggestion.stop.as_deref(), Some("Brook"));
            assert!(response.stop_gap.is_none() && !response.deferred[2]);
        },
    );
}

#[test]
fn title_coverage_distinguishes_empty_from_failed_map_lookups_without_requesting_ai() {
    for (transport, expected) in [
        (
            (|_| {
                Ok(Reply {
                    status: 403,
                    retry: None,
                    body: vec![],
                })
            }) as Transport,
            "lookup failed",
        ),
        (
            |_| {
                Ok(Reply {
                    status: 200,
                    retry: None,
                    body: br#"{"elements":[]}"#.to_vec(),
                })
            },
            "No verified place names",
        ),
    ] {
        exercise(&Preferences::default(), transport, |service, _| {
            let mut run = Run::default();
            let response = service
                .fetch(&track(), [true, false, false], &mut run, &|| false)
                .unwrap();
            assert!(response.title_gap.unwrap().contains(expected));
            assert!(response.deferred[0]);
            assert_eq!(run.requests, 0);
        });
    }
}

#[test]
fn stop_during_pacing_write_prevents_transmission_and_charges() {
    exercise(
        &Preferences::default(),
        |_| panic!("request reached the provider after Stop"),
        |service, store| {
            let mut run = Run {
                cost: Some(0.),
                ..Default::default()
            };
            let account = service.account;
            let stopped = |name| {
                store
                    .read::<BTreeMap<String, i64>>(account, Record::Pacing)
                    .unwrap()
                    .is_some_and(|p| p.contains_key(name))
            };
            let result = service.ask("editor", &json!({}), false, &mut run, &|| stopped("AI"));
            assert_eq!(result.err().as_deref(), Some(CANCEL));
            assert_eq!((run.requests, run.cost), (0, Some(0.)));
            let result = service.places(&track(), [true, false, false], &|| stopped("Overpass"));
            assert_eq!(result.err(), Some(CANCEL));
        },
    );
}

#[test]
fn free_rates_unused_models_partial_and_offline_usage() {
    let p = Preferences {
        analyst: "other".into(),
        input_rate: Some(0.),
        output_rate: Some(0.),
        ..Default::default()
    };
    let tokens = json!({"prompt_tokens":100,"completion_tokens":10});
    let mut run = Run {
        cost: Some(0.),
        ..Default::default()
    };
    charge(&mut run, &tokens, &p, false);
    assert_eq!(run.cost, Some(0.));
    assert!(!run.missing_rates);
    charge(&mut run, &tokens, &p, true);
    assert!(run.missing_rates);
    assert_eq!(run.cost, None);
    charge(&mut run, &tokens, &p, false);
    assert_eq!(run.partial_cost, Some(0.));
    exercise(
        &p,
        |_| Err("offline".into()),
        |s, _| {
            let mut run = Run {
                cost: Some(0.5),
                requests: 1,
                ..Default::default()
            };
            assert!(
                s.ask("test", &json!({}), false, &mut run, &|| false)
                    .is_err()
            );
            assert!(run.uncertain_request);
            assert_eq!((run.cost, run.partial_cost), (None, Some(0.5)));
        },
    );
}

#[test]
fn usage_failures_block_handoff_or_leave_only_durable_intent() {
    for fail_before in [true, false] {
        exercise(
            &Preferences::default(),
            |_| panic!("unrecorded request"),
            |s, store| {
                assert!(crate::usage::load(store, s.account).unwrap().is_none());
                let mut run = Run {
                    id: uuid::Uuid::new_v4().to_string(),
                    source: "Analysis".into(),
                    cost: Some(0.),
                    ..Default::default()
                };
                if fail_before {
                    s.checkpoint = |_, _, _, _| Err("disk full".into());
                } else {
                    s.transport =
                        |_| json_reply(json!({"usage":{"prompt_tokens":12,"completion_tokens":9}}));
                    s.checkpoint = |writer, account, run, pending| {
                        if pending {
                            crate::usage::record(writer, account, run, true)
                        } else {
                            Err("disk full".into())
                        }
                    };
                }
                for _ in 0..2 {
                    let error = s
                        .ask(
                            "private-task",
                            &json!({"lat":43,"note":"private-message"}),
                            false,
                            &mut run,
                            &|| false,
                        )
                        .err()
                        .unwrap();
                    assert_eq!(error, crate::usage::RECORDING);
                    s.transport = |_| panic!("sent after recording failure");
                }
                let record = crate::usage::load(store, s.account).unwrap();
                if fail_before {
                    assert!(record.is_none());
                    assert_eq!(run.requests, 0);
                } else {
                    let record = record.unwrap();
                    let raw = serde_json::to_string(&record).unwrap();
                    assert!(
                        !raw.contains("private")
                            && !raw.contains("lat\"")
                            && !raw.contains("messages")
                    );
                    let projected = record.project("interrupted");
                    assert_eq!(projected.id, run.id);
                    assert_eq!(
                        (projected.requests, projected.input_tokens, projected.cost),
                        (0, 0, None)
                    );
                    assert!(projected.uncertain_request);
                    assert_eq!(run.requests, 1);
                }
            },
        );
    }
}

#[test]
fn request_accounting_separates_model_rates_retry_after_cancellation_and_missing_usage() {
    let p = Preferences {
        analyst: "analyst".into(),
        model: "editor".into(),
        input_rate: Some(2.),
        output_rate: Some(4.),
        analyst_input: Some(1.),
        analyst_output: Some(1.),
        ..Default::default()
    };
    let mut run = Run {
        cost: Some(0.),
        ..Default::default()
    };
    exercise(
        &p,
        |req| {
            let wire = req.build().unwrap();
            let data: Value =
                serde_json::from_slice(wire.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(data["messages"][0]["content"], data["model"]);
            assert!(!data.to_string().contains("private-key"));
            let body = json!({"choices":[{"message":{"content":"{\"score\":80}"}}],"usage":{"prompt_tokens":100,"completion_tokens":10}});
            Ok(Reply {
                status: 200,
                retry: None,
                body: body.to_string().into_bytes(),
            })
        },
        |s, _| {
            s.ask("analyst", &json!({}), true, &mut run, &|| false)
                .unwrap();
            assert!(
                s.ask("editor", &json!({}), false, &mut run, &|| true)
                    .is_err()
            );
            assert_eq!(run.requests, 1);
            assert_eq!(run.cost, Some(0.00011));
            s.ask("editor", &json!({}), false, &mut run, &|| false)
                .unwrap();
            assert_eq!(
                (run.requests, run.input_tokens, run.output_tokens),
                (2, 200, 20)
            );
            assert!((run.cost.unwrap() - 0.00035).abs() < 1e-10);
            s.transport = |_| {
                Ok(Reply {
                    status: 429,
                    retry: Some(600),
                    body: b"private-key".to_vec(),
                })
            };
            assert_eq!(
                s.request("Overpass", s.client.get("https://example.org"), &|| false)
                    .unwrap_err(),
                UNAVAILABLE
            );
            assert!(s.pace["Overpass"] > chrono::Utc::now().timestamp_millis() + 550_000);
            assert_eq!(
                s.ask("editor", &json!({}), false, &mut run, &|| false)
                    .err()
                    .unwrap(),
                AI_ERROR
            );
            assert_eq!((run.requests, run.input_tokens, run.cost), (3, 200, None));
        },
    );
    for (usage, prefs) in [
        (json!({}), p),
        (
            json!({"prompt_tokens":1,"completion_tokens":1}),
            Preferences::default(),
        ),
    ] {
        let mut run = Run {
            cost: Some(0.),
            ..Default::default()
        };
        charge(&mut run, &usage, &prefs, false);
        assert_eq!(run.cost, None)
    }
}

#[test]
fn measured_briefing_never_replaces_rider_text_or_warnings() {
    let mut r = track();
    assert_eq!(describe(&r, false), None);
    assert_eq!(r.description, "Existing warning");
    r.description.clear();
    let metric = describe(&r, false).unwrap();
    let imperial = describe(&r, true).unwrap();
    assert!(metric.contains("km") && metric.contains("67 m"));
    assert!(imperial.contains("mi") && imperial.contains("220 ft"));
    assert!(metric.chars().count() <= 250 && imperial.chars().count() <= 250);
    r.distance = 0.;
    assert_eq!(describe(&r, false), None);
}

mod trial;
#[test]
fn short_local_names_need_an_alias_or_matching_article_and_label() {
    let r = track();
    let mut feature = json!({"type":"way","geometry":[{"lat":-51.012,"lon":-1.014},{"lat":-51.011,"lon":-1.011}],"bounds":{"minlat":-51.012,"maxlat":-51.011,"minlon":-1.014,"maxlon":-1.011},
        "tags":{"name":"Old Bridge","man_made":"bridge","wikidata":"Q1","wikipedia":"en:Old Bridge in Town"}});
    let mut reply = json!({"entities":{"Q1":{"labels":{"en":{"value":"Old Bridge in Town"}},"sitelinks":{"enwiki":{"title":"Old Bridge in Town"}}}}});
    let found = |f: &Value, w: &Value| {
        !verified_names(landmarks(&r, &json!({"elements":[f]})).unwrap(), w).is_empty()
    };
    assert!(found(&feature, &reply));
    feature["tags"]["name"] = json!("Old Mill");
    assert!(!found(&feature, &reply));
    feature["tags"]["name"] = json!("Old Bridge");
    feature["tags"]["wikipedia"] = json!("en:Another bridge");
    assert!(!found(&feature, &reply));
    let mut road = feature.clone();
    road["tags"]["wikipedia"] = json!("en:Old Bridge in Town");
    let candidates = landmarks(&r, &json!({"elements":[feature,road]})).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(verified_names(candidates, &reply).len(), 1);
    reply["entities"]["Q1"]["aliases"] = json!({"en":[{"value":"Old Bridge"}]});
    assert!(found(&feature, &reply));
    let node = json!({"type":"node","lat":-51.011111,"lon":-1.012345,"tags":feature["tags"]});
    assert!(!found(&node, &reply));
    feature["tags"]["name"] = json!("Silver Lake");
    feature["tags"]["wikipedia"] = json!("en:Silver (Town)");
    reply["entities"]["Q1"] = json!({"labels":{"en":{"value":"Silver in Town"}},"sitelinks":{"enwiki":{"title":"Silver (Town)"}}});
    assert!(found(&feature, &reply));
    feature["tags"]["name"] = json!("Silver Lake Hotel");
    assert!(!found(&feature, &reply));
}

#[test]
fn urban_turnaround_and_shared_start_use_track_geometry() {
    let mut r = track();
    let start = point(-51.011);
    let far = point(-51.041);
    r.segments = vec![vec![
        start.clone(),
        point(-51.02),
        far.clone(),
        point(-51.02),
        start.clone(),
    ]];
    let mut others = vec![r.clone(); 3];
    others[1].id = "other".into();
    others[2].id = "another".into();
    assert!(!shared_start(&r, &others[..2]));
    assert!(shared_start(&r, &others));
    let nodes = json!({"elements":[
        {"type":"node","tags":{"name":"Start Park","wikidata":"Q1","leisure":"park"},"lat":start.lat,"lon":start.lon},
        {"type":"node","tags":{"name":"End Park","wikidata":"Q2","leisure":"park"},"lat":far.lat,"lon":far.lon}
    ]});
    let mut places = verified_names(
        landmarks(&r, &nodes).unwrap(),
        &json!({"entities":{
            "Q1":{"labels":{"en":{"value":"Start Park"}}},
            "Q2":{"labels":{"en":{"value":"End Park"}}}
        }}),
    );
    assert_eq!(
        title_names(&r, places.clone(), &BTreeMap::new(), false)[0],
        "End Park"
    );
    places[0].fit.score = places[1].fit.score;
    places[0].articles = 2;
    assert_eq!(
        title_names(&r, places.clone(), &BTreeMap::new(), false)[0],
        "Start Park"
    );
    assert_eq!(
        title_names(&r, places.clone(), &BTreeMap::new(), true)[0],
        "End Park"
    );
    let library = (0..3)
        .map(|id| (id.to_string(), title_words("End Park")))
        .collect();
    places[0].fit.score = 4;
    places[1].fit.score = 9;
    assert_eq!(title_names(&r, places, &library, false)[0], "End Park");
    assert!(local_cells(&r).contains(&cell(&far)));
    assert!(local_cells(&r).len() <= SAMPLES);
    assert!(query(&r, true).contains("out geom 24"));
    assert!(!query(&r, false).contains("out tags"));
    assert!(
        landmarks(
            &r,
            &json!({"elements":vec![json!({"type":"way"});CELL_LIMIT+1]})
        )
        .is_err()
    );
    assert!(
        landmarks(
            &r,
            &json!({"elements":vec![json!({"type":"way","geometry":[]});cell_limit(&r)+1]})
        )
        .is_err()
    );
    r.segments = vec![
        vec![start.clone(), start.clone()],
        vec![far.clone(), far.clone()],
    ];
    let split = proximity(&r, None, |_| 0.).unwrap();
    r.segments = vec![vec![start, far]];
    assert!(proximity(&r, None, |_| 0.).unwrap().score > split.score);
}

#[test]
fn drafts_should_preserve_verified_names_at_any_distance() {
    let mut r = track();
    let names = vec!["River".to_owned(), "Old Bridge".to_owned()];
    r.title = "River & Old Bridge".into();
    assert!(keep_title(&r, &names, Some("Old Bridge & River")));
    r.title = "Old Bridge Spin".into();
    assert!(keep_title(&r, &names, Some("River")));
    assert!(!keep_title(&r, &names, Some("Old Bridge")));
    r.title = "Old Bridge".into();
    assert!(keep_title(&r, &names, Some("Old Bridge & River")));
    r.distance = 30.;
    assert!(keep_title(&r, &names, Some("River")));
    r.title = "Old Bridge Circuit".into();
    assert!(!keep_title(&r, &names, None));
    assert!(!keep_title(&r, &names, Some("Old Bridge & River")));
    assert!(keep_title(&r, &names, Some("River")));
    r.distance = 140.;
    r.title = "River & Old Bridge".into();
    assert!(keep_title(&r, &names, None));
    r.title = "River & Ridge — Touring Loop".into();
    assert!(keep_title(&r, &names, None));
}

#[test]
fn keeping_a_verified_pair_finishes_the_review_without_an_edit_or_retry() {
    fn provider(req: RequestBuilder) -> Result<Reply> {
        match req.build().unwrap().url().host_str().unwrap() {
            "overpass-api.de" => json_reply(json!({"elements":[
                {"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Town Park","leisure":"park","wikidata":"Q1"}}
            ]})),
            "www.wikidata.org" => {
                json_reply(json!({"entities":{"Q1":{"labels":{"en":{"value":"Town Park"}}}}}))
            }
            _ => panic!(),
        }
    }
    let prefs = Preferences {
        geocoder: "https://example.org/reverse".into(),
        private_points: true,
        ..Default::default()
    };
    exercise(&prefs, provider, |service, _| {
        let mut r = track();
        r.title = "Town Park & Mill Bridge".into();
        assert!(!geocode_points(&r, &prefs, true, 1).is_empty());
        let mut run = Run::default();
        let response = service
            .fetch(&r, [true, false, false], &mut run, &|| false)
            .unwrap();
        assert_eq!(run.requests, 0);
        assert!(response.suggestion.title.is_none() && response.suggestion.alternate.is_none());
        assert!(!response.deferred[0]);
        assert!(
            response
                .title_gap
                .unwrap()
                .contains("Kept the current title")
        );
    });
}

#[test]
fn actual_edges_exclude_empty_corners_and_include_sparse_crossings() {
    let mut r = track();
    let pt = |lat, lon| Point {
        lat,
        lon,
        ele: None,
    };
    let mut area = json!({"type":"way","bounds":{"minlat":0.0,"maxlat":0.01,"minlon":0.0,"maxlon":0.01},
      "geometry":[pt(0.,0.),pt(0.01,0.),pt(0.,0.01),pt(0.,0.)],
      "tags":{"landuse":"village_green","name":"Town Green","wikidata":"Q8"}});
    r.segments = vec![vec![pt(0.009, 0.009), pt(0.009, 0.008)]];
    let find = |r: &Route, v: &Value| landmarks(r, &json!({"elements":[v]})).unwrap();
    assert!(find(&r, &area).is_empty());
    r.segments = vec![vec![pt(0.003, 0.003), pt(0.003, 0.004)]];
    let hit = find(&r, &area);
    assert_eq!(hit[0].1.kind, Kind::Local);
    assert!(hit[0].1.fit.near_start);
    assert!(hit[0].1.point.is_none());
    area["geometry"] = json!([pt(0., 0.), pt(0.01, 0.01)]);
    r.segments = vec![vec![pt(0., 0.01), pt(0.01, 0.)]];
    let hit = find(&r, &area);
    assert_eq!(hit[0].1.fit.score, 2);
    r.segments = vec![vec![pt(0., 0.01)], vec![pt(0.01, 0.)]];
    assert!(find(&r, &area).is_empty());
    r.segments = vec![vec![pt(0., 0.), pt(0.01, 0.01)]];
    for invalid in [
        Value::Null,
        json!([pt(0., 0.)]),
        json!([pt(0., 0.), pt(91., 0.)]),
        json!([pt(0., 0.), null, pt(0.01, 0.01)]),
    ] {
        area["geometry"] = invalid;
        assert!(find(&r, &area).is_empty());
    }
}

#[test]
fn local_boundaries_handle_split_rings_and_islands() {
    let mut r = track();
    let pt = |lat, lon| Point {
        lat,
        lon,
        ele: None,
    };
    let mut lake = json!({"type":"relation","bounds":{"minlat":-0.009,"maxlat":0.009,"minlon":-0.009,"maxlon":0.009},"members":[
        {"type":"way","role":"outer","geometry":[pt(-0.009,-0.009),pt(-0.009,0.009),pt(0.009,0.009)]},
        {"type":"way","role":"outer","geometry":[pt(-0.009,-0.009),pt(0.009,-0.009),pt(0.009,0.009)]},
        {"type":"way","role":"inner","geometry":[pt(-0.004,-0.004),pt(0.004,-0.004),pt(0.004,0.004),pt(-0.004,0.004),pt(-0.004,-0.004)]}
    ],"tags":{"type":"multipolygon","water":"lake","name":"Lake","wikidata":"Q8"}});
    r.segments = vec![vec![pt(0., 0.), pt(0., 0.001)]];
    assert!(geometry::local_fit(&r, &lake, None).is_none());
    r.segments = vec![vec![pt(0., 0.006), pt(0.001, 0.006)]];
    assert_eq!(geometry::local_fit(&r, &lake, None).unwrap().1.score, 2);
    lake["members"][1]["geometry"][0] = json!(pt(-0.007, -0.009));
    assert!(geometry::local_fit(&r, &lake, None).is_none());
}

#[test]
fn sparse_local_points_distinguish_crossings_from_gaps_and_distant_turns() {
    let mut r = track();
    let start = point(-51.);
    let end = point(-51.03);
    let park = |r: &Route, lat| {
        let data = json!({"elements":[{"type":"node","lat":lat,"lon":start.lon,
            "tags":{"name":"Town Park","wikidata":"Q8","leisure":"park"}}]});
        landmarks(r, &data).unwrap()
    };
    r.segments = vec![vec![start.clone(), end.clone()]];
    assert_eq!(park(&r, -51.015)[0].1.fit.score, 2);
    assert_eq!(park(&r, -51.0303)[0].1.fit.score, 2);
    r.segments[0].push(start.clone());
    assert_eq!(park(&r, -51.0303)[0].1.fit.score, 7);
    assert_eq!(park(&r, -51.0315)[0].1.fit.score, 0);
    r.segments = vec![vec![start.clone()], vec![end]];
    assert!(park(&r, -51.015).is_empty());
}

#[test]
fn abbreviated_reserve_needs_both_the_linked_article_and_a_supporting_alias() {
    let mut r = track();
    r.distance = 48.;
    let reserve = json!({"type":"relation","tags":{"name":"Reserve Blue Rock",
        "wikidata":"Q8","wikipedia":"en:Blue Rock","leisure":"nature_reserve"}});
    let places = landmarks(&r, &json!({"elements":[reserve]})).unwrap();
    let mut reply = json!({"entities":{"Q8":{
        "labels":{"en":{"value":"Blue Rock"}},
        "sitelinks":{"enwiki":{"title":"Blue Rock"}},
        "aliases":{"en":[{"value":"Reserve of Blue Rock"}]}
    }}});
    let found = |data: &Value| !verified_names(places.clone(), data).is_empty();
    assert!(found(&reply));
    reply["entities"]["Q8"]["sitelinks"]["enwiki"]["title"] = json!("Other Rock");
    assert!(!found(&reply));
    reply["entities"]["Q8"]["sitelinks"]["enwiki"]["title"] = json!("Blue Rock");
    reply["entities"]["Q8"]["aliases"]["en"] = json!([{"value":"Blue Rock Reserve"}]);
    assert!(!found(&reply));
    reply["entities"]["Q8"]["aliases"] = Value::Null;
    assert!(!found(&reply));
}

#[test]
fn title_pairs_make_room_for_a_shorter_feature_before_truncation() {
    let mut r = track();
    r.distance = 85.;
    let elements: Vec<_> = (1..=4)
        .map(|id| {
            json!({"type":"way","tags":{
                "waterway":"river","wikidata":format!("Q{id}"),"name":format!("River {id}")
            }})
        })
        .collect();
    let mut places: Vec<_> = landmarks(&r, &json!({"elements":elements}))
        .unwrap()
        .into_iter()
        .map(|(_, mut place)| {
            place.languages.push("pl".into());
            place
        })
        .collect();
    places[0].name = "Ł".repeat(34);
    places[1].name = "A".repeat(14);
    places[2].name = "B".repeat(15);
    places[3].name = "C".repeat(13);
    let names = title_names(&r, places, &BTreeMap::new(), false);
    assert_eq!(names, ["Ł".repeat(34), "C".repeat(13)]);
    assert!(title_problem(&names.join(" & "), &names).is_none());
}

#[test]
fn enclosing_landscapes_do_not_compete_as_repeated_local_parks() {
    let mut r = track();
    r.distance = 68.;
    let park = json!({"type":"area","tags":{"boundary":"protected_area","protect_class":"5",
        "leisure":"nature_reserve","wikidata":"Q1","name":"Broad Park"}});
    let river = json!({"type":"way","tags":{"waterway":"river","wikidata":"Q2","name":"River"}});
    let end = json!({"type":"count"});
    let mut places = verified_names(
        landmarks(
            &r,
            &json!({"elements":[park,end,park,end,park,end,park,river,end]}),
        )
        .unwrap(),
        &json!({"entities":{
            "Q1":{"labels":{"en":{"value":"Broad Park"}}},
            "Q2":{"labels":{"en":{"value":"River"}}}
        }}),
    );
    let broad = places.iter_mut().find(|p| p.name == "Broad Park").unwrap();
    assert_eq!(broad.coverage, 4);
    broad.articles = 4;
    assert_eq!(
        title_names(&r, places, &BTreeMap::new(), false),
        ["River", "Broad Park"]
    );
}

#[test]
fn a_long_loop_rewards_a_recognizable_close_pass_away_from_the_start() {
    let mut r = track();
    r.distance = 70.;
    r.segments = vec![vec![point(-51.), point(-51.18), point(-51.2), point(-51.)]];
    let rank = |r: &Route, lat: f64, articles| {
        let items = json!({"elements":[
            {"type":"node","lat":lat,"lon":point(lat).lon,"tags":{"name":"Hill","wikidata":"Q1","natural":"peak"}},
            {"type":"way","tags":{"name":"River","wikidata":"Q2","waterway":"river"}}
        ]});
        let mut places = verified_names(
            landmarks(r, &items).unwrap(),
            &json!({"entities":{
                "Q1":{"labels":{"en":{"value":"Hill"}}},"Q2":{"labels":{"en":{"value":"River"}}}
            }}),
        );
        places
            .iter_mut()
            .find(|p| p.name == "Hill")
            .unwrap()
            .articles = articles;
        title_names(r, places, &BTreeMap::new(), false).remove(0)
    };
    assert_eq!(rank(&r, -51.1805, 2), "Hill");
    assert_eq!(rank(&r, -51.1805, 1), "River");
    assert_eq!(rank(&r, -51.182, 2), "River");
    assert_eq!(rank(&r, -51., 2), "River");
    r.segments[0].pop();
    assert_eq!(rank(&r, -51.1805, 2), "River");
}

#[test]
fn longer_title_queries_cover_separate_tracks_without_sending_the_line() {
    let mut r = track();
    assert!(!query(&r, true).contains("rel(bw.water)"));
    r.distance = SHORT_KM;
    r.segments = vec![
        (0..100)
            .map(|i| point(-51.012345 + i as f64 * 0.001))
            .collect(),
        (0..100)
            .map(|i| point(-40.012345 + i as f64 * 0.001))
            .collect(),
    ];
    let q = query(&r, true);
    assert!(q.contains("rel(bw.water)"));
    assert!(!q.contains("012345") && !q.contains(&r.title));
    assert!(!query(&r, false).contains("rel(bw.water)"));
    let areas = q.matches("town|village|hamlet").count();
    assert!((2..=SAMPLES).contains(&areas));
    assert!(q.contains("(-51.02,") && q.contains("(-40.02,"));
    assert_eq!(
        cell(&Point {
            lat: 90.,
            lon: 180.,
            ele: None
        }),
        (4499, 8999)
    );
}

fn extended_map(r: &Route, groups: [Vec<Value>; 4]) -> Value {
    let end = json!({"type":"count"});
    let mut elements = vec![end.clone(); nearby_cells(r).len()];
    for group in groups {
        elements.extend(group);
        elements.push(end.clone());
    }
    json!({"elements":elements})
}

#[test]
fn extra_settlements_are_title_only_and_cannot_leak_into_stops_on_partial_output() {
    let mut r = track();
    r.distance = 60.;
    r.segments = vec![vec![point(-51.), point(-51.2), point(-51.)]];
    let village = json!({"type":"node","lat":-51.19,"lon":-1.012345,
        "tags":{"name":"Far End","place":"village","wikidata":"Q1"}});
    let map = |nodes| extended_map(&r, [nodes, vec![], vec![], vec![]]);
    let data = map(vec![village.clone()]);
    let found = discover(&r, &data).unwrap();
    assert_eq!(found.points.len(), 1);
    assert_eq!(found.points[0].1.fit.score, 9);
    assert!(found.points[0].1.point.is_none());
    assert!(discover(&r, &map(vec![village; 121])).is_err());
    let mut partial = data;
    partial["elements"].as_array_mut().unwrap().pop();
    assert!(discover(&r, &partial).is_err());
}

#[test]
fn local_waterway_match_survives_unavailable_stop_verification() {
    fn provider(req: RequestBuilder) -> Result<Reply> {
        let request = req.build().unwrap();
        match request.url().host_str().unwrap() {
            "overpass-api.de" => {
                let mut map = extended_map(
                    &track(),
                    [
                        vec![
                            json!({"type":"node","lat":-51.011,"lon":-1.012345,"tags":{"place":"town","name":"Town","wikidata":"Q1"}}),
                        ],
                        vec![],
                        vec![
                            json!({"type":"way","id":9,"tags":{"waterway":"canal"},"geometry":[point(-51.012),point(-51.011)]}),
                        ],
                        vec![
                            json!({"type":"relation","tags":{"type":"waterway","waterway":"canal","name":"Blue Canal"},"members":[{"type":"way","ref":9,"role":"main_stream"}]}),
                        ],
                    ],
                );
                // Corridor settlements are title-only. Include a genuine visit to exercise failed verification.
                map["elements"].as_array_mut().unwrap().insert(0, json!({"type":"node","lat":-51.011111,"lon":-1.012345,"tags":{"name":"Bridge","wikidata":"Q2"}}));
                let body =
                    std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
                json_reply(if body.contains("out+body+256") {
                    counted(map, 1)
                } else {
                    map
                })
            }
            "www.wikidata.org" => Ok(Reply {
                status: 403,
                retry: None,
                body: vec![],
            }),
            _ => panic!("unexpected provider request"),
        }
    }
    let prefs = Preferences {
        geocoder: "https://example.org/reverse".into(),
        private_points: true,
        ..Default::default()
    };
    exercise(&prefs, provider, |service, _| {
        let mut r = track();
        r.distance = 65.;
        r.title = "Blue Canal Circuit".into();
        let response = service
            .fetch(&r, [true, false, false], &mut Run::default(), &|| false)
            .unwrap();
        assert_eq!(response.title_gap.as_deref(), Some(KEPT));
        assert!(!service.pace.contains_key("Wikidata"));
        service.pace.clear();
        let Lookup {
            places,
            preserve: keep,
            ..
        } = service.places(&r, [true, false, true], &|| false).unwrap();
        assert!(places.is_empty() && keep && service.pace.contains_key("Wikidata"));
    });
}

#[test]
fn only_close_main_waterway_members_can_protect_an_unlinked_original() {
    let mut r = track();
    r.distance = 65.;
    r.title = "Blue Canal Circuit".into();
    let mut way = json!({"type":"way","id":9,"tags":{"waterway":"canal","name":"South Branch"},
        "geometry":[point(-51.012),point(-51.011)]});
    let mut rel = json!({"type":"relation","tags":{"type":"waterway","waterway":"canal","name":"Blue Canal"},
        "members":[{"type":"way","ref":9,"role":"main_stream"}]});
    let find = |w: &Value, v: &Value| {
        discover(
            &r,
            &extended_map(&r, [vec![], vec![], vec![w.clone()], vec![v.clone()]]),
        )
        .unwrap()
    };
    let unlinked = find(&way, &rel);
    assert!(unlinked.preserve && unlinked.points.is_empty());
    rel["tags"]["wikidata"] = json!("bad");
    assert!(!find(&way, &rel).preserve);
    rel["tags"]["wikidata"] = json!("Q1");
    let linked = find(&way, &rel);
    assert!(!linked.preserve && linked.points.len() == 1 && linked.points[0].1.point.is_none());
    rel["members"][0]["role"] = json!("side_stream");
    assert!(find(&way, &rel).points.is_empty());
    rel["members"][0]["role"] = json!("");
    rel["members"][0]["ref"] = json!(11);
    assert!(find(&way, &rel).points.is_empty());
    rel["members"][0]["ref"] = json!(9);
    way["geometry"] =
        json!([point(-51.02),{"lat":-51.02,"lon":-1.03},{"lat":-51.0,"lon":-1.03},point(-51.)]);
    assert!(find(&way, &rel).points.is_empty());
    way["geometry"] = json!([point(-51.), point(-51.)]);
    assert!(find(&way, &rel).points.is_empty());
}

fn landmarks(r: &Route, v: &Value) -> Result<Vec<(String, Place)>> {
    discover(r, v).map(|d| d.points)
}
