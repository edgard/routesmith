//! GPX is a user-directed copy, never a library input. The host resolves the
//! selection and the native folder picker before calling this module.

use routesmith_adapters::komoot::{Session, matches_output, verified_segments};
use routesmith_domain::{Point, Route};
use std::{
    collections::{HashMap, HashSet},
    io::{BufReader, BufWriter, ErrorKind, Seek, Write},
    path::Path,
};
use tempfile::NamedTempFile;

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

/// Allocate in selection order, including case collisions on Windows and macOS.
pub fn preview(routes: &[Route]) -> Vec<String> {
    let mut used = HashSet::new();
    let mut next = HashMap::new();
    routes
        .iter()
        .map(|route| {
            let name = stem(&route.title);
            let number = next.entry(name.to_lowercase()).or_insert(1);
            loop {
                let candidate = match *number {
                    1 => format!("{name}.gpx"),
                    n => format!("{name} ({n}).gpx"),
                };
                *number += 1;
                if used.insert(candidate.to_lowercase()) {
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
        match file.persist_noclobber(destination.join(&name)) {
            Ok(_) => return Ok(name),
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => file = error.file,
            Err(_) => return Err(UNSAVED.into()),
        }
    }
    Err("Too many conflicting filenames. Choose a different folder.".into())
}

pub fn write(
    routes: &[Route],
    destination: &Path,
    session: Option<&Session>,
) -> Result<Vec<String>, String> {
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
    Ok(routes
        .iter()
        .zip(preview(routes))
        .map(
            |(route, filename)| match save(route, destination, &filename, &verify) {
                Ok(name) => format!("Exported {name}"),
                Err(reason) => format!("Skipped {filename} · {reason}"),
            },
        )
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
            let result = save(&route, destination.path(), &names[0], &|r| {
                let mut pts = r.segments.clone();
                match change {
                    0 => pts[0].reverse(),
                    1 => pts = vec![pts.into_iter().flatten().collect()],
                    _ => pts[0][0].ele = Some(0.0),
                }
                Ok(pts)
            });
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
        let results = write(&routes, destination.path(), None).unwrap();
        assert!(results[0].starts_with("Skipped"));
        assert_eq!(results[1], "Exported Up & _down_ (2).gpx");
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
