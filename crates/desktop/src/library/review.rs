//! Review owns only choices and route identity. All track, policy and proposal
//! data still comes from the current immutable application snapshot.
mod comparison;
mod fields;
#[cfg(test)]
mod tests;

use super::*;
use crate::controller::Intent;
use gpui_kit::{Role, ScrollHandle};
use routesmith_application::{Snapshot, Suggestion};
use routesmith_domain::{Route, policy::Pair};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Review {
    account: String,
    snapshot: std::sync::Weak<Snapshot>,
    scope: Option<routesmith_application::RouteUpdate>,
    analysis_id: Option<String>,
    queue: Vec<usize>,
    pairs: Vec<Pair>,
    drafts: HashMap<String, Draft>,
    // A comparison can sit on top of Review. Preserve both the route ID and
    // the scroll position while the rider reads the two copies.
    pub(super) route: Option<String>,
    pair: Option<Pair>,
    origin: Option<Return>,
    pub trigger: Option<FocusHandle>,
    scroll: ScrollHandle,
}

struct Return {
    page: Page,
    map_open: bool,
    trigger: Option<FocusHandle>,
    queue: FocusHandle,
    compare: FocusHandle,
    apply: FocusHandle,
    remove: FocusHandle,
}

// Compare the full proposal, including alternative names, protection,
// evidence and waypoint, instead of hashing only the displayed strings.
struct Draft {
    revision: String,
    suggestion: Suggestion,
    choices: Choices,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Choices {
    selected: [bool; 3],
    alternate: bool,
}

const FIELDS: [&str; 3] = ["title", "description", "stops"];

impl Choices {
    fn available(r: &Route, s: &Suggestion) -> Self {
        let changed = |value: &Option<String>, old: &str| {
            value
                .as_deref()
                .is_some_and(|v| !v.trim().is_empty() && v.trim() != old.trim())
        };
        Self {
            selected: [
                s.protection.is_none() && changed(&s.title, &r.title),
                r.description.is_empty() && changed(&s.description, &r.description),
                s.waypoint.is_some()
                    && s.stop.as_deref().is_some_and(|name| {
                        !name.trim().is_empty()
                            && !r.stops.iter().any(|stop| stop.name.trim() == name.trim())
                    }),
            ],
            alternate: false,
        }
    }

    fn fields(self) -> Vec<String> {
        FIELDS
            .into_iter()
            .zip(self.selected)
            .filter(|&(_, checked)| checked)
            .map(|(name, _)| name.to_owned())
            .collect()
    }
}

impl Review {
    pub(super) fn has_more(r: &Route, s: &Suggestion) -> bool {
        let [title, description, stops] = Choices::available(r, s).selected;
        stops || (title && (description || s.alternate.is_some()))
    }

    pub(super) fn scope_update(
        &mut self,
        scope: Option<(routesmith_application::RouteUpdate, &str)>,
        snapshot: &Arc<Snapshot>,
    ) {
        (self.scope, self.analysis_id) =
            scope.map(|(request, id)| (request, id.to_owned())).unzip();
        self.snapshot = Default::default();
        self.reconcile(snapshot);
    }

    fn visible(&self, mut choices: Choices) -> Choices {
        if let Some(scope) = &self.scope {
            for (choice, enabled) in choices.selected.iter_mut().zip(scope.fields) {
                *choice &= enabled;
            }
        }
        choices
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn pair_count(&self) -> usize {
        self.pairs.len()
    }

    pub(super) fn has_pair(&self, pair: &Pair) -> bool {
        self.pairs.contains(pair)
    }

    /// Only a verified local save may carry choices across revisions.
    pub(super) fn saved_draft(&mut self, snapshot: &Snapshot, last_run: &str) {
        let Some(run) = snapshot.history.first().filter(|run| {
            run.id == last_run && run.source == "Review" && run.status == "completed"
        }) else {
            return;
        };
        let Some(change) = run
            .changes
            .iter()
            .find(|c| c.status == "applied" && c.restorable)
        else {
            return;
        };
        let id = &change.id;
        let (Some(draft), Some(s)) = (self.drafts.get_mut(id), snapshot.suggestions.get(id)) else {
            return;
        };
        let Some(r) = snapshot
            .inventory
            .routes
            .iter()
            .find(|r| r.id == *id && r.revision != draft.revision)
        else {
            return;
        };
        let old = &draft.suggestion;
        let same = [
            s.title == old.title && s.alternate == old.alternate && s.protection == old.protection,
            s.description == old.description,
            s.stop == old.stop && s.waypoint == old.waypoint,
        ];
        let available = Choices::available(r, s);
        for (i, checked) in draft.choices.selected.iter_mut().enumerate() {
            *checked &= same[i] && available.selected[i];
        }
        draft.choices.alternate &= same[0] && available.selected[0];
        draft.suggestion.clone_from(s);
        draft.revision.clone_from(&r.revision);
    }

    pub fn reconcile(&mut self, snapshot: &Arc<Snapshot>) {
        if self.snapshot.ptr_eq(&Arc::downgrade(snapshot)) {
            return;
        }
        if self.account != snapshot.account {
            *self = Self {
                account: snapshot.account.clone(),
                ..Self::default()
            };
        }
        let previous = self.snapshot.upgrade();
        self.snapshot = Arc::downgrade(snapshot);
        let old_queue = std::mem::take(&mut self.queue);
        self.pairs.clear();
        if snapshot.suggestions.is_empty() && snapshot.pairs.is_empty() {
            self.drafts.clear();
            return;
        }
        let routes = &snapshot.inventory.routes;
        let active = |id: &str| {
            !snapshot
                .organization
                .assignments
                .get(id)
                .is_some_and(|a| a.archived)
        };
        let revisions: HashMap<_, _> = routes
            .iter()
            .filter(|r| active(&r.id))
            .map(|r| (r.id.as_str(), &r.revision))
            .collect();
        self.pairs.extend(
            snapshot
                .pairs
                .iter()
                .filter(|p| {
                    revisions.contains_key(p.keeper.as_str())
                        && revisions.contains_key(p.copy.as_str())
                })
                .cloned(),
        );
        let copies: HashSet<_> = self.pairs.iter().map(|p| p.copy.as_str()).collect();
        self.queue
            .extend(routes.iter().enumerate().filter_map(|(i, r)| {
                if !revisions.contains_key(r.id.as_str()) {
                    return None;
                }
                let suggestion = snapshot.suggestions.get(&r.id);
                if let Some(scope) = &self.scope {
                    if !scope.ids.contains(&r.id) {
                        return None;
                    }
                    let applicable = suggestion.is_some_and(|s| {
                        (scope.fields[0] && s.protection.is_some())
                            || Choices::available(r, s)
                                .selected
                                .into_iter()
                                .zip(scope.fields)
                                .any(|(yes, on)| yes && on)
                    });
                    return (applicable
                        || (scope.fields.contains(&true) && copies.contains(r.id.as_str())))
                    .then_some(i);
                }
                (suggestion.is_some() || copies.contains(r.id.as_str())).then_some(i)
            }));
        if let Some(id) = &self.route
            && let Some(old) = previous
        {
            // Komoot may reorder even a partially saved route. Keep the displayed
            // order for surviving IDs and append new entries in inventory order.
            let mut remaining: HashMap<_, _> =
                self.queue.iter().map(|&i| (&routes[i].id, i)).collect();
            let mut ordered = Vec::with_capacity(self.len());
            let mut removed_at = None;
            for i in old_queue {
                let old_id = &old.inventory.routes[i].id;
                if let Some(row) = remaining.remove(old_id) {
                    ordered.push(row);
                } else if old_id == id {
                    removed_at = Some(ordered.len());
                }
            }
            if let Some(at) = removed_at {
                self.route = ordered.get(at).map(|&i| routes[i].id.clone());
                self.scroll = ScrollHandle::new();
            }
            ordered.extend(
                self.queue
                    .iter()
                    .filter(|&&i| remaining.contains_key(&routes[i].id)),
            );
            self.queue = ordered;
        }
        self.drafts.retain(|id, draft| {
            snapshot.suggestions.get(id) == Some(&draft.suggestion)
                && revisions.get(id.as_str()).copied() == Some(&draft.revision)
        });
    }

    fn choices(&self, r: &Route, s: &Suggestion) -> Choices {
        self.visible(
            self.drafts
                .get(&r.id)
                .map_or_else(|| Choices::available(r, s), |d| d.choices),
        )
    }

    pub(super) fn can_advance_after(&self, edited: &str, s: &Snapshot) -> bool {
        self.editing()
            && self
                .position(s)
                .is_some_and(|at| self.route.as_deref() != Some(edited) || at + 1 < self.len())
    }

    fn position(&self, s: &Snapshot) -> Option<usize> {
        let id = self.route.as_ref()?;
        self.queue
            .iter()
            .position(|&i| &s.inventory.routes[i].id == id)
    }

    pub(super) fn editing(&self) -> bool {
        self.route.is_some() && self.pair.is_none()
    }

    pub(super) fn pair_position(&self) -> Option<usize> {
        let pair = self.pair.as_ref()?;
        self.pairs.iter().position(|p| p == pair)
    }

    pub(super) fn comparing(&self) -> bool {
        self.pair.is_some()
    }

    pub(super) fn waypoint<'a>(
        &self,
        snapshot: &'a Snapshot,
    ) -> Option<&'a routesmith_domain::Stop> {
        if !self.editing() || self.scope.as_ref().is_some_and(|s| !s.fields[2]) {
            return None;
        }
        let q = snapshot.suggestions.get(self.route.as_ref()?)?;
        q.stop.as_ref()?;
        q.waypoint.as_ref()
    }
}

impl Library {
    fn start_review(&mut self, window: &Window, cx: &App) {
        if self.review.origin.is_none() {
            let focus = || cx.focus_handle().tab_stop(true);
            self.review.origin = Some(Return {
                page: self.page,
                map_open: self.map.open,
                trigger: self.review.trigger.take().or_else(|| window.focused(cx)),
                queue: focus(),
                compare: focus(),
                apply: focus(),
                remove: focus(),
            });
        }
        self.page = Page::Library;
        self.map.open = true;
        self.map.expanded = false;
    }

    pub(super) fn enter_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.queue.is_empty() {
            self.review.trigger = None;
            return;
        }
        self.start_review(window, cx);
        self.show_entry(0, window, cx);
    }

    fn show_entry(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.review.queue.get(at) else {
            return;
        };
        let data = self.results.as_ref().unwrap();
        self.review.route = Some(data.index.row(i).route.id.clone());
        self.review.pair = None;
        self.review.scroll = ScrollHandle::new();
        self.map.inspect(vec![i], &data.index.geo);
        window.focus(&self.review.origin.as_ref().unwrap().queue, cx);
        cx.notify();
    }

    pub(super) fn sync_review(&mut self) {
        if self.review.origin.is_none() {
            return;
        }
        let data = self.results.as_ref().unwrap();
        let s = &data.index.snapshot;
        let mut rows = vec![];
        if let Some(pair) = &self.review.pair {
            if self.review.pairs.contains(pair) {
                for id in [&pair.keeper, &pair.copy] {
                    if let Some(i) = s.inventory.routes.iter().position(|r| r.id == *id) {
                        rows.push(i);
                    }
                }
            } else {
                // A disappeared pair never silently advances to a different
                // copy, even if the new pair is at the same queue position.
                self.review.pair = None;
            }
        }
        if rows.is_empty()
            && let Some(at) = self.review.position(s)
        {
            rows.push(self.review.queue[at]);
        }
        if rows.is_empty() {
            self.exit_review();
        } else {
            self.map.sync_detail(rows, &data.index.geo);
        }
    }

    pub(super) fn exit_review(&mut self) {
        if self.review.scope.is_some()
            && let Some(data) = &self.results
        {
            self.review.scope_update(None, &data.index.snapshot);
        } else if self.review.origin.is_some() {
            self.review.queue.sort_unstable();
        }
        if let Some(origin) = self.review.origin.take() {
            self.map.end_detail();
            self.map.open = origin.map_open;
            self.review.route = None;
            self.review.pair = None;
        }
    }

    pub(super) fn back_from_review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(origin) = &self.review.origin else {
            return false;
        };
        if self.review.pair.take().is_some() && self.review.route.is_some() {
            let trigger = origin.compare.clone();
            self.sync_review();
            window.focus(&trigger, cx);
            cx.notify();
            return true;
        }
        let page = origin.page;
        let trigger = origin.trigger.clone();
        self.exit_review();
        self.navigate(page, window, cx);
        if let Some(trigger) = trigger {
            window.focus(&trigger, cx);
        }
        true
    }

    pub(super) fn review_from_map(
        &mut self,
        rows: &[usize],
        trigger: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let data = self.results.as_ref().unwrap();
        if let [i] = rows
            && let Some(n) = self.review.queue.iter().position(|j| i == j)
        {
            self.review.trigger = Some(trigger);
            self.start_review(window, cx);
            self.show_entry(n, window, cx);
            return true;
        }
        if let [a, b] = rows
            && let Some(pair) = self
                .review
                .pairs
                .iter()
                .find(|p| {
                    p.keeper == data.index.row(*a).route.id && p.copy == data.index.row(*b).route.id
                })
                .cloned()
        {
            self.review.trigger = Some(trigger);
            self.open_pair(pair, window, cx);
            return true;
        }
        false
    }
}

impl Library {
    pub(super) fn after_save(&mut self, edited: &str, w: &mut Window, cx: &mut Context<Self>) {
        if !self.review.editing() {
            return;
        }
        if self.review.route.as_deref() != Some(edited) {
            w.focus(&self.review.origin.as_ref().unwrap().queue, cx);
            return;
        }
        let next = self
            .review
            .position(self.controller.read(cx).snapshot().unwrap())
            .unwrap_or_default()
            + 1;
        if next < self.review.len() {
            self.queue_entry(next, w, cx);
        } else {
            self.back_from_review(w, cx);
        }
    }
}
