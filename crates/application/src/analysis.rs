//! Account-local observations are distinct from disposable provider evidence.
//! Reading a library never refreshes an evidence clock or accepts a suggestion.
use crate::{Inventory, Preferences, Run, Snapshot, Suggestion, mutations};
use routesmith_adapters::store::{Record, Store, Writer};
use routesmith_domain::{
    Route,
    library::{Organization, fold},
    policy::{Ownership, Title},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
mod evidence;
#[cfg(not(feature = "synthetic"))]
mod remote;
#[cfg(not(feature = "synthetic"))]
pub(crate) use remote::fallback_url;
type Result<T> = std::result::Result<T, String>;
type Proposals = BTreeMap<String, Suggestion>;
const PAUSED: &str =
    "A restore paused description and stop edits until the track or sport changes.";
const TITLE_VERSION: u8 = 8;
const MONTH: i64 = 30 * 24 * 60 * 60 * 1000;
const STALE: &str =
    "The proposal or supporting evidence changed. Select the route and choose Update again.";
type Seen = BTreeMap<String, Observation>;
type Cached = BTreeMap<String, Assessment>;

#[derive(Serialize, Deserialize, PartialEq, Clone)]
struct Observation {
    title: Title,
    description: String,
    stops: String,
    manual_description: bool,
    manual_stops: bool,
    paused: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
struct Assessment {
    source: String,
    profile: String,
    imperial: bool,
    proposed: Suggestion,
    #[serde(default)]
    attribution: [String; 3],
    checked: [Option<i64>; 3],
    #[serde(default)]
    title_version: u8,
}
impl Assessment {
    // Measurements are deterministic local renderings. Changing units must
    // neither discard review decisions nor trigger new provider requests.
    fn display_units(&mut self, r: &Route, imperial: bool) {
        if imperial == self.imperial {
            return;
        }
        self.imperial = imperial;
        let q = &mut self.proposed;
        #[cfg(not(feature = "synthetic"))]
        if q.description.is_some() {
            q.description = describe(r, imperial);
        }
        #[cfg(feature = "synthetic")]
        if let Some(rendered) = crate::synthetic::sample_draft(r, imperial, &mut BTreeSet::new()) {
            if q.description.is_some() {
                q.description = rendered.description;
            }
            if q.waypoint.is_some() {
                q.waypoint = rendered.waypoint;
                q.stop = rendered.stop;
            }
            if q.protection.is_none() {
                q.reason = rendered.reason;
            }
        }
    }
    fn defer_invalid_stop(&mut self, r: &Route) -> Option<String> {
        let stop = self.proposed.waypoint.as_ref()?;
        let problem = evidence::insertion_slot(r, stop).err()?;
        if self
            .proposed
            .description
            .as_ref()
            .is_some_and(|text| mentions_stop(r, text, &stop.name))
        {
            self.invalidate(1);
        }
        self.invalidate(2);
        Some(problem)
    }
    fn credit_sources(&mut self) {
        let mut credits = Vec::new();
        for (active, source) in fields(&self.proposed).into_iter().zip(&self.attribution) {
            if !active {
                continue;
            }
            for part in source.split(" · ") {
                if !part.is_empty() && !credits.contains(&part) {
                    credits.push(part);
                }
            }
        }
        if !credits.is_empty() {
            let reason = &mut self.proposed.reason;
            credits.extend((!reason.is_empty()).then_some(reason.as_str()));
            *reason = credits.join(" · ");
        }
    }
    fn due(&self, at: i64, category: usize) -> bool {
        !self.checked[category].is_some_and(|t| (0..MONTH).contains(&at.saturating_sub(t)))
    }
    fn invalidate(&mut self, category: usize) {
        self.checked[category] = None;
        self.attribution[category].clear();
        match category {
            0 => {
                self.proposed.title = None;
                self.proposed.alternate = None;
            }
            1 => self.proposed.description = None,
            _ => {
                self.proposed.stop = None;
                self.proposed.waypoint = None;
            }
        }
    }
}
fn digest<T: Serialize>(v: &T) -> String {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, v).expect("serializable evidence key");
    format!("{:x}", hash.finalize())
}
fn profile(p: &Preferences) -> String {
    digest(&(
        &p.ai,
        &p.model,
        &p.analyst,
        &p.overpass,
        &p.wikidata,
        &p.agent,
        p.nextgis,
        &p.geocoder,
        p.private_points,
    ))
}
fn usable(r: &Route) -> bool {
    !r.segments.is_empty() && r.segments.iter().all(|points| points.len() >= 2)
}
fn active(o: &Organization, r: &Route) -> bool {
    !o.assignments.get(&r.id).is_some_and(|a| a.archived)
}
fn fields(q: &Suggestion) -> [bool; 3] {
    [
        q.title.is_some(),
        q.description.is_some(),
        q.waypoint.is_some(),
    ]
}
fn has_stop_named(r: &Route, name: &str) -> bool {
    let name = fold(name);
    r.stops.iter().any(|stop| fold(&stop.name) == name)
}

fn without_missing(
    s: &mut Suggestion,
    r: &Route,
    names: &BTreeSet<String>,
) -> Option<&'static str> {
    let rejected = s.title.as_ref().and_then(|v| {
        if fold(v) == fold(&r.title) {
            Some("Title · The suggestion matched the current title.")
        } else if names.contains(&fold(v)) {
            Some("Title · Another route already uses this title or has it reserved.")
        } else if v.chars().count() > 50 {
            Some("Title · The draft exceeded 50 characters.")
        } else {
            None
        }
    });
    if rejected.is_some() {
        s.title = None;
        s.alternate = None;
    }
    if s.alternate
        .as_ref()
        .is_some_and(|v| names.contains(&fold(v)) || v.chars().count() > 50)
    {
        s.alternate = None
    }
    if !r.description.trim().is_empty()
        || s.description.as_ref().is_some_and(|d| {
            d.trim().is_empty() || d.chars().count() > 250 || d.chars().any(char::is_control)
        })
    {
        s.description = None;
    }
    if s.waypoint
        .as_ref()
        .is_some_and(|p| has_stop_named(r, &p.name))
    {
        s.stop = None;
        s.waypoint = None;
    }
    rejected
}
fn cached_evidence(store: &Store, account: &str) -> Result<Cached> {
    let mut cached: Cached = store.read(account, Record::Evidence)?.unwrap_or_default();
    // Legacy records shared one credit and did not verify shortlist completeness.
    for item in cached.values_mut() {
        if !item.proposed.reason.starts_with("Recorded route · Komoot") {
            continue;
        }
        // A later lookup could overwrite the shared credit even if deferred.
        // Keep the paid lookup clock, but require explicit review for a new title.
        if item.proposed.title.take().is_some() {
            item.proposed.alternate = None;
            item.title_version = 0;
        }
        let reason = &mut item.proposed.reason;
        let message = reason.find("Keeping your ").or_else(|| reason.find(PAUSED));
        reason.drain(..message.unwrap_or(reason.len()));
        if item.proposed.description.is_some() {
            item.attribution[1] = "Recorded route · Komoot".into();
        }
        if let Some(stop) = &item.proposed.waypoint {
            if stop.highlight.is_some() {
                item.attribution[2] = "Recorded route · Komoot · Verified point Highlight".into();
            } else {
                item.invalidate(2);
            }
        }
    }
    Ok(cached)
}

pub(crate) fn current(
    store: &Store,
    account: &str,
    inventory: &Inventory,
    p: &Preferences,
    org: &Organization,
) -> Result<(Proposals, Vec<String>)> {
    let mut out = Proposals::default();
    let mut checked = vec![];
    if inventory.refreshed.is_none() {
        return Ok((out, checked));
    }
    let mut cached = cached_evidence(store, account)?;
    let seen: Seen = store.read(account, Record::Assessment)?.unwrap_or_default();
    let now = chrono::Utc::now().timestamp_millis();
    let key = profile(p);
    let names = inventory.routes.iter().map(|r| fold(&r.title)).collect();
    for r in inventory.routes.iter().filter(|r| active(org, r)) {
        if !usable(r) {
            continue;
        }
        if let Some(obs) = seen.get(&r.id)
            && !obs.title.eligible(false)
            && obs.title.track == mutations::track_id(r)
        {
            let label = if obs.title.owner == Ownership::Restored {
                "Restored title"
            } else {
                "Manual title"
            };
            out.insert(
                r.id.clone(),
                Suggestion {
                    protection: Some(label.into()),
                    reason: "The current title is protected until this track or sport changes."
                        .into(),
                    ..Default::default()
                },
            );
        }
        let Some(mut item) = cached.remove(&r.id) else {
            continue;
        };
        if item.profile != key || item.source != digest(r) {
            continue;
        }
        for i in 0..3 {
            if item.due(now, i) {
                item.invalidate(i)
            }
        }
        item.display_units(r, p.imperial);
        item.defer_invalid_stop(r);
        if item.checked.iter().all(Option::is_some) {
            checked.push(r.id.clone())
        }
        without_missing(&mut item.proposed, r, &names);
        if fields(&item.proposed).contains(&true) || item.proposed.protection.is_some() {
            item.credit_sources();
            out.insert(r.id.clone(), item.proposed);
        }
    }
    Ok((out, checked))
}

pub(crate) fn observe(
    store: &Store,
    writer: &Writer<'_>,
    account: &str,
) -> Result<BTreeSet<String>> {
    let Some(inventory) = store.read::<Inventory>(account, Record::Downloads)? else {
        return Ok(BTreeSet::new());
    };
    let mut observations: Seen = store.read(account, Record::Assessment)?.unwrap_or_default();
    let mut cache = cached_evidence(store, account)?;
    let mut dirty = false;
    let mut stale = false;
    let owners = mutations::ownership_index(store, account)?;
    for r in &inventory.routes {
        // A refresh may already see a write whose readback was interrupted.
        // Keep the previous ownership and evidence until History verifies it.
        if owners.pending.contains(&r.id) {
            continue;
        }
        // A locked export is missing evidence, not a change of track.
        // Leave the last trusted ownership and pause information intact.
        if !usable(r) {
            continue;
        }
        let track = mutations::track_id(r);
        let (verified, paused) = owners.get(r);
        let prev = observations.get(&r.id).filter(|o| o.title.track == track);
        // A previous manual deviation remains protected, even if the rider later
        // puts the managed text back. Only a verified operation can claim ownership.
        let prior = prev.map(|o| &o.title);
        let accepted = verified.as_ref().filter(|t| {
            t.value == r.title
                && !prior
                    .is_some_and(|p| p.owner == Ownership::Manual && t.owner != Ownership::Restored)
        });
        let title = Title::observed(
            accepted.or(prior).or(verified.as_ref()),
            r.title.clone(),
            track,
        );
        let description = digest(&r.description);
        let stops = digest(&r.stops);
        let (written_note, written_stop) = owners.verified_fields(r);
        let o = Observation {
            title,
            manual_description: prev.map_or(!r.description.is_empty(), |p| {
                p.manual_description || (!written_note && p.description != description)
            }),
            manual_stops: prev
                .is_some_and(|p| p.manual_stops || (!written_stop && p.stops != stops)),
            description,
            stops,
            paused,
        };
        if let Some(item) = cache.get_mut(&r.id) {
            let source = digest(r);
            if item.source != source {
                let saved_title = accepted.is_some_and(|v| v.owner == Ownership::Managed);
                let note_changed = prev.is_none_or(|p| p.description != o.description);
                let stops_changed = prev.is_none_or(|p| p.stops != o.stops);
                let title_changed = prev.is_none_or(|p| p.title.value != o.title.value);
                if !paused
                    && prev.is_some()
                    && (!note_changed || written_note)
                    && (!stops_changed || written_stop)
                    && (!title_changed || saved_title)
                    && (note_changed || stops_changed || title_changed)
                {
                    item.source = source;
                    if note_changed {
                        item.proposed.description = None
                    }
                    if stops_changed {
                        item.proposed.stop = None;
                        item.proposed.waypoint = None;
                    }
                    if title_changed {
                        item.proposed.title = None;
                        item.proposed.alternate = None;
                    }
                } else {
                    cache.remove(&r.id);
                }
                stale = true;
            }
        }
        if prev != Some(&o) {
            observations.insert(r.id.clone(), o);
            dirty = true;
        }
    }
    let ids = inventory
        .routes
        .iter()
        .map(|r| r.id.as_str())
        .collect::<BTreeSet<_>>();
    let n = cache.len();
    cache.retain(|id, _| ids.contains(id.as_str()) || owners.pending.contains(id));
    if dirty {
        writer.write(account, Record::Assessment, &observations)?;
    }
    if stale || n != cache.len() {
        writer.write(account, Record::Evidence, &cache)?;
    }
    Ok(owners.pending)
}

#[cfg(any(not(feature = "synthetic"), test))]
fn describe(r: &Route, imperial: bool) -> Option<String> {
    if !r.description.trim().is_empty() {
        return None;
    }
    measurements(r, imperial)
}

fn measurements(r: &Route, imperial: bool) -> Option<String> {
    if r.segments.is_empty() || r.distance <= 0. || r.ascent < 0. {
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

pub(crate) fn mentions_stop(r: &Route, description: &str, name: &str) -> bool {
    // A name like Ås can match “ascent” in a measurements-only description.
    fold(description).contains(&fold(name))
        && ![false, true]
            .into_iter()
            .any(|imperial| measurements(r, imperial).as_deref() == Some(description))
}

pub(crate) fn selected(
    s: &Snapshot,
    id: &str,
    selected: &[String],
    alternate: bool,
) -> Result<Route> {
    let q = s.suggestions.get(id).ok_or(STALE)?;
    let r = s
        .inventory
        .routes
        .iter()
        .find(|r| r.id == id && active(&s.organization, r))
        .ok_or(STALE)?;
    let keys: BTreeSet<_> = selected.iter().map(String::as_str).collect();
    if keys.is_empty() || keys.len() != selected.len() || alternate && !keys.contains("title") {
        return Err("Select available edits first.".into());
    }
    let mut next = r.clone();
    for key in &keys {
        match *key {
            "title" if q.protection.is_none() => {
                next.title = if alternate {
                    q.alternate.clone()
                } else {
                    q.title.clone()
                }
                .ok_or(STALE)?
            }
            "description" if r.description.is_empty() => {
                next.description = q.description.clone().ok_or(STALE)?
            }
            "stops" => evidence::insert_stop(&mut next, q.waypoint.clone().ok_or(STALE)?)?,
            _ => return Err(STALE.into()),
        }
    }
    if !keys.contains("stops")
        && keys.contains("description")
        && q.stop
            .as_ref()
            .is_some_and(|v| mentions_stop(r, &next.description, v))
    {
        return Err(
            "The description refers to the proposed stop. Select both or skip the description."
                .into(),
        );
    }
    Ok(next)
}

fn automatic_edit(
    r: &Route,
    q: &Suggestion,
    [title, description, stops]: [bool; 3],
) -> Result<Route> {
    let mut next = r.clone();
    if title
        && q.protection.is_none()
        && let Some(title) = &q.title
    {
        next.title.clone_from(title);
    }
    if stops && let Some(stop) = &q.waypoint {
        evidence::insert_stop(&mut next, stop.clone())?;
    }
    if description
        && let Some(description) = &q.description
        && !q.stop.as_ref().is_some_and(|name| {
            mentions_stop(r, description, name) && !next.stops.iter().any(|p| p.name == *name)
        })
    {
        next.description.clone_from(description);
    }
    Ok(next)
}

/// The reloaded snapshot may have expired a field while other routes were being analyzed.
pub(crate) fn check_automatic(s: &Snapshot, desired: &[Route]) -> Result<()> {
    let mut pending: BTreeMap<_, _> = desired.iter().map(|r| (&r.id, r)).collect();
    for r in &s.inventory.routes {
        let Some(after) = pending.remove(&r.id) else {
            continue;
        };
        let q = s.suggestions.get(&r.id).ok_or(STALE)?;
        let changed = [
            r.title != after.title,
            r.description != after.description,
            r.stops != after.stops,
        ];
        if automatic_edit(r, q, changed)? != *after {
            return Err(STALE.into());
        }
    }
    if !pending.is_empty() {
        return Err(STALE.into());
    }
    Ok(())
}

#[derive(Default)]
struct Response {
    suggestion: Suggestion,
    attribution: [String; 3],
    title_gap: Option<String>,
    deferred: [bool; 3],
}
trait Source {
    fn fetch(
        &mut self,
        route: &Route,
        due: [bool; 3],
        run: &mut Run,
        stop: &dyn Fn() -> bool,
    ) -> Result<Response>;
}
#[cfg(feature = "synthetic")]
impl Source for Proposals {
    fn fetch(
        &mut self,
        r: &Route,
        _: [bool; 3],
        _: &mut Run,
        _: &dyn Fn() -> bool,
    ) -> Result<Response> {
        Ok(Response {
            suggestion: self.remove(&r.id).unwrap_or_default(),
            ..Default::default()
        })
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate(
    store: &Store,
    writer: &Writer<'_>,
    s: &Snapshot,
    pending: &BTreeSet<String>,
    request: Option<&crate::RouteUpdate>,
    usage: &mut Run,
    stop: impl Fn() -> bool,
    progress: impl Fn(usize),
) -> Result<Vec<Route>> {
    #[cfg(feature = "synthetic")]
    let mut source = crate::synthetic::suggestions(s);
    #[cfg(not(feature = "synthetic"))]
    let mut source = remote::Remote::new(store, writer, s, request.map_or(0, |u| u.ids.len()))?;
    let mut ctx = Context {
        store,
        writer,
        s,
        pending,
        stop: &stop,
        progress: &progress,
    };
    ctx.analyze(usage, &mut source, request)
}
struct Context<'a> {
    store: &'a Store,
    writer: &'a Writer<'a>,
    s: &'a Snapshot,
    pending: &'a BTreeSet<String>,
    stop: &'a dyn Fn() -> bool,
    progress: &'a dyn Fn(usize),
}
impl Context<'_> {
    fn analyze(
        &mut self,
        run: &mut Run,
        source: &mut impl Source,
        request: Option<&crate::RouteUpdate>,
    ) -> Result<Vec<Route>> {
        let s = self.s;
        let key = profile(&s.preferences);
        let at = run.at;
        let auto = run.source != "Analysis";
        let p = &s.preferences;
        let policy = if let Some(update) = request {
            update.fields
        } else if auto {
            [p.titles, p.descriptions, p.stops]
        } else {
            [true; 3]
        };
        let observations: Seen = self
            .store
            .read(&s.account, Record::Assessment)?
            .unwrap_or_default();
        let mut saved = cached_evidence(self.store, &s.account)?;
        let mut reserved: BTreeSet<_> = s.inventory.routes.iter().map(|r| fold(&r.title)).collect();
        let mut queued: BTreeSet<_> = if request.is_some() {
            BTreeSet::new()
        } else {
            s.pairs.iter().map(|p| p.copy.clone()).collect()
        };
        let mut changes = vec![];
        let mut dirty = false;
        let mut failure = None;
        let mut protections = BTreeSet::new();
        for r in
            s.inventory.routes.iter().filter(|r| {
                active(&s.organization, r) && request.is_none_or(|u| u.ids.contains(&r.id))
            })
        {
            if (self.stop)() {
                break;
            }
            let deferred = if self.pending.contains(&r.id) {
                Some("Check status in History before analyzing this route.")
            } else if !usable(r) {
                Some(
                    "Komoot did not provide a usable track. Check that you can open the route in Komoot.",
                )
            } else {
                None
            };
            if let Some(reason) = deferred {
                run.gaps.insert(r.id.clone(), vec![reason.into()]);
                run.deferred = run.gaps.len();
                run.checked += 1;
                (self.progress)(run.checked);
                continue;
            }
            let o = observations.get(&r.id).ok_or(STALE)?;
            let signature = digest(&r);
            let existing = saved
                .get(&r.id)
                .filter(|a| a.profile == key && a.source == signature);
            let mut item = existing.cloned().unwrap_or_else(|| Assessment {
                profile: key.clone(),
                imperial: p.imperial,
                source: signature,
                ..Default::default()
            });
            item.display_units(r, p.imperial);
            let allowed = [
                o.title.eligible(auto),
                !o.paused && !o.manual_description && r.description.is_empty(),
                !o.paused && !o.manual_stops,
            ];
            if request.is_some() {
                if policy[0] && !allowed[0] {
                    protections.insert(match o.title.owner {
                        Ownership::Rider => "Automatic updates keep existing titles. Choose Review before applying to check for suggestions.",
                        _ => "Manual and restored titles stay protected until the track or sport changes.",
                    });
                }
                if policy[1] && !allowed[1] {
                    protections.insert(if o.paused {
                        PAUSED
                    } else {
                        "Existing descriptions are preserved."
                    });
                }
                if policy[2] && !allowed[2] {
                    protections.insert(if o.paused {
                        PAUSED
                    } else {
                        "Manually edited stops are preserved."
                    });
                }
            }
            let mut due = [false; 3];
            for i in 0..3 {
                if request.is_some() && !policy[i] {
                    continue;
                }
                // Refresh older rankings on explicit review only, never on a scheduled run.
                if item.due(at, i) || (!auto && i == 0 && item.title_version != TITLE_VERSION) {
                    item.invalidate(i);
                    if policy[i] {
                        if allowed[i] {
                            due[i] = true
                        } else if !(i == 0 && o.title.eligible(false)) {
                            item.checked[i] = Some(at);
                        }
                    }
                }
            }
            if due.iter().any(|b| *b) {
                let response = match source.fetch(r, due, run, self.stop) {
                    Ok(response) => response,
                    Err(e) => {
                        run.gaps
                            .entry(r.id.clone())
                            .or_default()
                            .push("Analysis stopped before verification. Retry this route.".into());
                        run.deferred = run.gaps.len();
                        failure = Some(e);
                        break;
                    }
                };
                if (self.stop)() {
                    break;
                }
                if due[0]
                    && !response.deferred[0]
                    && let Some(reason) = &response.title_gap
                {
                    run.gaps
                        .entry(r.id.clone())
                        .or_default()
                        .push(reason.clone());
                }
                let mut q = response.suggestion;
                if let Some(reason) = without_missing(&mut q, r, &reserved)
                    && due[0]
                    && !response.deferred[0]
                {
                    run.gaps
                        .entry(r.id.clone())
                        .or_default()
                        .push(reason.into());
                }
                for (i, missing) in response.deferred.into_iter().enumerate() {
                    if missing && due[i] {
                        let reason = [
                            response.title_gap.as_deref().unwrap_or(
                                "Title · Couldn’t verify a distinctive name for this route.",
                            ),
                            "Description · Route measurements are incomplete.",
                            "Stops · Couldn’t verify a new stop along the track.",
                        ][i];
                        run.gaps
                            .entry(r.id.clone())
                            .or_default()
                            .push(reason.into());
                    }
                }
                run.deferred = run.gaps.len();
                for (i, d) in due.into_iter().enumerate() {
                    if !d || response.deferred[i] {
                        continue;
                    }
                    item.checked[i] = Some(at);
                    item.attribution[i].clone_from(&response.attribution[i]);
                    match i {
                        0 => {
                            item.title_version = TITLE_VERSION;
                            item.proposed.title = q.title.take();
                            item.proposed.alternate = q.alternate.take();
                        }
                        1 => item.proposed.description = q.description.take(),
                        _ => {
                            item.proposed.stop = q.stop.take();
                            item.proposed.waypoint = q.waypoint.take();
                        }
                    }
                }
                if !q.reason.is_empty() {
                    item.proposed.reason = q.reason;
                }
                if let Some(label) = q.protection {
                    item.proposed.protection = Some(label);
                }
            }
            if let Some(reason) = item.defer_invalid_stop(r)
                && policy[2]
            {
                run.gaps
                    .entry(r.id.clone())
                    .or_default()
                    .push(format!("Stops · {reason}"));
                run.deferred = run.gaps.len();
            }
            let q = &mut item.proposed;
            if !o.title.eligible(false) {
                q.title = None;
                q.alternate = None;
                q.protection = Some(
                    match o.title.owner {
                        Ownership::Restored => "Restored title",
                        _ => "Manual title",
                    }
                    .into(),
                );
                if q.reason.is_empty() {
                    q.reason =
                        "The current title is protected until this track or sport changes.".into();
                }
            }
            if !allowed[1] {
                q.description = None
            }
            let preserve = if o.paused {
                Some(PAUSED)
            } else if o.manual_description && o.manual_stops {
                Some("Keeping your description and stop edits.")
            } else if o.manual_description {
                Some("Keeping your description.")
            } else if o.manual_stops {
                Some("Keeping your stop edits.")
            } else {
                None
            };
            if let Some(message) = preserve
                && !q.reason.contains(message)
            {
                q.reason.push(' ');
                q.reason.push_str(message);
            }
            if !allowed[2] {
                q.stop = None;
                q.waypoint = None;
            }
            without_missing(q, r, &reserved);
            if let Some(t) = &q.title {
                reserved.insert(fold(t));
            }
            if let Some(t) = &q.alternate {
                reserved.insert(fold(t));
            }
            if fields(q).into_iter().zip(policy).any(|(v, on)| v && on)
                || (policy[0] && q.protection.is_some())
            {
                queued.insert(r.id.clone());
            }
            if auto {
                let next = automatic_edit(r, q, std::array::from_fn(|i| policy[i] && allowed[i]))?;
                if &next != r {
                    changes.push(next);
                }
            }
            if existing != Some(&item) {
                saved.insert(r.id.clone(), item);
                dirty = true;
            }
            run.checked += 1;
            (self.progress)(run.checked);
        }
        run.proposed = queued.len();
        if changes.is_empty() && (auto || queued.is_empty()) && !protections.is_empty() {
            run.message = protections.into_iter().collect::<Vec<_>>().join(" ");
        }
        if dirty {
            self.writer.write(&s.account, Record::Evidence, &saved)?;
        }
        if let Some(e) = failure {
            return Err(e);
        }
        Ok(changes)
    }
}

#[cfg(all(test, feature = "synthetic"))]
mod tests;
