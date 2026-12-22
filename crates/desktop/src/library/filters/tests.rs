use crate::tests::Preview;
use gpui_kit::{TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
fn invalid_folder_name_stays_editable_and_correction_saves_the_original_scope(
    cx: &mut TestAppContext,
) {
    let p = Preview::open(1440., 940., cx);
    p.click("No folder, 2", cx);
    p.click("Filters", cx);
    p.click("Save smart folder", cx);
    p.check(cx, |window, cx| {
        window.click("folder-name", cx);
        window.input("KRAKOW", cx); // Conflicts with Kraków after Polish folding.
    });
    p.click("Save folder", cx);
    p.check(cx, |window, cx| {
        assert_eq!(window.find("folder-name").value(), Some("KRAKOW"));
        assert_eq!(window.find("folder-name").focused(), Some(true));
        assert!(
            window
                .find("folder-error")
                .label()
                .unwrap()
                .contains("unique")
        );
        let state = p.view.read(cx).controller.read(cx);
        assert!(!state.busy && state.error.is_none());
        window.input(" gravel", cx);
    });
    p.check(cx, |window, _| {
        assert!(window.try_find("folder-error").is_none());
        assert_eq!(window.find("folder-name").value(), Some("KRAKOW gravel"));
    });
    p.check(cx, |w, cx| w.press("enter", cx));
    p.check(cx, |window, cx| {
        assert!(window.try_find("folder-name").is_none());
        let state = p.view.read(cx).controller.read(cx);
        let saved = state
            .snapshot()
            .unwrap()
            .organization
            .collections
            .last()
            .unwrap();
        assert_eq!(saved.name, "KRAKOW gravel");
        assert_eq!(saved.query.as_ref().unwrap().base, "unfiled");
        assert_eq!(state.index.as_ref().unwrap().shelf(&saved.id).count, 2);
    });
}

#[gpui_kit::test]
fn cancelling_after_a_blank_name_leaves_the_library_unchanged(cx: &mut TestAppContext) {
    let p = Preview::open(1024., 720., cx);
    let version = cx.read(|cx| {
        p.view
            .read(cx)
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .version
            .clone()
    });
    p.click("Filters", cx);
    p.click("Save smart folder", cx);
    p.click("Save folder", cx);
    p.check(cx, |window, _| {
        assert!(window.find("folder-error").visible());
        assert_eq!(window.find("folder-name").focused(), Some(true));
    });
    p.click("Cancel", cx);
    p.check(cx, |window, cx| {
        assert!(window.try_find("folder-name").is_none());
        let state = p.view.read(cx).controller.read(cx);
        assert!(state.error.is_none());
        assert_eq!(state.snapshot().unwrap().version, version);
    });
}
