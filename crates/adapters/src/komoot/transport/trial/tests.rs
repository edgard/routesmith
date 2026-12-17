use super::super::tests::evidence;
use super::*;

#[test]
fn pin_excludes_collisions_and_never_substitutes_a_different_id() {
    let mut org = Organization::default();
    let mut r = evidence("7").route;
    let mut second = evidence("9").route;
    for name in ["Válley", "VALLEY (qa)"] {
        second.title = name.into();
        let routes = [r.clone(), second.clone()];
        assert!(choose(&routes, &org, "7").is_err());
        assert!(inventory(&routes, &r).is_err());
    }
    second.title = "River".into();
    for state in ["Public", "Unknown", "Friends only"] {
        r.visibility = state.into();
        let routes = [r.clone(), second.clone()];
        assert!(choose(&routes, &org, "7").is_err());
        assert_eq!(choose(&routes, &org, "choose-private").unwrap().id, "9");
    }
    r.visibility = "Private".into();
    let routes = [r, second];
    org.assignments.entry("7".into()).or_default().favorite = true;
    org.assignments.entry("9".into()).or_default().archived = true;
    assert!(choose(&routes, &org, "choose-private").is_err());
    assert!(choose(&routes, &Organization::default(), "first-private").is_err());
}

fn sample(proof: &Evidence) -> Trial {
    Trial {
        account: "42".into(),
        original: proof.route.clone(),
        planner: proof.planner.clone(),
        inventory: [0; 32],
        metadata: metadata(&proof.document).unwrap(),
        phase: Phase::Pinned,
        renamed_at: None,
        restored_at: None,
    }
}

#[test]
fn trial_only_prepares_exact_title_then_verified_inverse() -> Result<()> {
    let mut proof = evidence("7");
    let mut t = sample(&proof);
    let (forward, next) = t.prepare(&proof)?;
    assert_eq!(
        forward.parts(),
        ("PATCH", "7", Some(&json!({"name":"Valley (QA)"})))
    );
    t.phase = next;
    assert!(t.prepare(&proof).is_err());
    assert!(t.reconcile(&proof).is_err());
    proof.route.title.push_str(SUFFIX);
    proof.document["name"] = json!(proof.route.title);
    assert!(t.reconcile(&proof).is_err());
    proof.route.revision = "two".into();
    proof.document["changed_at"] = json!("two");
    t.reconcile(&proof)?;
    let (undo, next) = t.prepare(&proof)?;
    assert_eq!(
        undo.parts(),
        ("PATCH", "7", Some(&json!({"name":"Valley"})))
    );
    t.phase = next;
    assert!(t.prepare(&proof).is_err());
    let mut stale = evidence("7");
    assert!(t.reconcile(&stale).is_err());
    stale.route.revision = "three".into();
    stale.document["changed_at"] = json!("three");
    t.reconcile(&stale)?;
    assert_eq!(t.phase, Phase::Restored);
    assert!(t.prepare(&stale).is_err());
    Ok(())
}

#[test]
fn trial_rechecks_ownership_metadata_and_evidence() {
    let proof = evidence("7");
    let t = sample(&proof);
    for (field, v) in [
        ("id", json!(8)),
        ("name", json!("different")),
        ("status", json!("public")),
        ("type", json!("tour_recorded")),
        ("changed_at", json!("stale")),
        ("segments", json!([])),
    ] {
        let mut bad = evidence("7");
        bad.document[field] = v;
        assert!(t.prepare(&bad).is_err());
    }
    let mut bad = evidence("7");
    bad.document["_embedded"]["creator"]["username"] = json!("99");
    assert!(t.prepare(&bad).is_err());
    let mut bad = evidence("7");
    bad.export[0].reverse();
    assert!(t.prepare(&bad).is_err());
    let mut bad = evidence("7");
    bad.planner = None;
    assert!(t.prepare(&bad).is_err());
}

#[test]
fn a_restart_cannot_repeat_an_uncertain_patch() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"), dir.path().join("cache"))?;
    let proof = evidence("7");
    let mut t = sample(&proof);
    {
        let w = store.writer()?;
        w.bootstrap("42")?;
        w.set_account(Some("42"))?;
        t.phase = Phase::RenamePending;
        t.save(&w)?;
    }
    let _w = store.writer()?;
    let mut saved = store.read::<Trial>("42", Record::Journal)?.unwrap();
    assert!(saved.reconcile(&proof).is_err());
    assert!(saved.prepare(&proof).is_err());
    assert_eq!(saved.phase, Phase::RenamePending);
    Ok(())
}

#[test]
fn explicit_operations_cannot_retarget_resume_or_repeat_the_trial() {
    assert!(action("once", None, Some("choose-private")).is_ok());
    assert!(action("pin", None, Some("7")).is_ok());
    for x in ["active", "first-private", "0", ""] {
        assert!(action("once", None, Some(x)).is_err());
    }
    for p in [
        Phase::Pinned,
        Phase::RenamePending,
        Phase::RenameRejected,
        Phase::Renamed,
        Phase::RestorePending,
        Phase::RestoreRejected,
        Phase::Restored,
    ] {
        assert!(action("once", Some(p), Some("7")).is_err());
        assert!(action("check", Some(p), None).is_ok());
        for cmd in ["round-trip", "restore", "check"] {
            assert!(action(cmd, Some(p), Some("9")).is_err());
        }
        assert_eq!(
            action("restore", Some(p), None).is_ok(),
            p == Phase::Renamed
        );
        assert_eq!(
            action("round-trip", Some(p), None).is_ok(),
            p == Phase::Pinned
        );
        assert_eq!(
            action("pin", Some(p), Some("9")).is_ok(),
            matches!(p, Phase::Pinned | Phase::Restored)
        );
    }
}

#[test]
fn rejection_cannot_authorize_an_inverse_even_if_the_title_later_matches() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"), dir.path().join("cache"))?;
    let w = store.writer()?;
    w.bootstrap("42")?;
    w.set_account(Some("42"))?;
    let mut proof = evidence("7");
    let mut t = sample(&proof);
    let read = store.clone();
    let staged = Prepared::stage(move || async move {
        let record = read.read::<Trial>("42", Record::Journal).unwrap().unwrap();
        assert_eq!(record.phase, Phase::RenamePending);
        Some(reqwest::StatusCode::FORBIDDEN)
    })?;
    assert_eq!(
        t.submit(&w, Phase::RenamePending, staged)?,
        Receipt::Rejected
    );
    let mut saved = store.read::<Trial>("42", Record::Journal)?.unwrap();
    assert_eq!(saved.phase, Phase::RenameRejected);
    saved.reconcile(&proof)?;
    proof.route.title.push_str(SUFFIX);
    proof.route.revision = "two".into();
    assert!(saved.reconcile(&proof).is_err());
    assert!(saved.prepare(&proof).is_err());
    Ok(())
}

#[test]
fn desktop_must_be_idle_bound_and_have_no_destructive_grant() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let desktop = Store::at(dir.path().join("data"), dir.path().join("cache"))?;
    let w = desktop.writer()?;
    w.bootstrap("42")?;
    w.set_account(Some("42"))?;
    guard(&desktop, "42")?;
    assert!(guard(&desktop, "99").is_err());
    w.grant_if_current("42", desktop.policy("42")?.revision)?;
    assert!(guard(&desktop, "42").is_err());
    desktop.revoke("42")?;
    w.prepare_schedule("42", "fixture", 480)?;
    assert!(guard(&desktop, "42").is_err());
    w.retire_schedule()?;
    guard(&desktop, "42")?;
    for journal in [
        json!({"account":"42","ops":{"test":{"state":"Pending"}}}),
        json!({"account":"42","ops":{},"restore":{"run":"open"}}),
        json!({"account":"99","ops":{}}),
        json!({"ops":[]}),
    ] {
        w.write("42", Record::Journal, &journal)?;
        assert!(guard(&desktop, "42").is_err());
    }
    Ok(())
}

#[test]
fn a_late_commit_can_be_verified_but_never_replayed() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"), dir.path().join("cache"))?;
    let w = store.writer()?;
    w.bootstrap("42")?;
    w.set_account(Some("42"))?;
    let mut proof = evidence("7");
    let mut t = sample(&proof);
    let staged = Prepared::stage(|| async { None })?;
    assert_eq!(
        t.submit(&w, Phase::RenamePending, staged)?,
        Receipt::Uncertain
    );
    let mut saved = store.read::<Trial>("42", Record::Journal)?.unwrap();
    assert!(saved.reconcile(&proof).is_err());
    assert!(saved.prepare(&proof).is_err());
    proof.route.title.push_str(SUFFIX);
    proof.route.revision = "two".into();
    proof.document["name"] = json!(proof.route.title);
    proof.document["changed_at"] = json!("two");
    saved.reconcile(&proof)?;
    assert_eq!(saved.phase, Phase::Renamed);
    assert!(action("round-trip", Some(saved.phase), None).is_err());
    assert!(action("restore", Some(saved.phase), None).is_ok());
    proof.route.revision = "external".into();
    proof.document["changed_at"] = json!("external");
    assert!(saved.prepare(&proof).is_err());
    Ok(())
}
