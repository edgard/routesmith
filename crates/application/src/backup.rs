//! Account-local, untrusted organization documents. The caller supplies the
//! verified inventory and commits a preview only after checking it is current.
use routesmith_adapters::store::create_private_output;
use routesmith_domain::Route;
use routesmith_domain::library::{Assignment, Collection, Kind, Organization};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

const FORMAT: &str = "routesmith.desktop.organization";
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const INVALID: &str = "Choose a valid Routesmith Desktop organization backup.";
const INVENTORY: &str = "Refresh the complete Komoot library before continuing.";
const TOO_LARGE: &str = "Organization backups can be up to 64 MiB.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    account: String,
    collections: Vec<Collection>,
    // Include default assignments. A route with no assignments at backup time
    // must remain distinguishable from a route added after the backup.
    routes: Vec<(String, Assignment)>,
}

fn valid_id(id: &str) -> bool {
    id.parse::<u64>()
        .is_ok_and(|n| n > 0 && n.to_string() == id)
}

fn inventory<'a>(
    account: &str,
    org: &Organization,
    routes: &'a [Route],
) -> Result<BTreeSet<&'a str>, String> {
    org.validate()?;
    let ids: BTreeSet<_> = routes.iter().map(|r| r.id.as_str()).collect();
    if !valid_id(account) || ids.len() != routes.len() || ids.iter().any(|id| !valid_id(id)) {
        return Err(INVENTORY.into());
    }
    Ok(ids)
}

pub fn save(
    account: &str,
    org: &Organization,
    routes: &[Route],
    path: &Path,
) -> Result<(), String> {
    let ids = inventory(account, org, routes)?;
    let document = Document {
        format: FORMAT.into(),
        version: 1,
        account: account.into(),
        collections: org.collections.clone(),
        routes: ids
            .into_iter()
            .map(|id| {
                (
                    id.to_owned(),
                    org.assignments.get(id).cloned().unwrap_or_default(),
                )
            })
            .collect(),
    };
    let bytes = serde_json::to_vec(&document).map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(TOO_LARGE.into());
    }
    let mut file = create_private_output(path)?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "The backup could not be completed. Choose another location and retry.".into())
}

fn read(account: &str, path: &Path) -> Result<Organization, String> {
    if !path.symlink_metadata().is_ok_and(|info| info.is_file()) {
        return Err(INVALID.into());
    }
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| INVALID)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(TOO_LARGE.into());
    }
    let doc: Document = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    if doc.format != FORMAT || doc.version != 1 {
        return Err(
            "Unsupported backup format. Select a desktop organization backup in version 1.".into(),
        );
    }
    if doc.account != account {
        return Err(
            "This backup belongs to a different Komoot account. Choose a matching backup.".into(),
        );
    }
    let mut assignments = BTreeMap::new();
    for (id, value) in doc.routes {
        if assignments.insert(id, value).is_some() {
            return Err("The backup assigns the same route twice. Choose another file.".into());
        }
    }
    Ok(Organization {
        collections: doc.collections,
        assignments,
    })
}

pub fn preview(
    account: &str,
    org: &Organization,
    routes: &[Route],
    path: &Path,
) -> Result<(Organization, String), String> {
    let ids = inventory(account, org, routes)?;
    let source = read(account, path)?;
    let next = org.replacing(&source, routes)?;
    let count = |kind| next.collections.iter().filter(|c| c.kind == kind).count();
    let mut missing = vec![];
    for id in source.assignments.keys() {
        if !ids.contains(id.as_str()) {
            missing.push(id.as_str());
        }
    }
    let matched = source.assignments.len() - missing.len();
    let unaffected = routes.len() - matched;
    let mut entering = vec![];
    let mut leaving = vec![];
    let mut archived = 0;
    for route in routes {
        let before = org.assignments.get(&route.id).is_some_and(|a| a.archived);
        let after = next.assignments[&route.id].archived;
        archived += usize::from(after);
        if before != after {
            let item = format!(
                "{} ({})",
                route.title.replace(char::is_control, " "),
                route.id
            );
            if after {
                entering.push(item)
            } else {
                leaving.push(item)
            }
        }
    }
    let mut lines = vec![
        format!(
            "Replace local organization for account {account} with {} folders, {} tags and {} smart folders.",
            count(Kind::Folder),
            count(Kind::Tag),
            count(Kind::Smart)
        ),
        format!(
            "{matched} matching routes · {unaffected} outside this backup · {} missing",
            missing.len()
        ),
    ];
    if !missing.is_empty() {
        lines.push(format!("Skipping missing IDs {}", missing.join(", ")));
    }
    if unaffected > 0 {
        lines.push("Routes outside the backup keep favorite and Archive status. Only assignments to surviving folders and tags remain.".into());
    }
    if !entering.is_empty() {
        lines.push(format!("Move to Archive — {}", entering.join(", ")));
    }
    if !leaving.is_empty() {
        lines.push(format!("Restore to active — {}", leaving.join(", ")));
    }
    lines.push(format!("{} active · {archived} excluded. Future Full Auto runs, including scheduled runs, can edit active routes and permanently remove exact copies with permission. No run starts now.",routes.len()-archived));
    Ok((next, lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::fs;
    use tempfile::tempdir;
    fn routes() -> Vec<Route> {
        ["11", "22", "33"]
            .into_iter()
            .map(|id| Route {
                id: id.into(),
                title: format!("Private {id}"),
                description: "Keep this personal".into(),
                ..Default::default()
            })
            .collect()
    }
    fn org() -> Organization {
        serde_json::from_value(json!({
            "collections":[{"id":"f","kind":"folder","name":"Weekends"},{"id":"t","kind":"tag","name":"Easy"}],
            "assignments":{
                "11":{"archived":true,"favorite":false,"folder":"f","tags":[]},
                "33":{"archived":false,"favorite":true,"folder":null,"tags":["t"]}
            }
        })).unwrap()
    }
    #[test]
    fn exclusive_organization_only_and_explicit_empty_assignments() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("backup.json");
        save("900", &org(), &routes(), &path).unwrap();
        let data = fs::read_to_string(&path).unwrap();
        assert!(!data.contains("Private") && !data.contains("personal"));
        assert!(save("900", &Organization::default(), &routes(), &path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), data);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
        }
        let mut current = org();
        current.assignments.entry("22".into()).or_default().favorite = true;
        let (after, _) = preview("900", &current, &routes(), &path).unwrap();
        assert_eq!(after.assignments["22"], Assignment::default());
    }

    #[test]
    fn preview_shows_both_archive_changes_even_with_unchanged_total() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("backup.json");
        let mut backup_routes = routes();
        backup_routes[2].id = "44".into();
        save("900", &org(), &backup_routes, &path).unwrap();
        let mut current = org();
        current.assignments.get_mut("11").unwrap().archived = false;
        current.assignments.entry("22".into()).or_default().archived = true;
        current.collections.push(Collection {
            id: "extra".into(),
            kind: Kind::Folder,
            name: "Expired".into(),
            query: None,
        });
        current.assignments.get_mut("33").unwrap().folder = Some("extra".into());
        let before = current.clone();
        let (after, message) = preview("900", &current, &routes(), &path).unwrap();
        assert_eq!(current, before);
        assert!(after.assignments["33"].favorite);
        assert!(after.assignments["33"].tags.contains("t"));
        assert_eq!(after.assignments["33"].folder, None);
        for term in [
            "account 900",
            "2 matching",
            "1 outside",
            "missing IDs 44",
            "Private 11 (11)",
            "Private 22 (22)",
            "2 active",
            "1 excluded",
            "scheduled",
            "permanently",
        ] {
            assert!(message.contains(term), "{message}");
        }
    }

    #[test]
    fn invalid_documents_cannot_replace_or_reveal_an_account() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("backup.json");
        save("900", &org(), &routes(), &path).unwrap();
        assert!(preview("901", &org(), &routes(), &path).is_err());
        let mut dup = routes();
        dup[0].id = "22".into();
        assert!(preview("900", &org(), &dup, &path).is_err());
        let source: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for case in 0..6 {
            let mut value = source.clone();
            match case {
                0 => value["version"] = json!(2),
                1 => value["schedule"] = json!(true),
                2 => value["routes"][0][1]["folder"] = json!("missing"),
                3 => value["routes"][0][0] = json!("22"),
                4 => {
                    value["collections"][0] = json!({"id":"f","name":"Bad","kind":"smart","query":{"base":"f","sport":"","status":"","near":false,"distance":"","ascent":"","search":""}})
                }
                _ => value = json!("broken"),
            }
            fs::write(&path, value.to_string()).unwrap();
            assert!(preview("900", &org(), &routes(), &path).is_err());
        }
    }
}
