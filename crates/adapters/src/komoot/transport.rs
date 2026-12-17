//! Candidate provider write contract. Production dispatch stays closed until
//! each platform and the live wire format pass explicit acceptance. The gate
//! is not a user preference, environment variable or renderer argument.
use super::{
    CHANGED, Point, Route, Session, Stop, UNVERIFIED,
    planner::{self, Planner, Update},
};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use std::{
    future::poll_fn,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread::JoinHandle,
    time::Duration,
};
mod document;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trial;

// Supplied by trusted packaging only. A missing, malformed or stale matrix
// result fails closed. No process environment is consulted at runtime.
pub const CONNECTED_ACCEPTED: bool = matrix_passed(
    option_env!("ROUTESMITH_BUILD_SHA"),
    [
        option_env!("ROUTESMITH_MACOS_ACCEPTED_SHA"),
        option_env!("ROUTESMITH_WINDOWS_ACCEPTED_SHA"),
        option_env!("ROUTESMITH_LINUX_ACCEPTED_SHA"),
    ],
);

const fn matrix_passed(build: Option<&str>, jobs: [Option<&str>; 3]) -> bool {
    let Some(sha) = build else {
        return false;
    };
    let bytes = sha.as_bytes();
    if bytes.len() != 40 {
        return false;
    }
    let mut at = 0;
    let mut nonzero = false;
    while at < 40 {
        let b = bytes[at];
        if !matches!(b,b'0'..=b'9'|b'a'..=b'f') {
            return false;
        }
        nonzero |= b != b'0';
        let mut job = 0;
        while job < jobs.len() {
            let Some(revision) = jobs[job] else {
                return false;
            };
            if revision.len() != 40 || revision.as_bytes()[at] != b {
                return false;
            }
            job += 1;
        }
        at += 1;
    }
    nonzero
}
pub const LOCKED: &str = "Connected Komoot changes are disabled pending platform verification.";
type Result<T> = std::result::Result<T, String>;

pub struct Evidence {
    pub route: Route,
    pub export: Vec<Vec<Point>>,
    pub planner: Option<Planner>,
    pub document: Value,
}

impl Evidence {
    /// Also available when incomplete planner data permits only a text edit.
    pub fn metadata(&self) -> Result<[u8; 32]> {
        super::fingerprint::metadata(&self.document)
    }

    /// Indicates a complete verified source shape only. An actual insertion
    /// must still pass the unique sample, leg and fresh reference checks.
    pub fn has_complete_planner(&self) -> bool {
        self.planner
            .as_ref()
            .is_some_and(|p| p.attributes.contains_key("editable_sha256"))
    }

    pub fn check(&self, expected: &Route) -> Result<()> {
        if self.route != *expected || !super::valid_id(&expected.id) || expected.revision.is_empty()
        {
            return Err(CHANGED.into());
        }
        planner::verify_track(&self.route, &self.export)
    }

    pub fn read(session: &Session, route: &Route) -> Result<Self> {
        Self::read_with(&super::client()?, session, route)
    }

    pub(super) fn read_with(
        reader: &impl super::Reader,
        session: &Session,
        route: &Route,
    ) -> Result<Self> {
        let document = super::track::mutation_detail(reader, session, route)?.ok_or(UNVERIFIED)?;
        if super::route(&document, &session.account)?
            .is_none_or(|r| r.description != route.description)
            || document
                .get("description")
                .is_some_and(|v| !v.is_null() && !v.is_string())
            || document["path"]
                .as_array()
                .is_none_or(|path| path.len() != route.stops.len() + 2)
            || super::itinerary(&document)? != route.stops
        {
            return Err(UNVERIFIED.into());
        }
        let export = super::track::verify_with_document(reader, session, route, Some(&document))?;
        // Text updates and independent GPX checks do not need to modify
        // planner legs. A stop edit always requires a fully decoded document.
        let planner = document::capture(&document, route, &session.account)
            .or_else(|_| Planner::from_document(&document, route))
            .ok();
        let result = Self {
            route: route.clone(),
            document,
            export,
            planner,
        };
        result.check(route)?;
        Ok(result)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receipt {
    Sent,
    Rejected,
    Uncertain,
}

/// Construct the request and a private transport worker before taking the
/// grant lock. Dropping this value never polls the transport.
pub struct Prepared {
    start: SyncSender<()>,
    polled: Receiver<()>,
    worker: JoinHandle<Receipt>,
}

pub struct InFlight(JoinHandle<Receipt>);

impl InFlight {
    pub fn wait(self) -> Receipt {
        self.0.join().unwrap_or(Receipt::Uncertain)
    }
}

const UNSENT: &str = "The request could not be started. No change was sent.";

impl Prepared {
    fn stage<F: Future<Output = Option<StatusCode>>>(
        send: impl FnOnce() -> F + Send + 'static,
    ) -> Result<Self> {
        let (start, go) = sync_channel(0);
        let (signal, polled) = sync_channel(0);
        // The desktop caller can itself be a Tauri/Tokio blocking worker.
        // Never nest runtimes or poll an HTTP future on the caller's thread.
        let worker = std::thread::Builder::new()
            .name("routesmith-transport".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return Receipt::Uncertain;
                };
                if signal.send(()).is_err() || go.recv().is_err() {
                    return Receipt::Uncertain;
                }
                let response = runtime.block_on(async move {
                    let mut request = std::pin::pin!(send());
                    let mut first = Some(signal);
                    poll_fn(|cx| {
                        let state = request.as_mut().poll(cx);
                        if let Some(ack) = first.take() {
                            let _ = ack.send(());
                        }
                        state
                    })
                    .await
                });
                match response {
                    Some(status) if status.is_success() => Receipt::Sent,
                    Some(
                        StatusCode::BAD_REQUEST
                        | StatusCode::UNAUTHORIZED
                        | StatusCode::FORBIDDEN
                        | StatusCode::CONFLICT
                        | StatusCode::PRECONDITION_FAILED,
                    ) => Receipt::Rejected,
                    _ => Receipt::Uncertain,
                }
            })
            .map_err(|_| UNSENT)?;
        polled.recv().map_err(|_| UNSENT)?;
        Ok(Self {
            start,
            polled,
            worker,
        })
    }

    /// Call under the grant lock. The first poll hands the request to HTTP.
    /// A disconnected worker after that handoff is an uncertain outcome.
    pub fn submit(self) -> Result<InFlight> {
        self.start.send(()).map_err(|_| UNSENT)?;
        let _ = self.polled.recv();
        Ok(InFlight(self.worker))
    }
}

fn write_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("Routesmith-Desktop/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| UNSENT.into())
}

/// One dispatch owns one immutable request. A transport receipt by itself
/// never authorizes a successful checkpoint.
pub struct Request {
    account: String,
    id: String,
    method: Method,
    body: Option<Value>,
    expected: Option<Planner>,
    unchanged_metadata: Option<[u8; 32]>,
    fixture: bool,
}
pub struct Readback {
    id: String,
    expected: Option<Planner>,
    unchanged_metadata: Option<[u8; 32]>,
    deletion: bool,
}

fn waypoint(stop: &Stop, index: usize) -> Value {
    let mut item =
        json!({"name":stop.name,"index":index,"location":{"lat":stop.lat,"lng":stop.lon}});
    if let Some(id) = &stop.highlight {
        item["reference"] = json!({"type":"highlight","id":id});
    }
    item
}

fn full_document(before: &Evidence, desired: &Route, planner: &Planner) -> Result<Value> {
    let mut doc = before.document.clone();
    if super::id(&doc["id"])? != desired.id
        || doc["changed_at"].as_str() != Some(&desired.revision)
        || doc["type"] != "tour_planned"
        || ["replan", "reroute", "publish"]
            .iter()
            .any(|key| doc[*key].as_bool() == Some(true))
        || &Planner::from_document(&doc, &before.route)?
            != before.planner.as_ref().ok_or(UNVERIFIED)?
        || planner.legs.len() != desired.stops.len() + 1
    {
        return Err(CHANGED.into());
    }
    let prior = doc["path"].as_array().ok_or(UNVERIFIED)?;
    // Retain every original waypoint object, including linked Highlights.
    let mut path = vec![prior[0].clone()];
    for (stop, leg) in desired.stops.iter().zip(&planner.legs) {
        let row = if let Some(row) = prior.iter().find(|row| row["index"] == leg.last) {
            row.clone()
        } else {
            let point = &desired.segments[0][leg.last];
            if stop.lat != point.lat || stop.lon != point.lon {
                return Err(UNVERIFIED.into());
            }
            waypoint(stop, leg.last)
        };
        path.push(row);
    }
    path.push(prior.last().ok_or(UNVERIFIED)?.clone());
    doc["path"] = Value::Array(path);
    doc["segments"] = planner.segments();
    if Planner::from_document(&doc, desired)? != *planner {
        return Err(UNVERIFIED.into());
    }
    if desired.title != before.route.title {
        doc["name"] = json!(desired.title);
    }
    if desired.description != before.route.description {
        doc["description"] = json!(desired.description);
    }
    Ok(doc)
}

impl Request {
    pub fn edit(
        account: &str,
        before: &Evidence,
        desired: &Route,
        inverse: Option<&Planner>,
    ) -> Result<Self> {
        if before.route.stops != desired.stops {
            before.check(&before.route)?;
            let (body, expected) = document::replacement(account, before, desired, inverse)?;
            return Ok(Self {
                account: account.into(),
                id: desired.id.clone(),
                method: Method::PUT,
                body: Some(body),
                expected: Some(expected),
                unchanged_metadata: None,
                fixture: false,
            });
        }
        Self::narrow_or_fixture(account, before, desired, inverse, false)
    }

    /// The local provider owns synthetic planner documents. They are never
    /// accepted by the HTTP transport, even in a verified build.
    pub fn fixture_edit(
        account: &str,
        before: &Evidence,
        desired: &Route,
        inverse: Option<&Planner>,
    ) -> Result<Self> {
        Self::narrow_or_fixture(account, before, desired, inverse, true)
    }

    fn narrow_or_fixture(
        account: &str,
        before: &Evidence,
        desired: &Route,
        inverse: Option<&Planner>,
        fixture: bool,
    ) -> Result<Self> {
        before.check(&before.route)?;
        let change = planner::prepare(&before.route, desired, before.planner.as_ref(), inverse)?;
        let (method, body, expected) = match change {
            Update::Patch { name, description } => {
                let mut patch = json!({});
                if let Some(name) = name {
                    patch["name"] = json!(name);
                }
                if let Some(description) = description {
                    patch["description"] = json!(description);
                }
                // Text edits never send planner data. When available, retain
                // it locally so readback and crash recovery can detect drift.
                (Method::PATCH, patch, before.planner.clone())
            }
            Update::Planner(plan) if fixture => (
                Method::PUT,
                full_document(before, desired, &plan)?,
                Some(plan),
            ),
            Update::Planner(_) => return Err(UNVERIFIED.into()),
        };
        Ok(Self {
            account: account.into(),
            id: desired.id.clone(),
            unchanged_metadata: (method == Method::PATCH)
                .then(|| before.metadata())
                .transpose()?,
            method,
            body: Some(body),
            expected,
            fixture,
        })
    }

    pub fn remove(account: &str, copy: &Evidence, keeper: &Evidence) -> Result<Self> {
        copy.check(&copy.route)?;
        keeper.check(&keeper.route)?;
        let matches = routesmith_domain::policy::exact_pairs(
            &[copy.route.clone(), keeper.route.clone()],
            &Default::default(),
        );
        if !matches
            .iter()
            .any(|pair| pair.copy == copy.route.id && pair.keeper == keeper.route.id)
        {
            return Err(CHANGED.into());
        }
        Ok(Self {
            account: account.into(),
            id: copy.route.id.clone(),
            method: Method::DELETE,
            body: None,
            expected: None,
            unchanged_metadata: None,
            fixture: false,
        })
    }

    pub fn readback(&self) -> Readback {
        Readback {
            id: self.id.clone(),
            expected: self.expected.clone(),
            unchanged_metadata: self.unchanged_metadata,
            deletion: self.method == Method::DELETE,
        }
    }
    pub fn expected_planner(&self) -> Option<&Planner> {
        self.expected.as_ref()
    }

    /// The controlled transport consumes this exact JSON contract; no
    /// credentials or URL are exposed to the caller.
    pub fn parts(&self) -> (&str, &str, Option<&Value>) {
        (self.method.as_str(), &self.id, self.body.as_ref())
    }

    fn build(&self, client: &reqwest::Client, session: &Session) -> Result<reqwest::Request> {
        if self.fixture || session.account != self.account || !super::valid_id(&self.id) {
            return Err(CHANGED.into());
        }
        // Credentials stay on the same origin as the verified tour reads.
        let endpoint = super::url(&["v007", "tours", &self.id]);
        let mut builder = client
            .request(self.method.clone(), endpoint)
            .header(reqwest::header::ACCEPT, "application/hal+json")
            .basic_auth(&session.account, Some(&session.token));
        if let Some(body) = &self.body {
            builder = builder.json(body);
        }
        builder.build().map_err(|_| UNVERIFIED.into())
    }

    pub fn prepare(self, session: &Session) -> Result<Prepared> {
        self.prepare_with(session, |client, request| async move {
            client
                .execute(request)
                .await
                .ok()
                .map(|response| response.status())
        })
    }

    fn prepare_with<F: Future<Output = Option<StatusCode>>>(
        self,
        session: &Session,
        send: impl FnOnce(reqwest::Client, reqwest::Request) -> F + Send + 'static,
    ) -> Result<Prepared> {
        if !CONNECTED_ACCEPTED {
            return Err(LOCKED.into());
        }
        let client = write_client()?;
        let request = self.build(&client, session)?;
        Prepared::stage(move || send(client, request))
    }
}

impl Readback {
    pub fn verify(&self, evidence: &Evidence, desired: &Route) -> Result<()> {
        let mut expected = desired.clone();
        if evidence.route.revision == desired.revision
            || evidence.route.id != self.id
            || self.deletion
        {
            return Err(CHANGED.into());
        }
        expected.revision.clone_from(&evidence.route.revision);
        evidence.check(&expected)?;
        if let Some(metadata) = self.unchanged_metadata
            && metadata != evidence.metadata()?
        {
            return Err(CHANGED.into());
        }
        if let Some(plan) = &self.expected {
            plan.verify(
                evidence.planner.as_ref().ok_or(UNVERIFIED)?,
                &evidence.route,
                &evidence.export,
            )?;
        }
        Ok(())
    }
}
