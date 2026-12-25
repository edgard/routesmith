use super::*;

// Read the desktop cache. Only fallback and paid modes access provider credentials. Pacing writes go to a temporary store.
#[test]
#[ignore = "opt-in local trial with private map fixtures and optional paid generation"]
fn urban_trial() {
    let Ok(folder) = std::env::var("ROUTESMITH_TRIAL") else {
        return;
    };
    let dir = std::path::PathBuf::from(folder);
    let mode = std::env::var("TRIAL_MODE").unwrap();
    assert!(matches!(
        mode.as_str(),
        "maps" | "fallback" | "rank" | "blind" | "paid" | "verify"
    ));
    let data: Vec<(String, Vec<String>)> = serde_json::from_reader(std::io::stdin()).unwrap();
    assert!((1..=15).contains(&data.len()));
    assert!(dir.is_absolute());
    let store = Store::desktop().unwrap();
    let account = store.read_account().unwrap().unwrap();
    let inventory: crate::Inventory = store.read(&account, Record::Downloads).unwrap().unwrap();
    let prefs: Preferences = store.read(&account, Record::Preferences).unwrap().unwrap();
    assert_eq!(prefs.ai, "https://api.openai.com/v1");
    prefs.validate().unwrap();
    assert_eq!(prefs.overpass, Preferences::default().overpass);
    assert_eq!(prefs.wikidata, Preferences::default().wikidata);
    let mut run = Run::default();
    let mut fallback = None;
    let org = store
        .read(&account, Record::Organization)
        .unwrap()
        .unwrap_or_default();
    let (suggestions, _, _) = crate::analysis::current(
        &store,
        &account,
        &inventory,
        &prefs,
        &org,
        chrono::Utc::now().timestamp_millis(),
    )
    .unwrap();
    let titles_in_use = library_titles(&inventory.routes, &suggestions);
    exercise(&prefs, Reply::receive, |service, _| {
        service.library = titles_in_use;
        service.ai = None;
        for (original, mut choices) in data {
            let mut matching = inventory.routes.iter().filter(|r| r.title == original);
            let mut route = matching.next().expect("No matching route").clone();
            if mode == "blind" {
                route.title.clear();
            }
            let r = &route;
            assert!(matching.next().is_none(), "Route title is ambiguous");
            assert!(crate::analysis::usable(r));
            let query = query(r, true);
            let key = crate::analysis::digest(&query);
            let path = |kind: &str| dir.join(format!("{key}-{kind}.json"));
            let read = |key: &str| -> Value {
                serde_json::from_slice(&std::fs::read(path(key)).unwrap()).unwrap()
            };
            let save = |key: &str, v: &Value| {
                routesmith_adapters::store::write_private_output(
                    &path(key),
                    &serde_json::to_vec(v).unwrap(),
                )
                .unwrap()
            };
            let km = (r.distance * 10.).round() / 10.;
            let Discovery {
                points, preserve, ..
            } = if matches!(mode.as_str(), "maps" | "fallback") && !path("map").exists() {
                let (provider, endpoint) = if mode == "fallback" {
                    assert!(prefs.nextgis);
                    if fallback.is_none() {
                        assert!(vault::check_credential(&account, "nextgis", NEXTGIS).unwrap());
                        fallback = vault::load_provider_key(&account, "nextgis", NEXTGIS).unwrap();
                    }
                    (
                        "NextGIS",
                        fallback_url(fallback.as_deref().unwrap()).unwrap(),
                    )
                } else {
                    ("Overpass", prefs.overpass.parse().unwrap())
                };
                let req = service.client.post(endpoint).form(&[("data", &query)]);
                let raw = service.request(provider, req, &|| false).unwrap();
                let found = discover(r, &raw).unwrap();
                save("map", &raw);
                found
            } else {
                discover(r, &read("map")).unwrap()
            };
            if points.is_empty() {
                println!("empty {km} keep={preserve}");
                continue;
            }
            if matches!(mode.as_str(), "maps" | "fallback" | "verify") && !path("wiki").exists() {
                let wiki = service.wikidata(&points, true, &|| false).unwrap();
                assert!(wiki.get("entities").is_some());
                save("wiki", &wiki);
            }
            let wiki = read("wiki");
            assert!(
                points.iter().all(|(id, _)| !wiki["entities"][id].is_null()),
                "Missing Wikidata results. Refresh the fixture."
            );
            let places = verified_names(points, &wiki);
            if mode != "paid" {
                assert!(choices.is_empty());
                choices = title_names(
                    r,
                    places,
                    &service.library,
                    shared_start(r, &inventory.routes),
                );
                println!(
                    "{mode} {km} {} keep={}",
                    json!(choices),
                    preserve || keep_title(r, &choices, None)
                );
                continue;
            }
            assert!(!choices.is_empty() && choices.len() <= 3);
            assert!(choices.iter().all(|n| places.iter().any(|p| p.name == *n)));
            if preserve || keep_title(r, &choices, None) {
                println!("keep {km}");
                continue;
            }
            if service.ai.is_none() {
                assert!(vault::check_credential(&account, "ai", &prefs.ai).unwrap());
                service.ai = vault::load_provider_key(&account, "ai", &prefs.ai).unwrap();
            }
            let answer = titles(&facts(r, &choices), |task, payload, a| {
                service.ask(task, payload, a, &mut run, &|| false)
            })
            .unwrap();
            match answer {
                TitleDecision::Suggest(t, a) => {
                    let keep = keep_title(r, &choices, Some(&t));
                    let alternative = a
                        .as_ref()
                        .is_some_and(|s| !keep && !keep_title(r, &choices, Some(s)));
                    println!(
                        "draft {km} {} keep={keep} alternate={alternative}",
                        json!([t, a])
                    );
                }
                TitleDecision::Reject(reason) => println!("rejection {km} {reason}"),
            }
        }
        println!(
            "{} calls, {} input, {} output",
            run.requests, run.input_tokens, run.output_tokens
        );
    });
}
