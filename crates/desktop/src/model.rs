//! Library data derived once per snapshot on the engine worker. The UI only
//! holds positions in this snapshot and borrows the rows it needs to display.
mod query;
mod selection;
#[cfg(test)]
mod tests;
mod thumbnails;

pub use query::{Matches, ORDERS, blank};
use routesmith_application::Snapshot;
pub use routesmith_domain::library::Query;
use routesmith_domain::{
    Route,
    library::{Kind, fold},
};
pub use selection::{Results, Selection};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};
pub use thumbnails::Thumbnail;

pub struct LibraryIndex {
    pub snapshot: Arc<Snapshot>,
    pub geo: crate::geo::Geo,
    pub shelves: Vec<Shelf>,
    pub sports: Vec<String>,
    entries: Vec<Entry>,
    namesakes: std::sync::OnceLock<Vec<bool>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Library,
    Smart,
    Folder,
    Tag,
}

pub struct Shelf {
    pub id: String,
    pub label: String,
    pub group: Group,
    pub count: usize,
    pub archived: bool,
    pub requires_home: bool,
    members: Vec<usize>,
}

struct Entry {
    search: String,
    name_key: String,
    subtitle: String,
    favorite: bool,
    near: bool,
    duplicate: bool,
    suggestion: bool,
    protected: bool,
    analyzed: bool,
    tag: String,
    distance: String,
    ascent: String,
    trace: Thumbnail,
    profile: Thumbnail,
}

pub struct Row<'a> {
    pub route: &'a Route,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub favorite: bool,
    pub tag: &'a str,
    pub distance: &'a str,
    pub ascent: &'a str,
    pub trace: &'a Thumbnail,
    pub profile: &'a Thumbnail,
}

impl LibraryIndex {
    #[cfg(test)]
    pub fn new(snapshot: Arc<Snapshot>) -> Self {
        Self::with_previous(snapshot, None)
    }

    pub fn with_previous(snapshot: Arc<Snapshot>, previous: Option<&Self>) -> Self {
        let org = &snapshot.organization;
        let prefs = &snapshot.preferences;
        let mut sections = vec![
            ("all", "All routes", Group::Library),
            ("favorites", "Favorites", Group::Library),
            ("archive", "Archive", Group::Library),
            ("near", "Near home", Group::Smart),
            ("unfiled", "No folder", Group::Smart),
        ];
        for (kind, group) in [
            (Kind::Smart, Group::Smart),
            (Kind::Folder, Group::Folder),
            (Kind::Tag, Group::Tag),
        ] {
            for c in org.collections.iter().filter(|c| c.kind == kind) {
                sections.push((&c.id, &c.name, group));
            }
        }
        let saved = org
            .collections
            .iter()
            .filter_map(|c| Some((c.id.as_str(), c.query.as_ref()?)))
            .collect::<HashMap<_, _>>();
        // Older saved searches can still be scoped to the retired gravel shortcut.
        let needs_gravel = saved.values().any(|q| q.base == "gravel");
        let labels: HashMap<_, _> = sections.iter().map(|&(id, name, _)| (id, name)).collect();
        let mut buckets: HashMap<&str, Vec<usize>> = HashMap::new();
        let analyzed = snapshot.analyzed.iter().collect::<HashSet<_>>();
        let mut active = HashMap::new();
        let mut sports = BTreeSet::new();
        let mut entries = Vec::with_capacity(snapshot.inventory.routes.len());
        for (i, route) in snapshot.inventory.routes.iter().enumerate() {
            let assignment = org.assignments.get(&route.id);
            let archived = assignment.is_some_and(|a| a.archived);
            let favorite = assignment.is_some_and(|a| a.favorite);
            let folder = assignment.and_then(|a| a.folder.as_deref());
            let tags = assignment.into_iter().flat_map(|a| &a.tags);
            let near = prefs
                .home
                .as_ref()
                .is_some_and(|home| thumbnails::near_home(route, home));
            if !route.sport.is_empty() {
                sports.insert(route.sport.as_str());
            }
            if archived {
                buckets.entry("archive").or_default().push(i);
            } else {
                active.insert(&route.id, i);
                buckets.entry("all").or_default().push(i);
                if favorite {
                    buckets.entry("favorites").or_default().push(i);
                }
                if needs_gravel && route.distance < 50. && fold(&route.sport).contains("gravel") {
                    buckets.entry("gravel").or_default().push(i);
                }
                if near {
                    buckets.entry("near").or_default().push(i);
                }
                buckets
                    .entry(folder.unwrap_or("unfiled"))
                    .or_default()
                    .push(i);
                for id in tags.clone() {
                    buckets.entry(id).or_default().push(i);
                }
            }

            let mut fields = vec![route.title.as_str(), route.place.as_str()];
            if let Some(name) = folder.and_then(|id| labels.get(id)) {
                fields.push(name);
            }
            let names = tags
                .filter_map(|id| labels.get(id.as_str()).copied())
                .collect::<Vec<_>>();
            fields.extend(&names);
            let tag = match names.as_slice() {
                [] => String::new(),
                [name] => (*name).to_owned(),
                [first, more @ ..] => format!("{first} +{}", more.len()),
            };
            let (trace, profile) = thumbnails::paths(route);
            // A protected title can still have independent description/stop
            // proposals. Analysis and exact copies are separate dimensions.
            let proposal = snapshot.suggestions.get(&route.id).filter(|_| !archived);
            let protected =
                proposal.is_some_and(|s| s.protection.as_ref().is_some_and(|p| !p.is_empty()));
            let suggestion = proposal.is_some_and(|s| {
                !protected
                    || [&s.title, &s.description, &s.stop]
                        .into_iter()
                        .any(|value| value.as_ref().is_some_and(|v| !v.is_empty()))
            });
            entries.push(Entry {
                search: fold(&fields.join(" ")),
                name_key: fold(&route.title),
                analyzed: analyzed.contains(&route.id),
                near,
                protected,
                suggestion,
                duplicate: false,
                subtitle: [route.sport.as_str(), route.place.as_str()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                favorite,
                tag,
                distance: distance(route.distance, prefs.imperial),
                ascent: ascent(route.ascent, prefs.imperial),
                trace,
                profile,
            });
        }
        for pair in &snapshot.pairs {
            if let (Some(&a), Some(&b)) = (active.get(&pair.keeper), active.get(&pair.copy)) {
                entries[a].duplicate = true;
                entries[b].duplicate = true;
            }
        }
        let (archived, requires_home) =
            query::saved_searches(&entries, &snapshot.inventory.routes, &saved, &mut buckets);
        let shelves = sections
            .into_iter()
            .map(|(id, label, group)| {
                let members = buckets.remove(id).unwrap_or_default();
                Shelf {
                    id: id.into(),
                    label: label.into(),
                    group,
                    count: members.len(),
                    archived: archived.contains(id),
                    requires_home: requires_home.contains(id),
                    members,
                }
            })
            .collect();
        let sports = sports.into_iter().map(str::to_owned).collect();
        #[cfg(feature = "window-check")]
        crate::library::benchmark::phase("index");
        let geo = crate::geo::Geo::new(snapshot.clone(), previous.map(|index| &index.geo));
        #[cfg(feature = "window-check")]
        crate::library::benchmark::phase("geometry");
        Self {
            geo,
            snapshot,
            shelves,
            sports,
            entries,
            namesakes: Default::default(),
        }
    }

    pub fn shelf(&self, id: &str) -> &Shelf {
        self.shelves
            .iter()
            .find(|s| s.id == id)
            .unwrap_or(&self.shelves[0])
    }

    #[cfg(test)]
    fn search(&self, base: &str, search: &str) -> Matches {
        self.filter(
            &Query {
                search: search.into(),
                ..blank(base)
            },
            0,
        )
    }

    /// Facts for the details dialog can overlap. A protected title does not
    /// exclude an independent suggestion or an exact duplicate.
    pub fn review_status(&self, i: usize) -> String {
        let entry = &self.entries[i];
        let mut labels = Vec::new();
        if entry.protected {
            labels.push("Protected title");
        }
        if entry.suggestion {
            labels.push("Suggestion available");
        }
        if entry.duplicate {
            labels.push("Exact copy pair");
        }
        if !entry.analyzed {
            labels.push("Not analyzed");
        }
        if labels.is_empty() {
            labels.push("Analyzed");
        }
        labels.join(" · ")
    }

    pub(crate) fn decision_title(&self, i: usize) -> String {
        let route = &self.snapshot.inventory.routes[i];
        if route.title.trim().is_empty() {
            format!("Route {}", route.id)
        } else if self.namesakes.get_or_init(|| {
            // Compute once per snapshot, only when a decision needs titles.
            let mut names = HashMap::new();
            let mut repeated = vec![false; self.entries.len()];
            for (i, entry) in self.entries.iter().enumerate() {
                if let Some(first) = names.insert(&entry.name_key, i) {
                    repeated[first] = true;
                    repeated[i] = true;
                }
            }
            repeated
        })[i]
        {
            format!("{} · Route {}", route.title, route.id)
        } else {
            route.title.clone()
        }
    }

    pub fn row(&self, i: usize) -> Row<'_> {
        let entry = &self.entries[i];
        let route = &self.snapshot.inventory.routes[i];
        Row {
            route,
            title: if route.title.is_empty() {
                "Untitled route"
            } else {
                &route.title
            },
            subtitle: &entry.subtitle,
            favorite: entry.favorite,
            tag: &entry.tag,
            distance: &entry.distance,
            ascent: &entry.ascent,
            trace: &entry.trace,
            profile: &entry.profile,
        }
    }
}

pub(crate) fn distance(km: f64, imperial: bool) -> String {
    if imperial {
        format!("{:.1} mi", km / 1.609344)
    } else {
        format!("{km:.1} km")
    }
}

pub(crate) fn ascent(meters: f64, imperial: bool) -> String {
    let (value, units) = if imperial {
        (meters / 0.3048, "ft")
    } else {
        (meters, "m")
    };
    let mut digits = value.round().to_string();
    for i in (1..digits.len()).rev().skip(2).step_by(3) {
        digits.insert(i, ',');
    }
    format!("{digits} {units}")
}
