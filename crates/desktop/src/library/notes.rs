//! Presentation only: never normalize the evidence used to authorize an edit.
const ROUTE: &str = "Recorded route · Komoot";
const OSM: &str = "© OpenStreetMap contributors";
const HIGHLIGHT: &str = "Verified point Highlight";
const DESCRIPTION: &str = "Keeping your description.";
const STOPS: &str = "Keeping your stop edits.";
const BOTH: &str = "Keeping your description and stop edits.";

/// Old profiles store a generated credit list and a possible protection in one
/// string. Recognize only our vocabulary; preserve other explanations verbatim.
pub(super) fn format(reason: &str, scope: [bool; 3], inspect: bool) -> String {
    let (sources, protection) = [BOTH, DESCRIPTION, STOPS]
        .into_iter()
        .find_map(|p| Some((reason.strip_suffix(p)?.strip_suffix(' ')?, p)))
        .unwrap_or((reason, ""));
    let Some(rest) = sources.strip_prefix(ROUTE) else {
        return reason.into();
    };
    let mut credits = Vec::new();
    if inspect {
        credits.push("Komoot");
    }
    if !rest.is_empty() {
        let Some(list) = rest.strip_prefix(" · ") else {
            return reason.into();
        };
        let mut parts = list.split(" · ");
        while let Some(part) = parts.next() {
            match part {
                "Wikidata" if !inspect => continue,
                HIGHLIGHT if parts.next() == Some("Komoot") => {
                    credits.retain(|&s| s != "Komoot");
                    if !credits.contains(&"Verified point Highlight · Komoot") {
                        credits.push("Verified point Highlight · Komoot");
                    }
                    continue;
                }
                OSM | "Wikidata" | "NextGIS" | "Reverse geocoding" => (),
                _ => return reason.into(),
            }
            if !credits.contains(&part) {
                credits.push(part);
            }
        }
    }
    let note = match (
        scope[1] && matches!(protection, DESCRIPTION | BOTH),
        scope[2] && matches!(protection, STOPS | BOTH),
    ) {
        (true, true) => BOTH,
        (true, false) => DESCRIPTION,
        (false, true) => STOPS,
        _ => "",
    };
    let mut text = note.to_owned();
    if !credits.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&credits.join(" · "));
    }
    text
}

#[test]
fn notes_follow_route_and_scope_without_altering_evidence() {
    let original =
        format!("{ROUTE} · {OSM} · Wikidata · NextGIS · {OSM} · Reverse geocoding {DESCRIPTION}");
    let stored = original.clone();
    let stops = [false, false, true];
    assert_eq!(
        format(&stored, stops, false),
        format!("{OSM} · NextGIS · Reverse geocoding")
    );
    assert_eq!(format(ROUTE, stops, false), "");
    assert_eq!(
        format(&stored, stops, true),
        format!("Komoot · {OSM} · Wikidata · NextGIS · Reverse geocoding")
    );
    assert_eq!(format(&format!("{ROUTE} {BOTH}"), stops, false), STOPS);
    assert_eq!(
        format(&format!("{ROUTE} · {HIGHLIGHT} · Komoot"), stops, false),
        "Verified point Highlight · Komoot"
    );
    for legacy in [
        format!("{ROUTE} · Trail notes {DESCRIPTION}"),
        format!("Other · {OSM}"),
    ] {
        assert_eq!(format(&legacy, stops, false), legacy);
    }
    assert_eq!(original, stored);
}
