use super::{Entry, LibraryIndex, Query, Route, ascent, distance, fold};
use std::collections::{HashMap, HashSet};

pub const ORDERS: [&str; 6] = [
    "Default order",
    "Name",
    "Shortest first",
    "Longest first",
    "Most ascent",
    "Least ascent",
];

pub fn blank(base: &str) -> Query {
    Query {
        base: base.into(),
        search: String::new(),
        sport: String::new(),
        distance: String::new(),
        ascent: String::new(),
        near: false,
        status: String::new(),
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Totals {
    pub count: usize,
    pub km: f64,
    pub meters: f64,
}

impl Totals {
    pub fn add(&mut self, route: &Route) {
        self.count += 1;
        self.km += route.distance;
        self.meters += route.ascent;
    }

    pub fn summary(self, imperial: bool, selected: bool) -> String {
        let label = match (selected, self.count) {
            (true, _) => "selected",
            (_, 1) => "route",
            _ => "routes",
        };
        format!(
            "{} {label}   ·   {}   ·   {} ascent",
            self.count,
            distance(self.km, imperial),
            ascent(self.meters, imperial),
        )
    }
}

pub struct Matches {
    /// Ordered positions in this snapshot, independent of the visible window.
    pub rows: Vec<usize>,
    pub summary: String,
    pub(crate) totals: Totals,
}

fn predicate(q: &Query) -> impl Fn(&Entry, &Route) -> bool {
    let search = fold(&q.search);
    move |entry, route| {
        // Saved thresholds are physical quantities. Rounding is for labels only.
        let distance = match q.distance.as_str() {
            "" => true,
            "lt30" => route.distance < 30.,
            "lt50" => route.distance < 50.,
            "ge50" => route.distance >= 50.,
            _ => false,
        };
        let ascent = match q.ascent.as_str() {
            "" => true,
            "lt500" => route.ascent < 500.,
            "ge500" => route.ascent >= 500.,
            _ => false,
        };
        let status = match q.status.as_str() {
            "" => true,
            "duplicate" => entry.duplicate,
            "suggestion" => entry.suggestion,
            "protected" => entry.protected,
            "unanalyzed" => !entry.analyzed,
            _ => false,
        };
        distance
            && ascent
            && status
            && (!q.near || entry.near)
            && (q.sport.is_empty() || q.sport == route.sport)
            && (search.is_empty() || entry.search.contains(&search))
    }
}

/// Resolve dependencies before dependents, even when stored in reverse order.
/// A saved query may narrow Archive but must never fall back to active routes.
pub(super) fn saved_searches<'a>(
    entries: &[Entry],
    routes: &[Route],
    saved: &HashMap<&'a str, &'a Query>,
    buckets: &mut HashMap<&'a str, Vec<usize>>,
) -> (HashSet<&'a str>, HashSet<&'a str>) {
    let mut archived = HashSet::from(["archive"]);
    let mut requires_home = HashSet::from(["near"]);
    for &id in saved.keys() {
        let mut chain = Vec::new();
        let mut next = id;
        while !buckets.contains_key(next) {
            let Some(&query) = saved.get(next) else { break };
            // Desktop validates the graph before publication. Fail closed if
            // a malformed in-memory snapshot bypasses that validation.
            if chain.len() == saved.len() {
                break;
            }
            chain.push((next, query));
            next = &query.base;
        }
        for (name, query) in chain.into_iter().rev() {
            let test = predicate(query);
            let rows = buckets
                .get(query.base.as_str())
                .into_iter()
                .flatten()
                .copied()
                .filter(|&i| test(&entries[i], &routes[i]))
                .collect();
            if archived.contains(query.base.as_str()) {
                archived.insert(name);
            }
            if query.near || requires_home.contains(query.base.as_str()) {
                requires_home.insert(name);
            }
            buckets.insert(name, rows);
        }
    }
    (archived, requires_home)
}

impl LibraryIndex {
    pub(super) fn filter(&self, query: &Query, sort: usize) -> Matches {
        let routes = &self.snapshot.inventory.routes;
        let members = self
            .shelves
            .iter()
            .find(|s| s.id == query.base)
            .map_or(&[][..], |s| s.members.as_slice());
        let test = predicate(query);
        let mut rows = Vec::with_capacity(members.len());
        let mut totals = Totals::default();
        for &i in members {
            if test(&self.entries[i], &routes[i]) {
                rows.push(i);
                totals.add(&routes[i]);
            }
        }
        if (1..ORDERS.len()).contains(&sort) {
            rows.sort_unstable_by(|&i, &j| {
                let (a, b) = (&routes[i], &routes[j]);
                let order = match sort {
                    1 => self.entries[i].name_key.cmp(&self.entries[j].name_key),
                    2 => a.distance.total_cmp(&b.distance),
                    3 => b.distance.total_cmp(&a.distance),
                    4 => b.ascent.total_cmp(&a.ascent),
                    _ => a.ascent.total_cmp(&b.ascent),
                };
                // Canonical decimal IDs compare numerically by length then bytes.
                order.then_with(|| (a.id.len(), &a.id).cmp(&(b.id.len(), &b.id)))
            });
        }
        let summary = totals.summary(self.snapshot.preferences.imperial, false);
        Matches {
            rows,
            summary,
            totals,
        }
    }
}
