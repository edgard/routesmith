//! A flattened coordinate list alone cannot justify joining route segments.
//! Get segment boundaries from a separate GPX export of the same tour.

use super::{
    CHANGED, INCOMPLETE, Point, Reader, Resource, Route, Session, Stop, UNVERIFIED, Value, route,
    url, valid_id,
};
use serde::Deserialize;

pub(super) struct Evidence {
    pub segments: Vec<Vec<Point>>,
    pub stops: Vec<Stop>,
    pub description: Option<String>,
}

#[derive(Deserialize)]
enum Export {
    #[serde(rename = "gpx")]
    Gpx { trk: Vec<Track> },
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
    let Export::Gpx { trk } = Export::deserialize(&mut xml).ok()?;
    // A second document or trailing partial track must not be silently lost.
    xml.is_empty().then_some(trk)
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

fn match_export(items: &[Value], bytes: &[u8]) -> Result<Vec<Vec<Point>>, String> {
    let trk = parse(bytes).ok_or(UNVERIFIED)?;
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
                    || ele.zip(sample.ele).is_some_and(|(a, b)| a != b)
                {
                    return Err(UNVERIFIED.into());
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
    Ok(segments)
}

pub(super) fn detail(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Value>, String> {
    fetch_detail(reader, session, expected, "coordinates")
}

pub(super) fn mutation_detail(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Value>, String> {
    fetch_detail(reader, session, expected, "coordinates,timeline")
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
            let name = item["name"]
                .as_str()
                .or_else(|| item["reference"]["name"].as_str())
                .or_else(|| item["location"]["name"].as_str())
                .unwrap_or_default();
            Ok(Stop {
                name: name.into(),
                lat,
                lon,
                highlight: super::highlights::reference(item)?,
            })
        })
        .collect()
}

fn read(
    reader: &impl Reader,
    session: &Session,
    data: &Value,
    id: &str,
) -> Result<Evidence, String> {
    let stops = itinerary(data)?;
    let mut evidence = Evidence {
        segments: Vec::new(),
        stops,
        description: data["description"].as_str().map(str::to_owned),
    };
    // Locked tracks must not hide a known itinerary or acquire a made-up
    // geometry. A malformed supplied track is still a failed verification.
    if data.pointer("/_embedded/coordinates").is_none() {
        return Ok(evidence);
    }
    let coordinates = data
        .pointer("/_embedded/coordinates/items")
        .and_then(Value::as_array)
        .filter(|points| points.len() >= 2)
        .ok_or(UNVERIFIED)?;
    let endpoint = url(&["v007", "tours", &format!("{id}.gpx")]);
    if let Some(bytes) = reader.get(Resource::Gpx, endpoint, &session.account, &session.token)? {
        evidence.segments = match_export(coordinates, &bytes)?;
    }
    Ok(evidence)
}

pub(super) fn inspect(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Option<Evidence>, String> {
    detail(reader, session, expected)?
        .map(|data| read(reader, session, &data, &expected.id))
        .transpose()
}

pub(super) fn verify(
    reader: &impl Reader,
    session: &Session,
    expected: &Route,
) -> Result<Vec<Vec<Point>>, String> {
    if expected.segments.is_empty() {
        return Err(UNVERIFIED.into());
    }
    let before = detail(reader, session, expected)?.ok_or(UNVERIFIED)?;
    let checked = read(reader, session, &before, &expected.id)?;
    if checked.segments.is_empty() {
        return Err(UNVERIFIED.into());
    }
    // Recheck the detail track as well as the revision after retrieving GPX.
    // Contradictory samples under a reused revision cannot establish a match.
    let after = detail(reader, session, expected)?.ok_or(CHANGED)?;
    if checked.segments != expected.segments
        || before.pointer("/_embedded/coordinates/items")
            != after.pointer("/_embedded/coordinates/items")
    {
        return Err(CHANGED.into());
    }
    Ok(checked.segments)
}
