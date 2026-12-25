//! A replacement is narrower than a fetched tour. Only project a complete,
//! previously observed HAL shape. Unknown fields might be client-owned.
use super::{Evidence, Planner, Result, Route, Stop, UNVERIFIED, Value, json, planner};
use crate::komoot::{self, track};
use std::collections::BTreeSet;

const SECTIONS: [&str; 4] = ["coordinates", "way_types", "surfaces", "directions"];
const NON_EDITABLE: [&str; 7] = [
    "changed_at",
    "map_image",
    "map_image_preview",
    "vector_map_image",
    "vector_map_image_preview",
    "potential_route_update",
    "_links",
];
const FIELDS: &[&str] = &[
    "id",
    "description",
    "type",
    "name",
    "status",
    "date",
    "sport",
    "source",
    "routing_version",
    "constitution",
    "query",
    "duration",
    "distance",
    "elevation_up",
    "elevation_down",
    "kcal_active",
    "kcal_resting",
    "start_point",
    "summary",
    "difficulty",
    "tour_information",
    "path",
    "segments",
    "_embedded",
];
const INCOMPLETE: &str =
    "The complete planner and timeline could not be verified. No stop change can be sent.";
const UNSUPPORTED: &str = "This waypoint or Highlight cannot be preserved. Leave stops unchecked.";

// Surface and way-type intervals refer to adjacent stretches of the source
// track. Gaps and empty resources are valid. Instructions can share a sample.
fn validate_annotations(name: &str, items: &[Value], samples: usize) -> Result<()> {
    let index = |v: &Value| {
        v.as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < samples)
            .ok_or(INCOMPLETE)
    };
    let mut last = 0;
    for row in items {
        let label = match name {
            "surfaces" | "way_types" => {
                let from = index(&row["from"])?;
                let to = index(&row["to"])?;
                if from < last || from >= to {
                    return Err(INCOMPLETE.into());
                }
                last = to;
                &row["element"]
            }
            "directions" => {
                index(&row["index"])?;
                &row["type"]
            }
            _ => return Err(INCOMPLETE.into()),
        };
        if label.as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(INCOMPLETE.into());
        }
    }
    Ok(())
}

fn project(doc: &Value, route: &Route, account: &str) -> Result<Value> {
    let source = doc.as_object().ok_or(INCOMPLETE)?;
    let embedded = doc["_embedded"].as_object().ok_or(INCOMPLETE)?;
    if doc
        .get("potential_route_update")
        .is_some_and(|update| update != false)
    {
        return Err("Komoot reports a possible route update. Check the route in Komoot before adding stops.".into());
    }
    if source
        .keys()
        .any(|k| !FIELDS.contains(&k.as_str()) && !NON_EDITABLE.contains(&k.as_str()))
    {
        return Err(
            "The route has additional Komoot fields that a stop edit might overwrite.".into(),
        );
    }
    if embedded.len() != SECTIONS.len() + 2 || !embedded.contains_key("timeline") {
        return Err("Komoot returned an incomplete or unsupported set of planner sections.".into());
    }
    if komoot::id(&doc["_embedded"]["creator"]["username"])? != account
        || !doc["id"].is_u64()
        || doc
            .get("description")
            .is_some_and(|v| !v.is_null() && !v.is_string())
        || route.sport == "Unknown"
        || route.visibility == "Unknown"
    {
        return Err(INCOMPLETE.into());
    }
    let mut observed = komoot::route(doc, account)?.ok_or(INCOMPLETE)?;
    observed.segments.clone_from(&route.segments);
    observed.elevation_fingerprint = route.elevation_fingerprint;
    observed.stops = komoot::itinerary(doc)?;
    if observed != *route {
        return Err("Komoot's route details differ from the library. Refresh and retry.".into());
    }
    let mut body = Value::Object(
        source
            .iter()
            .filter(|(k, _)| FIELDS.contains(&k.as_str()) && k.as_str() != "_embedded")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    let samples = doc["_embedded"]["coordinates"]["items"]
        .as_array()
        .ok_or(INCOMPLETE)?
        .len();
    for name in SECTIONS {
        let section = embedded.get(name).ok_or(INCOMPLETE)?;
        let items = section["items"].as_array().ok_or(INCOMPLETE)?;
        track::complete_page(section, items)?;
        // Planner::from_document checks each coordinate against the route.
        if name != "coordinates" {
            validate_annotations(name, items, samples).map_err(
                |_| "Komoot's route directions or surface intervals do not match the track.",
            )?;
        }
        // A navigation link is not part of this replacement.
        if section.as_object().is_none_or(|o| {
            o.keys()
                .any(|k| !matches!(k.as_str(), "items" | "page" | "_links"))
        }) {
            return Err(INCOMPLETE.into());
        }
        let mut section = section.as_object().ok_or(INCOMPLETE)?.clone();
        section.remove("_links");
        body["_embedded"][name] = Value::Object(section);
    }
    Ok(body)
}

// Associate every visit with its exact path row. Ignore no hidden visit,
// private annotation, duplicated reference or contradictory Highlight ID.
fn verify_timeline(doc: &Value) -> Result<()> {
    let timeline = &doc["_embedded"]["timeline"];
    let rows = doc["path"].as_array().ok_or(INCOMPLETE)?;
    let events = timeline["_embedded"]["items"]
        .as_array()
        .ok_or(INCOMPLETE)?;
    let coordinates = doc["_embedded"]["coordinates"]["items"]
        .as_array()
        .ok_or(INCOMPLETE)?;
    track::complete_page(timeline, events)?;
    if timeline.get("page").is_none()
        || rows.len() != events.len()
        || coordinates.first().is_none_or(|point| point["t"] != 0)
    {
        return Err(INCOMPLETE.into());
    }
    let mut used = BTreeSet::new();
    for (row, event) in rows.iter().zip(events) {
        let index = row["index"]
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .ok_or(INCOMPLETE)?;
        let point = coordinates.get(index).ok_or(INCOMPLETE)?;
        let visit = &event["_embedded"]["reference"];
        if event["index"] != row["index"]
            || !visit.is_object()
            || row.get("end_index").is_some()
            || ["lat", "lng"]
                .iter()
                .any(|k| row["location"][*k].as_f64() != point[*k].as_f64())
        {
            return Err(UNSUPPORTED.into());
        }
        let reference = row
            .get("reference")
            .map(|v| v.as_str().ok_or(UNSUPPORTED))
            .transpose()?;
        if let Some(value) = reference
            && (!used.insert(value)
                || row["referenceKey"] != value.split(':').next().unwrap_or_default())
        {
            return Err(UNSUPPORTED.into());
        }
        match reference.and_then(|s| s.split_once(':')) {
            Some(("hlp", id)) if komoot::valid_id(id) => {
                let name = visit["base_name"]
                    .as_str()
                    .or_else(|| visit["name"].as_str())
                    .ok_or(UNSUPPORTED)?;
                if event["type"] != "highlight"
                    || visit["type"] != "highlight_point"
                    || komoot::id(&visit["id"])? != id
                    || name.trim().is_empty()
                    || !komoot::highlights::same_visit(&visit["mid_point"], point)
                    || row.get("name").is_some_and(|v| v != name)
                    || ["flagged", "poor_quality"]
                        .iter()
                        .any(|k| visit.get(k).is_some_and(|v| v != false))
                {
                    return Err(UNSUPPORTED.into());
                }
            }
            _ => {
                if reference.is_some_and(|s| !s.strip_prefix("cnw:").is_some_and(komoot::valid_id))
                    || (reference.is_none() && row.get("referenceKey").is_some())
                    || event["type"] != "point"
                    || ["lat", "lng"]
                        .iter()
                        .any(|k| visit["location"][*k].as_f64() != point[*k].as_f64())
                    || ["name", "description", "category"]
                        .iter()
                        .any(|k| visit[*k] != row[*k])
                {
                    return Err(UNSUPPORTED.into());
                }
            }
        }
    }
    Ok(())
}

// The timeline has been checked against the exact submitted path. Persist
// a digest of every editable field except the separately verified text. This
// includes both endpoints, linked references, the coordinate times and all
// directions and surface intervals. Do not retain creator/profile documents.
fn bind(mut planner: Planner, body: &Value) -> Result<Planner> {
    planner.attributes.clear();
    planner.attributes.insert(
        "editable_sha256".into(),
        json!(komoot::fingerprint::editable(body)?),
    );
    Ok(planner)
}

pub(super) fn capture(doc: &Value, route: &Route, account: &str) -> Result<Planner> {
    let body = project(doc, route, account)?;
    let planner = Planner::from_document(doc, route)?;
    verify_timeline(doc).map_err(|reason| {
        if reason == INCOMPLETE {
            "Komoot's timeline could not be matched to the complete route path.".to_owned()
        } else {
            reason
        }
    })?;
    bind(planner, &body)
}

fn waypoint(stop: &Stop, index: usize, points: &[Value], retained: &[Value]) -> Result<Value> {
    let point = points.get(index).ok_or(UNVERIFIED)?;
    if point["lat"].as_f64() != Some(stop.lat) || point["lng"].as_f64() != Some(stop.lon) {
        return Err(UNSUPPORTED.into());
    }
    let mut row = json!({"index":index,"location":{"lat":point["lat"],"lng":point["lng"]}});
    if let Some(ele) = point.get("alt") {
        row["location"]["alt"] = ele.clone();
    }
    if let Some(id) = &stop.highlight {
        row["reference"] = json!(format!("hlp:{id}"));
        row["referenceKey"] = json!("hlp");
    } else {
        let key = (1..=retained.len() + 1)
            .map(|i| format!("cnw:{i}"))
            .find(|key| !retained.iter().any(|item| item["reference"] == *key))
            .ok_or(UNSUPPORTED)?;
        row["name"] = json!(stop.name);
        row["reference"] = json!(key);
        row["referenceKey"] = json!("cnw");
        row["category"] = json!(27); // Komoot's generic Info marker.
    }
    Ok(row)
}

pub(super) fn replacement(
    account: &str,
    before: &Evidence,
    desired: &Route,
    inverse: Option<&Planner>,
) -> Result<(Value, Planner)> {
    let mut body = project(&before.document, &before.route, account)?;
    let source = capture(&before.document, &before.route, account)?;
    if before.planner.as_ref() != Some(&source) {
        return Err(INCOMPLETE.into());
    }
    // The leg algorithm compares unmodified metadata. The protected path
    // digest necessarily changes on insertion. Check its inverse separately
    // against the original checkpoint after rebuilding the actual body.
    let leg_checkpoint = inverse.map(|plan| Planner {
        attributes: source.attributes.clone(),
        ..plan.clone()
    });
    let planner::Update::Planner(target) = planner::prepare(
        &before.route,
        desired,
        Some(&source),
        leg_checkpoint.as_ref(),
    )?
    else {
        return Err(UNVERIFIED.into());
    };
    let mut path = body["path"].as_array().ok_or(INCOMPLETE)?.clone();
    let points = body["_embedded"]["coordinates"]["items"]
        .as_array()
        .ok_or(INCOMPLETE)?;
    // A planner PUT can round integer milliseconds down through floating
    // point seconds. Keep the original timestamps intact or decline the PUT.
    // A text-only PATCH never serializes the track.
    for point in points {
        let ms = point["t"].as_u64().ok_or(INCOMPLETE)?;
        if ms >= 1 << 53 || (ms as f64 / 1000.0 * 1000.0) as u64 != ms {
            return Err(
                "Saving stops could change the route timing. Leave stops unchecked.".into(),
            );
        }
    }
    let changed = before
        .route
        .stops
        .iter()
        .zip(&desired.stops)
        .take_while(|(a, b)| a == b)
        .count();
    let slot = changed + 1;
    if inverse.is_some() {
        let removed = path.remove(slot);
        if removed
            != waypoint(
                &before.route.stops[changed],
                source.legs[changed].last,
                points,
                &path,
            )?
        {
            return Err(UNSUPPORTED.into());
        }
    } else {
        let row = waypoint(
            &desired.stops[changed],
            target.legs[changed].last,
            points,
            &path,
        )?;
        path.insert(slot, row);
    }
    body["path"] = Value::Array(path);
    body["segments"] = target.segments();
    if desired.title != before.route.title {
        body["name"] = json!(desired.title);
    }
    if desired.description != before.route.description {
        body["description"] = json!(desired.description);
    }
    let expected = bind(target, &body)?;
    if inverse.is_some_and(|original| original != &expected) {
        return Err(UNSUPPORTED.into());
    }
    Ok((body, expected))
}
