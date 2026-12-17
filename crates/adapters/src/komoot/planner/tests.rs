use super::*;
use serde_json::json;

fn route() -> (Route, Route, Planner) {
    let points = (0..5)
        .map(|p| Point {
            lat: -1. - p as f64,
            lon: -20.,
            ele: Some(10. + p as f64),
        })
        .collect();
    let original = Route {
        id: "42".into(),
        revision: "1".into(),
        title: "South".into(),
        visibility: "Private".into(),
        sport: "Hiking".into(),
        segments: vec![points],
        ..Default::default()
    };
    let revised = Route {
        stops: vec![Stop {
            name: "Lake".into(),
            lat: -3.,
            lon: -20.,
            highlight: None,
        }],
        ..original.clone()
    };
    let planner = Planner {
        legs: vec![Leg {
            segment: 0,
            first: 0,
            last: 4,
            kind: "Routed".into(),
            attributes: Default::default(),
        }],
        timeline: vec![(0..5).map(Moment::Seconds).collect()],
        attributes: json!({"warnings":["Ferry"],"existing_highlights":[15]})
            .as_object()
            .unwrap()
            .clone(),
    };
    (original, revised, planner)
}

#[test]
fn narrow_patch_or_reversible_plain_split_on_original_samples() {
    let (a, b, plan) = route();
    let mut renamed = a.clone();
    renamed.title = "Valley".into();
    assert_eq!(
        prepare(&a, &renamed, None, None).unwrap(),
        Update::Patch {
            name: Some("Valley".into()),
            description: None
        }
    );
    renamed.title.clone_from(&a.title);
    renamed.description = "Head south".into();
    assert_eq!(
        prepare(&a, &renamed, None, None).unwrap(),
        Update::Patch {
            name: None,
            description: Some("Head south".into())
        }
    );
    let Update::Planner(split) = prepare(&a, &b, Some(&plan), None).unwrap() else {
        panic!()
    };
    assert_eq!(split.legs.len(), 2);
    assert_eq!(split.legs[0].last, 2);
    assert_eq!(split.legs[1].first, 2);
    assert_eq!(split.attributes, plan.attributes);
    assert_eq!(
        prepare(&b, &a, Some(&split), Some(&plan)).unwrap(),
        Update::Planner(plan.clone())
    );
    assert!(prepare(&b, &a, Some(&split), None).is_err());
    let mut mismatch = plan.clone();
    mismatch.attributes.clear();
    assert!(prepare(&b, &a, Some(&split), Some(&mismatch)).is_err());
}

#[test]
fn missing_ambiguous_off_grid_or_unrelated_changes_are_not_routable() {
    let (a, b, plan) = route();
    assert!(prepare(&a, &b, None, None).is_err());
    for mode in 0..10 {
        let mut a = a.clone();
        let mut b = b.clone();
        let mut plan = plan.clone();
        match mode {
            0 => plan.legs[0].kind = "off_grid".into(),
            1 => {
                plan.legs[0]
                    .attributes
                    .insert("link".into(), json!("preserve"));
            }
            2 => b.segments[0][1].ele = None,
            3 => b.visibility = "Public".into(),
            4 => b.sport = "Gravel".into(),
            5 => b.revision = "2".into(),
            6 => b.stops[0].lat = -1.,
            7 => {
                a.segments[0][1].lat = -3.;
                b.segments.clone_from(&a.segments);
            }
            8 => b.segments[0].reverse(),
            _ => plan.legs.clear(),
        }
        assert!(prepare(&a, &b, Some(&plan), None).is_err());
    }
}

#[test]
fn only_explicit_time_units_normalize_and_gpx_must_match_exactly() {
    let (a, _, plan) = route();
    let mut read = plan.clone();
    read.timeline[0][1] = Moment::Milliseconds(1000);
    plan.verify(&read, &a, &a.segments).unwrap();
    assert!(serde_json::from_str::<Moment>("1").is_err());
    for value in [Moment::Milliseconds(1001), Moment::Seconds(u64::MAX)] {
        read.timeline[0][1] = value;
        assert!(plan.verify(&read, &a, &a.segments).is_err());
    }
    let mut gpx = a.segments.clone();
    gpx[0][0].lon += 1e-10;
    assert!(plan.verify(&plan, &a, &gpx).is_err());
    let mut planner = plan.clone();
    planner.legs[0].last = 3;
    assert!(plan.verify(&planner, &a, &a.segments).is_err());
}
