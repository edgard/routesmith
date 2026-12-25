use crate::Route;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn fold(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == 'ł' { 'l' } else { c })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub folder: Option<String>,
    pub tags: BTreeSet<String>,
    pub favorite: bool,
    pub archived: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub base: String,
    pub search: String,
    pub sport: String,
    pub distance: String,
    pub ascent: String,
    pub near: bool,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    Tag,
    Smart,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub query: Option<Query>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organization {
    pub collections: Vec<Collection>,
    pub assignments: BTreeMap<String, Assignment>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Edit {
    #[serde(skip)]
    CreateAndAssign {
        name: String,
        kind: Kind,
        ids: Vec<String>,
    },
    Create {
        name: String,
        kind: Kind,
        query: Option<Query>,
    },
    Change {
        id: String,
        name: String,
        query: Option<Query>,
    },
    Delete {
        id: String,
    },
    Favorite {
        id: String,
        value: bool,
    },
    Move {
        ids: Vec<String>,
        folder: Option<String>,
    },
    Tag {
        ids: Vec<String>,
        tag: String,
        add: bool,
    },
    /// Absence means leave each route's current membership untouched.
    #[serde(skip)]
    Tags {
        ids: Vec<String>,
        changes: BTreeMap<String, bool>,
    },
    Archive {
        ids: Vec<String>,
        value: bool,
    },
}

const ROOTS: [&str; 6] = ["all", "favorites", "archive", "near", "gravel", "unfiled"];

fn valid_route_id(id: &str) -> bool {
    id.parse::<u64>()
        .is_ok_and(|n| n != 0 && n.to_string() == id)
}

impl Organization {
    pub fn validate(&self) -> Result<(), String> {
        let mut names = BTreeSet::new();
        let mut ids = BTreeMap::new();
        for c in &self.collections {
            if c.id.len() > 80
                || c.id.is_empty()
                || !c.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || ROOTS.contains(&c.id.as_str())
                || ids.insert(c.id.as_str(), c).is_some()
            {
                return Err("Invalid or repeated collection ID.".into());
            }
            let name = fold(&c.name);
            if name.is_empty()
                || c.name.chars().count() > 80
                || c.name.chars().any(char::is_control)
                || [
                    "all routes",
                    "favorites",
                    "archive",
                    "near home",
                    "gravel under 50 km",
                    "no folder",
                ]
                .contains(&name.as_str())
                || !names.insert(name)
            {
                return Err("Use a unique collection name between 1 and 80 characters.".into());
            }
            if (c.kind == Kind::Smart) != c.query.is_some() {
                return Err("Only smart folders can have a saved query.".into());
            }
        }
        let mut checked = BTreeSet::new();
        for c in &self.collections {
            let mut path = BTreeSet::new();
            let mut current = c;
            while let Some(q) = &current.query {
                if checked.contains(&current.id) {
                    break;
                }
                if !path.insert(&current.id) {
                    return Err("Smart folders cannot refer back to themselves.".into());
                }
                if !["", "lt30", "lt50", "ge50"].contains(&q.distance.as_str())
                    || !["", "lt500", "ge500"].contains(&q.ascent.as_str())
                    || !["", "suggestion", "protected", "duplicate", "unanalyzed"]
                        .contains(&q.status.as_str())
                    || q.search.len() > 4096
                    || q.sport.len() > 128
                {
                    return Err("Unsupported smart folder criteria.".into());
                }
                if ROOTS.contains(&q.base.as_str()) {
                    break;
                }
                current = ids
                    .get(q.base.as_str())
                    .ok_or_else(|| format!("{} references a missing collection.", current.name))?;
            }
            checked.extend(path);
        }
        for (id, a) in &self.assignments {
            if !valid_route_id(id)
                || a.folder
                    .as_ref()
                    .is_some_and(|id| !ids.get(id.as_str()).is_some_and(|c| c.kind == Kind::Folder))
                || a.tags
                    .iter()
                    .any(|id| !ids.get(id.as_str()).is_some_and(|c| c.kind == Kind::Tag))
            {
                return Err("A route has an invalid folder, tag or ID.".into());
            }
        }
        Ok(())
    }

    /// Build a complete candidate before replacing the account record.
    pub fn edited(&self, edit: Edit, routes: &[Route], new_id: String) -> Result<Self, String> {
        let mut next = self.clone();
        let edit = match edit {
            Edit::CreateAndAssign { name, kind, ids } => {
                let action = match kind {
                    Kind::Folder => Edit::Move {
                        ids,
                        folder: Some(new_id.clone()),
                    },
                    Kind::Tag => Edit::Tag {
                        ids,
                        tag: new_id.clone(),
                        add: true,
                    },
                    Kind::Smart => return Err("Smart folders use filters.".into()),
                };
                next.collections.push(Collection {
                    id: new_id.clone(),
                    name: name.trim().into(),
                    kind,
                    query: None,
                });
                action
            }
            other => other,
        };
        if let Edit::Tags { ids, changes } = &edit {
            let tags: BTreeSet<_> = self
                .collections
                .iter()
                .filter(|c| c.kind == Kind::Tag)
                .map(|c| &c.id)
                .collect();
            if changes.is_empty()
                || ids.is_empty()
                || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
                || changes.keys().any(|key| !tags.contains(key))
            {
                return Err(
                    "The tags or selection changed. Review the current routes and tags.".into(),
                );
            }
        }
        let changes = match &edit {
            Edit::Favorite { id, .. } => std::slice::from_ref(id),
            Edit::Move { ids, .. }
            | Edit::Tag { ids, .. }
            | Edit::Tags { ids, .. }
            | Edit::Archive { ids, .. } => ids.as_slice(),
            _ => &[],
        };
        if !changes.is_empty() {
            let active: BTreeSet<_> = routes.iter().map(|r| &r.id).collect();
            for id in changes {
                if !active.contains(id) {
                    return Err(
                        "The selection changed. Refresh and select the routes again.".into(),
                    );
                }
                let a = next.assignments.entry(id.clone()).or_default();
                match &edit {
                    Edit::Favorite { value, .. } => a.favorite = *value,
                    Edit::Move { folder, .. } => a.folder = folder.clone(),
                    Edit::Tag { tag, add, .. } => {
                        if *add {
                            a.tags.insert(tag.clone());
                        } else {
                            a.tags.remove(tag);
                        }
                    }
                    Edit::Tags { changes, .. } => {
                        for (tag, add) in changes {
                            if *add {
                                a.tags.insert(tag.clone());
                            } else {
                                a.tags.remove(tag);
                            }
                        }
                    }
                    Edit::Archive { value, .. } => a.archived = *value,
                    _ => unreachable!(),
                }
            }
        } else {
            match edit {
                Edit::Create { name, kind, query } => next.collections.push(Collection {
                    id: new_id,
                    name: name.trim().into(),
                    kind,
                    query,
                }),
                Edit::Change { id, name, query } => {
                    let c = next
                        .collections
                        .iter_mut()
                        .find(|c| c.id == id)
                        .ok_or("Choose a user collection.")?;
                    c.name = name.trim().into();
                    c.query = query;
                }
                Edit::Delete { id } => {
                    let blockers = next
                        .collections
                        .iter()
                        .filter(|c| c.query.as_ref().is_some_and(|q| q.base == id))
                        .map(|c| c.name.as_str())
                        .collect::<Vec<_>>();
                    if !blockers.is_empty() {
                        return Err(format!(
                            "Edit or remove these smart folders first:\n• {}",
                            blockers.join("\n• ")
                        ));
                    }
                    let n = next.collections.len();
                    next.collections.retain(|c| c.id != id);
                    if n == next.collections.len() {
                        return Err("Built-in or unavailable collection.".into());
                    }
                    for a in next.assignments.values_mut() {
                        if a.folder.as_ref() == Some(&id) {
                            a.folder = None
                        }
                        a.tags.remove(&id);
                    }
                }
                _ => return Err("Select at least one route.".into()),
            }
        }
        next.validate()?;
        Ok(next)
    }

    pub fn replacing(&self, source: &Self, routes: &[Route]) -> Result<Self, String> {
        source.validate()?;
        let mut next = Organization {
            collections: source.collections.clone(),
            ..Default::default()
        };
        let has = |id: &str, kind: Kind| {
            source
                .collections
                .iter()
                .any(|c| c.kind == kind && c.id == id)
        };
        for r in routes {
            let a = source.assignments.get(&r.id).cloned().unwrap_or_else(|| {
                let mut a = self.assignments.get(&r.id).cloned().unwrap_or_default();
                a.folder = a.folder.filter(|id| has(id, Kind::Folder));
                a.tags.retain(|id| has(id, Kind::Tag));
                a
            });
            next.assignments.insert(r.id.clone(), a);
        }
        next.validate()?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route(id: &str) -> Route {
        Route {
            id: id.into(),
            ..Default::default()
        }
    }
    fn folder() -> Organization {
        Organization::default()
            .edited(
                Edit::Create {
                    name: "Łódź".into(),
                    kind: Kind::Folder,
                    query: None,
                },
                &[],
                "x".into(),
            )
            .unwrap()
    }
    #[test]
    fn edits_are_atomic() {
        let src = folder();
        assert_eq!(fold("ŁÓDŹ"), "lodz");
        assert!(
            src.edited(
                Edit::Create {
                    name: "Lodz".into(),
                    kind: Kind::Tag,
                    query: None
                },
                &[],
                "y".into()
            )
            .is_err()
        );
        let inventory = [route("7")];
        assert!(
            src.edited(
                Edit::Move {
                    ids: vec!["7".into(), "9".into()],
                    folder: Some("x".into())
                },
                &inventory,
                String::new()
            )
            .is_err()
        );
        for ids in [vec![], vec!["7".into(), "9".into()]] {
            let edit = Edit::CreateAndAssign {
                name: "Weekend".into(),
                kind: Kind::Folder,
                ids,
            };
            assert!(src.edited(edit, &inventory, "new".into()).is_err());
        }
        assert_eq!(src.collections.len(), 1);
        assert!(src.assignments.is_empty());
        let mut a = src
            .edited(
                Edit::Move {
                    ids: vec!["7".into()],
                    folder: Some("x".into()),
                },
                &inventory,
                String::new(),
            )
            .unwrap();
        a.assignments.get_mut("7").unwrap().archived = true;
        let b = a
            .edited(Edit::Delete { id: "x".into() }, &inventory, String::new())
            .unwrap();
        assert!(b.assignments["7"].folder.is_none() && b.assignments["7"].archived);
        assert!(
            a.edited(Edit::Delete { id: "all".into() }, &inventory, String::new())
                .is_err()
        );
    }
    #[test]
    fn replacement_retains_newer_flags() {
        let mut a = folder();
        a.assignments.insert(
            "9".into(),
            Assignment {
                folder: Some("x".into()),
                favorite: true,
                archived: true,
                ..Default::default()
            },
        );
        let b = a
            .replacing(&Organization::default(), &[route("9")])
            .unwrap();
        assert!(
            b.assignments["9"].folder.is_none()
                && b.assignments["9"].favorite
                && b.assignments["9"].archived
        );
        assert_eq!(a.replacing(&folder(), &[route("9")]).unwrap(), a);
    }
    #[test]
    fn saved_scope_cannot_cycle_or_disappear() {
        let q = Query {
            base: "x".into(),
            search: "".into(),
            sport: "".into(),
            distance: "".into(),
            ascent: "".into(),
            near: false,
            status: "".into(),
        };
        let a = folder()
            .edited(
                Edit::Create {
                    name: "Mine".into(),
                    kind: Kind::Smart,
                    query: Some(q.clone()),
                },
                &[],
                "s".into(),
            )
            .unwrap();
        let mut linked = a.clone();
        for (id, name, base) in [("t", "Second", "x"), ("u", "Indirect", "s")] {
            linked.collections.push(Collection {
                id: id.into(),
                name: name.into(),
                kind: Kind::Smart,
                query: Some(Query {
                    base: base.into(),
                    ..q.clone()
                }),
            });
        }
        linked.assignments.insert(
            "1".into(),
            Assignment {
                folder: Some("x".into()),
                ..Default::default()
            },
        );
        let before = linked.clone();
        let reason = linked
            .edited(
                Edit::Delete { id: "x".into() },
                &[route("1")],
                String::new(),
            )
            .unwrap_err();
        assert_eq!(
            reason,
            "Edit or remove these smart folders first:\n• Mine\n• Second"
        );
        assert_eq!(linked, before);
        assert!(
            a.edited(
                Edit::Change {
                    id: "s".into(),
                    name: "Other".into(),
                    query: Some(Query {
                        base: "s".into(),
                        ..q
                    })
                },
                &[],
                String::new()
            )
            .is_err()
        );
    }
}
