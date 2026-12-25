//! Resolve a closed manual selection without calling providers or publishing a token.
//! Only the foreground owner can install a completed draft in the one preview slot.
use super::*;
#[cfg(all(test, feature = "synthetic"))]
mod tests;
use crate::{RouteUpdate, Suggestion};
use routesmith_domain::{library::fold, policy::Ownership};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewChoice {
    pub id: String,
    pub revision: String,
    pub proposal: Suggestion,
    pub fields: [bool; 3],
    pub alternate: bool,
    /// Exact before/after pair, present only for a deliberate personal title choice.
    pub personal: Option<(String, String)>,
}

#[derive(Default, Debug, Clone)]
pub struct ReviewSummary {
    pub ready: BTreeMap<String, [bool; 3]>,
    pub blocked: BTreeMap<String, Vec<String>>,
    pub edits: usize,
}

pub struct ReviewPlan {
    session: Uuid,
    plan: Option<Plan>,
    summary: ReviewSummary,
}

impl ReviewPlan {
    pub fn summary(&self) -> &ReviewSummary {
        &self.summary
    }
}

impl Desktop {
    pub fn prepare_review(
        &self,
        scope: Scope,
        allowed: Option<&RouteUpdate>,
        choices: Vec<ReviewChoice>,
    ) -> Result<ReviewPlan> {
        let s = self.checked(&scope)?;
        let (desired, summary) = resolve(&s, allowed, choices)?;
        let plan = if desired.is_empty() {
            None
        } else {
            Some(Plan {
                scope,
                token: random(),
                intent: Intent::Mutation(Box::new(mutations::prepare_review(
                    &self.store,
                    &s,
                    desired,
                )?)),
            })
        };
        Ok(ReviewPlan {
            session: self.review_session,
            plan,
            summary,
        })
    }

    /// Install only a still-displayed generation. A superseded worker result can be
    /// dropped without ever displacing a later preview or granting approval.
    pub fn publish_review(&self, prepared: ReviewPlan) -> Result<Preview> {
        if prepared.session != self.review_session {
            return Err(STALE.into());
        }
        let plan = prepared.plan.ok_or("No eligible edits selected.")?;
        let mut slot = self.pending.lock().unwrap();
        if slot.is_some() {
            return Err(STALE.into());
        }
        let token = plan.token.clone();
        *slot = Some(plan);
        Ok(Preview {
            token,
            title: None,
            export_names: vec![],
            message: format!(
                "{} edits on {} routes",
                prepared.summary.edits,
                prepared.summary.ready.len()
            ),
        })
    }
}

fn resolve(
    s: &Snapshot,
    allowed: Option<&RouteUpdate>,
    choices: Vec<ReviewChoice>,
) -> Result<(Vec<Route>, ReviewSummary)> {
    if s.inventory.refreshed.is_none() || allowed.is_some_and(|u| u.automatic) {
        return Err(STALE.into());
    }
    mutations::require_resolved(s)?;
    let mut index = BTreeMap::new();
    let mut holders = BTreeMap::<String, Vec<&str>>::new();
    for r in &s.inventory.routes {
        if index.insert(r.id.as_str(), r).is_some() {
            return Err(STALE.into());
        }
        holders.entry(fold(&r.title)).or_default().push(&r.id);
    }
    let mut summary = ReviewSummary::default();
    let mut edits = BTreeMap::new();
    let mut targets = BTreeMap::<String, Vec<String>>::new();
    let mut seen = BTreeSet::new();
    for c in choices {
        let id = c.id.as_str();
        let r = *index.get(id).ok_or(STALE)?;
        let q = s.suggestions.get(id).ok_or(STALE)?;
        if !seen.insert(c.id.clone())
            || c.revision != r.revision
            || &c.proposal != q
            || !c.fields.contains(&true)
            || s.organization
                .assignments
                .get(id)
                .is_some_and(|a| a.archived)
            || allowed.is_some_and(|u| {
                !u.ids.contains(id) || c.fields.iter().zip(u.fields).any(|(on, ok)| *on && !ok)
            })
            || (!c.fields[0] && (c.alternate || c.personal.is_some()))
        {
            return Err(STALE.into());
        }
        let mut fields = c.fields;
        if fields[0] {
            let title = if c.alternate {
                q.alternate.as_ref()
            } else {
                q.title.as_ref()
            }
            .ok_or(STALE)?;
            if q.protection.is_some()
                || !matches!(q.ownership, Some(Ownership::Managed | Ownership::Rider))
                || title.trim().is_empty()
                || title == &r.title
            {
                return Err(STALE.into());
            }
            let personal = q.ownership == Some(Ownership::Rider) && !r.title.trim().is_empty();
            if personal
                && !c
                    .personal
                    .as_ref()
                    .is_some_and(|(old, new)| old == &r.title && new == title)
            {
                return Err("Choose the personal title replacement individually.".into());
            }
            targets.entry(fold(title)).or_default().push(c.id.clone());
        }
        if fields[2]
            && let Err(reason) = analysis::selected_for(r, q, &["stops".into()], false)
        {
            fields[2] = false;
            summary
                .blocked
                .entry(c.id.clone())
                .or_default()
                .push(format!("Stops · {reason}"));
        }
        if fields[1]
            && !fields[2]
            && q.stop.as_ref().is_some_and(|name| {
                q.description
                    .as_ref()
                    .is_some_and(|text| fold(text).contains(&fold(name)))
            })
        {
            fields[1] = false;
            summary
                .blocked
                .entry(c.id.clone())
                .or_default()
                .push("Description requires the proposed stop.".into());
        }
        edits.insert(c.id, (fields, c.alternate));
    }
    // Free names in dependency order. A held name needs every current holder
    // (including archived routes) to have its own independently approved rename.
    let mut dependencies = BTreeMap::<String, usize>::new();
    let mut downstream = BTreeMap::<String, Vec<String>>::new();
    let mut queue = VecDeque::new();
    for (name, ids) in targets {
        for id in &ids {
            let mut required = usize::from(ids.len() > 1);
            for holder in holders
                .get(&name)
                .into_iter()
                .flatten()
                .filter(|h| **h != id)
            {
                required += 1;
                downstream
                    .entry((*holder).to_owned())
                    .or_default()
                    .push(id.clone());
            }
            dependencies.insert(id.clone(), required);
            if required == 0 {
                queue.push_back(id.clone());
            }
        }
    }
    let mut order = Vec::new();
    while let Some(id) = queue.pop_front() {
        for dependent in downstream.remove(&id).unwrap_or_default() {
            let n = dependencies.get_mut(&dependent).unwrap();
            *n -= 1;
            if *n == 0 {
                queue.push_back(dependent);
            }
        }
        order.push(id);
    }
    for (id, (fields, _)) in &mut edits {
        if fields[0] && dependencies[id] != 0 {
            fields[0] = false;
            summary
                .blocked
                .entry(id.clone())
                .or_default()
                .push("Title is held, duplicated or depends on a blocked rename.".into());
        }
        if !fields[0] {
            order.push(id.clone());
        }
    }
    let mut desired = Vec::new();
    for id in order {
        let (fields, alternate) = edits[&id];
        if !fields.contains(&true) {
            continue;
        }
        let keys = ["title", "description", "stops"]
            .into_iter()
            .zip(fields)
            .filter(|(_, on)| *on)
            .map(|(key, _)| key.to_owned())
            .collect::<Vec<_>>();
        let before = index[id.as_str()];
        let after =
            analysis::selected_for(before, &s.suggestions[&id], &keys, alternate && fields[0])?;
        if [
            before.title != after.title,
            before.description != after.description,
            before.stops != after.stops,
        ] != fields
        {
            return Err(STALE.into());
        }
        summary.edits += keys.len();
        summary.ready.insert(id, fields);
        desired.push(after);
    }
    Ok((desired, summary))
}
