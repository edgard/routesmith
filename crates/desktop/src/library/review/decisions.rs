use super::*;
use routesmith_application::ReviewChoice;
use routesmith_domain::policy::Ownership;

impl Choices {
    pub(super) fn personal(r: &Route, s: &Suggestion) -> bool {
        !r.title.trim().is_empty() && s.ownership == Some(Ownership::Rider)
    }
    pub(super) fn defaults(r: &Route, s: &Suggestion) -> Self {
        let mut choices = Self::available(r, s);
        choices.selected[0] &= !Self::personal(r, s);
        choices
    }
}

impl Review {
    /// A verified save may advance the route revision. Carry only negative
    /// choices for identical remaining evidence. Never transfer a personal
    /// approval, a selected alternate or any write authority across revisions.
    pub(in crate::library) fn rebase_verified(
        &mut self,
        s: &Snapshot,
        run: &routesmith_application::Run,
    ) {
        if self.account != s.account || run.source != "Review" || self.drafts.is_empty() {
            return;
        }
        let changed = run
            .changes
            .iter()
            .filter(|c| c.status == "applied")
            .map(|c| c.id.as_str())
            .collect::<HashSet<_>>();
        for r in &s.inventory.routes {
            if !changed.contains(r.id.as_str()) {
                continue;
            }
            let (Some(q), Some(old)) = (s.suggestions.get(&r.id), self.drafts.get_mut(&r.id))
            else {
                continue;
            };
            if old.revision == r.revision {
                continue;
            }
            let same = [
                q.title == old.suggestion.title && q.ownership == old.suggestion.ownership,
                q.description == old.suggestion.description,
                q.waypoint == old.suggestion.waypoint && q.stop == old.suggestion.stop,
            ];
            let mut choices = Choices::defaults(r, q);
            for (i, equal) in same.into_iter().enumerate() {
                if equal && !old.choices.selected[i] {
                    choices.selected[i] = false;
                }
            }
            *old = Draft {
                original: r.title.clone(),
                revision: r.revision.clone(),
                suggestion: q.clone(),
                choices,
            };
        }
    }

    pub(super) fn raw(&self, r: &Route, s: &Suggestion) -> Choices {
        self.drafts
            .get(&r.id)
            .map_or_else(|| Choices::defaults(r, s), |d| d.choices)
    }
    pub(super) fn change(&mut self, r: &Route, s: &Suggestion, edit: impl FnOnce(&mut Choices)) {
        let draft = self.drafts.entry(r.id.clone()).or_insert_with(|| Draft {
            original: r.title.clone(),
            revision: r.revision.clone(),
            suggestion: s.clone(),
            choices: Choices::defaults(r, s),
        });
        let alt = draft.choices.alternate;
        edit(&mut draft.choices);
        if alt != draft.choices.alternate && Choices::personal(r, s) {
            draft.choices.selected[0] = false;
        }
    }
    pub(super) fn ordinary(&self, r: &Route, q: &Suggestion) -> [bool; 3] {
        self.visible(Choices::defaults(r, q)).selected
    }
    pub(super) fn row_counts(&self, r: &Route, q: &Suggestion) -> (usize, usize) {
        let ordinary = self.ordinary(r, q);
        let effective = self.choices(r, q);
        let mut eligible = 0;
        let mut selected = 0;
        for (i, on) in ordinary.into_iter().enumerate() {
            if on && !self.masked[i] {
                eligible += 1;
                selected += usize::from(effective.selected[i]);
            }
        }
        (selected, eligible)
    }
    pub(super) fn toggle_route(&mut self, r: &Route, q: &Suggestion) {
        if self.excluded.remove(&r.id) {
            return;
        }
        let (checked, count) = self.row_counts(r, q);
        if count == 0 {
            return;
        }
        if checked == count {
            self.excluded.insert(r.id.clone());
            return;
        }
        let ordinary = self.ordinary(r, q);
        let masked = self.masked;
        self.change(r, q, |c| {
            for i in 0..3 {
                if ordinary[i] && !masked[i] {
                    c.selected[i] = true;
                }
            }
        });
    }
    pub(super) fn category_counts(&self, s: &Snapshot) -> [(usize, usize); 3] {
        let mut totals = [(0, 0); 3];
        for &i in &self.queue {
            let r = &s.inventory.routes[i];
            if self.excluded.contains(&r.id) {
                continue;
            }
            let Some(q) = s.suggestions.get(&r.id) else {
                continue;
            };
            let effective = self.choices(r, q);
            for (k, available) in self.ordinary(r, q).into_iter().enumerate() {
                if available {
                    totals[k].1 += 1;
                    totals[k].0 += usize::from(effective.selected[k]);
                }
            }
        }
        totals
    }
    pub(super) fn toggle_category(&mut self, s: &Snapshot, k: usize) {
        let (on, n) = self.category_counts(s)[k];
        if n == 0 {
            return;
        }
        if self.masked[k] || on == n {
            self.masked[k] = !self.masked[k];
            return;
        }
        for at in 0..self.queue.len() {
            let r = &s.inventory.routes[self.queue[at]];
            if let Some(q) = s.suggestions.get(&r.id)
                && !self.excluded.contains(&r.id)
                && self.ordinary(r, q)[k]
            {
                self.change(r, q, |c| c.selected[k] = true);
            }
        }
    }
    pub(super) fn set_all(&mut self, s: &Snapshot, on: bool) {
        self.excluded.clear();
        self.masked = [false; 3];
        for at in 0..self.queue.len() {
            let r = &s.inventory.routes[self.queue[at]];
            if let Some(q) = s.suggestions.get(&r.id) {
                let ordinary = self.ordinary(r, q);
                self.change(r, q, |c| {
                    if on {
                        for (v, eligible) in c.selected.iter_mut().zip(ordinary) {
                            *v |= eligible;
                        }
                    } else {
                        *c = Choices::default();
                    }
                });
            }
        }
    }
    pub(super) fn request(
        &self,
        s: &Snapshot,
        only: Option<usize>,
        title_only: bool,
    ) -> Vec<ReviewChoice> {
        let rows = only
            .as_ref()
            .map(std::slice::from_ref)
            .unwrap_or(&self.queue);
        rows.iter()
            .filter_map(|&i| {
                let r = &s.inventory.routes[i];
                let q = s.suggestions.get(&r.id)?;
                let mut c = self.choices(r, q);
                if title_only {
                    c.selected[1..].fill(false);
                }
                if !c.selected.contains(&true) {
                    return None;
                }
                let alternate = c.selected[0] && c.alternate;
                let personal = if c.selected[0] && Choices::personal(r, q) {
                    Some((
                        r.title.clone(),
                        if alternate {
                            q.alternate.clone()?
                        } else {
                            q.title.clone()?
                        },
                    ))
                } else {
                    None
                };
                Some(ReviewChoice {
                    id: r.id.clone(),
                    revision: r.revision.clone(),
                    proposal: q.clone(),
                    fields: c.selected,
                    alternate,
                    personal,
                })
            })
            .collect()
    }
}
