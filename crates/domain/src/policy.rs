use crate::{
    Route,
    library::{Organization, fold},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub keeper: String,
    pub copy: String,
}

fn coordinate(n: f64) -> u64 {
    if n == 0.0 { 0 } else { n.to_bits() }
}

/// Compare complete ordered segments. Elevation is independent evidence, never
/// a proxy for geographic identity. This is discovery, not deletion authority.
pub fn exact_pairs(routes: &[Route], org: &Organization) -> Vec<Pair> {
    let mut groups = BTreeMap::new();
    for r in routes {
        let sport = fold(&r.sport);
        if matches!(sport.as_str(), "" | "unknown" | "other" | "unspecified")
            || r.segments.is_empty()
            || r.segments.iter().any(|s| {
                s.len() < 2
                    || s.iter()
                        .any(|p| !(p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0))
            })
        {
            continue;
        }
        let segments: Vec<Vec<_>> = r
            .segments
            .iter()
            .map(|s| {
                s.iter()
                    .map(|p| (coordinate(p.lat), coordinate(p.lon)))
                    .collect()
            })
            .collect();
        groups
            .entry((sport, segments))
            .or_insert_with(Vec::new)
            .push(r);
    }
    let active = |r: &Route| !org.assignments.get(&r.id).is_some_and(|a| a.archived);
    let mut result = Vec::new();
    for mut group in groups.into_values().filter(|g| g.len() > 1) {
        let ids: BTreeSet<_> = group
            .iter()
            .filter_map(|r| r.id.parse::<u64>().ok())
            .collect();
        if ids.len() != group.len() || ids.contains(&0) {
            continue;
        }
        group.sort_by_key(|r| std::cmp::Reverse(r.id.parse::<u64>().unwrap()));
        let keeper = group[0];
        if active(keeper) {
            for copy in &group[1..] {
                if active(copy) {
                    result.push(Pair {
                        keeper: keeper.id.clone(),
                        copy: copy.id.clone(),
                    })
                }
            }
        }
    }
    result
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Ownership {
    Rider,
    Managed,
    Manual,
    Restored,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Title {
    pub value: String,
    pub owner: Ownership,
    pub track: String,
}
impl Title {
    pub fn observed(previous: Option<&Self>, value: String, track: String) -> Self {
        let owner = match previous {
            Some(p) if p.track == track && p.value != value => Ownership::Manual,
            Some(p) if p.track == track => p.owner.clone(),
            _ => Ownership::Rider,
        };
        Self {
            value,
            owner,
            track,
        }
    }
    pub fn eligible(&self, auto: bool) -> bool {
        match self.owner {
            Ownership::Rider => !auto || self.value.trim().is_empty(),
            Ownership::Managed => true,
            Ownership::Manual | Ownership::Restored => false,
        }
    }
}

/// A verified predecessor may release a name. The caller must re-evaluate
/// after each verified operation, never treating a proposed rename as proof.
pub fn available_names<'a>(
    all: &[Route],
    requested: &'a BTreeMap<String, String>,
) -> Vec<&'a String> {
    let mut owners: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for r in all {
        owners.entry(fold(&r.title)).or_default().push(&r.id);
    }
    for title in requested.values() {
        *counts.entry(fold(title)).or_insert(0) += 1;
    }
    requested
        .iter()
        .filter_map(|(id, t)| {
            let key = fold(t);
            (!key.is_empty()
                && counts[&key] == 1
                && t.chars().count() <= 50
                && all.iter().any(|r| r.id == *id && r.title != *t)
                && owners
                    .get(&key)
                    .is_none_or(|o| o.iter().all(|owner| owner == id)))
            .then_some(id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;
    fn ride(id: &str) -> Route {
        Route {
            id: id.into(),
            sport: "Gravel".into(),
            segments: vec![vec![
                Point {
                    lat: -10.,
                    lon: 12.,
                    ele: None,
                },
                Point {
                    lat: 30.,
                    lon: 10.,
                    ele: Some(9.),
                },
            ]],
            ..Default::default()
        }
    }
    #[test]
    fn exact_tracks_only() {
        let a = ride("2");
        for mode in 0..6 {
            let mut b = ride("10");
            match mode {
                0 => b.segments[0].reverse(),
                1 => b.segments[0][0].lon += 1e-10,
                2 => b.segments.push(b.segments[0].clone()),
                3 => b.sport = "Unknown".into(),
                4 => b.segments.clear(),
                _ => b.sport = "Hiking".into(),
            }
            assert!(exact_pairs(&[a.clone(), b], &Organization::default()).is_empty());
        }
        let mut org = Organization::default();
        let routes = [a, ride("30"), ride("9")];
        let pairs = exact_pairs(&routes, &org);
        assert!(pairs.len() == 2 && pairs.iter().all(|p| p.keeper == "30"));
        org.assignments.entry("9".into()).or_default().archived = true;
        assert_eq!(exact_pairs(&routes, &org).len(), 1);
        org.assignments.entry("30".into()).or_default().archived = true;
        assert!(exact_pairs(&routes, &org).is_empty());
    }
    #[test]
    fn protections_survive_observations() {
        let mut a = Title::observed(None, "Local name".into(), "a".into());
        assert!(!a.eligible(true) && a.eligible(false));
        a.owner = Ownership::Managed;
        assert!(a.eligible(true));
        let b = Title::observed(Some(&a), "".into(), "a".into());
        assert!(!b.eligible(false) && !b.eligible(true));
        a.owner = Ownership::Restored;
        assert!(!Title::observed(Some(&a), a.value.clone(), "a".into()).eligible(false));
        assert!(Title::observed(Some(&a), a.value.clone(), "b".into()).eligible(false));
    }
    #[test]
    fn chains_wait_and_cycles_stay_blocked() {
        let mut routes = [ride("1"), ride("2"), ride("3")];
        for (r, t) in routes.iter_mut().zip(["A", "B", "C"]) {
            r.title = t.into()
        }
        let mut requested = BTreeMap::from([("1".into(), "B".into()), ("2".into(), "A".into())]);
        assert!(available_names(&routes, &requested).is_empty());
        requested.insert("2".into(), "C".into());
        assert!(available_names(&routes, &requested).is_empty());
        requested.insert("2".into(), "D".into());
        assert_eq!(available_names(&routes, &requested), vec!["2"]);
        routes[1].title = "D".into();
        assert_eq!(available_names(&routes, &requested), vec!["1"]);
    }
}
