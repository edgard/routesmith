//! Komoot reads and isolated mutation contracts. Komoot has no public desktop API.
//! Keep the observed login and HAL response formats behind this boundary.
//! Unknown or contradictory pagination/ownership must never publish an empty library.

use reqwest::{StatusCode, blocking::Client, header::ACCEPT, redirect::Policy};
use routesmith_domain::{Point, Route, Stop};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    time::Duration,
};
use url::Url;

#[cfg(test)]
mod controlled;
mod fingerprint;
mod highlights;
pub mod planner;
pub use highlights::{Highlight, fetch_highlights};
#[cfg(test)]
mod tests;
mod track;
pub mod transport;
pub use track::{itinerary, matches_output};

const API: &str = "https://api.komoot.de";
const PAGE_SIZE: usize = 100;
const INCOMPLETE: &str =
    "Komoot returned an incomplete route list. Refresh to check all pages again.";
const CHANGED: &str = "Your Komoot library changed during refresh. Please retry.";
const UNVERIFIED: &str =
    "Komoot could not verify the track against the GPX export. Refresh and retry.";
const OFFLINE: &str = "Komoot is unavailable. Check your connection and try again.";
const SIGN_IN: &str = "Komoot could not verify your account. Sign in again.";

/// Intentionally does not implement Debug or Serialize. The login password
/// never becomes part of a session, an event or a cache record.
pub struct Session {
    pub account: String,
    pub(crate) token: String,
}

pub(crate) fn valid_id(s: &str) -> bool {
    !s.starts_with('0') && s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u64>().is_ok()
}

impl Session {
    pub(crate) fn from_token(account: &str, token: String) -> Result<Self, String> {
        if !valid_id(account) || token.trim().is_empty() || token.chars().any(char::is_control) {
            return Err(SIGN_IN.into());
        }
        Ok(Self {
            account: account.into(),
            token,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Resource {
    Login,
    Inventory,
    Detail,
    /// Only a direct 404 can corroborate an ID missing from readback.
    Absence,
    Gpx,
    Highlights,
}

// Only GET exists at this boundary. No user-supplied host, HAL link or
// redirect can cause an authorization header to be sent to another origin.
trait Reader {
    fn get(
        &self,
        resource: Resource,
        url: Url,
        user: &str,
        secret: &str,
    ) -> Result<Option<Vec<u8>>, String>;
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("Routesmith-Desktop/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| OFFLINE.into())
}

impl Reader for Client {
    fn get(
        &self,
        resource: Resource,
        url: Url,
        user: &str,
        secret: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        if url.origin().ascii_serialization() != API {
            return Err(INCOMPLETE.into());
        }
        let response = self
            .get(url)
            .basic_auth(user, Some(secret))
            .header(
                ACCEPT,
                if resource == Resource::Gpx {
                    "application/gpx+xml"
                } else {
                    "application/hal+json, application/json"
                },
            )
            .send()
            .map_err(|_| OFFLINE)?;
        response_body(resource, response.status(), response)
    }
}

// Neither error pages nor reqwest diagnostics can reach the renderer. The
// login URL itself carries the email, so even a transport error is private.
fn response_body(
    resource: Resource,
    status: StatusCode,
    response: impl Read,
) -> Result<Option<Vec<u8>>, String> {
    match status {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND if resource == Resource::Absence => return Ok(None),
        StatusCode::FORBIDDEN if matches!(resource, Resource::Detail | Resource::Gpx) => {
            // A route may be visible but its region locked for track access.
            return Ok(None);
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(SIGN_IN.into()),
        StatusCode::TOO_MANY_REQUESTS => {
            return Err("Komoot is limiting requests. Wait before refreshing again.".into());
        }
        StatusCode::NOT_FOUND if resource == Resource::Login => return Err(SIGN_IN.into()),
        StatusCode::NOT_FOUND => return Err(CHANGED.into()),
        _ => return Err(OFFLINE.into()),
    }
    let limit = match resource {
        Resource::Login => 256 * 1024,
        Resource::Inventory => 16 * 1024 * 1024,
        Resource::Highlights => 512 * 1024,
        Resource::Absence => return Err(CHANGED.into()),
        Resource::Detail | Resource::Gpx => 64 * 1024 * 1024,
    };
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| OFFLINE)?;
    if bytes.len() as u64 > limit {
        return Err(INCOMPLETE.into());
    }
    Ok(Some(bytes))
}

fn url(parts: &[&str]) -> Url {
    let mut url = Url::parse(API).expect("fixed HTTPS API origin");
    url.path_segments_mut().expect("HTTPS path").extend(parts);
    url
}

fn id(value: &Value) -> Result<String, String> {
    match value {
        Value::String(s) if valid_id(s) => Ok(s.clone()),
        Value::Number(n) if n.as_u64().is_some_and(|id| id > 0) => Ok(n.to_string()),
        _ => Err(INCOMPLETE.into()),
    }
}

pub fn login(email: &str, password: &str) -> Result<Session, String> {
    authenticate(&client()?, email.trim(), password)
}

fn authenticate(reader: &impl Reader, email: &str, password: &str) -> Result<Session, String> {
    if password.is_empty()
        || !email.contains('@')
        || email.contains([':', '/', '\\'])
        || email.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Enter your Komoot email address and password.".into());
    }
    let endpoint = url(&["v006", "account", "email", email, ""]);
    let body = reader
        .get(Resource::Login, endpoint, email, password)?
        .ok_or(SIGN_IN)?;
    #[derive(Deserialize)]
    struct Login {
        email: String,
        username: Value,
        // The server calls the newly issued session token "password".
        #[serde(rename = "password")]
        token: String,
    }
    let result: Login = serde_json::from_slice(&body).map_err(|_| SIGN_IN)?;
    if !result.email.eq_ignore_ascii_case(email) || result.token.trim() == password.trim() {
        return Err(SIGN_IN.into());
    }
    Session::from_token(&id(&result.username).map_err(|_| SIGN_IN)?, result.token)
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Page {
    number: usize,
    size: usize,
    total_elements: usize,
    total_pages: usize,
}

#[derive(Deserialize)]
struct Listing {
    page: Page,
    #[serde(rename = "_embedded")]
    content: Option<Contents>,
    #[serde(rename = "_links", default)]
    links: Value,
}

#[derive(Deserialize)]
struct Contents {
    tours: Vec<Value>,
}

fn check_page_link(endpoint: &Url, links: &Value, number: usize) -> Result<(), String> {
    let Some(link) = links.get("self") else {
        return Ok(());
    };
    let href = link["href"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(INCOMPLETE)?;
    let current = endpoint.join(href).map_err(|_| INCOMPLETE)?;
    if current.origin() != endpoint.origin()
        || current.path().trim_end_matches('/') != endpoint.path().trim_end_matches('/')
        || current
            .query_pairs()
            .any(|(key, value)| match key.as_ref() {
                "type" => value != "tour_planned",
                "page" => value.parse::<usize>() != Ok(number),
                // A visibility filter cannot establish complete membership.
                "status" => true,
                _ => false,
            })
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

fn owner(tour: &Value) -> Result<String, String> {
    let embedded = tour
        .pointer("/_embedded/creator/username")
        .map(id)
        .transpose()?;
    let linked = tour
        .pointer("/_links/creator")
        .map(|link| {
            let href = link["href"].as_str().ok_or(INCOMPLETE)?;
            let url = url(&[]).join(href).map_err(|_| INCOMPLETE)?;
            if url.origin().ascii_serialization() != API {
                return Err(INCOMPLETE);
            }
            let account = url
                .path()
                .strip_prefix("/v007/users/")
                .and_then(|path| path.strip_suffix("/profile_embedded"))
                .filter(|s| valid_id(s))
                .ok_or(INCOMPLETE)?;
            Ok::<String, &str>(account.into())
        })
        .transpose()?;
    if embedded.is_some() && linked.is_some() && embedded != linked {
        return Err(INCOMPLETE.into());
    }
    embedded.or(linked).ok_or_else(|| INCOMPLETE.into())
}

fn sport(code: &str) -> &'static str {
    match code {
        "racebike" => "Road cycling",
        "gravel_cycling" => "Gravel",
        "touringbicycle" => "Touring bicycle",
        "mtb" => "Mountain biking",
        "mtb_easy" => "Easy mountain biking",
        "mtb_advanced" => "Advanced mountain biking",
        "mtb_enduro" => "Enduro",
        "e_racebike" => "E-road cycling",
        "e_mtb" => "E-mountain biking",
        "e_touringbicycle" => "E-touring bicycle",
        "hike" | "hiking" => "Hiking",
        "mountaineering" => "Mountaineering",
        "nordic_walking" => "Nordic walking",
        "jogging" | "running" => "Running",
        "nordic" => "Cross-country skiing",
        "skitour" => "Ski touring",
        "snowshoe" => "Snowshoeing",
        "climbing" => "Climbing",
        _ => "Unknown",
    }
}

fn route(tour: &Value, account: &str) -> Result<Option<Route>, String> {
    match tour["type"].as_str() {
        Some("tour_recorded") => return Ok(None),
        Some("tour_planned") => {}
        _ => return Err(INCOMPLETE.into()),
    }
    if owner(tour)? != account {
        return Ok(None);
    }
    let metric = |key: &str| {
        tour[key]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or(INCOMPLETE)
    };
    let text = |key: &str| tour[key].as_str().unwrap_or_default().to_owned();
    let revision = text("changed_at");
    if revision.trim().is_empty() {
        return Err(INCOMPLETE.into());
    }
    Ok(Some(Route {
        id: id(&tour["id"])?,
        revision,
        title: tour["name"].as_str().ok_or(INCOMPLETE)?.into(),
        sport: sport(tour["sport"].as_str().unwrap_or_default()).into(),
        visibility: match tour["status"].as_str() {
            Some("private") => "Private",
            Some("friends") => "Friends only",
            Some("public") => "Public",
            _ => "Unknown",
        }
        .into(),
        place: tour["start_point"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        description: text("description"),
        distance: metric("distance")? / 1_000.0,
        ascent: metric("elevation_up")?,
        ..Route::default()
    }))
}

fn list(reader: &impl Reader, session: &Session) -> Result<Vec<Route>, String> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut totals = None;
    for number in 0.. {
        let mut endpoint = url(&["v007", "users", &session.account, "tours", ""]);
        endpoint
            .query_pairs_mut()
            .append_pair("type", "tour_planned")
            .append_pair("page", &number.to_string())
            .append_pair("limit", &PAGE_SIZE.to_string());
        let bytes = reader
            .get(
                Resource::Inventory,
                endpoint.clone(),
                &session.account,
                &session.token,
            )?
            .ok_or(INCOMPLETE)?;
        let Listing {
            page,
            content,
            links,
        } = serde_json::from_slice(&bytes).map_err(|_| INCOMPLETE)?;
        check_page_link(&endpoint, &links, number)?;
        let tours = match content {
            Some(content) => content.tours,
            // HAL can omit the embedded collection for zero rows. Require an
            // explicit account link and verified zero totals in that case.
            None if page.total_elements == 0 && links.get("self").is_some() => Vec::new(),
            None => return Err(INCOMPLETE.into()),
        };
        let key = (page.total_elements, page.total_pages, page.size);
        if page.number != number
            || page.size == 0
            || page.size > PAGE_SIZE
            || page.total_elements > 1_000_000
            || page.total_pages.max(1) != page.total_elements.div_ceil(page.size).max(1)
            || page.total_pages == 0 && page.total_elements != 0
            || totals.get_or_insert(key) != &key
            || tours.len()
                != page
                    .size
                    .min(page.total_elements.saturating_sub(seen.len()))
        {
            return Err(INCOMPLETE.into());
        }
        for tour in tours {
            if !seen.insert(id(&tour["id"])?) {
                return Err(INCOMPLETE.into());
            }
            if let Some(route) = route(&tour, &session.account)? {
                result.push(route);
            }
        }
        if number + 1 >= page.total_pages {
            if seen.len() != page.total_elements || !links["next"].is_null() {
                return Err(INCOMPLETE.into());
            }
            return Ok(result);
        }
    }
    unreachable!()
}

#[cfg(test)]
fn discover(
    reader: &impl Reader,
    session: &Session,
    report: impl FnMut(usize, usize),
) -> Result<Vec<Route>, String> {
    discover_cached(reader, session, &[], report)
}

// Stop at the request boundary, including pagination, GPX retries and linked timelines.
// Mutation readback deliberately never uses this adapter.
struct Cancellable<'a, R>(&'a R, &'a dyn Fn() -> bool);

impl<R: Reader> Reader for Cancellable<'_, R> {
    fn get(
        &self,
        resource: Resource,
        url: Url,
        user: &str,
        secret: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        if (self.1)() {
            return Err("Refresh stopped. The previous library was kept.".into());
        }
        self.0.get(resource, url, user, secret)
    }
}

/// Reuse only verified evidence from the active account. Never use cached
/// membership or this shortcut to verify an edit, export or removal.
pub fn refresh_cached(
    session: &Session,
    existing: &[Route],
    stopped: impl Fn() -> bool,
    progress: impl FnMut(usize, usize),
) -> Result<Vec<Route>, String> {
    discover_cached(
        &Cancellable(&client()?, &stopped),
        session,
        existing,
        progress,
    )
}

/// Re-list all owned planned tours during a mutation. An unchanged locked
/// route still participates in membership and name checks. The caller must
/// separately fetch fresh detail and GPX evidence for each dispatch target
/// and keeper. Readback IDs bypass reuse even under an unchanged revision.
pub fn mutation_inventory(
    session: &Session,
    existing: &[Route],
    readback: &[&str],
) -> Result<Vec<Route>, String> {
    discover_with(&client()?, session, existing, Some(readback), |_, _| {})
}

fn reusable(item: &Route, cached: &Route, readback: Option<&[&str]>) -> bool {
    item.id == cached.id
        && item.revision == cached.revision
        && item.title == cached.title
        && item.place == cached.place
        && item.sport == cached.sport
        && item.visibility == cached.visibility
        && item.distance == cached.distance
        && item.ascent == cached.ascent
        && (item.description.is_empty() || item.description == cached.description)
        && readback.is_none_or(|ids| !ids.contains(&item.id.as_str()))
        // A metadata-only entry might be a locked tour or a failed GPX
        // comparison. Recheck it even for unrelated mutation preflights.
        // Older downloads lack the independent elevation evidence required at save time.
        && !cached.itinerary_unavailable
        && cached.elevation_fingerprint.is_some()
        && !cached.segments.is_empty()
        && cached.segments.iter().all(|points| {
            points.len() >= 2
                && points.iter().all(|point| {
                    point.lat.abs() <= 90.
                        && point.lon.abs() <= 180.
                        && point.ele.is_none_or(f64::is_finite)
                })
        })
}

fn discover_cached(
    reader: &impl Reader,
    session: &Session,
    existing: &[Route],
    report: impl FnMut(usize, usize),
) -> Result<Vec<Route>, String> {
    discover_with(reader, session, existing, None, report)
}

fn discover_with(
    reader: &impl Reader,
    session: &Session,
    existing: &[Route],
    readback: Option<&[&str]>,
    mut report: impl FnMut(usize, usize),
) -> Result<Vec<Route>, String> {
    let inventory = list(reader, session)?;
    // Mutation inventories, including preflight with no explicit targets,
    // must fail on contradictory evidence rather than downgrade the tour.
    let inspect = if readback.is_some() {
        track::inspect
    } else {
        track::for_library
    };
    let cached: HashMap<_, _> = existing.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut routes = Vec::with_capacity(inventory.len());
    report(0, inventory.len());
    for mut item in inventory.iter().cloned() {
        if let Some(previous) = cached
            .get(item.id.as_str())
            .filter(|r| cached.len() == existing.len() && reusable(&item, r, readback))
        {
            item = (*previous).clone();
        } else if let Some(evidence) = inspect(reader, session, &item)? {
            item.segments = evidence.segments;
            item.elevation_fingerprint = evidence.elevation_fingerprint;
            item.itinerary_unavailable = evidence.stops.is_none();
            item.stops = evidence.stops.unwrap_or_default();
            if let Some(description) = evidence.description {
                item.description = description;
            }
        } else if readback.is_some_and(|ids| ids.contains(&item.id.as_str())) {
            // A locked detail response cannot establish that the stops were removed.
            return Err(
                "Komoot did not provide the route details. Check status again later.".into(),
            );
        } else {
            item.itinerary_unavailable = true;
        }
        routes.push(item);
        report(routes.len(), inventory.len());
    }
    if let Some(ids) = readback.filter(|ids| !ids.is_empty()) {
        // A missing list entry could be an ownership or visibility change.
        // Probe the exact ID before the second complete inventory traversal.
        let mut checked: HashSet<_> = routes.iter().map(|r| r.id.as_str()).collect();
        for &id in ids {
            if !valid_id(id) {
                return Err(CHANGED.into());
            }
            if checked.insert(id)
                && reader
                    .get(
                        Resource::Absence,
                        url(&["v007", "tours", id]),
                        &session.account,
                        &session.token,
                    )?
                    .is_some()
            {
                return Err(CHANGED.into());
            }
        }
    }
    // The server does not promise a snapshot across pages. Do not publish a
    // mixture of revisions, or infer a removal from an interrupted traversal.
    if inventory != list(reader, session)? {
        return Err(CHANGED.into());
    }
    Ok(routes)
}

pub fn verified_segments(session: &Session, route: &Route) -> Result<Vec<Vec<Point>>, String> {
    track::verify(&client()?, session, route)
}
