use super::*;
use gpui_kit::{AppContext, Entity, TestAppContext, ThreadedDispatcher};
use routesmith_domain::library::Kind;
use std::{path::Path, sync::mpsc, time::Duration};

const LAKESIDE: &str = "997";

#[test]
fn disclosures_match_models_and_reverse_geocoder_limits() {
    let app = Desktop::open_fixture("standard").unwrap();
    app.connect(None, String::new(), String::new()).unwrap();
    let mut s = app.snapshot().unwrap().unwrap();
    s.synthetic = false;
    s.preferences.model = "editor-model".into();
    s.preferences.analyst = "analyst-model".into();
    s.preferences.geocoder = "https://nominatim.openstreetmap.org/reverse".into();
    for (manual, count, allowed) in [
        (true, 5, true),
        (true, 6, false),
        (false, 1, false),
        (false, 0, false),
    ] {
        let text = disclosure(&s, [true, false, false], manual, count);
        assert!(
            text.contains("editor-model")
                && text.contains("analyst-model")
                && text.contains("unavailable")
        );
        assert!(
            text.contains(&s.preferences.ai)
                && text.contains("Charges may apply")
                && text.contains("place names")
        );
        assert_eq!(text.contains(&s.preferences.geocoder), allowed);
        assert_eq!(text.contains("Private points excluded"), allowed);
        assert!(!disclosure(&s, [false; 3], manual, count).contains("model"));
    }
    s.preferences.analyst = s.preferences.model.clone();
    s.preferences.geocoder = "https://example.org/reverse".into();
    s.preferences.private_points = true;
    let daily = disclosure(&s, [true; 3], false, 0);
    assert_eq!(daily.matches("editor-model").count(), 1);
    assert!(daily.contains("may be included"));
    s.preferences.nextgis = true;
    let stops = disclosure(&s, [false, false, true], true, 1);
    assert!(stops.contains(&s.preferences.overpass) && stops.contains(&s.preferences.wikidata));
    assert!(stops.contains("NextGIS") && stops.contains("approximate areas"));
    assert!(!stops.contains("Charges") && !stops.contains("editor-model"));
}

fn ready(cx: &mut TestAppContext) -> Entity<Controller> {
    let controller = cx.new(|cx| Controller::for_fixture("standard", cx));
    let idle = cx.read(|cx| {
        let state = controller.read(cx);
        assert!(state.busy);
        assert!(state.snapshot().is_none());
        state.wait_idle()
    });
    cx.foreground_executor().block_test(idle);
    cx.read(|cx| {
        let state = controller.read(cx);
        assert!(!state.busy);
        assert_eq!(state.error, None);
    });
    controller
}

#[gpui_kit::test]
fn inaccessible_credentials_have_an_actionable_library_warning(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let p = crate::tests::Preview::open(1024., 720., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let controller = cx.read(|cx| p.view.read(cx).controller.clone());
    controller.update(cx, |v, cx| {
        let s = v.snapshot().unwrap().clone();
        v.credentials.set(&s, "komoot", Err("locked".into()));
        v.credentials.set(&s, "ai", Ok(false));
        cx.notify();
    });
    p.check(cx, |w, cx| {
        assert_eq!(
            w.find("access-warning").label(),
            Some("Check access: Komoot · Open Connections")
        );
        w.click("access-warning", cx);
    });
    p.check(cx, |w, cx| {
        assert!(w.find("manage-komoot").visible());
        assert!(w.try_find("check-all-credentials").is_none());
        assert!(controller.read(cx).snapshot().unwrap().history.is_empty());
    });
}

#[gpui_kit::test]
fn credential_results_are_independent_and_scoped(cx: &mut TestAppContext) {
    let controller = ready(cx);
    controller.update(cx, |v, cx| {
        let s = v.snapshot().unwrap().clone();
        let report = routesmith_application::CredentialReport {
            account: s.account.clone(),
            endpoint: s.preferences.ai.clone(),
            komoot: Ok(true),
            ai: Err("locked".into()),
            nextgis: Ok(false),
        };
        v.credentials.begin("all");
        assert_eq!(v.credential_status("ai"), "Checking access…");
        v.reconcile_outcome(Outcome::Credentials(report.clone()), None);
        v.check_profile_access(cx);
        assert_eq!(v.credential_status("komoot"), "Available");
        assert_eq!(v.credential_status("nextgis"), "Not set");
        assert!(v.credential_status("ai").contains("locked"));
        assert_eq!(v.access_warning().as_deref(), Some("Check access: AI"));
        assert!(!v.needs_ai_key());
        assert!(v.access_problem([false, true, false]).is_none());
        v.reconcile_outcome(Outcome::Notice("unrelated".into()), None);
        assert!(v.credential_status("ai").contains("locked"));
        v.remember_ai(true);
        for stale in [
            routesmith_application::CredentialReport {
                account: "different".into(),
                ..report.clone()
            },
            routesmith_application::CredentialReport {
                endpoint: "https://other.invalid".into(),
                ..report
            },
        ] {
            v.reconcile_outcome(Outcome::Credentials(stale), None);
        }
        assert_eq!(v.credential_status("ai"), "Available");
        assert_eq!(v.credential_status("komoot"), "Available");
        assert!(v.access_warning().is_none());
    });
}

#[gpui_kit::test]
fn offline_account_and_reopen_use_only_the_disposable_store(cx: &mut TestAppContext) {
    let controller = ready(cx);
    cx.read(|cx| {
        let state = controller.read(cx);
        let index = state.index.as_ref().unwrap();
        let s = &index.snapshot;
        assert!(s.synthetic && s.inventory.refreshed.is_some());
        assert_eq!(index.shelf("all").count, 9);
        assert_eq!(index.shelf("archive").count, 2);
        assert_eq!(s.inventory.routes.len(), 11);
        assert!(s.history.is_empty() && !s.policy.enabled && !s.schedule.enabled);
        assert!(s.schedule.revision.is_none() && s.schedule.account.is_none());
        assert_eq!(s.schedule.state, "off");
        let sandbox = Path::new(&s.data).parent().unwrap();
        assert!(sandbox.starts_with(std::env::temp_dir()));
        assert_eq!(sandbox.join("Data"), Path::new(&s.data));
        assert_eq!(sandbox.join("Cache"), Path::new(&s.cache));
        let desktop = state.desktop.as_ref().unwrap();
        let reopened = desktop.reopen();
        assert_eq!(read(&reopened).unwrap().version, s.version);
        for interactive in [false, true] {
            assert!(
                desktop
                    .credentials(&scope(s), interactive)
                    .err()
                    .unwrap()
                    .contains("never accesses credentials")
            );
        }
        for service in ["komoot", "ai", "nextgis"] {
            let refusal = desktop
                .provider(&scope(s), service, false, None)
                .unwrap_err();
            assert!(refusal.contains("never accesses credentials"));
        }
    });
}

#[test]
fn new_process_does_not_inherit_the_first_library() {
    const OWNER: &str = "ROUTESMITH_TEST_PARENT_SANDBOX";
    let app = open(Some("standard"), &|_| {}).unwrap();
    let s = read(&app).unwrap();
    assert!(!s.organization.assignments[LAKESIDE].favorite);
    if let Ok(parent) = std::env::var(OWNER) {
        assert_ne!(s.data, parent);
        assert!(Path::new(&parent).exists());
        assert!(Path::new(&s.data).starts_with(std::env::temp_dir()));
        assert!(Path::new(&s.cache).starts_with(std::env::temp_dir()));
        return;
    }

    app.edit(
        &scope(&s),
        Edit::Favorite {
            id: LAKESIDE.into(),
            value: true,
        },
    )
    .unwrap();
    let profile = Path::new(&s.data).parent().unwrap().join("profile");
    std::fs::create_dir(&profile).unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "controller::tests::new_process_does_not_inherit_the_first_library",
        ])
        .env(OWNER, &s.data)
        .env("HOME", &profile)
        .env("USERPROFILE", &profile)
        .env("XDG_STATE_HOME", &profile)
        .env("XDG_CACHE_HOME", &profile)
        .env("LOCALAPPDATA", &profile)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    assert_eq!(std::fs::read_dir(profile).unwrap().count(), 0);
    let reopened = read(&app.reopen()).unwrap();
    assert!(reopened.organization.assignments[LAKESIDE].favorite);
}

#[gpui_kit::test]
fn losing_the_observing_view_keeps_the_accepted_command_and_result(cx: &mut TestAppContext) {
    struct Child;
    impl gpui_kit::Render for Child {
        fn render(
            &mut self,
            _: &mut gpui_kit::Window,
            _: &mut Context<Self>,
        ) -> impl gpui_kit::IntoElement {
            gpui_kit::div()
        }
    }

    let controller = ready(cx);
    let observer = cx.new(|cx| {
        cx.observe(&controller, |_: &mut Child, _, cx| cx.notify())
            .detach();
        Child
    });
    let weak = observer.downgrade();
    controller.update(cx, |state, cx| {
        state.favorite(LAKESIDE, cx);
        state.favorite(LAKESIDE, cx);
        assert!(state.busy);
        drop(observer);
    });
    assert!(weak.upgrade().is_none());
    cx.run_until_parked();
    controller.update(cx, |state, cx| {
        assert_eq!(state.error, None);
        assert!(state.snapshot().unwrap().organization.assignments[LAKESIDE].favorite);
        assert_eq!(state.generation, 2);
        state.refresh(cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let state = controller.read(cx);
        let s = state.snapshot().unwrap();
        assert!(!state.busy && state.error.is_none());
        assert!(s.organization.assignments[LAKESIDE].favorite);
        assert_eq!(
            s.version,
            read(&state.desktop.as_ref().unwrap().reopen())
                .unwrap()
                .version
        );
    });
}

#[gpui_kit::test]
fn rejected_refresh_keeps_the_last_index_and_retry_recovers(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let before = controller.update(cx, |state, cx| {
        state.fail_next_refresh();
        state.refresh(cx);
        state.index.clone().unwrap()
    });
    cx.run_until_parked();
    controller.update(cx, |state, cx| {
        assert!(!state.busy && state.error.is_some());
        assert!(Arc::ptr_eq(&before, state.index.as_ref().unwrap()));
        // An external writer makes a plain resubmission of the original scope fail.
        let other = state.desktop.as_ref().unwrap().reopen();
        other
            .edit(
                &scope(&before.snapshot),
                Edit::Favorite {
                    id: LAKESIDE.into(),
                    value: true,
                },
            )
            .unwrap();
        state.retry(cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let state = controller.read(cx);
        assert!(!state.busy && state.error.is_none());
        assert!(!Arc::ptr_eq(&before, state.index.as_ref().unwrap()));
        assert!(state.snapshot().unwrap().organization.assignments[LAKESIDE].favorite);
    });
}

#[test]
fn stop_and_revoke_reach_the_engine_while_the_writer_is_blocked() {
    // The deterministic GPUI test scheduler multiplexes both sessions onto
    // one thread. Use real dedicated sessions for this blocking checkpoint.
    let dispatcher = Arc::new(ThreadedDispatcher::new());
    let workers = Workers::new(&BackgroundExecutor::new(dispatcher.clone()));
    let scheduler = gpui_kit::ForegroundExecutor::new(dispatcher);
    let app = open(Some("standard"), &|_| {}).unwrap();
    let initial = read(&app).unwrap();
    let requested = scope(&initial);
    let writer = app.clone();
    let (started, job) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let timeout = Duration::from_secs(10);
    let command = workers.commands.spawn(async move {
        writer.refresh(&requested, |event| {
            if !event.finished {
                started.send(event).unwrap();
                gate.recv_timeout(timeout)
                    .expect("controls stranded behind writer");
            }
        })
    });
    let Progress { account, job, .. } = job.recv_timeout(timeout).unwrap();
    let stop = Control::Stop {
        account: account.clone(),
        job,
    };
    scheduler
        .block_on(workers.control(app.clone(), stop))
        .unwrap();
    scheduler
        .block_on(workers.control(app.clone(), Control::Revoke { account }))
        .unwrap();
    resume.send(()).unwrap();
    assert!(
        scheduler
            .block_on(command)
            .unwrap_err()
            .contains("Refresh stopped")
    );
    let final_state = read(&app).unwrap();
    assert_eq!(final_state.inventory.refreshed, initial.inventory.refreshed);
    assert_eq!(final_state.policy.revision, initial.policy.revision + 1);
}

#[gpui_kit::test]
fn stale_events_cannot_replace_the_active_command_or_its_result(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let other = Arc::new(Desktop::open().unwrap());
    other
        .connect(None, "alternate".into(), String::new())
        .unwrap();
    other
        .refresh(&scope(&read(&other).unwrap()), |_| {})
        .unwrap();
    let foreign = Arc::new(LibraryIndex::new(Arc::new(read(&other).unwrap())));
    let foreign_progress = other.progress().unwrap().unwrap();
    let (generation, event) = controller.update(cx, |state, cx| {
        let mut event = state.desktop.as_ref().unwrap().progress().unwrap().unwrap();
        event.finished = false;
        assert_ne!(event.account, foreign.snapshot.account);
        state.refresh(cx);
        let current = state.generation;
        assert!(!state.observe(current, foreign_progress));
        assert!(!state.publish(current - 1, Ok((other, Some(foreign)))));
        assert!(!state.observe(current - 1, event.clone()));
        assert!(!state.publish(current - 1, Err(Failure::Command("late".into()))));
        assert!(state.observe(current, event.clone()));
        assert!(!state.observe(current, event.clone()));
        let next = Progress {
            sequence: event.sequence + 1,
            ..event.clone()
        };
        assert!(!state.observe(
            current,
            Progress {
                job: "other".into(),
                ..next.clone()
            }
        ));
        assert!(!state.observe(
            current,
            Progress {
                completed: 0,
                ..next.clone()
            }
        ));
        assert!(state.observe(
            current,
            Progress {
                finished: true,
                ..next.clone()
            }
        ));
        assert!(state.busy);
        (current, next)
    });
    cx.run_until_parked();
    controller.update(cx, |state, _| {
        assert!(!state.observe(generation, event));
        assert!(!state.publish(generation, Err(Failure::Command("late".into()))));
        assert!(state.progress.is_none() && state.error.is_none() && !state.busy);
    });
}

#[gpui_kit::test]
fn losing_the_account_hides_previous_results_and_retry_opens_a_new_sandbox(
    cx: &mut TestAppContext,
) {
    for switched in [false, true] {
        let controller = ready(cx);
        let old_path = controller.update(cx, |state, cx| {
            let other = state.desktop.as_ref().unwrap().reopen();
            let original = state.snapshot().unwrap();
            let path = original.data.clone();
            if switched {
                other
                    .connect(Some(scope(original)), "alternate".into(), String::new())
                    .unwrap();
            } else {
                other.disconnect(&scope(original)).unwrap();
            }
            state.refresh(cx);
            path
        });
        cx.run_until_parked();
        controller.update(cx, |state, cx| {
            assert!(state.index.is_none() && state.desktop.is_none());
            assert!(state.error.is_some());
            state.retry(cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = controller.read(cx);
            let fresh = state.snapshot().unwrap();
            assert_ne!(fresh.data, old_path);
            assert_eq!(fresh.inventory.routes.len(), 11);
            assert!(state.error.is_none());
        });
    }
}

#[gpui_kit::test]
fn smart_search_is_saved_once_with_its_criteria_and_survives_reopen(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let mut query = crate::model::blank("all");
    query.search = "Ojców".into();
    query.distance = "lt50".into();
    let save = |state: &mut Controller, cx: &mut Context<Controller>| {
        state.organize(
            Edit::Create {
                name: "Local rides".into(),
                kind: Kind::Smart,
                query: Some(query.clone()),
            },
            cx,
        );
    };
    controller.update(cx, |state, cx| {
        save(state, cx);
        save(state, cx);
    });
    cx.run_until_parked();
    controller.update(cx, |state, cx| {
        assert_eq!(state.error, None);
        let reopened = read(&state.desktop.as_ref().unwrap().reopen()).unwrap();
        let mut saved = reopened
            .organization
            .collections
            .iter()
            .filter(|s| s.name == "Local rides");
        let collection = saved.next().unwrap();
        assert_eq!(collection.kind, Kind::Smart);
        assert_eq!(collection.query.as_ref(), Some(&query));
        assert!(saved.next().is_none());
        assert_eq!(state.snapshot().unwrap().version, reopened.version);
        // A later duplicate goes through the service's validation.
        save(state, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let state = controller.read(cx);
        assert!(state.error.as_ref().unwrap().contains("unique"));
        assert_eq!(
            state
                .snapshot()
                .unwrap()
                .organization
                .collections
                .iter()
                .filter(|s| s.name == "Local rides")
                .count(),
            1
        );
    });
}

#[gpui_kit::test]
fn changing_each_category_never_starts_an_action_or_grants_permission(cx: &mut TestAppContext) {
    let controller = ready(cx);
    let original = cx.read(|cx| controller.read(cx).snapshot().unwrap().clone());
    let mut expected = original.preferences.clone();
    for (titles, descriptions, stops) in [
        (false, true, true),
        (false, false, true),
        (false, false, false),
        (true, false, false),
    ] {
        (expected.titles, expected.descriptions, expected.stops) = (titles, descriptions, stops);
        controller.update(cx, |state, cx| {
            state.save_preferences(
                |p| {
                    (p.titles, p.descriptions, p.stops) = (titles, descriptions, stops);
                },
                cx,
            );
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let state = controller.read(cx);
            assert_eq!(state.error, None);
            let s = read(&state.desktop.as_ref().unwrap().reopen()).unwrap();
            assert_eq!(s.preferences, expected);
            assert_eq!(s.inventory.refreshed, original.inventory.refreshed);
            assert_eq!(s.organization, original.organization);
            assert_eq!(s.policy.revision, original.policy.revision);
            assert!(s.history.is_empty() && !s.policy.enabled && !s.schedule.enabled);
            assert!(s.schedule.revision.is_none());
        });
    }
}

mod operations;
