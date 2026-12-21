use super::{
    BTreeMap, BTreeSet, Fit, Kind, Place, Point, Result, Route, SAMPLES, UNAVAILABLE, Value, cell,
    evidence, geometry, named, title_words, valid_id,
};
use std::fmt::Write;

const LIMITS: [usize; 4] = [120, 36, 128, 32];

// Cover up to six sections by distance with unordered, outward-rounded search boxes.
// Split at track gaps and fall back to the existing lookup for unbounded areas.
fn boxes(r: &Route) -> BTreeSet<(i32, i32, i32, i32)> {
    let legs = || r.segments.iter().flat_map(|s| s.windows(2));
    let total: f64 = legs().map(|w| evidence::metres(&w[0], &w[1])).sum();
    let mut boxes = BTreeSet::new();
    if total <= 0. || r.segments.len() > SAMPLES {
        return boxes;
    }
    // Each segment break can split one section into two boxes.
    let sections = SAMPLES + 1 - r.segments.len();
    let mut distance = 0.;
    for segment in &r.segments {
        let mut section = 0;
        let mut bounds: Option<(i32, i32, i32, i32)> = None;
        for (i, p) in segment.iter().enumerate() {
            if i > 0 {
                distance += evidence::metres(&segment[i - 1], p);
            }
            let next = ((distance * sections as f64 / total) as usize).min(sections - 1);
            if next != section
                && let Some(b) = bounds.take()
            {
                boxes.insert(b);
            }
            section = next;
            let (y, x) = cell(p);
            let (s, w, n, e) = bounds.get_or_insert((y, x, y, x));
            *s = (*s).min(y);
            *w = (*w).min(x);
            *n = (*n).max(y);
            *e = (*e).max(x);
        }
        boxes.extend(bounds);
    }
    // Keep bounded sections even if another crosses the date line or spans too much area.
    boxes.retain(|(s, w, n, e)| (n - s + 1) * (e - w + 1) <= 12 * 16 && n - s < 24 && e - w < 32);
    boxes
}

pub(super) fn append(r: &Route, out: &mut String) {
    let boxes = boxes(r);
    if boxes.is_empty() {
        return;
    }
    let [villages, sites, ways, relations] = LIMITS;
    let mut nodes = String::new();
    let mut history = String::new();
    let mut water = String::new();
    for (s, w, n, e) in boxes {
        let b = format!(
            "({:.2},{:.2},{:.2},{:.2})",
            s as f64 / 50.,
            w as f64 / 50.,
            (n + 1) as f64 / 50.,
            (e + 1) as f64 / 50.
        );
        write!(
            nodes,
            r#"node["place"~"^(town|village|hamlet)$"]["name"]["wikidata"]{b};"#
        )
        .unwrap();
        write!(history,concat!(
            r#"wr["historic"~"^(castle|fort|monastery|abbey|palace)$"]["name"]["wikidata"]{0};"#,
            r#"wr["amenity"="monastery"]["name"]["wikidata"]{0};"#
        ), b).unwrap();
        write!(water, r#"way["waterway"~"^(river|canal)$"]["name"]{b};"#).unwrap();
    }
    write!(out, "({nodes});out body {villages};out count;").unwrap();
    write!(out, "({history});out geom {sites};out count;").unwrap();
    write!(
        out,
        "({water})->.water;.water out geom {ways};.water out count;"
    )
    .unwrap();
    write!(
        out,
        r#"rel(bw.water)["waterway"~"^(river|canal)$"]["name"];out body {relations};out count;"#
    )
    .unwrap();
}

// The normal six samples are followed by separately capped groups for title evidence.
// None of these candidates carries a stop position.
pub(super) fn split<'a>(
    r: &Route,
    elements: &'a [Value],
) -> Result<(&'a [Value], Vec<&'a [Value]>)> {
    let mut groups = Vec::new();
    if r.distance < super::SHORT_KM {
        return Ok((elements, groups));
    }
    let counts = elements
        .iter()
        .enumerate()
        .filter(|(_, v)| v["type"] == "count")
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if counts.len() <= LIMITS.len() {
        return Ok((elements, groups));
    }
    let start = counts.len() - LIMITS.len();
    let cells = super::nearby_cells(r).len();
    if start != cells {
        if counts.len() > cells {
            return Err(UNAVAILABLE.into());
        }
        return Ok((elements, groups));
    }
    let mut first = counts[start - 1] + 1;
    let core = &elements[..first];
    for (&end, limit) in counts[start..].iter().zip(LIMITS) {
        if end - first > limit {
            return Err(UNAVAILABLE.into());
        }
        groups.push(&elements[first..end]);
        first = end + 1;
    }
    if first != elements.len() {
        return Err(UNAVAILABLE.into());
    }
    Ok((core, groups))
}

pub(super) fn extend<'a>(
    r: &Route,
    groups: &[&'a [Value]],
    turn: Option<&Point>,
    ranked: &mut Vec<(f64, &'a str, Place)>,
) -> bool {
    let [towns, sites, ways, relations] = groups else {
        return false;
    };
    let original = title_words(&r.title);
    let mut preserve = false;
    let mut add = |v: &'a Value, kind: Kind, fit: Fit| {
        let tags = &v["tags"];
        let Some(name) = tags["name"].as_str().filter(|n| named(n)) else {
            return;
        };
        let Some(id) = tags["wikidata"].as_str().filter(|id| valid_id(id)) else {
            // An unlinked waterway can protect an existing name but never supply a new one.
            if kind == Kind::Landscape
                && tags["wikidata"].is_null()
                && tags["type"] == "waterway"
                && fit.score >= 2
                && original.contains(&title_words(name))
                && r.title.chars().count() <= 50
            {
                preserve = true;
            }
            return;
        };
        ranked.push((
            f64::INFINITY,
            id,
            Place {
                kind,
                fit,
                coverage: 1,
                articles: 0,
                wikipedia: tags["wikipedia"]
                    .as_str()
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
                languages: vec![],
                cell: None,
                name: name.into(),
                point: None,
            },
        ));
    };
    for v in *towns {
        if !matches!(
            v["tags"]["place"].as_str(),
            Some("town" | "village" | "hamlet")
        ) {
            continue;
        }
        let Some(point) = super::map_point(v) else {
            continue;
        };
        if let Some(mut fit) = super::proximity(r, None, |p| evidence::metres(p, &point)) {
            // A settlement on the far side of the loop can be its destination.
            if fit.close
                && v["tags"]["place"] != "hamlet"
                && turn.is_some_and(|t| super::far_side(r, t, &point))
            {
                fit.score = 9;
            }
            add(v, Kind::Area, fit);
        }
    }
    for v in *sites {
        let tags = &v["tags"];
        if matches!(v["type"].as_str(), Some("way" | "relation"))
            && (matches!(
                tags["historic"].as_str(),
                Some("castle" | "fort" | "monastery" | "abbey" | "palace")
            ) || tags["amenity"] == "monastery")
            && let Some((Kind::Local, fit)) = geometry::local_fit(r, v, turn)
            && (fit.score >= 3
                || v["tags"]["name"]
                    .as_str()
                    .is_some_and(|n| original.contains(&title_words(n))))
        {
            add(v, Kind::Local, fit);
        }
    }
    let mut near = BTreeMap::new();
    for v in *ways {
        if v["type"] == "way"
            && let Some(id) = v["id"].as_u64()
            && matches!(v["tags"]["waterway"].as_str(), Some("river" | "canal"))
            && let Some(fit) = geometry::line_fit(r, v)
        {
            near.insert(id, (&v["tags"]["waterway"], fit));
            if v["tags"]["wikidata"].is_string() {
                add(v, Kind::Landscape, fit);
            }
        }
    }
    for v in *relations {
        if v["type"] != "relation" {
            continue;
        }
        // Match a river to actual member segments, never to a similar spelling.
        if let Some(fit) = v["members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                if m["type"] != "way" || !matches!(m["role"].as_str(), Some("" | "main_stream")) {
                    return None;
                }
                let (kind, fit) = near.get(&m["ref"].as_u64()?)?;
                (**kind == v["tags"]["waterway"]).then_some(*fit)
            })
            .max_by_key(|fit| fit.score)
        {
            add(v, Kind::Landscape, fit);
        }
    }
    preserve
}
