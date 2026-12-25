use super::*;
use gpui_kit::component::{checkbox::Checkbox, radio::Radio};
use routesmith_application::{RouteUpdate, Run};

pub(super) fn summary(run: &Run) -> String {
    let mut text = format!("{} checked", run.checked);
    if run.deferred > 0 {
        text.push_str(&format!(" · {} with skipped fields", run.deferred));
    }
    if run.requests > 0 {
        text.push_str(&format!(
            " · {} AI request{}",
            run.requests,
            if run.requests == 1 { "" } else { "s" }
        ));
    }
    if run.uncertain_request {
        text.push_str(" · 1 possible AI request");
    }
    if run.requests > 0 || run.uncertain_request {
        text.push_str(&format!(
            " · Estimated cost: {}",
            super::history::estimated_cost(run)
        ));
    }
    text
}

impl Library {
    pub(super) fn update_button(&self, cx: &Context<Self>) -> Button {
        let state = self.controller.read(cx);
        Button::new("update")
            .main_action()
            .rounded(px(10.))
            .h(px(40.))
            .min_w(px(128.))
            .label("Update")
            .accessibility_label(format!("Update {}", self.selection.ids().len()))
            .track_focus(&self.ops.update)
            .disabled(
                state.needs_record()
                    || state.busy
                    || state.revoking
                    || self.selection.ids().is_empty(),
            )
            .on_click(cx.listener(|v, _, window, cx| v.open_update(None, window, cx)))
    }

    pub(super) fn open_update(
        &self,
        retry: Option<(RouteUpdate, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.controller.read(cx);
        let Some(snapshot) = state.snapshot().cloned() else {
            return;
        };
        let ids = self.selection.ids().clone();
        if let Some((request, message)) = &retry
            && (self.page != Page::Library
                || ids.len() != request.ids.len()
                || !ids.iter().all(|id| request.ids.contains(id)))
        {
            let message = message.clone();
            self.notice("LIBRARY   /   UPDATE", "Check your selection",
                move |_| div().child(message.clone()).child(style::detail_line("Selection changed",
                    "Check which routes are still available in this view before starting another update.")),
                |_| sheet_footer().child(style::dismiss("Close")), window, cx);
            return;
        }
        if ids.is_empty() || state.busy || state.revoking || state.needs_record() {
            return;
        }
        let n = ids.len();
        let routes = format!("{n} route{}", if n == 1 { "" } else { "s" });
        let Some(data) = self.results.as_ref() else {
            return;
        };
        let active = data.index.shelf("all").count;
        let scope = if n == active {
            "ALL ACTIVE ROUTES"
        } else if self.query.base != "all" || data.matches.rows.len() < active {
            "FILTERED SELECTION"
        } else {
            "SELECTED ROUTES"
        };
        let selection = if n == 1 {
            let Some(r) = snapshot
                .inventory
                .routes
                .iter()
                .find(|r| ids.contains(&r.id))
            else {
                return;
            };
            r.title.clone()
        } else if n == active {
            format!("All {n} active routes · Archive excluded")
        } else {
            format!(
                "{n} of {active} active routes · {}",
                if scope == "FILTERED SELECTION" {
                    "Filtered selection"
                } else {
                    "Selected routes"
                }
            )
        };
        let p = &snapshot.preferences;
        let (choices, intro) = match retry {
            Some((request, reason)) => ((request.fields, request.automatic), reason),
            None => (
                ([p.titles, p.descriptions, p.stops], p.automatic_updates),
                if snapshot.synthetic {
                    "Update checks the offline sample first.".into()
                } else {
                    "Update checks Komoot first. Choices apply once.".into()
                },
            ),
        };
        let draft = cx.new(|_| choices);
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
        window.open_dialog(cx, move |dialog, window, cx| {
            let (fields, automatic) = *draft.read(cx);
            let valid = owner
                .upgrade()
                .is_some_and(|entity| current(entity.read(cx), cx));
            if !valid {
                let owner = owner.clone();
                return sheet(dialog, "LIBRARY   /   UPDATE", "Review your selection")
                    .width(px(560. * text_scale(cx)))
                    .child("The selection or library changed while Update was open. No changes were sent from this dialog.")
                    .child(style::detail_line("Check the current routes", "Open the library and choose Update again when you’re ready."))
                    .footer(sheet_footer().child(style::dismiss("Close").track_focus(&cancel))
                        .child(Button::new("recheck-selection").main_action().label("Open library")
                        .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                        .on_click(move |_,w,cx| {
                            w.close_dialog(cx);
                            let _ = owner.update(cx,|v,cx| v.navigate(Page::Library,w,cx));
                        })));
            }
            let spacious = window.viewport_size().height >= px(720.) && text_scale(cx) == 1.;
            let mut options = div().flex().flex_none().flex_wrap().gap(px(24.)).py(px(8.));
            for (i, (id, name)) in [
                ("update-title", "Titles"),
                ("update-description", "Descriptions"),
                ("update-stops", "Stops"),
            ]
            .into_iter()
            .enumerate()
            {
                let draft = draft.clone();
                options = options.child(
                    Checkbox::new(id)
                        .font_weight(FontWeight::SEMIBOLD)
                        .label(name)
                        .accessibility_label(name)
                        .checked(fields[i])
                        .on_change(move |on: &bool, window, cx| {
                            draft.update(cx, |v, _| v.0[i] = *on);
                            window.refresh();
                        }),
                );
            }
            let check_only = !fields.contains(&true);
            let mode_padding = if spacious { 21. } else { 10. };
            let mut modes = div()
                .flex_none()
                .flex()
                .flex_col()
                .border_b_1()
                .border_color(rgb(RULE));
            for (id, label, why, on) in [
                (
                    "update-review",
                    "Review before applying",
                    "Check suggestions and choose what to save for each ride.",
                    false,
                ),
                (
                    "update-auto",
                    "Apply automatically",
                    "Save eligible changes to Komoot as soon as they’re ready.",
                    true,
                ),
            ] {
                let draft = draft.clone();
                modes = modes.child(
                    div()
                        .py(px(mode_padding))
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .child(
                            Radio::new(id)
                                .font_weight(FontWeight::SEMIBOLD)
                                .label(label)
                                .accessibility_label(label)
                                .disabled(check_only)
                                .checked(!check_only && automatic == on)
                                .on_change(move |_, w, cx| {
                                    draft.update(cx, |v, _| v.1 = on);
                                    w.refresh()
                                }),
                        )
                        .child(
                            div()
                                .pl(px(24.))
                                .text_size(text_units(14.))
                                .text_color(rgb(SLATE))
                                .child(why),
                        ),
                );
            }
            let (action, detail) = if check_only {
                (
                    "Check",
                    "Check inventory and exact duplicates only. No AI requests or edits.",
                )
            } else if automatic {
                ("Update", "Manual and restored fields stay protected.")
            } else {
                ("Review", "Manual and restored fields stay protected.")
            };
            let explanation = format!(
                "{detail} No routes will be deleted.{}",
                crate::controller::disclosure(&snapshot, fields, !automatic, n)
            );
            // Keep the frame still as disclosure text changes. Connected accounts
            // also need room for provider details and possible charges.
            let body_limit = if !snapshot.synthetic {
                410. * text_scale(cx)
            } else if text_scale(cx) > 1. {
                424.
            } else if spacious {
                384.
            } else {
                324.
            };
            let body = prompt::keyboard_scroll(div().id("update-options"), &scroll)
                .test_support()
                .h(px((f32::from(window.viewport_size().height) - 276.).clamp(210., body_limit)))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(if spacious { 16. } else { 12. }))
                .child(
                    div()
                        .text_color(rgb(SLATE))
                        .flex_none()
                        .id("update-intro").test_support().role(gpui_kit::Role::Status)
                        .aria_label(intro.clone())
                        .child(intro.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .bg(rgb(TINT))
                        .rounded(px(8.))
                        .border_l_4()
                        .border_color(rgb(ACCENT))
                        .px(px(16.))
                        .py(px(10.))
                        .text_color(rgb(PINE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .id("update-scope")
                        .test_support()
                        .role(gpui_kit::Role::Label)
                        .aria_label(selection.clone())
                        .child(selection.clone()),
                )
                .child(options)
                .child(modes)
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(SLATE))
                        .text_size(text_units(14.))
                        .id("update-disclosure")
                        .test_support()
                        .role(gpui_kit::Role::Label)
                        .aria_label(explanation.clone())
                        .child(explanation),
                );
            let (owner, current, draft) = (owner.clone(), current.clone(), draft.clone());
            let submit = Button::new("submit-update")
                .label(format!("{action} {routes}"))
                .main_action()
                .min_w(text_units(172. + 10. * n.ilog10() as f32))
                .on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        if !current(view, cx) {
                            return;
                        }
                        let (fields, automatic) = *draft.read(cx);
                        let request = RouteUpdate {
                            ids: view.selection.ids().iter().cloned().collect(),
                            fields,
                            automatic: automatic && fields.contains(&true),
                        };
                        window.close_dialog(cx);
                        view.ops.updating = Some(request.clone());
                        view.controller
                            .update(cx, |c, cx| c.update_routes(request, cx));
                    });
                });
            sheet(
                dialog,
                &format!("LIBRARY   /   {scope}   /   ACCOUNT {}", snapshot.account),
                format!("Update {routes}"),
            )
            .width(px(610. * text_scale(cx)))
            .child(body)
            .footer(
                sheet_footer()
                    .child(
                        Button::new("cancel-update")
                            .secondary_action()
                            .track_focus(&cancel)
                            .label("Cancel")
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    )
                    .child(submit),
            )
        });
        window.focus(&initial, cx);
    }

    pub(super) fn update_result(
        &self,
        run: &Run,
        check_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let heading = match run.status.as_str() {
            "stopped" => "Update stopped".to_owned(),
            "failed" => "Update incomplete".to_owned(),
            _ if run.updated > 0 => format!(
                "Updated {} route{}",
                run.updated,
                if run.updated == 1 { "" } else { "s" }
            ),
            _ if check_only => "Route check complete".to_owned(),
            _ if run.deferred > 0 => "No verified edits available".to_owned(),
            _ if !run.message.is_empty() => "Kept existing values".to_owned(),
            _ if run.source == "Analysis" && run.proposed > 0 => "Suggestions ready".to_owned(),
            _ if run.proposed > 0 => "No automatic edits available".to_owned(),
            _ => "No edits needed".to_owned(),
        };
        let details = if run.status == "failed" {
            run.message.clone()
        } else if run.updated > 0 {
            format!(
                "Saved and verified {}. You can restore previous values in History.",
                history::field_counts(run)
            )
        } else if check_only && run.status == "completed" {
            format!(
                "{} exact duplicate pair{} in the library. No edits or AI requests were made.",
                run.pairs,
                if run.pairs == 1 { "" } else { "s" }
            )
        } else if run.status == "completed" && run.source == "Analysis" && run.proposed > 0 {
            format!(
                "{} ready for review. Nothing was saved to Komoot.",
                run.proposed
            )
        } else if run.proposed > 0 && run.status == "unchanged" && run.message.is_empty() {
            "No suggestions were eligible for automatic saving. Choose Review before applying to inspect them.".into()
        } else {
            "No changes were sent to Komoot.".into()
        };
        let stats = summary(run);
        let protection = matches!(run.status.as_str(), "completed" | "unchanged")
            && run.updated == 0
            && !run.message.is_empty();
        let reasons = run
            .gaps
            .values()
            .flatten()
            .chain(protection.then_some(&run.message))
            .collect::<std::collections::BTreeSet<_>>();
        let mut gaps = reasons
            .iter()
            .take(4)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if reasons.len() > 4 {
            gaps.push_str("\nView History for all reasons by route.");
        }
        let target = run.id.clone();
        let focus = cx.focus_handle();
        let initial = focus.clone();
        self.notice(
            "LIBRARY   /   UPDATE",
            heading,
            move |_| {
                div()
                    .child(details.clone())
                    .when(!gaps.is_empty(), |d| {
                        d.child(
                            style::detail_line("Left unchanged", gaps.clone())
                                .id("update-reasons")
                                .test_support()
                                .role(gpui_kit::Role::Label)
                                .aria_label(gaps.clone()),
                        )
                    })
                    .child(
                        div()
                            .mt(px(16.))
                            .id("update-summary")
                            .test_support()
                            .role(gpui_kit::Role::Status)
                            .aria_label(stats.clone())
                            .child(stats.clone()),
                    )
            },
            move |cx| {
                let target = target.clone();
                sheet_footer()
                    .child(
                        Button::new("result-history")
                            .secondary_action()
                            .label("View history")
                            .on_click(cx.listener(move |v, _, w, cx| {
                                w.close_dialog(cx);
                                v.ops.history_id = Some(target.clone());
                                v.navigate(Page::History, w, cx);
                            })),
                    )
                    .child(
                        Button::new("result-done")
                            .main_action()
                            .label("Done")
                            .track_focus(&focus)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    )
            },
            window,
            cx,
        );
        window.focus(&initial, cx);
    }
}
