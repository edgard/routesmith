use super::*;
use gpui_kit::component::{Selectable, checkbox::Checkbox};
use routesmith_application::RouteUpdate;

impl Library {
    pub(super) fn update_button(&self, cx: &Context<Self>) -> Button {
        let state = self.controller.read(cx);
        Button::new("update")
            .primary()
            .bg(rgb(PINE))
            .h(px(44.))
            .label(format!("Update {}…", self.selection.ids().len()))
            .track_focus(&self.ops.update)
            .disabled(state.busy || state.revoking || self.selection.ids().is_empty())
            .on_click(cx.listener(|v, _, window, cx| v.open_update(window, cx)))
    }

    fn open_update(&self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.controller.read(cx);
        let Some(snapshot) = state.snapshot().cloned() else {
            return;
        };
        let ids = self.selection.ids().clone();
        if ids.is_empty() || state.busy || state.revoking {
            return;
        }
        let n = ids.len();
        let routes = format!("{n} route{}", if n == 1 { "" } else { "s" });
        let p = &snapshot.preferences;
        let draft = cx.new(|_| ([p.titles, p.descriptions, p.stops], p.automatic_updates));
        let owner = cx.weak_entity();
        window.focus(&self.ops.update, cx);
        let cancel = cx.focus_handle();
        let initial = cancel.clone();
        let scroll = gpui_kit::ScrollHandle::new();
        let opened = snapshot.clone();
        let current = move |view: &Library, cx: &App| {
            let service = view.controller.read(cx);
            !service.busy
                && !service.revoking
                && view.selection.ids() == &ids
                && service.snapshot().is_some_and(|s| Arc::ptr_eq(s, &opened))
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let (fields, automatic) = *draft.read(cx);
            let valid = owner.upgrade().is_some_and(|entity| current(entity.read(cx), cx));
            let mut options = div().flex().flex_wrap().gap(px(18.));
            for (i, (id, name)) in [
                ("update-title", "Titles"),
                ("update-description", "Descriptions"),
                ("update-stops", "Stops"),
            ].into_iter().enumerate() {
                let draft = draft.clone();
                options = options.child(
                    Checkbox::new(id)
                        .label(name)
                        .accessibility_label(name)
                        .checked(fields[i])
                        .on_change(move |on: &bool, window, cx| {
                            draft.update(cx, |v, _| v.0[i] = *on);
                            window.refresh();
                        })
                );
            }
            let mut modes = div().flex().flex_wrap().gap(px(8.));
            for (id, label, on) in [
                ("update-review", "Review before applying", false),
                ("update-auto", "Apply automatically", true),
            ] {
                let draft = draft.clone();
                modes = modes.child(
                    Button::new(id).label(label)
                        .toggled(automatic == on)
                        .selected(automatic == on)
                        .when(automatic == on, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                        .on_click(move |_, w, cx| {
                            draft.update(cx, |v, _| v.1 = on);
                            w.refresh()
                        })
                );
            }
            let (action, detail) = if !fields.contains(&true) {
                ("Check", "Check inventory and duplicates only. No paid analysis or edits.")
            } else if automatic {
                ("Update", "Save eligible changes to Komoot immediately. Manual and restored fields stay protected.")
            } else {
                ("Review", "Inspect suggestions before saving any changes to Komoot.")
            };
            let explanation = if valid {
                format!("{detail} No routes will be deleted.{}", crate::controller::disclosure(&snapshot, fields))
            } else {
                "Selection or library changed. Cancel and reopen Update.".into()
            };
            let body = div().id("update-options").test_support()
                .max_h(px(320.)).overflow_y_scroll().track_scroll(&scroll)
                .flex().flex_col().gap(px(16.))
                .child(format!("Komoot account {} · Selected routes only", snapshot.account))
                .child(options).child(modes)
                .child(div().id("update-disclosure").test_support()
                    .role(gpui_kit::Role::Label).aria_label(explanation.clone()).child(explanation));
            let (owner, current, draft) = (owner.clone(), current.clone(), draft.clone());
            let submit = Button::new("submit-update").label(format!("{action} {routes}"))
                .disabled(!valid).primary()
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        if !current(view, cx) { return }
                        let (fields, automatic) = *draft.read(cx);
                        let request = RouteUpdate {
                            ids: view.selection.ids().iter().cloned().collect(),
                            fields, automatic
                        };
                        window.close_dialog(cx);
                        view.ops.updating = Some(request.clone());
                        view.controller.update(cx, |c, cx| c.update_routes(request, cx));
                    });
                });
            dialog.title(format!("Update {routes}"))
                .width(px(560.*text_scale(cx))).centered().close_button(false)
                .entrance(DialogEntrance::None).child(body)
                .footer(DialogFooter::new().gap(px(12.))
                    .child(Button::new("cancel-update").track_focus(&cancel)
                        .label("Cancel").on_click(|_, w, cx| w.close_dialog(cx)))
                    .child(submit))
        });
        window.focus(&initial, cx);
    }
}
