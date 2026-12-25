use super::{LibraryIndex, Matches, Query, query::Totals};
use std::{collections::HashSet, sync::Arc};

/// Each issue owns a fresh identity, including an identical reissue on the
/// same snapshot. Late callbacks retain the old identity until they finish.
struct Request {
    index: Arc<LibraryIndex>,
    query: Query,
    sort: usize,
}

impl Request {
    fn run(self: Arc<Self>) -> Results {
        Results {
            index: self.index.clone(),
            matches: self.index.filter(&self.query, self.sort),
            request: self,
        }
    }
}

pub struct Results {
    pub index: Arc<LibraryIndex>,
    pub matches: Matches,
    request: Arc<Request>,
}

#[derive(Default)]
pub struct Selection {
    latest: Option<Arc<Request>>,
    ids: Arc<HashSet<String>>,
    totals: Totals,
}

impl Selection {
    pub fn ids(&self) -> &Arc<HashSet<String>> {
        &self.ids
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Narrow the existing selection, then intersect with fresh results and rebuild totals.
    pub(crate) fn retain_failed(&mut self, failed: &HashSet<String>) {
        Arc::make_mut(&mut self.ids).retain(|id| failed.contains(id));
        self.totals = Totals::default();
    }

    fn issue(&mut self, index: Arc<LibraryIndex>, query: &Query, sort: usize) -> Arc<Request> {
        if self.latest.as_ref().is_some_and(|r| {
            r.index.snapshot.account != index.snapshot.account || r.query.base != query.base
        }) {
            self.clear();
        }
        let request = Arc::new(Request {
            index,
            query: query.clone(),
            sort,
        });
        self.latest = Some(request.clone());
        request
    }

    pub fn current(&self, results: &Results) -> bool {
        self.latest.as_ref().is_some_and(|latest| {
            Arc::ptr_eq(latest, &results.request) && Arc::ptr_eq(&latest.index, &results.index)
        })
    }

    fn accept(&mut self, results: Results) -> Option<Results> {
        if !self.current(&results) {
            return None;
        }
        if !self.ids.is_empty() {
            // Compare complete membership, including off-screen rows. Never
            // infer identity from the result count or keep a sticky Select all.
            let routes = &results.index.snapshot.inventory.routes;
            let mut retained = HashSet::new();
            let mut totals = Totals::default();
            for &i in &results.matches.rows {
                if self.ids.contains(&routes[i].id) {
                    retained.insert(routes[i].id.clone());
                    totals.add(&routes[i]);
                }
            }
            // An outstanding action holds an Arc to its selection. Preserve its identity
            // on reorder/refresh, but never after narrowing, clearing or reselecting.
            if retained.len() != self.ids.len() {
                self.ids = Arc::new(retained);
            }
            self.totals = totals;
        }
        Some(results)
    }

    pub fn query(&mut self, index: Arc<LibraryIndex>, query: &Query, sort: usize) -> Results {
        let results = self.issue(index, query, sort).run();
        self.accept(results).expect("synchronous query is current")
    }

    pub fn toggle(&mut self, results: &Results, id: &str) -> bool {
        if !self.current(results) {
            return false;
        }
        let routes = &results.index.snapshot.inventory.routes;
        if !results.matches.rows.iter().any(|&i| routes[i].id == id) {
            return false;
        }
        let ids = Arc::make_mut(&mut self.ids);
        if !ids.remove(id) {
            ids.insert(id.into());
        }
        // Recompute instead of accumulating rounding errors on repeated clicks.
        self.totals = Totals::default();
        for &i in &results.matches.rows {
            if ids.contains(&routes[i].id) {
                self.totals.add(&routes[i]);
            }
        }
        true
    }

    pub fn select_all(&mut self, results: &Results, checked: bool) -> bool {
        if !self.current(results) {
            return false;
        }
        if checked {
            let routes = &results.index.snapshot.inventory.routes;
            self.ids = Arc::new(
                results
                    .matches
                    .rows
                    .iter()
                    .map(|&i| routes[i].id.clone())
                    .collect(),
            );
            self.totals = results.matches.totals;
        } else {
            self.ids = Arc::default();
            self.totals = Totals::default();
        }
        true
    }

    /// Never replace a live selection with the submitted scope. Only subtract
    /// clean outcomes, and only from the same copy-on-write selection generation.
    pub(crate) fn finish_run(
        &mut self,
        results: &Results,
        origin: &Arc<HashSet<String>>,
        approved: &std::collections::BTreeSet<String>,
        run: &routesmith_application::Run,
    ) {
        if !self.current(results) || !Arc::ptr_eq(origin, &self.ids) {
            return;
        }
        // A check can finish without a Change. A reviewed route cannot: it
        // needs positive readback evidence, even if a summary says completed.
        let complete = run.source != "Review"
            && matches!(run.status.as_str(), "completed" | "unchanged")
            && run.checked == approved.len()
            && !run.uncertain_request;
        let mut verified = HashSet::new();
        let mut blocked = HashSet::new();
        for change in &run.changes {
            if change.status == "applied" {
                verified.insert(&change.id);
            } else {
                blocked.insert(&change.id);
            }
        }
        let mut remaining = self.ids.as_ref().clone();
        remaining.retain(|id| {
            !approved.contains(id)
                || run.gaps.contains_key(id)
                || blocked.contains(id)
                || (!complete && !verified.contains(id))
        });
        if remaining.len() == self.ids.len() {
            return;
        }
        self.ids = Arc::new(remaining);
        self.totals = Totals::default();
        for &i in &results.matches.rows {
            let route = &results.index.snapshot.inventory.routes[i];
            if self.ids.contains(&route.id) {
                self.totals.add(route);
            }
        }
    }

    pub fn summary(&self, results: &Results) -> String {
        if self.current(results) {
            self.totals
                .summary(results.index.snapshot.preferences.imperial, true)
        } else {
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{blank, tests::fixture};

    #[test]
    fn export_retry_only_keeps_still_matching_failed_routes() {
        use crate::controller::ExportReport;
        let index = Arc::new(LibraryIndex::new(Arc::new(fixture("standard"))));
        for successes in 0..=2 {
            let mut selection = Selection::default();
            let all = selection.query(index.clone(), &blank("all"), 0);
            let ids = ["997", "1000"];
            for id in ids {
                assert!(selection.toggle(&all, id));
            }
            let results = ids
                .into_iter()
                .enumerate()
                .map(|(i, id)| routesmith_application::export::Outcome {
                    id: id.into(),
                    preview: format!("{i}.gpx"),
                    published: if i < successes {
                        Ok(format!("{i}.gpx"))
                    } else {
                        Err("Track unavailable".into())
                    },
                })
                .collect();
            let report = ExportReport::new(results);
            assert_eq!(
                report.summary,
                format!("{successes} exported · {} skipped", 2 - successes)
            );
            assert_eq!(
                report.details().matches("Track unavailable").count(),
                2 - successes
            );
            selection.retain_failed(&report.failed);
            let _ = selection.query(index.clone(), &blank("all"), 0);
            assert_eq!(selection.ids().len(), 2 - successes);
            let mut river = blank("all");
            river.search = "River meadows".into();
            let _ = selection.query(index.clone(), &river, 0);
            selection.retain_failed(&report.failed);
            let _ = selection.query(index.clone(), &blank("all"), 0);
            assert!(!selection.ids().contains("997"));
            assert_eq!(selection.ids().contains("1000"), successes < 2);
        }
    }

    #[test]
    fn maintenance_subtracts_only_verified_routes_from_the_original_selection() {
        use routesmith_application::{Run, mutations::Change};
        let index = Arc::new(LibraryIndex::new(Arc::new(fixture("standard"))));
        let mut selection = Selection::default();
        let data = selection.query(index, &blank("all"), 0);
        let approved = ["1000", "999", "998", "997", "996"]
            .map(str::to_owned)
            .into();
        let change = |id: &str, field: &str, status: &str| Change {
            id: id.into(),
            field: field.into(),
            status: status.into(),
            ..Default::default()
        };
        let mut run = Run {
            source: "Review".into(),
            checked: 5,
            changes: vec![
                change("1000", "title", "applied"),
                change("999", "title", "applied"),
                change("999", "description", "skipped"),
                change("998", "stops", "failed"),
                change("997", "title", "unresolved"),
            ],
            ..Default::default()
        };
        for status in ["stopped", "failed", "unresolved", "completed"] {
            run.status = status.into();
            selection.select_all(&data, true);
            let origin = selection.ids.clone();
            selection.finish_run(&data, &origin, &approved, &run);
            assert_eq!(selection.ids.len(), 8);
            assert!(!selection.ids.contains("1000"));
            for id in ["999", "998", "997", "996", "995"] {
                assert!(selection.ids.contains(id));
            }
            selection.select_all(&data, false);
            selection.select_all(&data, true);
            selection.finish_run(&data, &origin, &approved, &run);
            assert_eq!(selection.ids.len(), 9);
        }
        run.changes.clear();
        run.status = "failed".into();
        let origin = selection.ids.clone();
        selection.finish_run(&data, &origin, &approved, &run);
        assert_eq!(selection.ids.len(), 9);
        for (source, status) in [("Analysis", "unchanged"), ("Full Auto", "completed")] {
            run.source = source.into();
            run.status = status.into();
            selection.select_all(&data, true);
            let origin = selection.ids.clone();
            selection.finish_run(&data, &origin, &approved, &run);
            assert_eq!(selection.ids.len(), 4);
            assert!(
                selection
                    .ids
                    .is_disjoint(&approved.iter().cloned().collect())
            );
        }
        selection.select_all(&data, false);
        let empty = selection.ids.clone();
        selection.finish_run(&data, &empty, &approved, &run);
        assert!(selection.ids.is_empty());
    }

    #[test]
    fn late_pages_are_rejected_after_identical_reissue_reorder_or_snapshot_change() {
        let index = Arc::new(LibraryIndex::new(Arc::new(fixture("standard"))));
        let mut selection = Selection::default();
        let all = blank("all");
        let first = selection.issue(index.clone(), &all, 0);
        let second = selection.issue(index.clone(), &blank("favorites"), 0);
        let third = selection.issue(index.clone(), &all, 0);
        let latest = selection.query(index.clone(), &all, 0);
        assert!(selection.toggle(&latest, "1000"));
        let summary = selection.summary(&latest);
        for request in [third, first, second] {
            assert!(selection.accept(request.run()).is_none());
            assert!(selection.current(&latest));
            assert_eq!(selection.summary(&latest), summary);
        }
        let reordered = selection.query(index, &all, 3);
        assert!(!selection.current(&latest));
        assert!(!selection.select_all(&latest, false));
        assert_eq!(selection.summary(&reordered), summary);
        let mut changed = fixture("standard");
        changed.version = "B".into();
        changed.inventory.routes.reverse();
        changed.preferences.imperial = true;
        let new_index = Arc::new(LibraryIndex::new(Arc::new(changed)));
        let refreshed = selection.query(new_index, &all, 3);
        assert!(selection.current(&refreshed));
        assert!(!selection.toggle(&reordered, "1000"));
        assert!(selection.summary(&reordered).is_empty());
        assert_eq!(selection.ids().len(), 1);
        assert!(selection.ids().contains("1000"));
        assert!(selection.summary(&refreshed).contains(" mi "));
    }

    #[test]
    fn previous_account_and_reopened_session_cannot_restore_the_same_ids() {
        let index = Arc::new(LibraryIndex::new(Arc::new(fixture("standard"))));
        let mut selection = Selection::default();
        let all = blank("all");
        let original = selection.query(index.clone(), &all, 0);
        assert!(selection.select_all(&original, true));
        let delayed = selection.issue(index.clone(), &all, 0);
        let mut foreign = fixture("standard");
        foreign.account = "another".into();
        foreign.version.clone_from(&index.snapshot.version);
        let other = Arc::new(LibraryIndex::new(Arc::new(foreign)));
        let current = selection.query(other.clone(), &all, 0);
        assert!(selection.ids().is_empty());
        assert!(selection.accept(delayed.run()).is_none());
        assert!(!selection.select_all(&original, true));
        assert!(selection.toggle(&current, "1000"));
        let render_ids = selection.ids().clone();
        assert!(selection.toggle(&current, "1000"));
        assert!(render_ids.contains("1000"));
        assert!(selection.ids().is_empty());
        selection.clear();
        let reopened = selection.query(other, &all, 0);
        assert!(selection.current(&reopened));
        assert!(!selection.current(&current));
        assert!(!selection.toggle(&current, "1000"));
    }
}
