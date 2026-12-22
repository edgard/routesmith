//! Read existing point Highlights only. A single bounded page and at most
//! four nearby detail checks avoid silently accepting a truncated search.
use super::{Point, Reader, Resource, Route, Session, Value, client, id, sport, url, valid_id};
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;

const LIMIT: usize = 25;
const MAX_NEARBY: usize = 4;
const MAX_AGE: i64 = 15 * 60 * 1000;
const INCOMPLETE: &str = "The Highlight search was incomplete or ambiguous. Try again later.";
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub id: String,
    pub label: String,
    pub sport: String,
    pub point: Point,
    pub quality: u8,
    pub expires: i64,
    pub complete: bool,
}

impl Highlight {
    pub fn supports(&self, stop: &super::Stop, route: &Route) -> bool {
        self.complete
            && self.expires > Utc::now().timestamp_millis()
            && self.sport == route.sport
            && self.quality >= 80
            && stop.highlight.as_ref() == Some(&self.id)
            && meters(
                &self.point,
                &Point {
                    lat: stop.lat,
                    lon: stop.lon,
                    ele: None,
                },
            ) <= 10.
    }
}

pub(super) fn reference(item: &Value) -> Result<Option<String>> {
    let mut ids = BTreeSet::new();
    if let Some(value) = item["reference"].as_str() {
        if let Some(key) = value.strip_prefix("hlp:") {
            if !valid_id(key) || item.get("referenceKey").is_some_and(|kind| kind != "hlp") {
                return Err(INCOMPLETE.into());
            }
            ids.insert(key.into());
        } else if item["referenceKey"] == "hlp" {
            return Err(INCOMPLETE.into());
        }
    }
    if matches!(
        item["reference"]["type"].as_str(),
        Some("highlight" | "highlight_point")
    ) {
        ids.insert(id(&item["reference"]["id"])?);
    }
    for path in ["/highlight_id", "/_embedded/highlight/id"] {
        if let Some(value) = item.pointer(path).filter(|v| !v.is_null()) {
            ids.insert(id(value)?);
        }
    }
    if let Some(href) = item.pointer("/_links/highlight/href") {
        let link = url(&[])
            .join(href.as_str().ok_or(INCOMPLETE)?)
            .map_err(|_| INCOMPLETE)?;
        let key = link
            .path()
            .strip_prefix("/v007/highlights/")
            .filter(|s| valid_id(s))
            .ok_or(INCOMPLETE)?;
        if link.origin() != url(&[]).origin() {
            return Err(INCOMPLETE.into());
        }
        ids.insert(key.into());
    }
    if ids.len() > 1 {
        return Err(INCOMPLETE.into());
    }
    Ok(ids.into_iter().next())
}

fn meters(a: &Point, b: &Point) -> f64 {
    let y = (a.lat - b.lat).to_radians();
    let x = (a.lon - b.lon).to_radians();
    let h = (y / 2.).sin().powi(2)
        + a.lat.to_radians().cos() * b.lat.to_radians().cos() * (x / 2.).sin().powi(2);
    12_742_017.6 * h.sqrt().asin()
}

pub(super) fn same_visit(location: &Value, sample: &Value) -> bool {
    let point = |v: &Value| -> Option<Point> {
        Some(Point {
            lat: v["lat"].as_f64().filter(|n| n.abs() <= 90.)?,
            lon: v["lng"].as_f64().filter(|n| n.abs() <= 180.)?,
            ele: None,
        })
    };
    point(location)
        .zip(point(sample))
        .is_some_and(|(a, b)| meters(&a, &b) <= 10.)
}

fn candidate(row: &Value, route: &Route, now: i64) -> Result<Option<Highlight>> {
    if row["type"] != "highlight_point"
        || ["flagged", "poor_quality"]
            .iter()
            .any(|key| row.get(key).is_some_and(|v| v != false))
        || !row["sport"]
            .as_str()
            .is_some_and(|code| sport(code) == route.sport && route.sport != "Unknown")
    {
        return Ok(None);
    }
    let lat = row["mid_point"]["lat"]
        .as_f64()
        .filter(|v| v.abs() <= 90.)
        .ok_or(INCOMPLETE)?;
    let lon = row["mid_point"]["lng"]
        .as_f64()
        .filter(|v| v.abs() <= 180.)
        .ok_or(INCOMPLETE)?;
    let point = Point {
        lat,
        lon,
        ele: None,
    };
    let mut nearby = route
        .segments
        .iter()
        .flat_map(|samples| {
            samples
                .iter()
                .enumerate()
                .map(move |(i, p)| (i, samples.len(), p))
        })
        .filter(|(_, _, p)| meters(p, &point) <= 10.);
    let Some((index, len, _)) = nearby.next() else {
        return Ok(None);
    };
    if index == 0 || index + 1 == len || nearby.next().is_some() {
        return Ok(None);
    }
    let label = row["name"].as_str().map(str::trim).ok_or(INCOMPLETE)?;
    let Some(quality) = row["quality"].as_u64().filter(|v| (80..=100).contains(v)) else {
        return Ok(None);
    };
    if label.is_empty() || label.chars().count() > 30 || label.chars().any(char::is_control) {
        return Ok(None);
    }
    let mut expires = now.saturating_add(MAX_AGE);
    if let Some(expiry) = row.get("expires_at") {
        let end = DateTime::parse_from_rfc3339(expiry.as_str().ok_or(INCOMPLETE)?)
            .map_err(|_| INCOMPLETE)?;
        expires = expires.min(end.timestamp_millis());
    }
    if expires <= now {
        return Ok(None);
    }
    Ok(Some(Highlight {
        id: id(&row["id"])?,
        label: label.into(),
        sport: route.sport.clone(),
        point,
        quality: quality as u8,
        expires,
        complete: true,
    }))
}

fn fetch(
    reader: &impl Reader,
    session: &Session,
    route: &Route,
    now: i64,
) -> Result<Vec<Highlight>> {
    if route.segments.is_empty() || route.sport == "Unknown" {
        return Ok(vec![]);
    }
    let get = |endpoint| {
        let bytes = reader
            .get(
                Resource::Highlights,
                endpoint,
                &session.account,
                &session.token,
            )?
            .ok_or(INCOMPLETE)?;
        serde_json::from_slice::<Value>(&bytes).map_err(|_| INCOMPLETE.to_owned())
    };
    // Account library discovery never sends route coordinates or private
    // stop labels. Filter proximity locally before requesting point details.
    let mut endpoint = url(&["v007", "users", &session.account, "highlights", ""]);
    endpoint
        .query_pairs_mut()
        .append_pair("page", "0")
        .append_pair("limit", &LIMIT.to_string());
    let page = get(endpoint.clone())?;
    // Komoot may omit the HAL collection entirely for an empty library.
    // Missing rows with an unknown total or a different account are unsafe.
    if page
        .get("_embedded")
        .is_none_or(|v| v.as_object().is_some_and(|o| o.is_empty()))
        && page["page"]["number"] == 0
        && page["page"]["totalElements"] == 0
        && page["page"]["totalPages"].as_u64().is_some_and(|n| n <= 1)
        && page["page"]["size"]
            .as_u64()
            .is_some_and(|n| (1..=LIMIT as u64).contains(&n))
        && page["_links"]["next"].is_null()
        && page["_links"].get("self").is_some()
        && super::check_page_link(&endpoint, &page["_links"], 0).is_ok()
    {
        return Ok(vec![]);
    }
    let items = page
        .pointer("/_embedded/items")
        .and_then(Value::as_array)
        .ok_or(INCOMPLETE)?;
    if items.len() > LIMIT
        || !page["_links"]["next"].is_null()
        || page["page"]["number"] != 0
        || page["page"]["totalElements"].as_u64() != Some(items.len() as u64)
        || page["page"]["totalPages"].as_u64() != Some(u64::from(!items.is_empty()))
    {
        return Err(INCOMPLETE.into());
    }
    let mut seen = BTreeSet::new();
    let mut accepted: Vec<Highlight> = vec![];
    for row in items {
        if !seen.insert(id(&row["id"])?) {
            return Err(INCOMPLETE.into());
        }
        if let Some(item) = candidate(row, route, now)? {
            if route
                .stops
                .iter()
                .any(|stop| stop.highlight.as_ref() == Some(&item.id))
            {
                continue;
            }
            if accepted.len() == MAX_NEARBY
                || accepted
                    .iter()
                    .any(|h| meters(&h.point, &item.point) <= 20.)
            {
                return Err(INCOMPLETE.into());
            }
            accepted.push(item);
        }
    }
    for item in &accepted {
        let fresh = get(url(&["v007", "highlights", &item.id]))?;
        if candidate(&fresh, route, now)?.as_ref() != Some(item) {
            return Err(INCOMPLETE.into());
        }
    }
    Ok(accepted)
}

pub fn fetch_highlights(
    session: &Session,
    route: &Route,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Highlight>> {
    fetch(
        &super::Cancellable(&client()?, stopped),
        session,
        route,
        Utc::now().timestamp_millis(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{cell::RefCell, collections::VecDeque};

    struct Fixture(RefCell<VecDeque<Value>>);
    impl Reader for Fixture {
        fn get(
            &self,
            resource: Resource,
            endpoint: url::Url,
            user: &str,
            _: &str,
        ) -> Result<Option<Vec<u8>>> {
            assert!(resource == Resource::Highlights);
            assert_eq!(user, "42");
            assert_eq!(endpoint.origin(), url(&[]).origin());
            assert!(
                endpoint
                    .query_pairs()
                    .all(|(k, _)| matches!(k.as_ref(), "limit" | "page"))
            );
            Ok(Some(
                serde_json::to_vec(&self.0.borrow_mut().pop_front().unwrap()).unwrap(),
            ))
        }
    }
    fn setup() -> (Session, Route, Value) {
        let session = Session::from_token("42", "fixture".into()).unwrap();
        let route = Route {
            sport: "Hiking".into(),
            segments: vec![
                (0..8)
                    .map(|p| Point {
                        lat: -14. + p as f64 / 100.,
                        lon: -8.,
                        ele: None,
                    })
                    .collect(),
            ],
            ..Default::default()
        };
        let value = json!({"name":"Lake","id":13,"type":"highlight_point","sport":"hike","quality":90,"mid_point":{"lat":-13.98999,"lng":-8.}});
        (session, route, value)
    }
    fn page(rows: &[Value]) -> Value {
        json!({"page":{"number":0,"totalPages":1,"totalElements":rows.len()},"_embedded":{"items":rows}})
    }

    #[test]
    fn empty_hal_response_needs_consistent_totals_and_an_account_link() {
        let (s, r, _) = setup();
        let empty = json!({"page":{"number":0,"totalPages":0,"totalElements":0,"size":25},
            "_links":{"self":{"href":"/v007/users/42/highlights/?page=0&limit=25"}}});
        let read = |response| {
            fetch(
                &Fixture(RefCell::new(VecDeque::from([response]))),
                &s,
                &r,
                1,
            )
        };
        assert!(read(empty.clone()).unwrap().is_empty());
        for (path, value) in [
            ("/page/totalElements", json!(1)),
            ("/page/totalPages", json!(2)),
            ("/page/number", json!(1)),
            ("/page/size", json!(0)),
            ("/_links/self/href", json!("/v007/users/43/highlights/")),
        ] {
            let mut bad = empty.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(read(bad).is_err());
        }
        let mut bad = empty.clone();
        bad["_links"]["next"] = json!({"href":"?page=1"});
        assert!(read(bad).is_err());
        let mut bad = empty.clone();
        bad["_embedded"] = json!({"items":null});
        assert!(read(bad).is_err());
        let mut bad = empty;
        bad.as_object_mut().unwrap().remove("_links");
        assert!(read(bad).is_err());
    }

    #[test]
    fn stop_after_listing_prevents_highlight_details() {
        let (s, r, h) = setup();
        let listing = page(std::slice::from_ref(&h));
        let reader = Fixture(RefCell::new(VecDeque::from([listing, h])));
        let stopped = || reader.0.borrow().len() == 1;
        let error = fetch(&super::super::Cancellable(&reader, &stopped), &s, &r, 1).unwrap_err();
        assert!(error.contains("stopped"));
        assert_eq!(reader.0.borrow().len(), 1);
    }

    #[test]
    fn bounded_evidence_rechecks_existing_points_only() {
        let (s, r, h) = setup();
        let listing = page(std::slice::from_ref(&h));
        let good = Fixture(RefCell::new(VecDeque::from([listing.clone(), h.clone()])));
        let result = fetch(&good, &s, &r, 1).unwrap();
        assert_eq!(result[0].id, "13");
        assert!(result[0].complete && result[0].expires > 1);
        assert!(good.0.borrow().is_empty());
        let mut changed = h.clone();
        changed["name"] = json!("Renamed");
        let drift = Fixture(RefCell::new(VecDeque::from([listing.clone(), changed])));
        assert!(fetch(&drift, &s, &r, 1).is_err());
        for (k, v) in [
            ("quality", json!(79)),
            ("flagged", json!(true)),
            ("poor_quality", json!(true)),
            ("sport", json!("racebike")),
            ("type", json!("highlight_segment")),
            ("expires_at", json!("1970-01-01T00:00:00Z")),
        ] {
            let mut item = h.clone();
            item[k] = v;
            assert!(candidate(&item, &r, 1).unwrap().is_none());
        }
        let mut revisit = r.clone();
        revisit.segments.push(r.segments[0].clone());
        assert!(candidate(&h, &revisit, 1).unwrap().is_none());
        let mut incomplete = listing;
        incomplete["page"]["totalPages"] = json!(2);
        let mut dense = h.clone();
        dense["id"] = json!(14);
        for bad in [incomplete, page(&[h.clone(), h.clone()]), page(&[h, dense])] {
            assert!(fetch(&Fixture(RefCell::new(VecDeque::from([bad]))), &s, &r, 1).is_err());
        }
    }
}
