use super::*;
#[cfg(feature = "synthetic")]
use routesmith_adapters::komoot::planner;
use routesmith_adapters::{
    komoot::{
        self,
        transport::{self, Evidence, Receipt, Request},
    },
    vault,
};
#[cfg(feature = "synthetic")]
use routesmith_domain::Point;
#[cfg(feature = "synthetic")]
use serde_json::json;

// Inspection and recovery never dispatch a mutation.
pub(super) enum Readback {
    Connected(komoot::Session),
    #[cfg(feature = "synthetic")]
    Offline(Sandbox),
}

pub(super) enum Submission {
    Remote(transport::Prepared),
    #[cfg(feature = "synthetic")]
    Local(Box<Request>),
}

pub(super) enum Ticket {
    Remote(transport::InFlight),
    #[cfg(feature = "synthetic")]
    Local(Receipt),
}

impl Ticket {
    pub fn wait(self) -> Receipt {
        match self {
            Self::Remote(worker) => worker.wait(),
            #[cfg(feature = "synthetic")]
            Self::Local(receipt) => receipt,
        }
    }
}

impl Readback {
    pub fn open(store: &Store, s: &Snapshot) -> Result<Self> {
        Self::load(store, &s.account, s.synthetic, vault::load_session)
    }

    fn load(
        store: &Store,
        account: &str,
        synthetic: bool,
        session: impl FnOnce(&str) -> Result<komoot::Session>,
    ) -> Result<Self> {
        if store.read_account()?.as_deref() != Some(account) {
            return Err(STALE.into());
        }
        #[cfg(feature = "synthetic")]
        if synthetic && account == crate::synthetic::ID {
            let sandbox = Sandbox::new(fixture(store, account)?);
            #[cfg(test)]
            let sandbox = Sandbox {
                provider: crate::recovery::Provider::open(store),
                ..sandbox
            };
            return Ok(Self::Offline(sandbox));
        }
        if cfg!(feature = "synthetic") || synthetic {
            return Err(STALE.into());
        }
        Ok(Self::Connected(session(account)?))
    }

    pub fn routes(&self, prior: &[Route], readback: &[&str]) -> Result<Vec<Route>> {
        match self {
            Self::Connected(session) => komoot::mutation_inventory(session, prior, readback),
            #[cfg(feature = "synthetic")]
            Self::Offline(sandbox) => {
                #[cfg(test)]
                crate::review_probe::inventory(!readback.is_empty())?;
                Ok(sandbox.routes.clone())
            }
        }
    }

    pub fn inspect(&self, route: &Route) -> Result<Evidence> {
        komoot::planner::verify_track(route, &route.segments)?;
        let evidence = match self {
            Self::Connected(session) => Evidence::read(session, route)?,
            #[cfg(feature = "synthetic")]
            Self::Offline(sandbox) => {
                #[cfg(test)]
                crate::review_probe::detail();
                sandbox.inspect(route)?
            }
        };
        evidence.check(route)?;
        Ok(evidence)
    }

    pub fn recheck_highlights(&self, before: &Route, desired: &Route) -> Result<()> {
        for stop in desired.stops.iter().filter(|s| !before.stops.contains(s)) {
            let Some(id) = stop.highlight.as_ref() else {
                continue;
            };
            match self {
                Self::Connected(session) => {
                    let available = komoot::fetch_highlights(session, before)?;
                    if !available
                        .iter()
                        .any(|h| h.id == *id && h.label == stop.name && h.supports(stop, before))
                    {
                        return Err("The Highlight changed. Review the current route again.".into());
                    }
                }
                // The sample account never contacts Komoot to resolve an ID.
                #[cfg(feature = "synthetic")]
                Self::Offline(_) => return Err(STALE.into()),
            }
        }
        Ok(())
    }
}

pub(super) struct Dispatcher(Readback);

impl Dispatcher {
    pub fn open(store: &Store, s: &Snapshot) -> Result<Self> {
        Readback::open(store, s).map(Self)
    }

    pub fn reader(&self) -> &Readback {
        &self.0
    }

    pub fn stage(&self, req: Request) -> Result<Submission> {
        match &self.0 {
            Readback::Connected(session) => req.prepare(session).map(Submission::Remote),
            #[cfg(feature = "synthetic")]
            Readback::Offline(_) => Ok(Submission::Local(Box::new(req))),
        }
    }

    pub fn submit(&mut self, request: Submission) -> Result<Ticket> {
        match (&mut self.0, request) {
            (Readback::Connected(_), Submission::Remote(req)) => req.submit().map(Ticket::Remote),
            #[cfg(feature = "synthetic")]
            (Readback::Offline(sandbox), Submission::Local(req)) => {
                #[cfg(test)]
                if crate::review_probe::reject_submission() {
                    return Ok(Ticket::Local(Receipt::Rejected));
                }
                let receipt = sandbox.submit(*req).unwrap_or(Receipt::Rejected);
                #[cfg(test)]
                if receipt == Receipt::Sent
                    && let Some(provider) = &sandbox.provider
                {
                    provider.accepted(&sandbox.routes);
                }
                Ok(Ticket::Local(receipt))
            }
            #[cfg(feature = "synthetic")]
            _ => Err(STALE.into()),
        }
    }

    pub fn checkpoint(&self, j: &mut Journal, writer: &Writer<'_>) -> Result<()> {
        #[cfg(feature = "synthetic")]
        if let Readback::Offline(sandbox) = &self.0 {
            j.provider = Some(sandbox.routes.clone());
            return j.persist(writer);
        }
        let _ = (j, writer);
        Ok(())
    }
}

#[cfg(feature = "synthetic")]
pub(super) struct Sandbox {
    routes: Vec<Route>,
    exports: BTreeMap<String, Vec<Vec<Point>>>,
    #[cfg(test)]
    provider: Option<crate::recovery::Provider>,
    #[cfg(test)]
    pub(super) planner_overrides: BTreeMap<String, Option<planner::Planner>>,
    #[cfg(test)]
    pub(super) changed_duration: Option<String>,
}

#[cfg(feature = "synthetic")]
impl Sandbox {
    pub(super) fn new(routes: Vec<Route>) -> Self {
        let exports = routes
            .iter()
            .map(|r| (r.id.clone(), r.segments.clone()))
            .collect();
        Self {
            routes,
            exports,
            #[cfg(test)]
            provider: None,
            #[cfg(test)]
            planner_overrides: BTreeMap::new(),
            #[cfg(test)]
            changed_duration: None,
        }
    }

    fn inspect(&self, route: &Route) -> Result<Evidence> {
        if current(&self.routes, &route.id) != Some(route) {
            return Err(STALE.into());
        }
        let planner = fixture_planner(route)?;
        let samples = &route.segments[0];
        let mut path = vec![];
        for (index, p) in samples.iter().enumerate() {
            let mut row = json!({"index":index,"location":{"lat":p.lat,"lng":p.lon}});
            if let Some(stop) = route
                .stops
                .iter()
                .find(|stop| stop.lat == p.lat && stop.lon == p.lon)
            {
                row["name"] = json!(stop.name);
                if let Some(id) = &stop.highlight {
                    row["reference"] = json!({"type":"highlight","id":id});
                }
            } else if index != 0 && index + 1 != samples.len() {
                continue;
            }
            path.push(row);
        }
        let points: Vec<_> = samples
            .iter()
            .enumerate()
            .map(|(i, p)| json!({"lat":p.lat,"lng":p.lon,"alt":p.ele,"t":i*1000}))
            .collect();
        let document = json!({"id":route.id,"type":"tour_planned","name":route.title,"description":route.description,
            "changed_at":route.revision,"status":route.visibility,"sport":route.sport,
            "path":path,"segments":planner.segments(),"_embedded":{"coordinates":{"items":points}}});
        #[cfg(test)]
        let document = {
            let mut document = document;
            if self.changed_duration.as_ref() == Some(&route.id) {
                document["duration"] = json!(3600);
            }
            document
        };
        let planner = Some(planner);
        #[cfg(test)]
        let planner = self
            .planner_overrides
            .get(&route.id)
            .cloned()
            .unwrap_or(planner);
        Ok(Evidence {
            route: route.clone(),
            planner,
            document,
            export: self.exports.get(&route.id).ok_or(STALE)?.clone(),
        })
    }

    // Interpret the same request body as the connected client. Never hand a
    // desired Route to readback as a substitute for observing the result.
    fn submit(&mut self, request: Request) -> Result<Receipt> {
        let (method, id, body) = request.parts();
        #[cfg(test)]
        if let Some(provider) = &self.provider {
            provider.record(method, id);
        }
        let index = self.routes.iter().position(|r| r.id == id).ok_or(STALE)?;
        if method == "DELETE" && body.is_none() {
            self.routes.remove(index);
            return Ok(Receipt::Sent);
        }
        let body = body.ok_or(STALE)?;
        let mut saved = self.routes[index].clone();
        if let Some(name) = body.get("name") {
            saved.title = name.as_str().ok_or(STALE)?.into();
        }
        if let Some(text) = body.get("description") {
            saved.description = text.as_str().ok_or(STALE)?.into();
        }
        match method {
            "PATCH"
                if body.as_object().is_some_and(|o| {
                    !o.is_empty()
                        && o.keys()
                            .all(|k| matches!(k.as_str(), "name" | "description"))
                }) => {}
            "PUT" if body["id"] == saved.id && body["changed_at"] == saved.revision => {
                saved.stops = komoot::itinerary(body)?;
                let sent = planner::Planner::from_document(body, &saved)?;
                if sent != fixture_planner(&saved)? {
                    return Err(STALE.into());
                }
            }
            _ => return Err(STALE.into()),
        }
        saved.revision = saved
            .revision
            .parse::<u64>()
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(STALE)?
            .to_string();
        self.routes[index] = saved;
        Ok(Receipt::Sent)
    }
}

/// Synthetic planner and explicit time evidence are never synthesized for
/// connected accounts. Each fixture stop is already a routed leg boundary.
#[cfg(feature = "synthetic")]
fn fixture_planner(r: &Route) -> Result<planner::Planner> {
    let mut legs = vec![];
    let mut timeline = vec![];
    for (segment, samples) in r.segments.iter().enumerate() {
        if samples.len() < 2 {
            return Err(STALE.into());
        }
        let mut first = 0;
        for (index, p) in samples.iter().enumerate().skip(1) {
            if index + 1 == samples.len()
                || r.stops.iter().any(|s| s.lat == p.lat && s.lon == p.lon)
            {
                legs.push(planner::Leg {
                    segment,
                    first,
                    last: index,
                    kind: "Routed".into(),
                    attributes: Default::default(),
                });
                first = index;
            }
        }
        timeline.push(
            (0..samples.len())
                .map(|i| planner::Moment::Milliseconds(i as u64 * 1000))
                .collect(),
        );
    }
    Ok(planner::Planner {
        legs,
        timeline,
        attributes: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_and_fixture_mismatches_fail_before_session_access() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::at(temp.path().join("data"), temp.path().join("cache")).unwrap();
        let writer = store.writer().unwrap();
        writer.bootstrap("42").unwrap();
        writer.set_account(Some("42")).unwrap();
        assert_eq!(
            Readback::load(&store, "43", false, |_| panic!(
                "unexpected access to the vault"
            ))
            .err()
            .as_deref(),
            Some(STALE)
        );
        assert_eq!(
            Readback::load(&store, "42", true, |_| panic!(
                "unexpected access to the vault"
            ))
            .err()
            .as_deref(),
            Some(STALE)
        );
        // Inject a failed lookup rather than reading a developer's Keychain.
        // The isolated build must never try to read a real session.
        let result = Readback::load(&store, "42", false, |account| {
            assert_eq!(account, "42");
            Err("mock session unavailable".into())
        });
        let expected = if cfg!(feature = "synthetic") {
            STALE
        } else {
            "mock session unavailable"
        };
        assert_eq!(result.err().as_deref(), Some(expected));
    }
}
