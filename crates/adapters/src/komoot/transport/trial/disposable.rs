//! Explicit, one-shot QA operations in the unit-test binary only. A matching
//! title alone never authorizes a send. Pin both identities and their evidence
//! in a separate private database, then require a fresh exact match each time.
use super::*;
use crate::komoot::{self, Reader, Resource, controlled::QA_NAMES};
use routesmith_domain::{Stop, policy::exact_pairs};

const BLOCKED: &str = "Expected two unchanged, unassigned, private QA plans with identical tracks.";
const UNRESOLVED: &str = "Unconfirmed request. Use check for readback only. Do not retry.";

#[derive(Serialize, Deserialize)]
struct Pin {
    route: Route,
    planner: Option<Planner>,
    metadata: [u8; 32],
}

impl Pin {
    fn new(observed: Evidence) -> Result<Self> {
        Ok(Self {
            metadata: observed.metadata()?,
            route: observed.route,
            planner: observed.planner,
        })
    }

    fn verify(&self, evidence: &Evidence) -> Result<()> {
        evidence.check(&self.route)?;
        if self.metadata != evidence.metadata()? || self.planner != evidence.planner {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
enum Step {
    Description,
    Combined,
    Custom,
    Highlight,
    Restore,
    Delete,
}

#[derive(Serialize, Deserialize)]
struct Intent {
    step: Step,
    desired: Route,
    planner: Option<Planner>,
    metadata: Option<[u8; 32]>,
}

#[derive(Serialize, Deserialize)]
struct Pair {
    account: String,
    original: Pin,
    keeper: Pin,
    inventory: [u8; 32],
    // Only the older copy may change. After a restore only its revision differs.
    current: Option<Pin>,
    pending: Option<Intent>,
    completed: Vec<Step>,
    rejected: bool,
}

fn eligible(r: &Route, org: &Organization) -> bool {
    suitable(r, org)
        && QA_NAMES.contains(&r.title.as_str())
        && org
            .assignments
            .get(&r.id)
            .is_none_or(|a| a == &Default::default())
        && r.stops.is_empty()
        && r.description.trim().is_empty()
}

fn validate_pair(copy: &Route, keeper: &Route, org: &Organization) -> Result<()> {
    if !eligible(copy, org)
        || !eligible(keeper, org)
        || copy.title == keeper.title
        || !exact_pairs(&[copy.clone(), keeper.clone()], org)
            .iter()
            .any(|pair| pair.copy == copy.id && pair.keeper == keeper.id)
    {
        return Err(BLOCKED.into());
    }
    Ok(())
}

fn unique<'a>(routes: &'a [Route], name: &str) -> Result<&'a Route> {
    let mut matched = routes.iter().filter(|r| fold(&r.title) == fold(name));
    let route = matched.next().ok_or(BLOCKED)?;
    if route.title != name || route.visibility != "Private" || matched.next().is_some() {
        return Err(BLOCKED.into());
    }
    Ok(route)
}

impl Pair {
    fn pin(session: &Session, org: &Organization) -> Result<Self> {
        let routes = list(&client()?, session)?;
        let mut pair = [unique(&routes, QA_NAMES[0])?, unique(&routes, QA_NAMES[1])?];
        pair.sort_by_key(|r| r.id.parse::<u64>().ok());
        let [a, b] = pair;
        let copy = read(session, a)?;
        let keeper = read(session, b)?;
        validate_pair(&copy.route, &keeper.route, org)?;
        if list(&client()?, session)? != routes {
            return Err(CHANGED.into());
        }
        let inventory = inventory(&routes, &copy.route)?;
        Ok(Self {
            account: session.account.clone(),
            original: Pin::new(copy)?,
            keeper: Pin::new(keeper)?,
            inventory,
            current: None,
            pending: None,
            completed: vec![],
            rejected: false,
        })
    }

    fn active(&self) -> &Pin {
        self.current.as_ref().unwrap_or(&self.original)
    }

    fn save(&self, writer: &Writer<'_>) -> Result<()> {
        writer.write(&self.account, Record::Journal, self)
    }

    fn observe(&self, desktop: &Store, session: &Session) -> Result<(Option<Evidence>, Evidence)> {
        let org = guard(desktop, &self.account)?;
        validate_pair(&self.original.route, &self.keeper.route, &org)?;
        if session.account != self.account || self.active().route.id != self.original.route.id {
            return Err(BLOCKED.into());
        }
        let http = client()?;
        let routes = list(&http, session)?;
        let keeper = read(session, unique(&routes, &self.keeper.route.title)?)?;
        self.keeper.verify(&keeper)?;
        let id = &self.original.route.id;
        let mut observed = routes.clone();
        let copy = if let Some(summary) = routes.iter().find(|r| r.id == *id) {
            if summary.visibility != "Private" {
                return Err(BLOCKED.into());
            }
            Some(read(session, summary)?)
        } else {
            if !(self
                .pending
                .as_ref()
                .is_some_and(|p| p.step == Step::Delete)
                || self.completed.contains(&Step::Delete))
                || Reader::get(
                    &http,
                    Resource::Absence,
                    komoot::url(&["v007", "tours", id]),
                    &session.account,
                    &session.token,
                )?
                .is_some()
            {
                return Err(UNRESOLVED.into());
            }
            // Reconstruct only the excluded ID for the digest of *other* routes.
            observed.push(self.original.route.clone());
            None
        };
        if self.inventory != inventory(&observed, &self.original.route)?
            || routes != list(&http, session)?
        {
            return Err(CHANGED.into());
        }
        Ok((copy, keeper))
    }

    fn reconcile(&mut self, desktop: &Store, session: &Session, writer: &Writer<'_>) -> Result<()> {
        let (copy, _) = self.observe(desktop, session)?;
        let Some(p) = &self.pending else {
            if self.completed.contains(&Step::Delete) {
                return if copy.is_none() {
                    Ok(())
                } else {
                    Err(CHANGED.into())
                };
            }
            return self.active().verify(&copy.ok_or(BLOCKED)?);
        };
        if p.step == Step::Delete {
            if copy.is_some() {
                return Err(UNRESOLVED.into());
            }
            println!(
                "Confirmed absence in two inventories, direct 404 and unchanged keeper including GPX."
            );
        } else {
            let proof = copy.ok_or(UNRESOLVED)?;
            Readback {
                id: self.original.route.id.clone(),
                expected: p.planner.clone(),
                unchanged_metadata: p.metadata,
                deletion: false,
            }
            .verify(&proof, &p.desired)
            .map_err(|_| UNRESOLVED)?;
            if p.step == Step::Restore {
                let mut original = self.original.route.clone();
                original.revision.clone_from(&proof.route.revision);
                proof.check(&original)?;
                if self.original.planner != proof.planner
                    || self.original.metadata != proof.metadata()?
                {
                    return Err(UNRESOLVED.into());
                }
            }
            self.current = Some(Pin::new(proof)?);
            println!(
                "{:?} verified on the pinned copy, with exact planner, text, GPX and keeper.",
                p.step
            );
        }
        self.completed.push(p.step);
        self.pending = None;
        self.save(writer)
    }

    fn allowed(&self, step: Step) -> bool {
        if self.rejected || self.pending.is_some() || self.completed.contains(&Step::Delete) {
            return false;
        }
        if self.completed.last().is_some_and(|s| *s != Step::Restore) {
            return step == Step::Restore;
        }
        if self.completed.contains(&step) || step == Step::Restore {
            return false;
        }
        match step {
            Step::Description => self.completed.is_empty(),
            Step::Combined => self.completed.contains(&Step::Description),
            _ => self.completed.contains(&Step::Combined),
        }
    }

    fn send(
        &mut self,
        step: Step,
        session: &Session,
        desktop: &Store,
        writer: &Writer<'_>,
    ) -> Result<()> {
        if !self.allowed(step) {
            return Err(BLOCKED.into());
        }
        let (copy, keeper) = self.observe(desktop, session)?;
        let before = copy.ok_or(BLOCKED)?;
        self.active().verify(&before)?;
        let mut desired = before.route.clone();
        let mut inverse = None;
        let request = match step {
            Step::Delete => {
                validate_pair(
                    &before.route,
                    &keeper.route,
                    &guard(desktop, &self.account)?,
                )?;
                Request::remove(&self.account, &before, &keeper)?
            }
            _ => {
                match step {
                    Step::Description | Step::Combined => {
                        desired.description = "Temporary Routesmith test".into();
                        if step == Step::Combined {
                            desired.title.push_str(SUFFIX);
                        }
                    }
                    Step::Restore => {
                        if !desired.stops.is_empty() {
                            inverse = self.original.planner.as_ref();
                        }
                        desired = self.original.route.clone();
                        desired.revision.clone_from(&before.route.revision);
                    }
                    Step::Custom | Step::Highlight => {
                        desired.stops.push(marker(session, &before, step)?);
                    }
                    Step::Delete => return Err(BLOCKED.into()),
                }
                Request::edit(&self.account, &before, &desired, inverse)?
            }
        };
        let (method, id, body) = request.parts();
        if id != self.original.route.id
            || match method {
                "DELETE" => step != Step::Delete || body.is_some(),
                "PATCH" => {
                    let mut expected = json!({});
                    if desired.title != before.route.title {
                        expected["name"] = json!(desired.title);
                    }
                    if desired.description != before.route.description {
                        expected["description"] = json!(desired.description);
                    }
                    body != Some(&expected) || expected == json!({})
                }
                "PUT" => {
                    desired.stops == before.route.stops
                        || body.is_none_or(|b| b["status"] != "private")
                }
                _ => true,
            }
        {
            return Err(BLOCKED.into());
        }
        let intent = Intent {
            step,
            desired,
            planner: request.expected.clone(),
            metadata: request.unchanged_metadata,
        };
        let staged = request.prepare_with(session, |http, req| async move {
            let response = http.execute(req).await.ok()?;
            println!("Komoot returned HTTP {}.", response.status().as_u16());
            Some(response.status())
        })?;
        guard(desktop, &self.account)?;
        self.pending = Some(intent);
        self.save(writer)?;
        println!("Submitting one {step:?} request.");
        let receipt = staged.submit()?.wait();
        if receipt == Receipt::Rejected {
            self.rejected = true;
            self.pending = None;
            self.save(writer)?;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        self.reconcile(desktop, session, writer)?;
        if self.rejected {
            return Err("Rejected. Prior state verified. No retry.".into());
        }
        Ok(())
    }
}

fn marker(session: &Session, proof: &Evidence, step: Step) -> Result<Stop> {
    let route = &proof.route;
    if !proof.has_complete_planner() || route.segments.len() != 1 || !route.stops.is_empty() {
        return Err(BLOCKED.into());
    }
    let track = &route.segments[0];
    let highlights = if step == Step::Highlight {
        komoot::fetch_highlights(session, route, &|| false)?
    } else {
        vec![]
    };
    if step == Step::Highlight && highlights.is_empty() {
        return Err("No eligible point Highlight in the verified listing. No request sent.".into());
    }
    let mut samples: Vec<_> = (1..track.len().saturating_sub(1)).collect();
    samples.sort_by_key(|i| i.abs_diff(track.len() / 2));
    for index in samples {
        let p = &track[index];
        if track
            .iter()
            .filter(|q| q.lat == p.lat && q.lon == p.lon)
            .count()
            != 1
        {
            continue;
        }
        let stop = Stop {
            name: "Routesmith test".into(),
            lat: p.lat,
            lon: p.lon,
            highlight: None,
        };
        if step == Step::Custom {
            return Ok(stop);
        }
        for h in &highlights {
            let linked = Stop {
                name: h.label.clone(),
                highlight: Some(h.id.clone()),
                ..stop
            };
            if h.supports(&linked, route) {
                return Ok(linked);
            }
        }
    }
    Err("No eligible interior sample or matching verified point Highlight.".into())
}

#[test]
#[ignore = "local disposable private QA pair only, separate explicit operation required"]
fn private_pair() -> Result<()> {
    let op = env::var("ROUTESMITH_QA_DISPOSABLE").unwrap_or_default();
    if env::var_os("CI").is_some()
        || env::var_os("GITHUB_ACTIONS").is_some()
        || !matches!(
            op.as_str(),
            "pin" | "text" | "custom" | "highlight" | "delete-older" | "restore" | "check"
        )
    {
        return Err(BLOCKED.into());
    }
    let desktop = Store::desktop()?;
    let account = desktop.read_account()?.ok_or(STOP)?;
    let _lock = desktop.writer()?;
    let org = guard(&desktop, &account)?;
    let store = Store::at(
        desktop.data_dir().join("disposable-trial"),
        desktop.cache_dir().join("disposable-trial"),
    )?;
    let writer = store.writer()?;
    match store.read_account()? {
        Some(id) if id == account => store.check_integrity(&account)?,
        None if op == "pin" => {
            writer.bootstrap(&account)?;
            writer.set_account(Some(&account))?;
        }
        _ => return Err(BLOCKED.into()),
    }
    let prior = store.read::<Pair>(&account, Record::Journal)?;
    let session = vault::load_session(&account)?;
    if op == "pin" && prior.is_none() {
        let pair = Pair::pin(&session, &org)?;
        pair.save(&writer)?;
        println!(
            "Pinned both private plans. Confirmed ownership, no assignments, exact duplicate, GPX and unchanged inventory."
        );
        return Ok(());
    }
    let mut pair = prior.ok_or(BLOCKED)?;
    let steps: &[Step] = match op.as_str() {
        "check" => return pair.reconcile(&desktop, &session, &writer),
        "text" => &[
            Step::Description,
            Step::Restore,
            Step::Combined,
            Step::Restore,
        ],
        "custom" => &[Step::Custom, Step::Restore],
        "highlight" => &[Step::Highlight, Step::Restore],
        "restore" => &[Step::Restore],
        "delete-older" => &[Step::Delete],
        _ => return Err(BLOCKED.into()),
    };
    for &step in steps {
        pair.send(step, &session, &desktop, &writer)?;
    }
    Ok(())
}

#[test]
fn no_substitution_nonprivate_assigned_or_reversed_copy() {
    let mut org = Organization::default();
    let mut older = super::super::tests::evidence("7").route;
    older.stops.clear();
    older.description.clear();
    older.title = QA_NAMES[0].into();
    let mut keeper = older.clone();
    keeper.id = "10".into();
    keeper.title = QA_NAMES[1].into();
    validate_pair(&older, &keeper, &org).unwrap();
    assert!(validate_pair(&keeper, &older, &org).is_err());
    let mut other = keeper.clone();
    other.visibility = "Friends only".into();
    assert!(validate_pair(&older, &other, &org).is_err());
    other = keeper.clone();
    other.title = "My own plan".into();
    assert!(validate_pair(&older, &other, &org).is_err());
    other = keeper.clone();
    other.segments[0].reverse();
    assert!(validate_pair(&older, &other, &org).is_err());
    assert!(unique(&[keeper.clone(), other], QA_NAMES[1]).is_err());
    org.assignments
        .entry(older.id.clone())
        .or_default()
        .favorite = true;
    assert!(validate_pair(&older, &keeper, &org).is_err());
}

#[test]
fn cannot_resend_or_remove_before_verified_restoration() {
    let mut pair = Pair {
        account: "42".into(),
        original: Pin::new(super::super::tests::evidence("7")).unwrap(),
        keeper: Pin::new(super::super::tests::evidence("10")).unwrap(),
        inventory: [0; 32],
        current: None,
        pending: None,
        completed: vec![],
        rejected: false,
    };
    assert!(!pair.allowed(Step::Delete));
    assert!(pair.allowed(Step::Description));
    pair.completed = vec![Step::Description, Step::Restore, Step::Combined];
    assert!(pair.allowed(Step::Restore));
    assert!(!pair.allowed(Step::Delete));
    pair.completed.push(Step::Restore);
    assert!(!pair.allowed(Step::Combined));
    assert!(pair.allowed(Step::Delete));
    pair.pending = Some(Intent {
        step: Step::Delete,
        desired: pair.original.route.clone(),
        planner: None,
        metadata: None,
    });
    assert!(!pair.allowed(Step::Delete));
    pair.pending = None;
    pair.completed.push(Step::Delete);
    assert!(!pair.allowed(Step::Delete));
    assert!(!pair.allowed(Step::Restore));
}
