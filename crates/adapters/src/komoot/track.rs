//! A flattened coordinate list alone cannot justify joining route segments.
//! Get segment boundaries from a separate GPX export of the same tour.

use super::{
    CHANGED, INCOMPLETE, Point, Reader, Resource, Route, Session, Stop, UNVERIFIED, Value, route,
    url, valid_id,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub(super) struct Evidence {
    pub segments: Vec<Vec<Point>>,
    pub elevation_fingerprint: Option<[u8; 32]>,
    pub stops: Option<Vec<Stop>>,
    pub description: Option<String>,
}

impl Evidence {
    fn metadata(data: &Value) -> Self {
        Self {
            segments: Vec::new(),
            elevation_fingerprint: None,
            stops: None,
            description: data["description"].as_str().map(str::to_owned),
        }
    }
}

// Only content errors on an already identified tour are recoverable. Keep
// transport, account, inventory and revision failures on the Result path.
enum Inspection {
    Complete(Evidence),
    Unverified(Evidence),
}

impl Inspection {
    fn strict(self) -> Result<Evidence, String> {
        match self {
            Self::Complete(evidence) => Ok(evidence),
            Self::Unverified(_) => Err(UNVERIFIED.into()),
        }
    }
}

#[derive(Deserialize)]
enum Export {
    #[serde(rename = "gpx")]
    Gpx {
        trk: Vec<Track>,
        #[serde(default)]
        rte: Vec<serde::de::IgnoredAny>,
    },
}

#[derive(Deserialize)]
struct Track {
    trkseg: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    trkpt: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    #[serde(rename = "@lat")]
    lat: f64,
    #[serde(rename = "@lon")]
    lon: f64,
    ele: Option<f64>,
}

fn parse(file: impl std::io::BufRead) -> Option<Vec<Track>> {
    let mut reader = quick_xml::NsReader::from_reader(file);
    reader.config_mut().trim_text(true);
    let mut xml = quick_xml::de::Deserializer::buffering(reader);
    let Export::Gpx { trk, rte } = Export::deserialize(&mut xml).ok()?;
    // One track can have several segments. Never concatenate independent
    // tracks or silently discard parallel route geometry.
    (xml.is_empty() && trk.len() == 1 && rte.is_empty()).then_some(trk)
}

/// Verify Routesmith's newly staged output before making it visible to the
/// rider. Never return local GPX contents as evidence for remote operations.
pub fn matches_output(file: impl std::io::BufRead, expected: &[Vec<Point>]) -> bool {
    let Some(trk) = parse(file) else {
        return false;
    };
    let [track] = trk.as_slice() else {
        return false;
    };
    !expected.is_empty()
        && track.trkseg.len() == expected.len()
        && track.trkseg.iter().zip(expected).all(|(segment, points)| {
            !points.is_empty()
                && segment.trkpt.len() == points.len()
                && segment.trkpt.iter().zip(points).all(|(sample, point)| {
                    sample.lat == point.lat && sample.lon == point.lon && sample.ele == point.ele
                })
        })
}

fn position(value: &Value) -> Result<(f64, f64), String> {
    let lat = value["lat"].as_f64().filter(|v| (-90.0..=90.0).contains(v));
    let lon = value["lng"]
        .as_f64()
        .filter(|v| (-180.0..=180.0).contains(v));
    lat.zip(lon).ok_or_else(|| UNVERIFIED.into())
}

struct MatchedTrack {
    segments: Vec<Vec<Point>>,
    elevation_fingerprint: [u8; 32],
}

fn match_export(items: &[Value], bytes: &[u8]) -> Result<MatchedTrack, String> {
    let trk = parse(bytes).ok_or(UNVERIFIED)?;
    let mut heights = Sha256::new();
    let mut source = items.iter();
    let mut segments = Vec::new();
    for track in trk {
        for segment in track.trkseg {
            let mut points = Vec::new();
            for sample in segment.trkpt {
                let expected = source.next().ok_or(UNVERIFIED)?;
                let (lat, lon) = position(expected)?;
                let ele = match &expected["alt"] {
                    Value::Null => None,
                    altitude => Some(altitude.as_f64().ok_or(UNVERIFIED)?),
                };
                if sample.lat != lat
                    || sample.lon != lon
                    || sample.ele.is_some_and(|e| !e.is_finite())
                {
                    return Err(UNVERIFIED.into());
                }
                // Match every horizontal sample exactly. Keep the planner's
                // height when present, as a PUT must preserve its coordinates.
                // Commit to each source separately so even a change confined
                // to the GPX profile or a missing sample invalidates readback.
                for height in [ele, sample.ele] {
                    heights.update([u8::from(height.is_some())]);
                    heights.update(height.unwrap_or_default().to_be_bytes());
                }
                points.push(Point {
                    lat,
                    lon,
                    ele: ele.or(sample.ele),
                });
            }
            if points.is_empty() {
                return Err(UNVERIFIED.into());
            }
            segments.push(points);
        }
    }
    if source.next().is_some() || segments.is_empty() {
        return Err(UNVERIFIED.into());
    }
    Ok(MatchedTrack {
        segments,
        elevation_fingerprint: heights.finalize().into(),
    })
}

fn detail(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Value>, String> {
    let data = fetch_detail(reader, session, expected, "coordinates")?;
    if let Some(doc) = &data {
        check_coordinates(doc)?;
    }
    Ok(data)
}

pub(super) fn mutation_detail(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Value>, String> {
    let Some(doc) = fetch_detail(
        reader,
        session,
        expected,
        "coordinates,way_types,surfaces,directions,timeline",
    )?
    else {
        return Ok(None);
    };
    // The full document must agree with the route even for a text-only
    // change where a valid planner split is neither required nor attempted.
    check_coordinates(&doc)?;
    let items = doc["_embedded"]["coordinates"]["items"]
        .as_array()
        .ok_or(UNVERIFIED)?;
    let mut samples = expected.segments.iter().flatten();
    for row in items {
        let sample = samples.next().ok_or(UNVERIFIED)?;
        if position(row)? != (sample.lat, sample.lon)
            || !row["alt"].is_null() && Some(row["alt"].as_f64().ok_or(UNVERIFIED)?) != sample.ele
        {
            return Err(UNVERIFIED.into());
        }
    }
    if samples.next().is_some() {
        return Err(UNVERIFIED.into());
    }
    Ok(Some(doc))
}

pub(super) fn complete_page(section: &Value, items: &[Value]) -> Result<(), String> {
    if section
        .get("_links")
        .is_some_and(|links| !links.is_object() || links.get("next").is_some())
        || section.get("page").is_some_and(|page| {
            page["number"] != 0
                || page["totalPages"] != 1
                || page["totalElements"].as_u64() != Some(items.len() as u64)
        })
    {
        return Err(UNVERIFIED.into());
    }
    Ok(())
}

fn check_coordinates(data: &Value) -> Result<(), String> {
    if let Some(section) = data.pointer("/_embedded/coordinates") {
        complete_page(section, section["items"].as_array().ok_or(UNVERIFIED)?)?;
    }
    Ok(())
}

fn fetch_detail(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
    embed: &str,
) -> Result<Option<Value>, String> {
    if !valid_id(&expected.id) || expected.revision.is_empty() {
        return Err(INCOMPLETE.into());
    }
    let mut endpoint = url(&["v007", "tours", &expected.id]);
    endpoint.query_pairs_mut().append_pair("_embedded", embed);
    if embed.split(',').any(|kind| kind == "directions") {
        endpoint.query_pairs_mut().append_pair("directions", "v2");
    }
    let Some(bytes) = reader.get(Resource::Detail, endpoint, &session.account, &session.token)?
    else {
        return Ok(None);
    };
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| INCOMPLETE)?;
    let observed = route(&data, &session.account)?.ok_or(CHANGED)?;
    if observed.id != expected.id
        || observed.revision != expected.revision
        || observed.sport != expected.sport
        || observed.visibility != expected.visibility
        || observed.title != expected.title
        || observed.distance != expected.distance
        || observed.ascent != expected.ascent
        || (!expected.description.is_empty()
            && data.get("description").is_some()
            && expected.description != observed.description)
    {
        return Err(CHANGED.into());
    }
    Ok(Some(data))
}

/// A v007 path includes the two ends of the route. Only points strictly
/// between them are interior stops. Preserve the full path in the planner.
pub fn itinerary(data: &Value) -> Result<Vec<Stop>, String> {
    let Some(path) = data.get("path").filter(|item| !item.is_null()) else {
        return Ok(vec![]);
    };
    let items = path.as_array().ok_or(UNVERIFIED)?;
    if items.len() < 2 {
        return Ok(vec![]);
    }
    items[1..items.len() - 1]
        .iter()
        .map(|item| {
            let (lat, lon) = position(&item["location"])?;
            let highlight = super::highlights::reference(item)?;
            let mut linked_name = None;
            if let Some(id) = &highlight
                && let Some(events) = data
                    .pointer("/_embedded/timeline/_embedded/items")
                    .and_then(Value::as_array)
            {
                let mut matching = events
                    .iter()
                    .filter(|event| event["index"] == item["index"]);
                if let Some(event) = matching.next() {
                    let point = &event["_embedded"]["reference"];
                    if matching.next().is_some()
                        || event["type"] != "highlight"
                        || super::id(&point["id"])? != *id
                        || point["type"] != "highlight_point"
                    {
                        return Err(UNVERIFIED.into());
                    }
                    linked_name = point["base_name"]
                        .as_str()
                        .or_else(|| point["name"].as_str());
                }
            }
            let name = item["name"]
                .as_str()
                .or_else(|| item["reference"]["name"].as_str())
                .or_else(|| item["location"]["name"].as_str())
                .or(linked_name)
                .unwrap_or_default();
            Ok(Stop {
                name: name.into(),
                lat,
                lon,
                highlight,
            })
        })
        .collect()
}

fn read(
    reader: &impl Reader,
    session: &Session,
    data: &Value,
    id: &str,
) -> Result<Inspection, String> {
    let mut evidence = Evidence::metadata(data);
    let Ok(stops) = itinerary(data) else {
        return Ok(Inspection::Unverified(evidence));
    };
    if data["path"].as_array().is_some_and(|path| path.len() >= 2) {
        evidence.stops = Some(stops);
    }
    // Locked tracks must not hide a known itinerary or acquire a made-up
    // geometry. A malformed supplied track is still a failed verification.
    if data.pointer("/_embedded/coordinates").is_none() {
        return Ok(Inspection::Complete(evidence));
    }
    let Some(coordinates) = data
        .pointer("/_embedded/coordinates/items")
        .and_then(Value::as_array)
        .filter(|points| points.len() >= 2 && check_coordinates(data).is_ok())
    else {
        return Ok(Inspection::Unverified(evidence));
    };
    let endpoint = url(&["v007", "tours", &format!("{id}.gpx")]);
    if let Some(bytes) = reader.get(Resource::Gpx, endpoint, &session.account, &session.token)? {
        let Ok(track) = match_export(coordinates, &bytes) else {
            return Ok(Inspection::Unverified(evidence));
        };
        evidence.segments = track.segments;
        evidence.elevation_fingerprint = Some(track.elevation_fingerprint);
    }
    Ok(Inspection::Complete(evidence))
}

fn inspect_once(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Inspection>, String> {
    let Some(mut data) = fetch_detail(reader, session, expected, "coordinates")? else {
        return Ok(None);
    };
    // Linked point labels can live only on the timeline. Request it just
    // for tours using that representation, never by visiting a supplied URL.
    if data.pointer("/_embedded/timeline").is_none()
        && data["path"].as_array().is_some_and(|path| {
            path.iter().any(|row| {
                row["reference"]
                    .as_str()
                    .is_some_and(|v| v.starts_with("hlp:"))
                    && row["name"].is_null()
            })
        })
    {
        if check_coordinates(&data).is_ok()
            && let Some(linked) = fetch_detail(reader, session, expected, "coordinates,timeline")?
        {
            data = linked;
        } else {
            return Ok(Some(Inspection::Unverified(Evidence::metadata(&data))));
        }
    }
    read(reader, session, &data, &expected.id).map(Some)
}

pub(super) fn inspect(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Evidence>, String> {
    inspect_once(reader, session, expected)?
        .map(Inspection::strict)
        .transpose()
}

/// A library refresh may keep metadata without geometry. Retry the whole
/// detail/export pair once so we never splice together different attempts.
pub(super) fn for_library(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Evidence>, String> {
    let mut result = inspect_once(reader, session, expected)?;
    if matches!(result, Some(Inspection::Unverified(_))) {
        result = inspect_once(reader, session, expected)?;
    }
    Ok(result.map(|outcome| match outcome {
        Inspection::Complete(evidence) | Inspection::Unverified(evidence) => evidence,
    }))
}

pub(super) fn verify(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Vec<Vec<Point>>, String> {
    verify_with_document(reader, session, expected, None)
}

pub(super) fn verify_with_document(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
    document: Option<&Value>,
) -> Result<Vec<Vec<Point>>, String> {
    if expected.segments.is_empty() {
        return Err(UNVERIFIED.into());
    }
    let before = detail(reader, session, expected)?.ok_or(UNVERIFIED)?;
    if let Some(document) = document {
        // The displayed route may fill gaps with GPX heights. A PUT must
        // preserve the planner's own values, including null and absent keys.
        let planner = document["_embedded"]["coordinates"]["items"]
            .as_array()
            .ok_or(UNVERIFIED)?;
        let detail = before["_embedded"]["coordinates"]["items"]
            .as_array()
            .ok_or(UNVERIFIED)?;
        let height = |row: &Value| row.get("alt").map(|v| v.as_f64().map(f64::to_bits));
        if !planner.iter().map(height).eq(detail.iter().map(height)) {
            return Err(CHANGED.into());
        }
    }
    let checked = read(reader, session, &before, &expected.id)?.strict()?;
    if checked.segments.is_empty() {
        return Err(UNVERIFIED.into());
    }
    // A coordinate-only reread could miss a concurrent surface, path or
    // instruction edit under a reused revision. Bracket GPX with the same
    // full detail request for mutations. Keep export-only reads lightweight.
    let after = if let Some(original) = document {
        let current = mutation_detail(reader, session, expected)?.ok_or(CHANGED)?;
        if original.get("description") != current.get("description")
            || super::fingerprint::metadata(original)? != super::fingerprint::metadata(&current)?
        {
            return Err(CHANGED.into());
        }
        current
    } else {
        detail(reader, session, expected)?.ok_or(CHANGED)?
    };
    if checked.segments != expected.segments
        || checked.elevation_fingerprint != expected.elevation_fingerprint
        || before.pointer("/_embedded/coordinates/items")
            != after.pointer("/_embedded/coordinates/items")
    {
        return Err(CHANGED.into());
    }
    Ok(checked.segments)
}
