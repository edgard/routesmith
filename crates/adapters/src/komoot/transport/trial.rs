//! Manual, test-binary-only contract check. No CLI, IPC or worker entry point.
//! Pin one private tour with GETs first. A write never resolves a selector.
use super::{
    CHANGED, CONNECTED_ACCEPTED, Evidence, Planner, Prepared, Readback, Receipt, Request, Result,
    Route, Session, write_client,
};
use crate::{
    komoot::{client, controlled::inspect, list, valid_id},
    store::{Record, Store, Writer},
    vault,
};
use routesmith_domain::library::{Organization, fold};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, env};

const STOP: &str =
    "The title trial requires a matching, idle desktop account and its pinned private tour.";
const PENDING: &str = "Verification pending. Use check, never repeat a submitted PATCH.";
const SUFFIX: &str = " (QA)";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Phase {
    Pinned,
    RenamePending,
    RenameRejected,
    Renamed,
    RestorePending,
    RestoreRejected,
    Restored,
}

#[derive(Serialize, Deserialize)]
struct Trial {
    account: String,
    original: Route,
    planner: Option<Planner>,
    inventory: [u8; 32],
    metadata: [u8; 32],
    phase: Phase,
    renamed_at: Option<String>,
    restored_at: Option<String>,
}

// Exclude expiring links, creator profiles and generated map previews. Bind
// unedited path metadata even when the planner cannot safely split a leg.
fn metadata(doc: &Value) -> Result<[u8; 32]> {
    let mut digest = Sha256::new();
    for key in [
        "path",
        "segments",
        "sport",
        "status",
        "type",
        "distance",
        "duration",
        "elevation_up",
        "elevation_down",
        "description",
        "routing_version",
        "source",
    ] {
        serde_json::to_writer(&mut digest, &doc.get(key)).map_err(|_| STOP)?;
    }
    for key in ["coordinates", "way_types", "surfaces", "directions"] {
        serde_json::to_writer(&mut digest, &doc["_embedded"][key]["items"]).map_err(|_| STOP)?;
    }
    Ok(digest.finalize().into())
}

fn inventory(routes: &[Route], original: &Route) -> Result<[u8; 32]> {
    let mut other: Vec<_> = routes.iter().filter(|r| r.id != original.id).collect();
    other.sort_by_key(|r| &r.id);
    let reserved = [
        fold(&original.title),
        fold(&(original.title.clone() + SUFFIX)),
    ];
    if other.len() + 1 != routes.len() || other.iter().any(|r| reserved.contains(&fold(&r.title))) {
        return Err(CHANGED.into());
    }
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &other).map_err(|_| STOP)?;
    Ok(digest.finalize().into())
}

fn suitable(r: &Route, org: &Organization) -> bool {
    valid_id(&r.id)
        && r.visibility == "Private"
        && r.sport != "Unknown"
        && !r.title.is_empty()
        && r.title.trim() == r.title
        && !r.title.ends_with(SUFFIX)
        && !r.title.chars().any(char::is_control)
        && r.title.chars().count() + SUFFIX.len() <= 50
        && !org
            .assignments
            .get(&r.id)
            .is_some_and(|a| a.archived || a.favorite)
}

fn choose<'a>(routes: &'a [Route], org: &Organization, target: &str) -> Result<&'a Route> {
    let mut names = HashMap::new();
    for r in routes {
        *names.entry(fold(&r.title)).or_insert(0usize) += 1;
    }
    routes
        .iter()
        .filter(|r| (r.id == target || target == "choose-private") && suitable(r, org))
        .filter(|r| {
            names[&fold(&r.title)] == 1 && !names.contains_key(&fold(&(r.title.clone() + SUFFIX)))
        })
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
        .ok_or_else(|| STOP.into())
}

fn guard(desktop: &Store, account: &str) -> Result<Organization> {
    if !valid_id(account)
        || desktop.read_account()?.as_deref() != Some(account)
        || desktop.policy(account)?.enabled
        || desktop.schedule()?.is_some_and(|s| s.enabled || s.prepared)
    {
        return Err(STOP.into());
    }
    desktop.check_integrity(account)?;
    if let Some(j) = desktop.read::<Value>(account, Record::Journal)?
        && (j["account"] != account
            || !j["restore"].is_null()
            || j["ops"].as_object().is_none_or(|ops| {
                ops.values().any(|op| {
                    !matches!(
                        op["state"].as_str(),
                        Some("Applied" | "Unapplied" | "Skipped")
                    )
                })
            }))
    {
        return Err(STOP.into());
    }
    Ok(desktop
        .read(account, Record::Organization)?
        .unwrap_or_default())
}

fn read(session: &Session, summary: &Route) -> Result<Evidence> {
    let target = inspect(session, summary)?;
    let proof = Evidence::read(session, &target)?;
    if proof.planner.is_none() || proof.document["status"] != "private" {
        return Err(STOP.into());
    }
    Ok(proof)
}

impl Trial {
    fn pin(session: &Session, org: &Organization, target: &str) -> Result<Self> {
        let routes = list(&client()?, session)?;
        let summary = choose(&routes, org, target)?;
        let digest = inventory(&routes, summary)?;
        let proof = read(session, summary)?;
        println!(
            "Private planned tour, itinerary, planner and GPX verified. Stop planner complete: {}. Update pending: {}.",
            proof.has_complete_planner(),
            proof.document["potential_route_update"] == true
        );
        Ok(Self {
            account: session.account.clone(),
            original: proof.route,
            planner: proof.planner,
            metadata: metadata(&proof.document)?,
            inventory: digest,
            phase: Phase::Pinned,
            renamed_at: None,
            restored_at: None,
        })
    }

    fn observe(&self, session: &Session, desktop: &Store, before_send: bool) -> Result<Evidence> {
        let org = guard(desktop, &self.account)?;
        if session.account != self.account || !suitable(&self.original, &org) {
            return Err(STOP.into());
        }
        let routes = list(&client()?, session)?;
        // Check both name reservations before each send. A background change
        // to an unrelated tour must not strand an otherwise exact inverse.
        if before_send {
            let current = inventory(&routes, &self.original)?;
            if self.phase == Phase::Pinned && current != self.inventory {
                return Err("The inventory changed since selection. No edit was sent.".into());
            }
        }
        let summary = routes
            .iter()
            .find(|r| r.id == self.original.id && r.visibility == "Private")
            .ok_or(STOP)?;
        let proof = read(session, summary)?;
        if self.metadata != metadata(&proof.document)? {
            return Err("The provider returned different unselected metadata.".into());
        }
        if self.planner != proof.planner {
            return Err("The provider returned different planner evidence.".into());
        }
        Ok(proof)
    }

    fn renamed(&self) -> Result<Route> {
        let mut r = self.original.clone();
        r.title.push_str(SUFFIX);
        r.revision = self.renamed_at.clone().ok_or(STOP)?;
        Ok(r)
    }

    fn prepare(&self, proof: &Evidence) -> Result<(Request, Phase)> {
        let (before, title, next) = match self.phase {
            Phase::Pinned => (
                self.original.clone(),
                self.original.title.clone() + SUFFIX,
                Phase::RenamePending,
            ),
            Phase::Renamed => (
                self.renamed()?,
                self.original.title.clone(),
                Phase::RestorePending,
            ),
            _ => return Err(PENDING.into()),
        };
        proof.check(&before)?;
        if !valid_id(&self.account)
            || before.visibility != "Private"
            || crate::komoot::owner(&proof.document)? != self.account
            || crate::komoot::id(&proof.document["id"])? != before.id
            || proof.document["type"] != "tour_planned"
            || proof.document["status"] != "private"
            || proof.document["name"] != before.title
            || proof.document["changed_at"] != before.revision
            || self.planner.is_none()
            || proof.planner != self.planner
            || self.metadata != metadata(&proof.document)?
        {
            return Err(STOP.into());
        }
        let mut desired = before;
        desired.title.clone_from(&title);
        let request = Request::edit(&self.account, proof, &desired, None)?;
        if request.parts()
            != (
                "PATCH",
                self.original.id.as_str(),
                Some(&json!({"name":title})),
            )
        {
            return Err(STOP.into());
        }
        Ok((request, next))
    }

    fn reconcile(&mut self, evidence: &Evidence) -> Result<()> {
        let mut desired = self.original.clone();
        match self.phase {
            Phase::RenamePending => desired.title.push_str(SUFFIX),
            Phase::RestorePending => desired.revision = self.renamed_at.clone().ok_or(STOP)?,
            Phase::Pinned | Phase::RenameRejected => return evidence.check(&desired),
            Phase::Renamed | Phase::RestoreRejected => return evidence.check(&self.renamed()?),
            Phase::Restored => {
                desired.revision = self.restored_at.clone().ok_or(STOP)?;
                return evidence.check(&desired);
            }
        }
        if self.phase == Phase::RestorePending && evidence.route.revision == self.original.revision
        {
            return Err(PENDING.into());
        }
        Readback {
            id: self.original.id.clone(),
            expected: self.planner.clone(),
            deletion: false,
        }
        .verify(evidence, &desired)
        .map_err(|_| PENDING)?;
        if self.phase == Phase::RenamePending {
            self.renamed_at = Some(evidence.route.revision.clone());
            self.phase = Phase::Renamed;
        } else {
            self.restored_at = Some(evidence.route.revision.clone());
            self.phase = Phase::Restored;
        }
        Ok(())
    }

    fn save(&self, writer: &Writer<'_>) -> Result<()> {
        writer.write(&self.account, Record::Journal, self)
    }

    fn submit(&mut self, writer: &Writer<'_>, pending: Phase, staged: Prepared) -> Result<Receipt> {
        self.phase = pending;
        self.save(writer)?;
        let receipt = staged.submit()?.wait();
        if receipt == Receipt::Rejected {
            self.phase = match pending {
                Phase::RenamePending => Phase::RenameRejected,
                Phase::RestorePending => Phase::RestoreRejected,
                _ => return Err(STOP.into()),
            };
            self.save(writer)?;
        }
        Ok(receipt)
    }

    fn send(&mut self, desktop: &Store, writer: &Writer<'_>, session: &Session) -> Result<()> {
        let evidence = self.observe(session, desktop, true)?;
        let (patch, pending) = self.prepare(&evidence)?;
        let http = write_client()?;
        let req = patch.build(&http, session)?;
        let staged = Prepared::stage(move || async move {
            let response = http.execute(req).await.ok()?;
            println!(
                "Komoot title PATCH returned HTTP {}.",
                response.status().as_u16()
            );
            Some(response.status())
        })?;
        guard(desktop, &self.account)?;
        let receipt = self.submit(writer, pending, staged)?;
        println!("Transport: {receipt:?}. Checking the same tour and independent GPX.");
        // Never repeat a request. A fresh read can reconcile a lost response.
        std::thread::sleep(std::time::Duration::from_secs(2));
        self.reconcile(&self.observe(session, desktop, false)?)?;
        if receipt == Receipt::Rejected {
            return Err(
                "Komoot rejected the PATCH. Confirmed the pre-request state. No retry.".into(),
            );
        }
        self.save(writer)?;
        println!(
            "{:?}. Verified a new revision, exact text, visibility, metadata, planner and GPX.",
            self.phase
        );
        Ok(())
    }
}

// The single-session path may only create the very first pin. A repeated
// invocation cannot arm another tour, even after a completed restore.
fn action(op: &str, phase: Option<Phase>, target: Option<&str>) -> Result<()> {
    let pick = target.is_some_and(|s| valid_id(s) || s == "choose-private");
    match (op, phase) {
        ("pin", None | Some(Phase::Pinned | Phase::Restored)) if pick => Ok(()),
        ("once", None) if pick => Ok(()),
        ("check", Some(_))
        | ("round-trip", Some(Phase::Pinned))
        | ("restore", Some(Phase::Renamed))
            if target.is_none() =>
        {
            Ok(())
        }
        _ => Err(STOP.into()),
    }
}

#[test]
#[ignore = "local title trial only, requires a pinned private tour and explicit operation"]
fn private_title() -> Result<()> {
    let op = env::var("ROUTESMITH_QA_TITLE").unwrap_or_default();
    if env::var_os("CI").is_some()
        || env::var_os("GITHUB_ACTIONS").is_some()
        || CONNECTED_ACCEPTED
        || !matches!(
            op.as_str(),
            "once" | "pin" | "round-trip" | "check" | "restore"
        )
    {
        return Err(STOP.into());
    }
    let desktop = Store::desktop()?;
    let account = desktop.read_account()?.ok_or(STOP)?;
    if env::var_os("ROUTESMITH_QA_ACCOUNT").is_some_and(|expected| expected != account.as_str()) {
        return Err(STOP.into());
    }
    let _lock = desktop.writer()?;
    let org = guard(&desktop, &account)?;
    let store = Store::at(
        desktop.data_dir().join("title-trial"),
        desktop.cache_dir().join("title-trial"),
    )?;
    let writer = store.writer()?;
    match store.read_account()? {
        Some(id) if id != account => return Err(STOP.into()),
        Some(_) => store.check_integrity(&account)?,
        None => {
            writer.bootstrap(&account)?;
            writer.set_account(Some(&account))?;
        }
    }
    let prior = store.read::<Trial>(&account, Record::Journal)?;
    let target = env::var_os("ROUTESMITH_QA_ROUTE")
        .map(|v| v.into_string().map_err(|_| STOP))
        .transpose()?;
    action(&op, prior.as_ref().map(|p| p.phase), target.as_deref())?;
    println!("Requesting the signed-in Routesmith session from the system vault.");
    let session = vault::load_session(&account)?;
    if let Some(target) = target {
        let trial = Trial::pin(&session, &org, &target)?;
        trial.save(&writer)?;
        println!(
            "Pinned exact account, route and revision in the private trial journal. No edits sent."
        );
        if op == "pin" {
            return Ok(());
        }
    }
    // Reload even in single-session mode. Selection is over. From this point
    // only the durable numeric account and tour may identify a write target.
    let mut trial = store
        .read::<Trial>(&account, Record::Journal)?
        .ok_or(STOP)?;
    if account != trial.account || !suitable(&trial.original, &org) {
        return Err(STOP.into());
    }
    match (op.as_str(), trial.phase) {
        ("once" | "round-trip", Phase::Pinned) => {
            trial.send(&desktop, &writer, &session)?;
            if trial.phase != Phase::Renamed {
                return Err(PENDING.into());
            }
            trial.send(&desktop, &writer, &session)
        }
        ("restore", Phase::Renamed) => trial.send(&desktop, &writer, &session),
        ("check", _) => {
            trial.reconcile(&trial.observe(&session, &desktop, false)?)?;
            trial.save(&writer)?;
            println!("Verified {:?} by readback. No edits sent.", trial.phase);
            Ok(())
        }
        _ => Err(STOP.into()),
    }
}

mod tests;
