//! Strict, transport-independent planner evidence. Positions are existing
//! samples in a segment, inclusive at both ends of a leg. Never ask a routing
//! service to generate a connecting path.
use super::{Point, Route, Stop};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const UNSAFE: &str =
    "The original route cannot be preserved. Refresh its planner and GPX evidence.";
const POSITION: &str = "Choose one unambiguous interior sample on a plain routed leg.";
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Moment {
    Seconds(u64),
    Milliseconds(u64),
}
impl Moment {
    fn millis(&self) -> Result<u64> {
        match self {
            Self::Seconds(n) => n.checked_mul(1000).ok_or_else(|| UNSAFE.into()),
            Self::Milliseconds(n) => Ok(*n),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub segment: usize,
    pub first: usize,
    pub last: usize,
    pub kind: String,
    #[serde(flatten)]
    pub attributes: serde_json::Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Planner {
    pub legs: Vec<Leg>,
    pub timeline: Vec<Vec<Moment>>,
    #[serde(flatten)]
    pub attributes: serde_json::Map<String, Value>,
}

/// Only touched text is sent on a partial update. Inserting a stop instead
/// requires the full planner for the same tour and the complete revised route.
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Patch {
        name: Option<String>,
        description: Option<String>,
    },
    Planner(Planner),
}

fn position(route: &Route, stop: &Stop) -> Result<(usize, usize)> {
    let mut at = None;
    for (segment, points) in route.segments.iter().enumerate() {
        for (index, point) in points.iter().enumerate() {
            if point.lat == stop.lat && point.lon == stop.lon {
                if index == 0 || index + 1 == points.len() || at.is_some() {
                    return Err(POSITION.into());
                }
                at = Some((segment, index));
            }
        }
    }
    at.ok_or_else(|| POSITION.into())
}

pub fn verify_track(route: &Route, export: &[Vec<Point>]) -> Result<()> {
    if route.segments != export
        || export.is_empty()
        || export.iter().any(|segment| {
            segment.len() < 2
                || segment.iter().any(|p| {
                    !(p.lat.abs() <= 90. && p.lon.abs() <= 180.)
                        || p.ele.is_some_and(|e| !e.is_finite())
                })
        })
    {
        return Err(UNSAFE.into());
    }
    Ok(())
}

impl Planner {
    /// Only a fully indexed provider path can be edited. A GPX gap has no
    /// inherent relationship to a planner boundary, so never guess which
    /// side of a gap a flat path index belongs to.
    pub fn from_document(doc: &Value, route: &Route) -> Result<Self> {
        let [samples] = route.segments.as_slice() else {
            return Err(UNSAFE.into());
        };
        let path = doc["path"].as_array().ok_or(UNSAFE)?;
        let raw = doc["segments"].as_array().ok_or(UNSAFE)?;
        if path.len() != raw.len() + 1
            || path.len() != route.stops.len() + 2
            || super::itinerary(doc)? != route.stops
        {
            return Err(UNSAFE.into());
        }
        let mut legs = Vec::new();
        for (i, item) in raw.iter().enumerate() {
            let mut attributes = item.as_object().cloned().ok_or(UNSAFE)?;
            let kind = item["type"].as_str().ok_or(UNSAFE)?;
            let index = |value: &Value| {
                value
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or(UNSAFE)
            };
            let first = index(&item["from"])?;
            let last = index(&item["to"])?;
            if first != index(&path[i]["index"])? || last != index(&path[i + 1]["index"])? {
                return Err(UNSAFE.into());
            }
            for key in ["type", "from", "to"] {
                attributes.remove(key);
            }
            legs.push(Leg {
                segment: 0,
                first,
                last,
                kind: kind.into(),
                attributes,
            });
        }
        let coords = doc
            .pointer("/_embedded/coordinates/items")
            .and_then(Value::as_array)
            .ok_or(UNSAFE)?;
        if coords.len() != samples.len() {
            return Err(UNSAFE.into());
        }
        let mut offsets = Vec::new();
        for (point, sample) in coords.iter().zip(samples) {
            if point["lat"].as_f64() != Some(sample.lat)
                || point["lng"].as_f64() != Some(sample.lon)
                || !point["alt"].is_null() && point["alt"].as_f64() != sample.ele
            {
                return Err(UNSAFE.into());
            }
            // The v007 coordinate contract defines t as milliseconds.
            offsets.push(Moment::Milliseconds(point["t"].as_u64().ok_or(UNSAFE)?));
        }
        let mut attributes = serde_json::Map::new();
        if let Some(timeline) = doc.pointer("/_embedded/timeline") {
            if !timeline["_links"]["next"].is_null() {
                return Err(UNSAFE.into());
            }
            // Text-only readback needs to detect changes, but a journal must
            // not retain embedded profiles, media or provider links.
            use sha2::{Digest, Sha256};
            let mut digest = Sha256::new();
            serde_json::to_writer(&mut digest, timeline).map_err(|_| UNSAFE)?;
            attributes.insert(
                "timeline_sha256".into(),
                format!("{:x}", digest.finalize()).into(),
            );
        }
        let result = Self {
            legs,
            timeline: vec![offsets],
            attributes,
        };
        result.normalized(route)?;
        Ok(result)
    }

    pub fn segments(&self) -> Value {
        Value::Array(
            self.legs
                .iter()
                .map(|leg| {
                    let mut row = Value::Object(leg.attributes.clone());
                    row["type"] = Value::String(leg.kind.clone());
                    row["from"] = Value::from(leg.first);
                    row["to"] = Value::from(leg.last);
                    row
                })
                .collect(),
        )
    }

    fn normalized(&self, route: &Route) -> Result<Vec<Vec<u64>>> {
        if self.timeline.len() != route.segments.len() {
            return Err(UNSAFE.into());
        }
        let mut times = Vec::new();
        let mut legs = self.legs.iter();
        for (segment, samples) in route.segments.iter().enumerate() {
            let values = self.timeline[segment]
                .iter()
                .map(Moment::millis)
                .collect::<Result<Vec<_>>>()?;
            if samples.len() < 2
                || values.len() != samples.len()
                || values.windows(2).any(|p| p[0] > p[1])
            {
                return Err(UNSAFE.into());
            }
            times.push(values);
            let mut first = 0;
            while first + 1 < samples.len() {
                let leg = legs.next().ok_or(UNSAFE)?;
                if leg.segment != segment
                    || leg.first != first
                    || leg.last <= first
                    || leg.last >= samples.len()
                {
                    return Err(UNSAFE.into());
                }
                first = leg.last;
            }
        }
        if legs.next().is_some() {
            return Err(UNSAFE.into());
        }
        Ok(times)
    }

    fn split(&mut self, route: &Route, stop: &Stop) -> Result<()> {
        let (segment, index) = position(route, stop)?;
        let n = self
            .legs
            .iter()
            .position(|leg| leg.segment == segment && leg.first < index && index < leg.last)
            .ok_or(POSITION)?;
        let mut right = self.legs[n].clone();
        if right.kind != "Routed" || !right.attributes.is_empty() {
            return Err(POSITION.into());
        }
        self.legs[n].last = index;
        right.first = index;
        self.legs.insert(n + 1, right);
        Ok(())
    }

    fn join(&mut self, route: &Route, stop: &Stop) -> Result<()> {
        let (segment, index) = position(route, stop)?;
        let n = self
            .legs
            .iter()
            .position(|leg| leg.segment == segment && leg.last == index)
            .ok_or(POSITION)?;
        let left = &self.legs[n];
        let right = self.legs.get(n + 1).ok_or(POSITION)?;
        if right.segment != segment
            || right.first != index
            || left.kind != "Routed"
            || right.kind != "Routed"
            || !left.attributes.is_empty()
            || !right.attributes.is_empty()
        {
            return Err(POSITION.into());
        }
        self.legs[n].last = right.last;
        self.legs.remove(n + 1);
        Ok(())
    }

    pub fn verify(&self, observed: &Self, route: &Route, independent: &[Vec<Point>]) -> Result<()> {
        verify_track(route, independent)?;
        if self.legs != observed.legs
            || self.attributes != observed.attributes
            || self.normalized(route)? != observed.normalized(route)?
        {
            return Err(UNSAFE.into());
        }
        Ok(())
    }
}

fn insertion<'a>(before: &[Stop], after: &'a [Stop]) -> Result<&'a Stop> {
    if after.len() != before.len() + 1 {
        return Err(POSITION.into());
    }
    let index = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let added = &after[index];
    if after[index + 1..] != before[index..]
        || before
            .iter()
            .any(|s| s.lat == added.lat && s.lon == added.lon)
        || added.name.trim().is_empty()
        || added.name.chars().count() > 30
        || added.name.chars().any(char::is_control)
        || added.highlight.as_ref().is_some_and(|id| {
            !super::valid_id(id)
                || before
                    .iter()
                    .any(|stop| stop.highlight.as_ref() == Some(id))
        })
    {
        return Err(POSITION.into());
    }
    Ok(added)
}

/// An inverse join is permitted only with the exact original pre-split
/// checkpoint. A caller cannot turn a generic stop removal into an undo.
pub fn prepare(
    before: &Route,
    desired: &Route,
    source: Option<&Planner>,
    original: Option<&Planner>,
) -> Result<Update> {
    let mut same = before.clone();
    same.title.clone_from(&desired.title);
    same.description.clone_from(&desired.description);
    same.stops.clone_from(&desired.stops);
    if same != *desired
        || before == desired
        || before.revision.is_empty()
        || !super::valid_id(&before.id)
    {
        return Err(UNSAFE.into());
    }
    if before.stops == desired.stops {
        return Ok(Update::Patch {
            name: (before.title != desired.title).then(|| desired.title.clone()),
            description: (before.description != desired.description)
                .then(|| desired.description.clone()),
        });
    }
    let source = source.ok_or(UNSAFE)?;
    source.normalized(before)?;
    let mut target = source.clone();
    if let Some(original) = original {
        let stop = insertion(&desired.stops, &before.stops)?;
        target.join(before, stop)?;
        if target != *original {
            return Err(UNSAFE.into());
        }
    } else {
        let stop = insertion(&before.stops, &desired.stops)?;
        target.split(before, stop)?;
        let mut inverse = target.clone();
        inverse.join(before, stop)?;
        if inverse != *source {
            return Err(UNSAFE.into());
        }
    }
    target.normalized(desired)?;
    Ok(Update::Planner(target))
}

#[cfg(test)]
mod tests;
