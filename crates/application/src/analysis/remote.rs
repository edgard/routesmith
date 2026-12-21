//! Provider boundary. Route text, account details and private annotations have
//! no representation in the data transfer object sent for language analysis.
use super::{Response, Result, Source, evidence, fold};
use crate::{Preferences, Run, Snapshot, models::public_nominatim};
use reqwest::blocking::{Client, RequestBuilder};
use routesmith_adapters::{
    komoot::{self, Highlight},
    store::{Record, Store, Writer},
    vault,
};
use routesmith_domain::{Point, Route, Stop};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    time::Duration,
};
use url::Url;

const UNAVAILABLE: &str = "The evidence service is unavailable. Retry the affected routes.";
const AI_ERROR: &str =
    "The AI provider could not complete this request. Check the model, key and endpoint.";
const KEY: &str = "Set up an AI key for this destination in Connections before analyzing titles.";
const CANCEL: &str = "Stopped before the next provider request.";
const NODE_LIMIT: usize = 65;
const NEXTGIS: &str = "https://api.nextgis.com";

pub(crate) fn fallback_url(secret: &str) -> Result<Url> {
    let url = Url::parse(secret).map_err(|_| "Paste the full private NextGIS Overpass link.")?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || !(host == "nextgis.com" || host.ends_with(".nextgis.com"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.port().is_some()
        || url.path() == "/"
        || secret.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Use the personal HTTPS Overpass link from NextGIS ID.".into());
    }
    Ok(url)
}

#[derive(Clone, Debug)]
struct Place {
    name: String,
    point: Option<Point>,
}

#[derive(Serialize)]
struct Facts<'a> {
    sport: &'static str,
    kilometres: f64,
    ascent_metres: f64,
    places: &'a [String],
}
fn facts<'a>(r: &Route, places: &'a [String]) -> Facts<'a> {
    let sport = match fold(&r.sport).as_str() {
        "gravel" | "gravel cycling" => "gravel",
        "road cycling" | "racebike" => "road cycling",
        "cycling" | "bike" | "mountain biking" | "mtb" => "cycling",
        "hiking" | "walking" => "walking",
        "running" | "jogging" => "running",
        _ => "outdoor",
    };
    Facts {
        sport,
        kilometres: (r.distance * 10.).round() / 10.,
        ascent_metres: r.ascent.round(),
        places,
    }
}
fn nearby_cells(r: &Route) -> Vec<(i32, i32)> {
    let points = r.segments.iter().flatten().collect::<Vec<_>>();
    if points.is_empty() {
        return vec![];
    }
    (0..=5)
        .map(|i| {
            let p = points[i * (points.len() - 1) / 5];
            ((p.lat * 50.).floor() as i32, (p.lon * 50.).floor() as i32)
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn query(r: &Route) -> String {
    let mut out = "[out:json][timeout:18];(".to_owned();
    for (y, x) in nearby_cells(r) {
        let s = y as f64 / 50.;
        let w = x as f64 / 50.;
        out += &format!(
            "node[\"name\"][\"wikidata\"]({s:.2},{w:.2},{:.2},{:.2});",
            s + 0.02,
            w + 0.02
        );
    }
    out += &format!(");out body {NODE_LIMIT};");
    out
}

fn private(r: &Route) -> bool {
    !r.visibility.eq_ignore_ascii_case("public")
}
fn geocode_points<'a>(r: &'a Route, p: &Preferences, manual: bool, count: usize) -> Vec<&'a Point> {
    let Ok(url) = Url::parse(&p.geocoder) else {
        return vec![];
    };
    if (private(r) && (!p.private_points || public_nominatim(&url)))
        || (public_nominatim(&url) && (!manual || !(1..=5).contains(&count)))
    {
        return vec![];
    }
    let points = r.segments.iter().flatten().collect::<Vec<_>>();
    let Some(start) = points.first().copied() else {
        return vec![];
    };
    let mut result = vec![start];
    for point in [
        points.last().copied(),
        points
            .iter()
            .copied()
            .max_by(|a, b| evidence::metres(a, start).total_cmp(&evidence::metres(b, start))),
    ]
    .into_iter()
    .flatten()
    {
        if !result
            .iter()
            .any(|p| p.lat == point.lat && p.lon == point.lon)
        {
            result.push(point)
        }
    }
    result.retain(|point| {
        !p.home.as_ref().is_some_and(|h| {
            (point.lat - h.lat).abs() < 0.00001 && (point.lon - h.lon).abs() < 0.00001
        })
    });
    result
}
fn named(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 64
        && text.chars().any(char::is_alphabetic)
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || " ’'-–.,()".contains(c))
}
fn valid_id(id: &str) -> bool {
    id.starts_with('Q')
        && (2..=14).contains(&id.len())
        && id[1..].bytes().all(|c| c.is_ascii_digit())
}
fn landmarks(r: &Route, value: &Value) -> Result<Vec<(String, Place)>> {
    let nodes = value["elements"].as_array().ok_or(UNAVAILABLE)?;
    if nodes.len() > NODE_LIMIT || value.get("remark").is_some() {
        return Err(UNAVAILABLE.into());
    }
    // A capped sample can support verified names, but not an unambiguous stop.
    let capped = nodes.len() == NODE_LIMIT;
    let mut ranked = nodes
        .iter()
        .filter_map(|node| {
            let name = node["tags"]["name"].as_str()?;
            let id = node["tags"]["wikidata"].as_str()?;
            let lat = node["lat"].as_f64()?;
            let lon = node["lon"].as_f64()?;
            if !named(name)
                || !valid_id(id)
                || node["type"] != "node"
                || lat.abs() > 90.
                || lon.abs() > 180.
            {
                return None;
            }
            let point = Point {
                lat,
                lon,
                ele: None,
            };
            let distance = r
                .segments
                .iter()
                .flatten()
                .map(|p| evidence::metres(p, &point))
                .reduce(f64::min)?;
            let place = Place {
                name: name.into(),
                point: (!capped).then_some(point),
            };
            Some((distance, id, place))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(ranked
        .into_iter()
        .take(40)
        .map(|(_, id, place)| (id.into(), place))
        .collect())
}
fn verified_names(points: Vec<(String, Place)>, reply: &Value) -> Vec<Place> {
    points
        .into_iter()
        .filter_map(|(id, place)| {
            let labels = reply["entities"][&id]["labels"].as_object()?;
            labels
                .values()
                .any(|l| {
                    l["value"]
                        .as_str()
                        .is_some_and(|s| fold(s) == fold(&place.name))
                })
                .then_some(place)
        })
        .collect()
}
fn candidate(r: &Route, places: &[Place]) -> Option<Stop> {
    let mut stops = places
        .iter()
        .filter_map(|place| evidence::attachment(r, place.point.as_ref()?, &place.name))
        .collect::<Vec<_>>();
    stops.dedup();
    if stops.len() > 8 {
        return None;
    }
    stops
        .iter()
        .find(|p| {
            !stops
                .iter()
                .any(|other| p != &other && other.lat == p.lat && other.lon == p.lon)
        })
        .cloned()
}
fn existing_highlight(r: &Route, options: &[Highlight], time: i64) -> Option<Stop> {
    if options.len() > 4 || options.iter().any(|o| !o.complete) {
        return None;
    }
    let mut hits = options
        .iter()
        .filter(|o| {
            o.sport == r.sport
                && (80..=100).contains(&o.quality)
                && o.expires > time
                && !o.id.is_empty()
                && o.id.bytes().all(|c| c.is_ascii_digit())
                && !r.stops.iter().any(|s| s.highlight.as_ref() == Some(&o.id))
        })
        .filter_map(|o| {
            let mut stop = evidence::attachment(r, &o.point, &o.label)?;
            stop.highlight = Some(o.id.clone());
            Some(stop)
        });
    let stop = hits.next()?;
    hits.next().is_none().then_some(stop)
}
pub(super) fn describe(r: &Route, imperial: bool) -> Option<String> {
    if !r.description.trim().is_empty()
        || r.segments.is_empty()
        || r.distance <= 0.
        || r.ascent < 0.
    {
        return None;
    }
    let d = if imperial {
        format!(
            "{:.1} mi with {:.0} ft of ascent.",
            r.distance / 1.609344,
            r.ascent / 0.3048
        )
    } else {
        format!("{:.1} km with {:.0} m of ascent.", r.distance, r.ascent)
    };
    Some(d)
}
#[derive(Deserialize)]
struct Answer {
    score: u16,
    #[serde(default)]
    place: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    alternate: String,
}
fn grounded(title: &str, places: &[String]) -> bool {
    let words = |s: &str| {
        fold(s)
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let mut allowed: BTreeSet<_> = places.iter().flat_map(|p| words(p)).collect();
    allowed.extend(
        [
            "to", "via", "loop", "ride", "and", "walk", "near", "route", "from", "round", "trip",
            "run", "hike",
        ]
        .map(str::to_string),
    );
    named(title)
        && title.chars().count() <= 50
        && places.iter().any(|p| fold(title).contains(&fold(p)))
        && words(title).iter().all(|w| allowed.contains(w))
}
fn rated(answer: &Answer) -> bool {
    (80..=100).contains(&answer.score)
}
fn charge(run: &mut Run, usage: &Value, p: &Preferences, analyst: bool) {
    let (Some(input), Some(output)) = (
        usage["prompt_tokens"].as_u64(),
        usage["completion_tokens"].as_u64(),
    ) else {
        run.cost = None;
        return;
    };
    run.input_tokens = run.input_tokens.saturating_add(input);
    run.output_tokens = run.output_tokens.saturating_add(output);
    let rates = if analyst && !p.analyst.is_empty() && p.model != p.analyst {
        (p.analyst_input, p.analyst_output)
    } else {
        (p.input_rate, p.output_rate)
    };
    run.cost = match (run.cost, rates) {
        (Some(prior), (Some(a), Some(b))) => {
            Some(prior + (input as f64 * a + output as f64 * b) / 1e6).filter(|c| c.is_finite())
        }
        _ => None,
    }
}
fn titles(
    facts: &Facts<'_>,
    mut ask: impl FnMut(&str, &Value, bool) -> Result<Answer>,
) -> Result<Option<(String, Option<String>)>> {
    if facts.places.is_empty() {
        return Ok(None);
    }
    let analyst = ask(
        "Select one supplied place that distinguishes this route. Return JSON with place and score from 0 to 100.",
        &json!(facts),
        true,
    )?;
    if !rated(&analyst) || !facts.places.contains(&analyst.place) {
        return Ok(None);
    }
    let prompt = json!({"facts":facts,"place":analyst.place});
    let editor = ask(
        "Create a distinctive route title and alternate, up to 50 characters each. Use only supplied place names and simple joining words. Return JSON with title, alternate and score from 0 to 100.",
        &prompt,
        false,
    )?;
    if !rated(&editor)
        || !grounded(&editor.title, facts.places)
        || !fold(&editor.title).contains(&fold(&analyst.place))
    {
        return Ok(None);
    }
    let alternate = (grounded(&editor.alternate, facts.places)
        && fold(&editor.title) != fold(&editor.alternate))
    .then_some(editor.alternate);
    let judge = ask(
        "Reject unsupported claims and vague or misleading titles. Rate all supplied titles together on grounding and distinctiveness. Return JSON with score from 0 to 100.",
        &json!({"facts":facts,"title":editor.title,"alternate":alternate}),
        false,
    )?;
    Ok(rated(&judge).then_some((editor.title, alternate)))
}

struct Reply {
    status: u16,
    retry: Option<i64>,
    body: Vec<u8>,
}
impl Reply {
    fn receive(request: RequestBuilder) -> Result<Self> {
        let mut response = request.send().map_err(|_| UNAVAILABLE)?;
        let status = response.status().as_u16();
        let retry = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<i64>().ok());
        let mut body = Vec::new();
        if response.status().is_success() {
            response
                .by_ref()
                .take(2_000_001)
                .read_to_end(&mut body)
                .map_err(|_| UNAVAILABLE)?;
            if body.len() > 2_000_000 {
                return Err(UNAVAILABLE.into());
            }
        }
        Ok(Self {
            status,
            retry,
            body,
        })
    }
}
type Transport = fn(RequestBuilder) -> Result<Reply>;
pub(super) struct Remote<'a> {
    transport: Transport,
    fallback: fn(&str) -> Result<String>,
    client: Client,
    prefs: &'a Preferences,
    account: &'a str,
    writer: &'a Writer<'a>,
    pace: BTreeMap<String, i64>,
    selected: usize,
    ai: Option<String>,
}
impl<'a> Remote<'a> {
    pub(super) fn new(
        store: &Store,
        writer: &'a Writer<'a>,
        s: &'a Snapshot,
        selected: usize,
    ) -> Result<Self> {
        let client = Client::builder()
            .user_agent(&s.preferences.agent)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(30))
            .no_proxy()
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let pace = store.read(&s.account, Record::Pacing)?.unwrap_or_default();
        Ok(Self {
            transport: Reply::receive,
            fallback: |account| {
                vault::load_provider_key(account, "nextgis", NEXTGIS)?.ok_or(UNAVAILABLE.into())
            },
            client,
            prefs: &s.preferences,
            writer,
            account: &s.account,
            pace,
            selected,
            ai: None,
        })
    }
    fn request(
        &mut self,
        service: &str,
        builder: RequestBuilder,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.send(service, builder, stop, None)
    }
    fn send(
        &mut self,
        service: &str,
        builder: RequestBuilder,
        stop: &dyn Fn() -> bool,
        mut usage: Option<&mut Run>,
    ) -> Result<Value> {
        let editing = service == "AI";
        let error = if editing { AI_ERROR } else { UNAVAILABLE };
        let attempts = if editing || (service == "Overpass" && self.prefs.nextgis) {
            1
        } else {
            2
        };
        for attempt in 0..attempts {
            let pause = match service {
                "geocoder" => 1100,
                "Overpass" | "NextGIS" => 1500,
                _ => 300,
            };
            let now = || chrono::Utc::now().timestamp_millis();
            let next = self.pace.get(service).copied().unwrap_or_default();
            if next.saturating_sub(now()) > 60_000 {
                return Err(error.into());
            }
            while now() < next {
                if stop() {
                    return Err(CANCEL.into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if stop() {
                return Err(CANCEL.into());
            }
            self.pace.insert(service.to_string(), now() + pause);
            self.writer
                .write(self.account, Record::Pacing, &self.pace)?;
            let request = builder.try_clone().ok_or(error)?;
            // Stop can arrive during the durable pacing write. Leave the slot
            // reserved but don't count or send an unissued provider request.
            if stop() {
                return Err(CANCEL.into());
            }
            if let Some(run) = usage.as_deref_mut() {
                run.requests += 1;
            }
            let reply = match (self.transport)(request) {
                Ok(r) => r,
                Err(_) if attempt + 1 < attempts => continue,
                Err(_) => return Err(error.into()),
            };
            if reply.status == 429 || reply.status >= 500 {
                let backoff = reply.retry.unwrap_or(3).clamp(2, 86400);
                self.pace.insert(service.into(), now() + backoff * 1000);
                self.writer
                    .write(self.account, Record::Pacing, &self.pace)?;
                continue;
            }
            if !(200..300).contains(&reply.status) {
                return Err(error.into());
            }
            return serde_json::from_slice(&reply.body).map_err(|_| error.into());
        }
        Err(error.into())
    }
    fn ask(
        &mut self,
        task: &str,
        payload: &Value,
        analyst: bool,
        run: &mut Run,
        stop: &dyn Fn() -> bool,
    ) -> Result<Answer> {
        if stop() {
            return Err(CANCEL.into());
        }
        let p = self.prefs;
        let model = if analyst && !p.analyst.is_empty() {
            &p.analyst
        } else {
            &p.model
        };
        let body = json!({"model":model,"response_format":{"type":"json_object"},"messages":[{"role":"system","content":task},{"role":"user","content":payload.to_string()}]});
        let request = self
            .client
            .post(format!("{}/chat/completions", p.ai.trim_end_matches('/')))
            .bearer_auth(self.ai.as_ref().ok_or(KEY)?)
            .json(&body);
        let before = run.requests;
        let result = self.send("AI", request, stop, Some(run)).inspect_err(|_| {
            if run.requests != before {
                run.cost = None;
            }
        })?;
        charge(run, &result["usage"], p, analyst);
        serde_json::from_str(
            result["choices"][0]["message"]["content"]
                .as_str()
                .ok_or(AI_ERROR)?,
        )
        .map_err(|_| AI_ERROR.into())
    }
    fn places(&mut self, r: &Route, stop: &dyn Fn() -> bool) -> Result<(Vec<Place>, bool)> {
        let p = self.prefs;
        let query = query(r);
        let primary = self.client.post(&p.overpass).form(&[("data", &query)]);
        let (landmarks, fallback) = match self
            .request("Overpass", primary, stop)
            .and_then(|response| landmarks(r, &response))
        {
            Ok(nodes) => (nodes, false),
            Err(_) if p.nextgis && !stop() => {
                let link = (self.fallback)(self.account)?;
                let req = self
                    .client
                    .post(fallback_url(&link)?)
                    .form(&[("data", &query)]);
                let response = self.request("NextGIS", req, stop)?;
                (landmarks(r, &response)?, true)
            }
            Err(e) => return Err(e),
        };
        if landmarks.is_empty() {
            return Ok((vec![], fallback));
        }
        let ids = landmarks
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join("|");
        let request = self.client.get(&p.wikidata).query(&[
            ("action", "wbgetentities"),
            ("ids", &ids),
            ("props", "labels"),
            ("languages", "en|pl|de|fr|es|it"),
            ("format", "json"),
        ]);
        let data = self.request("Wikidata", request, stop)?;
        Ok((verified_names(landmarks, &data), fallback))
    }
}
impl Source for Remote<'_> {
    fn fetch(
        &mut self,
        r: &Route,
        due: [bool; 3],
        run: &mut Run,
        stop: &dyn Fn() -> bool,
    ) -> Result<Response> {
        let mut res = Response::default();
        if r.segments.is_empty() || r.segments.iter().any(|s| s.len() < 2) {
            res.deferred = due;
            return Ok(res);
        }
        let p = self.prefs;
        if due[1] {
            res.suggestion.description = describe(r, p.imperial);
            res.deferred[1] = res.suggestion.description.is_none();
        }
        let mut attribution = vec!["Recorded route · Komoot"];
        if due[0] || due[2] {
            let mut lookup_failed = false;
            let mut places = match self.places(r, stop) {
                Ok((places, fallback)) => {
                    attribution.push("© OpenStreetMap contributors · Wikidata");
                    if fallback {
                        attribution.push("NextGIS");
                    }
                    places
                }
                Err(_) if stop() => return Err(CANCEL.into()),
                Err(_) => {
                    lookup_failed = true;
                    res.deferred[2] = due[2];
                    vec![]
                }
            };
            if due[2] {
                if stop() {
                    return Err(CANCEL.into());
                }
                let options = vault::load_session(self.account)
                    .and_then(|session| komoot::fetch_highlights(&session, r));
                let linked = options.ok().and_then(|items| {
                    existing_highlight(r, &items, chrono::Utc::now().timestamp_millis())
                });
                if linked.is_some() {
                    attribution.push("Verified point Highlight · Komoot");
                }
                res.suggestion.waypoint = linked.or_else(|| candidate(r, &places));
                res.suggestion.stop = res.suggestion.waypoint.as_ref().map(|p| p.name.clone());
                res.deferred[2] = res.suggestion.stop.is_none();
            }
            if due[0] {
                let points = geocode_points(r, p, run.source == "Analysis", self.selected);
                for point in points {
                    let request = self.client.get(&p.geocoder).query(&[
                        ("lat", point.lat.to_string()),
                        ("lon", point.lon.to_string()),
                        ("format", "jsonv2".into()),
                        ("zoom", "12".into()),
                    ]);
                    if let Ok(value) = self.request("geocoder", request, stop) {
                        for key in ["town", "village", "city", "municipality"] {
                            if let Some(name) =
                                value["address"][key].as_str().filter(|name| named(name))
                            {
                                places.push(Place {
                                    name: name.into(),
                                    point: None,
                                });
                                if !attribution
                                    .contains(&"© OpenStreetMap contributors · Reverse geocoding")
                                {
                                    attribution
                                        .push("© OpenStreetMap contributors · Reverse geocoding")
                                }
                                break;
                            }
                        }
                    } else {
                        lookup_failed = true;
                    }
                }
                if stop() {
                    return Err(CANCEL.into());
                }
                let mut seen = BTreeSet::new();
                let names = places
                    .into_iter()
                    .map(|p| p.name)
                    .filter(|name| seen.insert(fold(name)))
                    .take(12)
                    .collect::<Vec<_>>();
                if let Some((title, alt)) = titles(&facts(r, &names), |task, data, is_analyst| {
                    if self.ai.is_none() {
                        self.ai =
                            Some(vault::load_provider_key(self.account, "ai", &p.ai)?.ok_or(KEY)?);
                    }
                    self.ask(task, data, is_analyst, run, stop)
                })? {
                    res.suggestion.title = Some(title);
                    res.suggestion.alternate = alt;
                } else {
                    res.deferred[0] = true;
                    if names.is_empty() {
                        res.title_gap = Some(if lookup_failed {
                            "Title · Place lookup failed. Try again later. No AI request was made for this route."
                        } else {
                            "Title · No verified place names were available. No AI request was made for this route."
                        });
                    }
                }
            }
        }
        res.suggestion.reason = attribution.join(" · ");
        Ok(res)
    }
}

#[cfg(test)]
mod tests;
