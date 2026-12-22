//! Local GET-only contract probe. Never run on CI.
//! Read only the chosen private route in detail. Don't log the account, IDs,
//! coordinates, request body, provider response or vault entry.
use super::{Route, Session, client, list, track, transport, valid_id};
use crate::{store::Store, vault};

const NO_TARGET: &str = "The selected private planned route isn't available.";

// Limit discovery to the two explicitly named QA copies. Never print an ID,
// a tour title or route contents, even when the owner has no disposable rides.
pub(super) const QA_NAMES: [&str; 2] = ["Routesmith QA A", "Routesmith QA B"];

#[test]
#[ignore = "local read-only inventory of disposable private test routes"]
fn disposable_inventory() -> Result<(), String> {
    use std::env;
    if env::var_os("CI").is_some()
        || env::var_os("GITHUB_ACTIONS").is_some()
        || env::var("ROUTESMITH_QA_DISPOSABLE").as_deref() != Ok("inspect")
    {
        return Err("Use the local disposable inventory check outside CI.".into());
    }
    let store = Store::desktop()?;
    let account = store
        .read_account()?
        .ok_or("Sign in to Routesmith first.")?;
    let _writer = store.writer()?;
    store.check_integrity(&account)?;
    if store
        .schedule()?
        .is_some_and(|job| job.enabled || job.prepared)
        || store.policy(&account)?.enabled
    {
        return Err("Disable daily sync and automatic deletion before the trial.".into());
    }
    println!("Checking the signed-in desktop session. Read-only inventory only.");
    let session = vault::load_session(&account)?;
    let routes = list(&client()?, &session)?;
    if store.read_account()?.as_deref() != Some(&account) {
        return Err(super::CHANGED.into());
    }
    for (i, label) in QA_NAMES.iter().enumerate() {
        let matches: Vec<_> = routes.iter().filter(|r| r.title == *label).collect();
        let result = match matches.as_slice() {
            [r] if r.visibility == "Private" => {
                let route = inspect(&session, r)?;
                let evidence = transport::Evidence::read(&session, &route)?;
                if evidence.has_complete_planner() {
                    "private, complete planner"
                } else {
                    "private, limited planner"
                }
            }
            [] => "missing",
            [r] => match r.visibility.as_str() {
                "Public" => "public, ineligible",
                "Friends only" => "friends only, ineligible",
                _ => "unknown visibility, ineligible",
            },
            _ => "ambiguous",
        };
        println!("Fixture {}: {result}.", i + 1);
    }
    Ok(())
}

fn select<'a>(inventory: &'a [Route], target: &str) -> Result<&'a Route, String> {
    inventory
        .iter()
        .find(|r| r.visibility == "Private" && (target == "first-private" || r.id == target))
        .ok_or_else(|| NO_TARGET.into())
}

pub(super) fn inspect(session: &Session, summary: &Route) -> Result<Route, String> {
    let detail = track::inspect(&client()?, session, summary)?
        .filter(|item| !item.segments.is_empty())
        .ok_or("Unable to confirm the private tour's track and GPX.")?;
    let mut route = summary.clone();
    route.segments = detail.segments;
    route.elevation_fingerprint = detail.elevation_fingerprint;
    route.stops = detail
        .stops
        .ok_or("Unable to confirm the private tour's itinerary.")?;
    route.itinerary_unavailable = false;
    if let Some(description) = detail.description {
        route.description = description;
    }
    Ok(route)
}

#[test]
#[ignore = "manual read-only check using the desktop session and an explicitly selected private tour"]
fn read_only_preflight() -> Result<(), String> {
    use std::env;
    if env::var_os("CI").is_some() || env::var_os("GITHUB_ACTIONS").is_some() {
        return Err("Run this read-only check locally outside CI.".into());
    }
    let expected = env::var("ROUTESMITH_QA_ACCOUNT").unwrap_or_default();
    let target = env::var("ROUTESMITH_QA_ROUTE").unwrap_or_default();
    if !(valid_id(&expected) || expected == "active")
        || !(valid_id(&target) || target == "first-private")
    {
        return Err("Select a desktop account and a private planned route first.".into());
    }
    let store = Store::desktop()?;
    let id = store
        .read_account()?
        .ok_or("Sign in to the desktop app first.")?;
    if expected != "active" && id != expected {
        return Err("The active desktop account differs from the requested one.".into());
    }
    let session = vault::load_session(&id)?;
    let reader = client()?;
    let inventory = list(&reader, &session)?;
    let selected = select(&inventory, &target)?;
    println!("Verified the account and found the requested private planned route.");
    let before = inspect(&session, selected)?;
    println!("Verified the original itinerary and GPX.");
    let proof = transport::Evidence::read(&session, &before)?;
    println!(
        "Verified current tour detail and GPX. Planner decoded: {}. Complete planner: {}. Pending route update: {}.",
        proof.planner.is_some(),
        proof.has_complete_planner(),
        proof.document["potential_route_update"] == true
    );
    let mut draft = before.clone();
    draft.title.push_str(" (local preview)");
    let patch = transport::Request::edit(&id, &proof, &draft, None)?;
    let (method, route, body) = patch.parts();
    if method != "PATCH"
        || route != selected.id
        || body != Some(&serde_json::json!({"name": draft.title}))
    {
        return Err("The proposed name edit is not limited to the intended field.".into());
    }
    // Nothing calls prepare, submit, or any mutation operation. This proves
    // read stability only. A successful response to a write is a separate test.
    let after = list(&reader, &session)?;
    if inventory != after
        || store.read_account()?.as_deref() != Some(&id)
        || inspect(&session, select(&after, &selected.id)?)? != before
    {
        return Err(super::CHANGED.into());
    }
    println!("Confirmed unchanged membership, revision, fields and geometry. No edits sent.");
    Ok(())
}

#[test]
fn never_substitute_an_unrequested_or_non_private_tour() {
    let routes = ["Public", "Friends only", "Unknown", "Private"].map(|status| Route {
        id: if status == "Private" { "42" } else { "1" }.into(),
        visibility: status.into(),
        ..Default::default()
    });
    for rejected in ["1", "99", "", "private"] {
        assert!(select(&routes, rejected).is_err());
    }
    assert_eq!(select(&routes, "first-private").unwrap().id, "42");
    assert_eq!(select(&routes, "42").unwrap().id, "42");
    assert!(select(&routes[..3], "first-private").is_err());
}
