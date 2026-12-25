//! GPX is a user-directed copy, never a library input. The host resolves the
//! selection and the native folder picker before calling this module.

use caseless::Caseless;
use routesmith_adapters::komoot::{Session, matches_output, verified_segments};
use routesmith_domain::{Point, Route};
use std::{
    collections::{HashMap, HashSet},
    io::{BufReader, BufWriter, ErrorKind, Seek, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use unicode_normalization::UnicodeNormalization;

const NO_TRACK: &str = "Track unavailable. Refresh before exporting.";
const UNSAVED: &str = "Could not write a complete file in this folder.";
const CHANGED: &str = "The route changed. Refresh and review the new track.";

fn stem(title: &str) -> String {
    let mut name = String::new();
    for ch in title.trim().chars() {
        if name.len() + ch.len_utf8() > 144 {
            break;
        }
        name.push(match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '_',
            c if c.is_control() => '_',
            c => c,
        });
    }
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() {
        return "Route".into();
    }
    let device = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        device.as_str(),
        "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) || device
        .strip_prefix("COM")
        .or_else(|| device.strip_prefix("LPT"))
        .is_some_and(|suffix| suffix.chars().count() == 1 && "0123456789¹²³".contains(suffix))
    {
        return format!("_{name}");
    }
    name.into()
}

fn key(name: &str) -> String {
    name.nfd().default_case_fold().nfd().collect()
}

pub(crate) struct Batch(Vec<(Route, String)>);

impl Batch {
    pub(crate) fn prepare(
        routes: Vec<Route>,
        ids: Vec<String>,
        imperial: bool,
    ) -> Option<(Self, Vec<String>, String)> {
        let count = ids.len();
        let mut selected: HashSet<_> = ids.into_iter().collect();
        if count == 0 || count != selected.len() {
            return None;
        }
        let routes: Vec<_> = routes
            .into_iter()
            .filter(|r| selected.remove(&r.id))
            .collect();
        if !selected.is_empty() {
            return None;
        }
        let total: f64 = routes.iter().map(|r| r.distance).sum();
        let distance = if imperial {
            format!("{:.1} mi", total / 1.609344)
        } else {
            format!("{total:.1} km")
        };
        let batch = Self::new(routes);
        let names = batch.names();
        let message = format!(
            "{count} routes · {distance}\n\n{}\n\nFiles are verified before export. Existing files are kept.",
            names.join("\n")
        );
        Some((batch, names, message))
    }

    fn new(routes: Vec<Route>) -> Self {
        let names = preview(&routes);
        Self(routes.into_iter().zip(names).collect())
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.0.iter().map(|(_, name)| name.clone()).collect()
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub id: String,
    pub preview: String,
    pub published: Result<String, String>,
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.published {
            Ok(name) if name == &self.preview => write!(f, "Exported {name}"),
            Ok(name) => write!(f, "Exported {} → {name}", self.preview),
            Err(reason) => write!(f, "Skipped {} · {reason}", self.preview),
        }
    }
}

fn preview(routes: &[Route]) -> Vec<String> {
    let mut used = HashSet::new();
    let mut next = HashMap::new();
    routes
        .iter()
        .map(|route| {
            let name = stem(&route.title);
            let number = next.entry(key(&name)).or_insert(1);
            loop {
                let candidate = match *number {
                    1 => format!("{name}.gpx"),
                    n => format!("{name} ({n}).gpx"),
                };
                *number += 1;
                if used.insert(key(&candidate)) {
                    return candidate;
                }
            }
        })
        .collect()
}

fn label(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn encode(file: &mut NamedTempFile, name: &str, track: &[Vec<Point>]) -> std::io::Result<()> {
    let mut writer = BufWriter::new(file);
    writeln!(writer, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    writeln!(
        writer,
        r#"<gpx version="1.1" creator="Routesmith Desktop" xmlns="http://www.topografix.com/GPX/1/1">"#
    )?;
    writeln!(writer, "<trk><name>{}</name>", label(name))?;
    for segment in track {
        writeln!(writer, "<trkseg>")?;
        for sample in segment {
            write!(
                writer,
                r#"<trkpt lat="{}" lon="{}">"#,
                sample.lat, sample.lon
            )?;
            if let Some(ele) = sample.ele {
                write!(writer, "<ele>{ele}</ele>")?;
            }
            writeln!(writer, "</trkpt>")?;
        }
        writeln!(writer, "</trkseg>")?;
    }
    writeln!(writer, "</trk></gpx>")?;
    writer.flush()
}

fn save(
    route: &Route,
    destination: &Path,
    filename: &str,
    reserved: &mut HashSet<String>,
    verify: &impl Fn(&Route) -> Result<Vec<Vec<Point>>, String>,
) -> Result<String, String> {
    if route.segments.is_empty()
        || route.segments.iter().any(|segment| {
            segment.is_empty()
                || segment.iter().any(|p| {
                    !(-90.0..=90.0).contains(&p.lat)
                        || !(-180.0..=180.0).contains(&p.lon)
                        || p.ele.is_some_and(|e| !e.is_finite())
                })
        })
        || route.segments.iter().map(Vec::len).sum::<usize>() < 2
    {
        return Err(NO_TRACK.into());
    }
    let track = verify(route)?;
    if track != route.segments {
        return Err(CHANGED.into());
    }
    // Never open a previous export for writing, even if a different process
    // creates a new file under the chosen name after the preview.
    let mut file = NamedTempFile::new_in(destination).map_err(|_| UNSAVED)?;
    encode(&mut file, &route.title, &track).map_err(|_| UNSAVED)?;
    file.as_file().sync_all().map_err(|_| UNSAVED)?;
    file.rewind().map_err(|_| UNSAVED)?;
    if !matches_output(BufReader::new(&file), &track) {
        return Err(UNSAVED.into());
    }
    let base = filename.strip_suffix(".gpx").unwrap_or(filename);
    for n in 1..=10_000 {
        let name = if n == 1 {
            filename.to_owned()
        } else {
            format!("{base} ({n}).gpx")
        };
        // Only this entry can use its preview. Reserve retries before publication too.
        if n != 1 && !reserved.insert(key(&name)) {
            continue;
        }
        match file.persist_noclobber(destination.join(&name)) {
            Ok(_) => return Ok(name),
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => file = error.file,
            Err(_) => return Err(UNSAVED.into()),
        }
    }
    Err("Too many conflicting filenames. Choose a different folder.".into())
}

pub(crate) fn write(
    batch: Batch,
    destination: &Path,
    session: Option<&Session>,
) -> Result<Vec<Outcome>, String> {
    if session.is_none() && !cfg!(any(feature = "synthetic", test)) {
        return Err("Reconnect Komoot before exporting.".into());
    }
    if !destination.is_dir() {
        return Err("Choose an existing folder for the GPX files.".into());
    }
    let verify = |route: &Route| match session {
        Some(active) => verified_segments(active, route),
        #[cfg(any(feature = "synthetic", test))]
        None => Ok(route.segments.clone()),
        #[cfg(not(any(feature = "synthetic", test)))]
        None => Err("Sign in to verify the track.".into()),
    };
    let mut reserved = batch.0.iter().map(|(_, name)| key(name)).collect();
    Ok(batch
        .0
        .into_iter()
        .map(|(route, preview)| Outcome {
            published: save(&route, destination, &preview, &mut reserved, &verify),
            id: route.id,
            preview,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn example(name: &str) -> Route {
        let a = Point {
            lat: -4.123456789012345,
            lon: 14.0,
            ele: None,
        };
        let b = Point {
            lat: 45.0,
            lon: -35.1234,
            ele: Some(-3.2),
        };
        Route {
            title: name.into(),
            segments: vec![vec![a.clone(), b.clone()], vec![b, a]],
            ..Route::default()
        }
    }

    #[test]
    fn large_selection_preview() {
        let bench = |count: usize| {
            let routes: Vec<_> = (0..count)
                .map(|i| Route {
                    id: i.to_string(),
                    title: "Ride".into(),
                    distance: 2.5,
                    ..Route::default()
                })
                .collect();
            let ids: Vec<_> = routes.iter().rev().map(|r| r.id.clone()).collect();
            for invalid in [
                vec!["1".into(), "1".into()],
                vec!["1".into(), "missing".into()],
            ] {
                assert!(Batch::prepare(routes.clone(), invalid, false).is_none());
            }
            let trial = || {
                let (input, selection) = (routes.clone(), ids.clone());
                let start = std::time::Instant::now();
                let (batch, names, message) = Batch::prepare(input, selection, false).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                assert_eq!(names.len(), count);
                assert_eq!(names.last().unwrap(), &format!("Ride ({count}).gpx"));
                assert_eq!(
                    message.lines().next().unwrap(),
                    format!("{count} routes · {:.1} km", count as f64 * 2.5)
                );
                assert!(
                    batch
                        .0
                        .iter()
                        .enumerate()
                        .all(|(i, (r, name))| r.id == i.to_string() && name == &names[i])
                );
                elapsed
            };
            trial();
            let mut times = [0.; 10];
            for t in &mut times {
                *t = trial();
            }
            times.sort_by(f64::total_cmp);
            let median = (times[4] + times[5]) / 2.;
            eprintln!(
                "{count} preview median {median:.2} ms, max {:.2} ms",
                times[9]
            );
            median
        };
        let small = bench(5000);
        let large = bench(10000);
        if std::env::var_os("ROUTESMITH_CHECK_PREVIEW_BUDGET").is_some() {
            assert!(large <= 250. && large <= 3. * small);
        }
    }

    #[test]
    fn reservations_include_skips_case_and_unicode_equivalents() {
        let destination = tempfile::tempdir().unwrap();
        let mut routes = [
            "Ride",
            "Ride",
            "RIDE",
            "Café",
            "Cafe\u{301}",
            "CAFÉ",
            "Straße",
            "STRASSE",
        ]
        .map(example);
        for (i, route) in routes.iter_mut().enumerate() {
            route.id = (i + 1).to_string();
            route.segments[0][0].lat = i as f64;
        }
        routes[1].segments.clear();
        let batch = Batch::new(routes.to_vec());
        let names = batch.names();
        let folder = destination.path();
        fs::write(folder.join("Ride.gpx"), "previous").unwrap();
        let results = write(batch, folder, None).unwrap();
        assert_eq!(results.len(), routes.len());
        for (i, outcome) in results.iter().enumerate() {
            assert_eq!(outcome.id, routes[i].id);
            assert_eq!(outcome.preview, names[i]);
        }
        assert_eq!(results[1].published.as_deref(), Err(&NO_TRACK.to_owned()));
        assert!(!folder.join("Ride (2).gpx").exists(), "{results:?}");
        assert_eq!(
            fs::read_to_string(folder.join("Ride.gpx")).unwrap(),
            "previous"
        );
        assert_eq!(
            names,
            [
                "Ride.gpx",
                "Ride (2).gpx",
                "RIDE (3).gpx",
                "Café.gpx",
                "Cafe\u{301} (2).gpx",
                "CAFÉ (3).gpx",
                "Straße.gpx",
                "STRASSE (2).gpx"
            ]
        );
        for (i, route) in routes.iter().enumerate().filter(|(i, _)| *i != 1) {
            let name = if i == 0 { "Ride (4).gpx" } else { &names[i] };
            assert_eq!(results[i].published.as_ref().unwrap(), name);
            let file = fs::File::open(folder.join(name)).unwrap();
            assert!(matches_output(BufReader::new(file), &route.segments));
        }
    }

    #[test]
    fn safe_distinct_names_on_all_platforms() {
        let items: Vec<_> = [
            "ride",
            "RIDE",
            "ride (2)",
            " .. ",
            "../private:ride?",
            "CON.gpx",
            "lpt²",
            "NUL",
            "a\\b",
        ]
        .into_iter()
        .map(example)
        .collect();
        let names = preview(&items);
        assert_eq!(
            names,
            [
                "ride.gpx",
                "RIDE (2).gpx",
                "ride (2) (2).gpx",
                "Route.gpx",
                "_private_ride_.gpx",
                "_CON.gpx.gpx",
                "_lpt².gpx",
                "_NUL.gpx",
                "a_b.gpx"
            ]
        );
        assert!(stem(&"Ś".repeat(180)).len() <= 144);
        assert!(names.iter().all(|n| Path::new(n).components().count() == 1));
    }

    #[test]
    fn cancellation_and_failed_evidence_leave_no_files() {
        let destination = tempfile::tempdir().unwrap();
        let route = example("Night ride");
        let names = preview(std::slice::from_ref(&route));
        assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
        for change in 0..3 {
            let result = save(
                &route,
                destination.path(),
                &names[0],
                &mut HashSet::new(),
                &|r| {
                    let mut pts = r.segments.clone();
                    match change {
                        0 => pts[0].reverse(),
                        1 => pts = vec![pts.into_iter().flatten().collect()],
                        _ => pts[0][0].ele = Some(0.0),
                    }
                    Ok(pts)
                },
            );
            assert_eq!(result.unwrap_err(), CHANGED);
        }
        assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
    }

    #[test]
    fn no_overwrite_partial_failure_and_exact_track_with_gaps() {
        let destination = tempfile::tempdir().unwrap();
        let routes = [Route::default(), example("Up & <down>")];
        let occupied = destination.path().join("Up & _down_.gpx");
        fs::write(&occupied, "previous copy").unwrap();
        let results = write(Batch::new(routes.into()), destination.path(), None).unwrap();
        assert!(results[0].to_string().starts_with("Skipped"));
        assert_eq!(
            results[1].to_string(),
            "Exported Up & _down_.gpx → Up & _down_ (2).gpx"
        );
        assert_eq!(fs::read_to_string(occupied).unwrap(), "previous copy");
        assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 2);
        let gpx = fs::read_to_string(destination.path().join("Up & _down_ (2).gpx")).unwrap();
        assert!(gpx.contains("<name>Up &amp; &lt;down&gt;</name>"));
        assert_eq!(gpx.matches("<trkseg>").count(), 2);
        assert_eq!(gpx.matches("<trkpt ").count(), 4);
        assert_eq!(gpx.matches("<ele>").count(), 2);
        assert!(gpx.contains(r#"<trkpt lat="-4.123456789012345" lon="14"></trkpt>"#));
        assert!(gpx.contains("<ele>-3.2</ele></trkpt>\n</trkseg>\n<trkseg>\n<trkpt lat=\"45\""));
    }
}
