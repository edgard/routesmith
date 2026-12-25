//! Review owns only choices and route identity. All track, policy and proposal
//! data still comes from the current immutable application snapshot.
mod batch;
mod comparison;
mod decisions;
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
    batch: Option<batch::Batch>,
    title_only: bool,
    shortcut: Option<(Rc<()>, gpui_kit::Subscription)>,
    advance: Option<(String, String)>,
    prepared: Option<batch::Preparation>,
    preparation_gate: batch::Gate,
    masked: [bool; 3],
    excluded: HashSet<String>,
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
    original: String,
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
                s.protection.is_none()
                    && matches!(
                        s.ownership,
                        Some(
                            routesmith_domain::policy::Ownership::Rider
                                | routesmith_domain::policy::Ownership::Managed
                        )
                    )
                    && changed(&s.title, &r.title),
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
        if scope
            .as_ref()
            .is_some_and(|(_, id)| self.analysis_id.as_deref() != Some(*id))
        {
            self.masked = [false; 3];
            self.excluded.clear();
            self.drafts.clear();
        }
        (self.scope, self.analysis_id) =
            scope.map(|(request, id)| (request, id.to_owned())).unzip();
        self.snapshot = Default::default();
        self.reconcile(snapshot);
    }

    fn note(&self, q: &Suggestion, available: [bool; 3], inspect: bool) -> String {
        // A broad search can still produce just one actionable field. Keep
        // protection explanations for no-edit rows, not unrelated edits.
        let scope = if available.contains(&true) {
            available
        } else {
            self.scope.as_ref().map_or([true; 3], |u| u.fields)
        };
        if q.protection.as_ref() == Some(&q.reason) {
            return String::new();
        }
        notes::format(&q.reason, scope, inspect)
    }

    fn titles_in_scope(&self) -> bool {
        self.scope.as_ref().is_none_or(|u| u.fields[0])
    }

    fn can_compare_titles(&self, r: &Route, s: &Suggestion) -> bool {
        self.titles_in_scope()
            && Choices::available(r, s).selected[0]
            && s.alternate.as_deref().is_some_and(|name| {
                !name.trim().is_empty() && name.trim() != r.title.trim() && s.alternate != s.title
            })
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
        self.prepared = None;
        self.snapshot = Arc::downgrade(snapshot);
        self.queue.clear();
        self.pairs.clear();
        let gaps = self
            .analysis_id
            .as_ref()
            .and_then(|id| snapshot.history.iter().find(|r| &r.id == id))
            .map(|r| &r.gaps);
        if snapshot.suggestions.is_empty()
            && snapshot.pairs.is_empty()
            && gaps.is_none_or(|g| g.is_empty())
        {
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
            .map(|r| (r.id.as_str(), r))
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
                        || gaps.is_some_and(|g| g.contains_key(&r.id))
                        || (scope.fields.contains(&true) && copies.contains(r.id.as_str())))
                    .then_some(i);
                }
                (suggestion.is_some() || copies.contains(r.id.as_str())).then_some(i)
            }));
        if self.title_only
            && !self.route.as_ref().is_some_and(|id| {
                revisions
                    .get(id.as_str())
                    .zip(snapshot.suggestions.get(id))
                    .is_some_and(|(r, q)| self.can_compare_titles(r, q))
            })
        {
            self.title_only = false;
        }
        self.excluded.retain(|id| {
            revisions.contains_key(id.as_str()) && snapshot.suggestions.contains_key(id)
        });
        self.drafts.retain(|id, draft| {
            let Some(current) = snapshot.suggestions.get(id) else {
                return false;
            };
            if revisions
                .get(id.as_str())
                .is_none_or(|r| r.revision != draft.revision || r.title != draft.original)
            {
                return false;
            }
            // Preserve explicit opt-outs only when evidence was removed, not replaced.
            if current.title.is_none() {
                draft.suggestion.title = None;
                draft.suggestion.alternate = None;
                draft.choices.selected[0] = false;
                draft.choices.alternate = false;
            }
            if current.description.is_none() {
                draft.suggestion.description = None;
                draft.choices.selected[1] = false;
            }
            if current.stop.is_none() && current.waypoint.is_none() {
                draft.suggestion.stop = None;
                draft.suggestion.waypoint = None;
                draft.choices.selected[2] = false;
            }
            *current == draft.suggestion
        });
    }

    fn choices(&self, r: &Route, s: &Suggestion) -> Choices {
        let mut choices = self.visible(self.raw(r, s));
        for (i, on) in choices.selected.iter_mut().enumerate() {
            *on &= !self.masked[i] && !self.excluded.contains(&r.id);
        }
        choices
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

    pub(super) fn in_batch(&self) -> bool {
        self.batch.is_some() && self.route.is_none() && self.pair.is_none()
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
        self.review.batch = Some(Default::default());
        self.show_batch(window, cx);
    }

    fn show_entry(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.review.queue.get(at) else {
            return;
        };
        let data = self.results.as_ref().unwrap();
        self.review.prepared = None;
        self.review.advance = None;
        self.review.title_only = false;
        if let Some(b) = &mut self.review.batch {
            b.at = at;
        }
        self.map.open = true;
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
        if self.review.in_batch() {
            if self.review.queue.is_empty() {
                self.exit_review();
            } else if let Some(b) = &mut self.review.batch {
                b.at = b.at.min(self.review.queue.len() - 1);
            }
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
        if rows.is_empty() && self.review.route.is_some() && !self.review.queue.is_empty() {
            if let Some(at) = self.review.position(s) {
                rows.push(self.review.queue[at]);
            } else if let Some(batch) = &mut self.review.batch {
                // A vanished proposal must not redirect to an unrelated first row.
                // Only advance_verified may open the approved successor.
                batch.at = batch.at.min(self.review.queue.len() - 1);
                self.review.route = None;
                self.review.title_only = false;
                self.map.end_detail();
                self.map.open = false;
                return;
            }
        }
        if rows.is_empty() {
            self.exit_review();
        } else {
            self.map.sync_detail(rows, &data.index.geo);
        }
    }

    pub(super) fn exit_review(&mut self) {
        self.review.prepared = None;
        self.review.batch = None;
        self.review.shortcut = None;
        self.review.advance = None;
        self.review.title_only = false;
        if self.review.scope.is_some()
            && let Some(data) = &self.results
        {
            self.review.scope_update(None, &data.index.snapshot);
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
        let from_pair = self.review.pair.take().is_some();
        if from_pair && self.review.route.is_some() {
            let trigger = origin.compare.clone();
            self.sync_review();
            window.focus(&trigger, cx);
            cx.notify();
            return true;
        }
        if self.review.batch.is_some() && (from_pair || self.review.route.is_some()) {
            self.show_batch(window, cx);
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
    pub(super) fn advance_verified(
        &mut self,
        edited: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, next)) = self.review.advance.take() else {
            return;
        };
        if !(self.review.in_batch()
            || (self.review.editing() && self.review.route.as_ref() == Some(&id)))
            || edited != id
            || w.has_active_dialog(cx)
            || w.has_active_sheet(cx)
        {
            return;
        }
        let s = &self.results.as_ref().unwrap().index.snapshot;
        if let Some(at) = self
            .review
            .queue
            .iter()
            .position(|&i| s.inventory.routes[i].id == next)
        {
            self.show_entry(at, w, cx);
        }
    }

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
