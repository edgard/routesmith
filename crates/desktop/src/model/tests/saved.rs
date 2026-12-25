use super::*;
use routesmith_domain::{
    library::{Assignment, Collection},
    policy::Pair,
};

fn saved(id: &str, query: Query) -> Collection {
    Collection {
        id: id.into(),
        name: id.into(),
        kind: Kind::Smart,
        query: Some(query),
    }
}

#[test]
fn old_gravel_scopes_still_filter_without_a_builtin_shelf() {
    let mut s = fixture("standard");
    s.organization
        .collections
        .push(saved("short-rides", blank("gravel")));
    let index = LibraryIndex::new(Arc::new(s));
    assert!(!index.shelves.iter().any(|s| s.id == "gravel"));
    assert_eq!(ids(&index, &blank("short-rides"), 0), ["997", "993"]);
}

#[test]
fn restored_gravel_scope_excludes_archive_and_fifty_km() {
    use routesmith_application::backup;
    let mut s = snapshot((1..=4).map(route).collect());
    s.inventory.routes[0].distance = 49.999;
    s.inventory.routes[1].distance = 50.;
    s.inventory.routes[2].sport = "Road".into();
    s.organization.assignments.insert(
        "4".into(),
        Assignment {
            archived: true,
            ..Default::default()
        },
    );
    s.organization
        .collections
        .push(saved("short-rides", blank("gravel")));
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.json");
    backup::save(&s.account, &s.organization, &s.inventory.routes, &path).unwrap();
    s.organization = backup::preview(&s.account, &Default::default(), &s.inventory.routes, &path)
        .unwrap()
        .0;
    let index = LibraryIndex::new(Arc::new(s));
    assert!(!index.shelves.iter().any(|s| s.id == "gravel"));
    assert_eq!(ids(&index, &blank("short-rides"), 0), ["1"]);
    assert_eq!(ids(&index, &blank("archive"), 0), ["4"]);
}

#[test]
fn moving_home_rebuilds_polar_membership_in_both_units() {
    let mut r = route(1);
    r.segments = vec![vec![
        Point {
            lat: 89.8,
            ..point(150.)
        },
        Point {
            lat: 89.8,
            ..point(151.)
        },
    ]];
    let live = Query {
        near: true,
        ..blank("all")
    };
    for imperial in [false, true] {
        let mut previous = None;
        for (lat, expected) in [(0., vec![]), (89.8, vec!["1"]), (0., vec![])] {
            let mut s = snapshot(vec![r.clone()]);
            s.organization
                .collections
                .push(saved("nearby", live.clone()));
            s.preferences.imperial = imperial;
            s.preferences.home = Some(Home {
                name: "Home".into(),
                lat,
                lon: 0.,
                radius: 50,
            });
            let index = LibraryIndex::with_previous(Arc::new(s), previous.as_ref());
            for query in [&blank("near"), &live, &blank("nearby")] {
                assert_eq!(ids(&index, query, 0), expected);
            }
            previous = Some(index);
        }
    }
}

#[test]
fn reversed_home_chains_keep_their_dependencies() {
    for configured in [false, true] {
        let mut s = snapshot(vec![route(1)]);
        if !configured {
            s.preferences.home = None;
        }
        s.organization.collections = vec![
            saved("inner", blank("middle")),
            saved("middle", blank("outer")),
            saved(
                "outer",
                Query {
                    near: true,
                    ..blank("all")
                },
            ),
            saved("plain", blank("all")),
        ];
        let index = LibraryIndex::new(Arc::new(s));
        assert!(!index.shelf("plain").requires_home);
        for id in ["inner", "middle", "outer"] {
            assert!(index.shelf(id).requires_home);
            assert_eq!(index.shelf(id).count, usize::from(configured));
        }
    }
}

fn organized(member: &str) -> Snapshot {
    let mut s = snapshot((1..=3).map(route).collect());
    s.organization.collections = vec![
        saved(
            "local",
            Query {
                near: true,
                ..blank("short")
            },
        ),
        saved(
            "short",
            Query {
                distance: "lt50".into(),
                ..blank("f")
            },
        ),
        saved(
            "tagged",
            Query {
                search: "Krakow".into(),
                ..blank("t")
            },
        ),
        Collection {
            id: "f".into(),
            name: "Łąki".into(),
            kind: Kind::Folder,
            query: None,
        },
        Collection {
            id: "t".into(),
            name: "Góry".into(),
            kind: Kind::Tag,
            query: None,
        },
    ];
    s.organization.assignments.insert(
        member.into(),
        Assignment {
            folder: Some("f".into()),
            tags: ["t".into()].into(),
            ..Default::default()
        },
    );
    s.organization.validate().unwrap();
    s
}

#[test]
fn polish_names_and_combining_marks_are_folded_in_scope() {
    let mut s = organized("1");
    let rides = &mut s.inventory.routes;
    rides[0].title = "Niepołomice".into();
    rides[1].title = "Niepołomice".into();
    rides[1].place = "Łódź".into();
    rides[2].place = "Gdańsk".into();
    let index = LibraryIndex::new(Arc::new(s));
    assert_eq!(index.search("all", " niePOLOMICE ").rows, [0, 1]);
    assert_eq!(index.search("f", "Niepolomice").rows, [0]);
    assert_eq!(index.search("all", "LODZ").rows, [1]);
    assert_eq!(index.search("all", "GDAŃSK").rows, [2]);
    assert_eq!(index.search("all", "laki").rows, [0]);
    assert_eq!(index.search("all", "gory").rows, [0]);
}

#[test]
fn moving_folder_and_tag_rebuilds_saved_memberships_at_equal_counts() {
    let before = Arc::new(LibraryIndex::new(Arc::new(organized("1"))));
    let mut s = organized("2");
    s.organization.collections[3].name = "New".into();
    s.preferences.imperial = true;
    let after = Arc::new(LibraryIndex::new(Arc::new(s)));
    for id in ["local", "short", "tagged"] {
        assert_eq!(before.shelf(id).group, Group::Smart);
        assert_eq!(before.shelf(id).count, 1);
        assert_eq!(after.shelf(id).count, 1);
        let mut selection = Selection::default();
        let old = selection.query(before.clone(), &blank(id), 0);
        assert_eq!(old.matches.rows, [0]);
        assert!(selection.select_all(&old, true));
        let new = selection.query(after.clone(), &blank(id), 0);
        assert_eq!(new.matches.rows, [1]);
        assert!(selection.ids().is_empty());
        assert!(!selection.toggle(&new, "1"));
    }
    assert!(after.search("all", "laki").rows.is_empty());
    assert_eq!(after.search("all", "new").rows, [1]);
    let mut far = organized("1");
    far.preferences.home.as_mut().unwrap().lon = 15.;
    assert_eq!(LibraryIndex::new(Arc::new(far)).shelf("local").count, 0);
    let mut long = organized("1");
    long.inventory.routes[0].distance = 51.;
    assert_eq!(LibraryIndex::new(Arc::new(long)).shelf("local").count, 0);
}

#[test]
fn nested_archive_queries_and_both_duplicate_endpoints_follow_id_swaps() {
    for (archived, expected) in [("1", ["3", "4"]), ("2", ["3", "4"]), ("4", ["1", "2"])] {
        let mut s = snapshot((1..=4).map(route).collect());
        s.organization.collections = vec![
            saved("recent", blank("old")),
            saved(
                "old",
                Query {
                    sport: "Gravel".into(),
                    ..blank("archive")
                },
            ),
            saved(
                "copies",
                Query {
                    status: "duplicate".into(),
                    ..blank("all")
                },
            ),
            saved(
                "backlog",
                Query {
                    status: "suggestion".into(),
                    ..blank("all")
                },
            ),
        ];
        s.organization.assignments.insert(
            archived.into(),
            Assignment {
                favorite: true,
                archived: true,
                ..Default::default()
            },
        );
        s.organization.validate().unwrap();
        s.pairs = [("1", "2"), ("3", "4"), ("1", "6")]
            .map(|(a, b)| Pair {
                keeper: a.into(),
                copy: b.into(),
            })
            .into();
        s.suggestions.insert(archived.into(), Default::default());
        s.suggestions.insert("3".into(), Default::default());
        let index = LibraryIndex::new(Arc::new(s));
        assert_eq!(index.shelf("all").count, 3);
        assert_eq!(index.shelf("favorites").count, 0);
        assert_eq!(ids(&index, &blank("copies"), 0), expected);
        assert_eq!(ids(&index, &blank("backlog"), 0), ["3"]);
        assert!(!index.shelf("copies").archived);
        for id in ["archive", "old", "recent"] {
            assert!(index.shelf(id).archived);
            assert_eq!(ids(&index, &blank(id), 0), [archived]);
            assert!(index.search(id, "absent").rows.is_empty());
            for status in ["duplicate", "suggestion"] {
                let query = Query {
                    status: status.into(),
                    ..blank(id)
                };
                assert!(index.filter(&query, 0).rows.is_empty());
            }
        }
    }
}

#[test]
fn invalid_smart_references_do_not_expand_to_all_routes() {
    let mut s = snapshot(vec![route(1)]);
    s.organization.collections = vec![
        saved("a", blank("b")),
        saved("b", blank("a")),
        saved("lost", blank("missing")),
    ];
    assert!(s.organization.validate().is_err());
    let index = LibraryIndex::new(Arc::new(s));
    for id in ["a", "b", "lost", "missing"] {
        assert!(index.search(id, "").rows.is_empty());
    }
}
