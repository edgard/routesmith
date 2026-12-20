use crate::tests::Preview;
use gpui_kit::{
    TestAppContext, px,
    test::{TestQueryExt, TestWindowExt},
};

#[gpui_kit::test]
fn each_form_retains_and_saves_only_its_own_draft(cx: &mut TestAppContext) {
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
    p.click("Grid", cx);
    p.click("20 km", cx);
    p.click("Miles & feet", cx);
    p.check(cx, |window, cx| {
        assert_eq!(window.find("status").label(), Some("Unsaved changes"));
        assert!(window.find_by_label("12.4 mi").visible());
        assert!(!p.view.read(cx).grid);
    });
    assert_eq!(current(cx).version, initial.version);
    p.click("Update preferences", cx);
    p.click("Route titles", cx);
    p.click("Descriptions", cx);
    p.click("Revert", cx);
    p.check(cx, |window, _| {
        for label in ["Route titles", "Descriptions", "Stops"] {
            assert_eq!(window.find_by_label(label).checked(), Some(true));
        }
        assert_eq!(window.find_by_label("Save changes").disabled(), Some(true));
    });
    p.click("Descriptions", cx);
    p.click("Save changes", cx);
    let mut expected = initial.preferences.clone();
    expected.descriptions = false;
    assert_eq!(current(cx).preferences, expected);

    p.click("Stops", cx);
    p.click("Library & data", cx);
    p.click("Save changes", cx);
    let saved = current(cx);
    expected.imperial = true;
    expected.view = "grid".into();
    expected.home = Some(routesmith_application::Home {
        name: "Kraków".into(),
        lat: 50.061,
        lon: 19.937,
        radius: 20,
    });
    assert_eq!(saved.preferences, expected);
    p.check(cx, |_, cx| {
        assert!(p.view.read(cx).grid);
        let results = p.view.read(cx).results.as_ref().unwrap();
        assert!(results.matches.summary.contains(" mi"));
        assert!(results.matches.summary.contains(" ft"));
    });
    p.click("Kilometers & meters", cx);
    p.click("Revert", cx);
    assert_eq!(current(cx).version, saved.version);
    p.click("Update preferences", cx);
    p.click("Save changes", cx);
    expected.stops = false;
    assert_eq!(current(cx).preferences, expected);
    p.click("Library & data", cx);
    p.click("Kilometers & meters", cx);
    p.click("Save changes", cx);
    expected.imperial = false;
    assert_eq!(current(cx).preferences, expected);
    p.check(cx, |_, cx| {
        let results = p.view.read(cx).results.as_ref().unwrap();
        assert!(results.matches.summary.contains(" km"));
        assert!(results.matches.summary.contains(" m ascent"));
    });
    let final_state = current(cx);
    assert!(final_state.history.is_empty() && !final_state.policy.enabled);
    assert_eq!(initial.policy.revision, final_state.policy.revision);
    assert_eq!(initial.inventory.refreshed, final_state.inventory.refreshed);
    assert!(final_state.schedule.revision.is_none());
}

#[gpui_kit::test]
fn a_concurrent_preferences_change_requires_reverting_the_stale_draft(cx: &mut TestAppContext) {
    let p = Preview::open(1280., 800., cx);
    p.click("Settings", cx);
    p.click("Grid", cx);
    p.update(cx, |_, cx| {
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, |controller, cx| {
                controller.save_preferences(|prefs| prefs.imperial = true, cx);
            });
    });
    p.check(cx, |window, _| {
        assert_eq!(window.find_by_label("Save changes").disabled(), Some(true));
        assert!(window.find("status").label().unwrap().contains("Revert"));
    });
    p.click("Revert", cx);
    p.check(cx, |window, cx| {
        let view = p.view.read(cx);
        let saved = view.controller.read(cx).snapshot().unwrap();
        assert!(saved.preferences.imperial && saved.preferences.view == "list");
        assert!(window.find_by_label("12.4 mi").visible());
        assert_eq!(window.find_by_label("Revert").disabled(), Some(true));
    });

    p.click("Grid", cx);
    p.click("Save changes", cx);
    p.check(cx, |window, _| {
        assert_eq!(
            window.find("status").label(),
            Some("Preferences saved for this preview.")
        );
    });
    // If someone later restores the old preference, a committed draft must
    // not reappear as an unsaved change.
    p.update(cx, |_, cx| {
        p.view
            .read(cx)
            .controller
            .clone()
            .update(cx, |controller, cx| {
                controller.save_preferences(|prefs| prefs.view = "list".into(), cx);
            });
    });
    p.check(cx, |window, cx| {
        assert!(!p.view.read(cx).grid);
        assert_eq!(window.find_by_label("Save changes").disabled(), Some(true));
        assert_eq!(window.find_by_label("Revert").disabled(), Some(true));
    });
}

#[gpui_kit::test]
fn settings_and_update_preferences_share_header_and_footer_geometry(cx: &mut TestAppContext) {
    for (width, height) in [(1440., 940.), (1280., 800.), (1024., 720.)] {
        let p = Preview::open(width, height, cx);
        let mut reference = None;
        p.check(cx, |window, _| {
            reference = Some((
                window.find("heading").bounds(),
                window.find("footer").bounds(),
            ));
        });
        let (heading, footer) = reference.unwrap();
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
                assert_eq!(window.find("footer").bounds(), footer);
                let save = window.find_by_label("Save changes");
                assert!(save.visible() && save.bounds().right() <= px(width));
                assert!(save.bounds().top() >= footer.top());
                assert!(save.bounds().bottom() <= footer.bottom());
                let controls = if page == "Settings" {
                    ["Grid", "Miles & feet", "50 km"]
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
