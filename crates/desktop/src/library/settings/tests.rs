use crate::tests::Preview;
use gpui_kit::{
    TestAppContext, px,
    test::{TestQueryExt, TestWindowExt},
};

#[gpui_kit::test]
fn each_setting_saves_independently_and_survives_reopen(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    let current = |cx: &TestAppContext| {
        cx.read(|cx| {
            p.view
                .read(cx)
                .controller
                .read(cx)
                .snapshot()
                .unwrap()
                .clone()
        })
    };
    let initial = current(cx);
    p.click("Settings", cx);
    p.click("Opening view, List", cx);
    p.click("Grid", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("Radius").disabled(), Some(true))
    });
    p.click("Choose home", cx);
    p.check(cx, |w, cx| {
        w.click("Town or coordinates", cx);
        w.input("Krakow", cx);
    });
    p.click("Save home", cx);
    p.click("Radius, 10 km", cx);
    p.click("20 km", cx);
    p.click("Units, Kilometers & meters", cx);
    p.click("Miles & feet", cx);
    p.check(cx, |window, cx| {
        assert!(window.try_find("save-settings").is_none());
        assert!(window.try_find("revert").is_none());
        assert!(window.find_by_label("Radius, 12.4 mi").visible());
        let view = p.view.read(cx);
        assert!(view.grid);
        assert!(
            view.results
                .as_ref()
                .unwrap()
                .matches
                .summary
                .contains(" mi")
        );
    });
    let mut expected = initial.preferences.clone();
    expected.imperial = true;
    expected.view = "grid".into();
    expected.home = Some(routesmith_application::Home {
        name: "Kraków".into(),
        lat: 50.061,
        lon: 19.937,
        radius: 20,
    });
    assert_eq!(current(cx).preferences, expected);
    p.click("Update preferences", cx);
    p.click("Descriptions", cx);
    expected.descriptions = false;
    assert_eq!(current(cx).preferences, expected);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("settings-summary").label(),
            Some("Saved · Route titles, Stops · Review before applying")
        );
    });
    p.click("Run notifications", cx);
    expected.notifications = !expected.notifications;
    p.click("Library & data", cx);
    p.click("Units, Miles & feet", cx);
    p.click("Kilometers & meters", cx);
    expected.imperial = false;
    p.check(cx, |w, cx| {
        let view = p.view.read(cx);
        assert!(
            view.results
                .as_ref()
                .unwrap()
                .matches
                .summary
                .contains(" km")
        );
        assert!(w.find_by_label("Radius, 20 km").visible());
        view.controller.clone().update(cx, |c, cx| c.reopen(cx));
    });
    let saved = current(cx);
    assert_eq!(saved.preferences, expected);
    assert!(saved.history.is_empty() && !saved.policy.enabled);
    assert_eq!(saved.policy.revision, initial.policy.revision);
    assert_eq!(saved.inventory.refreshed, initial.inventory.refreshed);
    assert!(saved.schedule.revision.is_none());
}

#[gpui_kit::test]
fn failed_autosave_keeps_the_saved_value_and_offers_recovery(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    p.click("Settings", cx);
    p.click("Update preferences", cx);
    let service = cx.read(|cx| p.view.read(cx).controller.clone());
    service.update(cx, |c, cx| {
        c.save_preferences(|prefs| prefs.time = "bad".into(), cx)
    });
    cx.run_until_parked();
    p.check(cx, |w, _| {
        assert!(w.find("status").label().unwrap().contains("local time"));
        assert!(w.find_by_label("Local time · 08:00").visible());
    });
    p.click("Reload settings", cx);
    p.check(cx, |w, _| assert!(w.try_find("retry").is_none()));
    for action in ["Cancel", "Save time"] {
        p.click("Local time · 08:00", cx);
        p.check(cx, |w, cx| {
            w.press(
                if cfg!(target_os = "macos") {
                    "cmd-a"
                } else {
                    "ctrl-a"
                },
                cx,
            );
            w.input("09:15", cx);
        });
        p.click(action, cx);
    }
    p.check(cx, |w, cx| {
        assert!(w.find_by_label("Local time · 09:15").visible());
        let s = service.read(cx).snapshot().unwrap();
        assert!(!s.schedule.enabled && s.schedule.revision.is_none());
    });
}

#[gpui_kit::test]
fn settings_and_update_preferences_keep_work_actions_above_the_window_edge(
    cx: &mut TestAppContext,
) {
    for (width, height) in [(1440., 940.), (1280., 800.), (1024., 720.)] {
        let p = Preview::open(width, height, cx);
        let mut heading = None;
        p.check(cx, |w, _| heading = Some(w.find("heading").bounds()));
        let heading = heading.unwrap();
        for page in ["Settings", "Update preferences"] {
            if width < 1200. && page == "Settings" {
                p.click("Browse", cx);
            }
            p.click(page, cx);
            p.check(cx, |window, _| {
                let title = window.find("heading");
                assert_eq!(title.label(), Some("Settings"));
                assert_eq!(title.bounds().origin, heading.origin);
                assert_eq!(title.bounds().size.height, heading.size.height);
                let footer = window.find("footer").bounds();
                assert_eq!(footer.size.height, px(84.));
                assert_eq!(footer.bottom(), px(height));
                let back = window.find_by_label("Back to library");
                assert!(back.visible() && back.bounds().right() <= px(width));
                assert!(back.bounds().top() >= footer.top());
                assert!(back.bounds().bottom() <= footer.bottom());
                if page == "Update preferences" && width == 1440. {
                    assert!(window.find("grant").bounds().bottom() <= footer.top());
                }
                if page == "Settings" && width == 1024. {
                    assert!(
                        f32::from(window.find("open-library").bounds().top() - px(575.)).abs()
                            <= 8.,
                        "{:?}",
                        window.find("open-library").bounds()
                    );
                }
                let controls = if page == "Settings" {
                    [
                        "Opening view, List",
                        "Units, Kilometers & meters",
                        "Radius, Off",
                    ]
                } else {
                    ["Route titles", "Descriptions", "Stops"]
                };
                for label in controls {
                    let control = window.find_by_label(label);
                    assert!(control.visible());
                    assert!(control.bounds().bottom() <= footer.top());
                    assert!(control.bounds().right() <= footer.right());
                }
            });
        }
    }
}

#[gpui_kit::test]
fn connections_keep_each_confirmation_scoped(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Settings", cx);
    p.click("Connections", cx);
    p.check(cx, |w, _| {
        for (service, name) in [
            ("komoot", "Komoot"),
            ("ai", "AI provider"),
            ("nextgis", "NextGIS"),
        ] {
            let id = format!("access-{service}");
            let label = format!("{name} · Offline sample");
            assert_eq!(w.find(id).label(), Some(label.as_str()));
        }
    });
    p.click("Manage", cx);
    p.click("Disconnect", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("cancel").focused(), Some(true))
    });
    p.click("Cancel", cx);
    p.check(cx, |w, _| assert!(w.try_find("close-service").is_none()));
    let service = cx.read(|cx| p.view.read(cx).controller.clone());
    service.update(cx, |c, cx| {
        c.error = Some("NextGIS · Secure storage is unavailable.".into());
        cx.notify();
    });
    p.click("Configure", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("ai").disabled(), Some(true));
        assert_eq!(w.find("credential-state").label(), Some("Offline sample"));
    });
    p.check(cx, |w, _| {
        assert!(w.try_find("provider-endpoint").is_none() && w.try_find("models").is_none())
    });
    for _ in 0..10 {
        let mut found = false;
        p.check(cx, |w, cx| {
            found = w.find("ai-advanced").focused() == Some(true);
            w.press(if found { "enter" } else { "tab" }, cx);
        });
        if found {
            break;
        }
    }
    p.click("Edit provider", cx);
    p.check(cx, |w, _| {
        assert!(w.find("Service endpoint").visible());
        assert!(w.find("Model").visible());
    });
    p.click("Cancel", cx);
    p.click("Configure", cx);
    p.check(cx, |w, cx| {
        assert!(w.try_find("models").is_none());
        w.click("ai-advanced", cx);
    });
    p.click("Analyst and pricing", cx);
    p.check(cx, |w, _| {
        assert!(w.find("Title analyst").visible());
        assert!(w.try_find("Model").is_none());
    });
    p.click("Cancel", cx);
    p.click("Advanced", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("private-points").disabled(), Some(true))
    });
    p.click("Service addresses", cx);
    p.check(cx, |w, _| {
        assert!(w.find("Overpass").visible());
        assert!(w.try_find("AI endpoint").is_none());
    });
    p.click("Cancel", cx);
    p.check(cx, |w, _| assert!(w.try_find("done").is_none()));
    p.check(cx, |w, _| assert!(w.find("manage-komoot").visible()));
    for (url, disabled) in [
        ("https://nominatim.openstreetmap.org/", true),
        ("https://example.org/", false),
    ] {
        service.update(cx, |c, cx| {
            c.save_preferences(|prefs| prefs.geocoder = url.into(), cx)
        });
        cx.run_until_parked();
        p.click("Advanced", cx);
        if disabled {
            p.check(cx, |w, _| {
                assert_eq!(w.find("private-points").disabled(), Some(true))
            });
            p.click("Done", cx);
        } else {
            p.click("Share private points", cx);
            p.click("Cancel", cx);
        }
        assert!(!cx.read(|cx| {
            service
                .read(cx)
                .snapshot()
                .unwrap()
                .preferences
                .private_points
        }));
    }
}

#[gpui_kit::test]
fn approval_and_schedule_are_independent(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    p.click("Settings", cx);
    p.click("Update preferences", cx);
    p.click("Apply automatically", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("Apply automatically").checked(), Some(true));
        assert_eq!(w.find("Review before applying").checked(), Some(false));
        assert!(w.find("Enable daily sync").visible());
    });
    for label in ["Route titles", "Descriptions", "Stops"] {
        p.click(label, cx);
    }
    p.check(cx, |w, _| {
        for label in ["Review before applying", "Apply automatically"] {
            assert_eq!(w.find(label).disabled(), Some(true));
            assert_eq!(w.find(label).checked(), Some(false));
        }
    });
    p.click("Stops", cx);
    p.check(cx, |w, _| {
        assert_eq!(w.find("Apply automatically").checked(), Some(true))
    });
    p.click("Review before applying", cx);
    p.click("Enable daily sync", cx);
    p.click("Cancel", cx);
    p.check(cx, |w, cx| {
        assert_eq!(w.find("Review before applying").checked(), Some(true));
        let s = p.view.read(cx).controller.read(cx).snapshot().unwrap();
        assert!(!s.schedule.enabled && !s.policy.enabled && s.history.is_empty());
    });
}

#[gpui_kit::test]
fn daily_schedule_refresh_and_pause_never_enable_deletion(cx: &mut TestAppContext) {
    let p = Preview::open(1440., 940., cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let service = cx.read(|cx| p.view.read(cx).controller.clone());
    let saved = |cx: &TestAppContext| cx.read(|cx| service.read(cx).snapshot().unwrap().clone());
    for name in [
        "Settings",
        "Update preferences",
        "Route titles",
        "Descriptions",
        "Stops",
        "Enable daily sync",
    ] {
        p.click(name, cx);
    }
    assert!(saved(cx).schedule.revision.is_none());
    p.check(cx, |w, cx| w.click("submit", cx));
    let active = saved(cx);
    assert!(active.schedule.enabled && !active.policy.enabled && active.history.is_empty());
    service.update(cx, |c, cx| {
        c.error = Some("Unrelated connection error".into());
        cx.notify();
    });
    p.click("Schedule details", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("schedule-state").label(),
            Some(active.schedule.message.as_str())
        )
    });
    p.click("Refresh status", cx);
    p.check(cx, |w, _| {
        assert_eq!(
            w.find("schedule-state").label(),
            Some(active.schedule.message.as_str())
        );
        assert!(w.find("check-again").visible());
    });
    p.click("Close", cx);
    p.click("Local time · 08:00", cx);
    p.check(cx, |w, cx| {
        w.press(
            if cfg!(target_os = "macos") {
                "cmd-a"
            } else {
                "ctrl-a"
            },
            cx,
        );
        w.input("12:30", cx);
    });
    p.click("Save time", cx);
    let paused = saved(cx);
    assert!(!paused.schedule.enabled && paused.schedule.revision.is_some());
    assert_eq!(paused.preferences.time, "12:30");
    p.click("Remove schedule", cx);
    p.check(cx, |w, cx| w.click("submit", cx));
    let removed = saved(cx);
    assert!(
        removed.schedule.revision.is_none()
            && !removed.policy.enabled
            && removed.history.is_empty()
    );
    assert_eq!(removed.preferences, paused.preferences);
}
