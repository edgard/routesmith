//! One modal per prepared intent. The service owns the token and the worker
//! lifetime. A button can only submit the preview currently on screen.
use super::*;
use crate::controller::Intent;
use gpui_kit::component::dialog::DialogId;

#[cfg(test)]
mod tests;

pub(super) struct Operations {
    pub(super) connecting: bool,
    refreshing: bool,
    dismissed_issue: Option<String>,
    pub(super) refresh_error: Option<String>,
    submitted: Option<Intent>,
    dialog: Option<(u64, DialogId, Intent)>,
    pub(super) updating: Option<routesmith_application::RouteUpdate>,
    pub(super) update: FocusHandle,
    pub(super) export: FocusHandle,
    review: FocusHandle,
    pub(super) duplicates: FocusHandle,
    pub(super) restore: FocusHandle,
    pub(super) grant: FocusHandle,
    pub(super) history_focus: FocusHandle,
    pub(super) history_id: Option<String>,
    pub(super) restore_selection: history::RestoreSelection,
}

impl Operations {
    pub(super) fn new(cx: &App) -> Self {
        let button = || cx.focus_handle().tab_stop(true);
        Self {
            connecting: false,
            refreshing: false,
            dismissed_issue: None,
            refresh_error: None,
            submitted: None,
            dialog: None,
            updating: None,
            update: button(),
            export: button(),
            review: button(),
            duplicates: button(),
            restore: button(),
            grant: button(),
            history_focus: button(),
            history_id: None,
            restore_selection: Default::default(),
        }
    }
}

impl Library {
    pub(super) fn operation_buttons(&self, cx: &Context<Self>) -> Vec<Button> {
        let service = self.controller.read(cx);
        let mut buttons = vec![];
        if self
            .results
            .as_ref()
            .is_some_and(|data| data.index.shelf(&self.query.base).archived)
        {
            return buttons;
        }
        if !self.selection.ids().is_empty() {
            return vec![self.update_button(cx)];
        }
        // Before analysis the exact copy is already available in Duplicates.
        // Show it in the combined review queue once there are proposals.
        let count = if service
            .snapshot()
            .is_some_and(|s| !s.suggestions.is_empty())
        {
            self.review.len()
        } else {
            0
        };
        if count > 0 {
            buttons.push(
                Button::new("review")
                    .command()
                    .label(format!("Review queue · {count}"))
                    .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                    .track_focus(&self.ops.review)
                    .on_click(cx.listener(|v, _, window, cx| {
                        window.focus(&v.ops.review, cx);
                        v.enter_review(window, cx);
                    })),
            );
        }
        buttons
    }

    pub(super) fn operation_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.controller.read(cx);
        if self.ops.dismissed_issue.is_some()
            && service.error.is_none()
            && !service
                .snapshot()
                .is_some_and(|s| s.history.iter().any(history::pending))
        {
            self.ops.dismissed_issue = None;
        }
        let mut failed_preview = None;
        if let Some((id, dialog, _)) = &self.ops.dialog {
            let (id, dialog) = (*id, *dialog);
            if service.pending.as_ref().is_some_and(|p| p.id == id) {
                window.refresh();
            } else if !service.preparing(id) {
                failed_preview = self.ops.dialog.take().map(|(_, _, intent)| intent);
                window.close_dialog_by_id(dialog, cx);
            }
        }
        let service = self.controller.read(cx);
        if service.busy {
            return;
        }
        let submitted = self.ops.submitted.take();
        let snapshot = service.snapshot().cloned();
        let last = service.last_run.clone();
        let error = service.error.clone();
        let needs_record = service.needs_record();
        if let Some(run) = &service.last_run {
            self.ops.history_id = Some(run.clone());
            if self.page == Page::History && self.ops.restore.is_focused(window) {
                window.focus(&self.ops.history_focus, cx);
            }
        }
        let connecting = std::mem::take(&mut self.ops.connecting);
        let refreshing = std::mem::take(&mut self.ops.refreshing);
        if refreshing || connecting {
            self.ops.refresh_error = error
                .clone()
                .filter(|_| snapshot.is_some() && !needs_record);
        }
        let request = self.ops.updating.take();
        if let Some(s) = snapshot.as_ref().filter(|_| !window.has_active_dialog(cx)) {
            let run = s.history.iter().find(|r| Some(&r.id) == last.as_ref());
            let failure = error.or_else(|| {
                run.filter(|r| r.status == "failed")
                    .map(|r| r.message.clone())
            });
            if let Some(message) = failure {
                if needs_record {
                    self.record_issue(message, window, cx);
                    return;
                }
                if connecting || refreshing {
                    self.refresh_issue(message, window, cx);
                    return;
                }
                if s.history.iter().any(history::pending) {
                    return;
                }
                if let Some(request) = request {
                    if let Some(run) = run.filter(|r| r.updated > 0 || !r.changes.is_empty()) {
                        self.update_result(run, false, window, cx);
                    } else if request.fields[0]
                        && (message.starts_with("Set up an AI key for this destination")
                            || message.starts_with("The AI provider could not complete"))
                    {
                        self.provider_issue(message, request, window, cx);
                    } else {
                        if message == routesmith_application::UPDATE_CHANGED {
                            self.ops.refresh_error = None;
                        }
                        self.open_update(Some((request, message)), window, cx);
                    }
                    return;
                }
                if matches!(failed_preview, Some(Intent::Edit { .. })) {
                    self.notice(
                        "REVIEW   /   SUGGESTIONS",
                        "Couldn’t prepare these edits",
                        move |_| div().child(message.clone()),
                        |_| sheet_footer().child(style::dismiss("Back to review")),
                        window,
                        cx,
                    );
                    return;
                }
                let title = match submitted.as_ref().or(failed_preview.as_ref()) {
                    Some(Intent::Edit { .. }) => Some("Check the route in Komoot"),
                    Some(Intent::Remove { .. }) => Some("Check both copies again"),
                    Some(Intent::Restore { .. }) => Some("Review the restore again"),
                    _ => None,
                };
                if let Some(title) = title {
                    self.notice(
                        "LIBRARY   /   REVIEW REQUIRED",
                        title,
                        move |_| {
                            div().child(message.clone()).child(style::detail_line(
                                "Review current routes",
                                "Refresh from Komoot and review the current values before confirming again.",
                            ))
                        },
                        |cx| {
                            sheet_footer().child(style::dismiss("Close")).child(
                                Button::new("recover-refresh")
                                    .main_action()
                                    .label("Refresh from Komoot")
                                    .on_click(cx.listener(|v, _, w, cx| {
                                        w.close_dialog(cx);
                                        v.retry_read(cx);
                                    })),
                            )
                        },
                        window,
                        cx,
                    );
                    return;
                }
            } else if matches!(submitted, Some(Intent::Export(..)))
                && let Some(result) = &self.controller.read(cx).export_report
            {
                let report = result.details.clone();
                let summary = result.summary.clone();
                // The selection toolbar disappears after a successful export.
                window.focus(&self.search.focus_handle(cx), cx);
                self.notice(
                    "LIBRARY   /   GPX FILES",
                    summary,
                    move |_| {
                        div().pb(px(12.)).child(
                            div()
                                .id("export-report")
                                .test_support()
                                .role(gpui_kit::Role::Label)
                                .aria_label(report.clone())
                                .child(report.clone()),
                        )
                    },
                    |_| sheet_footer().child(style::dismiss("Done")),
                    window,
                    cx,
                );
                return;
            } else if connecting {
                self.ready_notice(window, cx);
                return;
            }
        }
        if let Some(intent) = submitted
            && let Some(s) = &snapshot
            && let Some(run) = s.history.iter().find(|r| Some(&r.id) == last.as_ref())
            && run.status == "completed"
            && !window.has_active_dialog(cx)
        {
            self.verified_result(intent, run, window, cx);
            return;
        }
        if let Some(request) = request
            && let Some(s) = snapshot
            && let Some(run) = s.history.iter().find(|r| Some(&r.id) == last.as_ref())
        {
            if matches!(run.status.as_str(), "completed" | "unchanged") {
                self.ops.refresh_error = None;
            }
            if window.has_active_dialog(cx) || history::pending(run) {
                return;
            }
            let check_only = !request.fields.contains(&true);
            if !check_only
                && !request.automatic
                && run.status == "completed"
                && self.page == Page::Library
            {
                self.review.scope_update(Some((request, &run.id)), &s);
                if self.review.len() > 0 {
                    self.enter_review(window, cx);
                    return;
                }
                self.review.scope_update(None, &s);
            }
            self.update_result(run, check_only, window, cx);
        }
    }

    pub(super) fn preview_intent(
        &mut self,
        intent: Intent,
        trigger: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        if self.ops.refresh_error.is_some()
            && matches!(
                intent,
                Intent::Edit { .. } | Intent::Remove { .. } | Intent::Restore { .. }
            )
        {
            self.refresh_issue(
                "Refresh the library before changing routes in Komoot.".into(),
                window,
                cx,
            );
            return;
        }
        let controller = self.controller.clone();
        let Some(id) = controller.update(cx, |c, cx| c.prepare(intent.clone(), cx)) else {
            return;
        };
        window.focus(trigger, cx);
        let cancel_focus = cx.focus_handle();
        let initial = cancel_focus.clone();
        let details_focus = cx.focus_handle().tab_stop(true);
        let confirm_focus = cx.focus_handle().tab_stop(true);
        let scroll = gpui_kit::ScrollHandle::new();
        let owner = cx.weak_entity();
        let dialog = window.open_dialog(cx, move |dialog, window, cx| {
            let ready = controller.read(cx).pending.as_ref().filter(|p| p.id == id);
            let close = controller.clone();
            let cancel = controller.clone();
            let cancel_button = Button::new("cancel-change")
                .secondary_action()
                .track_focus(&cancel_focus)
                .label("Cancel")
                .on_click(move |_, window, cx| {
                    cancel.update(cx, |c, cx| c.cancel(id, cx));
                    window.close_dialog(cx);
                });
            let mut footer = sheet_footer().child(cancel_button);
            let mut dialog = dialog;
            let mut details = div()
                .id("change-details")
                .map(|el| prompt::keyboard_scroll(el, &scroll))
                .test_support()
                .track_focus(&details_focus)
                .max_h((window.viewport_size().height - px(292.)).min(text_units(240.).to_pixels(window.rem_size())))
                .overflow_y_scroll()
                .text_size(text_units(15.))
                .line_height(text_units(23.));
            if let Some(p) = ready {
                let submit = controller.clone();
                let request = p.intent.clone();
                let owner = owner.clone();
                let (action, danger) = match p.intent {
                    Intent::Edit { .. } => ("Apply changes", false),
                    Intent::Remove { .. } => ("Delete permanently", true),
                    Intent::Restore { ref fields, .. } => (
                        match fields.as_slice() {
                            [field] if field == "title" => "Restore titles",
                            [field] if field == "description" => "Restore descriptions",
                            [field] if field == "stops" => "Restore stops",
                            _ => "Restore edits",
                        },
                        false,
                    ),
                    Intent::Grant => ("Allow automatic deletion", true),
                    Intent::Replace(_) => ("Replace organization", true),
                    Intent::ChooseFolder(_) => ("Choose folder", false),
                    Intent::Export(..) => (if p.name_conflict { "Keep both" } else { "Export GPX" }, false),
                };
                let activate = move |window: &mut Window, cx: &mut App| {
                    if !submit.read(cx).pending.as_ref().is_some_and(|p| p.id == id) {
                        return;
                    }
                    if let Intent::ChooseFolder(ids) | Intent::Export(ids, _) = &request {
                        let valid = owner.update(cx, |v, _| {
                            ids.len() == v.selection.ids().len()
                                && ids.iter().all(|id| v.selection.ids().contains(id))
                        }).unwrap_or(false);
                        if !valid {
                            submit.update(cx, |c, cx| {
                                c.cancel(id, cx);
                                c.error = Some("Selection changed. Preview the GPX files again.".into());
                            });
                            window.close_dialog(cx);
                            return;
                        }
                        if matches!(request, Intent::ChooseFolder(_)) {
                            let choosing = submit.update(cx, |c, _| c.choose_folder(id));
                            window.close_dialog(cx);
                            if choosing {
                                let _ = owner.update(cx, |v, cx| {
                                    v.ops.dialog = None;
                                    v.pick_export(ids.clone(), id, window, cx);
                                });
                            }
                            return;
                        }
                    }
                    let _ = owner.update(cx, |v, _| v.ops.submitted = Some(request.clone()));
                    submit.update(cx, |c, cx| c.confirm(id, cx));
                    window.close_dialog(cx);
                };
                // Dialog consumes Enter before Button. Never submit from Cancel or the details.
                let enter = activate.clone();
                let focused = confirm_focus.clone();
                let cancel = cancel_focus.clone();
                let dismiss = controller.clone();
                dialog = dialog.on_ok(move |_, window, cx| {
                    if cancel.is_focused(window) {
                        dismiss.update(cx, |c, cx| c.cancel(id, cx));
                        window.close_dialog(cx);
                        return false;
                    }
                    if focused.is_focused(window) {
                        enter(window, cx);
                    }
                    false // activate owns closing, including the folder-picker transition
                });
                footer = footer.child(
                    Button::new("confirm-change")
                        .track_focus(&confirm_focus)
                        .main_action()
                        .when(danger, |b| b.danger().px(px(25.)))
                        .label(action)
                        .on_click(move |_, window, cx| activate(window, cx)),
                );
                let warning = match p.intent {
                    Intent::Remove { .. } => Some("Permanent removal"),
                    Intent::Grant => Some("Deleted routes can’t be recovered"),
                    Intent::Replace(_) => Some("Current local organization will be replaced"),
                    _ => None,
                };
                let message = div()
                    .id("change-message")
                    .test_support()
                    .when_some(warning, |el, heading| {
                        el.rounded(px(10.)).p(px(16.)).bg(rgb(0xf8efea)).child(
                            div()
                                .id("loss-warning")
                                .test_support()
                                .role(gpui_kit::Role::Alert)
                                .aria_label(heading)
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .mb(px(8.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(RISK))
                                .child(Icon::new(IconName::TriangleAlert).with_size(px(18.)))
                                .child(heading),
                        )
                    })
                    .when(matches!(p.intent, Intent::Restore { .. }), |el| {
                        el.child(div().mb(px(14.)).child(
                            "Restore previous values only. Later edits and conflicting titles are skipped. Deleted routes cannot be recovered.",
                        ))
                    })
                    .when(matches!(p.intent, Intent::Export(..)), |el| {
                        el.child(
                            div()
                                .mb(px(14.))
                                .child("Keep both files. If a name is taken, the new GPX gets a numbered filename."),
                        )
                    })
                    .when(matches!(p.intent, Intent::Grant), |el| {
                        if let Some(s) = controller.read(cx).snapshot() {
                            let prefs = &s.preferences;
                            let mode = if prefs.titles || prefs.descriptions || prefs.stops {
                                "Saved edit categories stay unchanged."
                            } else {
                                "No edits are enabled. Deletion can still run."
                            };
                            let timing = if s.schedule.enabled {
                                format!("Daily sync is on at {} local time.", prefs.time)
                            } else {
                                "Daily sync stays off.".into()
                            };
                            el.child(div().mb(px(12.)).child(format!("{timing} {mode}")))
                        } else {
                            el
                        }
                    })
                    .child(p.message.clone());
                details = details.role(gpui_kit::Role::Label).aria_label(p.message.clone()).child(message);
            } else {
                details = details.child("Preparing preview");
            }
            let section = ready.map_or_else(
                || "LIBRARY".to_owned(),
                |p| {
                    let area = match p.intent {
                        Intent::Edit { .. } => "REVIEW",
                        Intent::Remove { .. } => "DUPLICATES",
                        Intent::Restore { .. } => "HISTORY",
                        Intent::Grant => "DAILY SYNC",
                        _ => "LIBRARY",
                    };
                    format!("{area}   /   ACCOUNT {}", p.account)
                },
            );
            let width = 560. * text_scale(cx);
            let removal = ready.is_some_and(|p| matches!(p.intent, Intent::Remove { .. }));
            sheet(
                dialog,
                &section,
                ready.map_or_else(
                    || "Preparing preview".to_owned(),
                    |p| match &p.intent {
                        Intent::Restore { fields, .. } if fields.len() == 1 => {
                            let noun = match fields[0].as_str() {
                                "stops" => "stop",
                                "description" => "description",
                                "title" => "title",
                                _ => "field",
                            };
                            p.title.replacen(" field", &format!(" {noun}"), 1)
                        }
                        Intent::Grant
                            if controller
                                .read(cx)
                                .snapshot()
                                .is_some_and(|s| !s.preferences.titles && !s.preferences.descriptions && !s.preferences.stops) =>
                        {
                            "Allow deletion without edits?".into()
                        }
                        _ => p.title.clone(),
                    },
                ),
            )
            .width(px(if removal { width.min(660.) } else { width }))
            .on_close(move |_, _, cx| close.update(cx, |c, cx| c.cancel(id, cx)))
            .child(div().id("change-dialog").test_support().child(details))
            .footer(footer)
        });
        window.focus(&initial, cx);
        self.ops.dialog = Some((id, dialog, intent));
    }

    pub(super) fn operation_status(
        &self,
        on_map: bool,
        drawer: bool,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let service = self.controller.read(cx);
        let running = service.progress.as_ref().filter(|p| !p.finished);
        let unfinished = service
            .snapshot()
            .and_then(|s| s.history.iter().find(|r| history::pending(r)))
            .filter(|_| self.page != Page::History && !service.busy && running.is_none());
        let beside_menu = drawer && !on_map;
        let compact = beside_menu && text_scale(cx) > 1.;
        let withdraw = running.is_some() && service.deletion_enabled();
        let text = if let Some(p) = running {
            let phase = match p.phase.as_str() {
                "Discovery" => "Checking library",
                "Analysis" if self.ops.updating.is_some() => "Preparing suggestions",
                other => other,
            };
            let separator = if compact { "\n" } else { " · " };
            if p.total == 0 {
                phase.to_owned()
            } else if p.phase == "Analysis" && p.total == 1 {
                format!("{phase}{separator}1 route")
            } else if p.verified == 0 {
                format!("{phase}{separator}{} of {}", p.completed, p.total)
            } else {
                format!(
                    "{phase}{separator}{} of {} · {} verified",
                    p.completed, p.total, p.verified
                )
            }
        } else if let Some(run) = unfinished {
            if run.status == "paused" {
                "Restore paused. Resume or end it in History.".into()
            } else {
                format!(
                    "{} needs verification. Check its status in History.",
                    run.source
                )
            }
        } else if on_map {
            service.error.clone()?
        } else {
            return None;
        };
        let issue = running
            .is_none()
            .then(|| unfinished.map_or_else(|| text.clone(), |run| run.id.clone()));
        if issue.is_some() && self.ops.dismissed_issue == issue {
            return None;
        }

        // Float above the artwork, clear of the drawer button and map controls.
        let actions = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(if compact { 4. } else { 8. }))
            .when_some(unfinished, |bar, run| {
                let id = run.id.clone();
                bar.child(
                    Button::new("open-run")
                        .command()
                        .on_pine(cx)
                        .label("Open History")
                        .on_click(cx.listener(move |v, _, window, cx| {
                            v.ops.history_id = Some(id.clone());
                            v.exit_review();
                            v.navigate(Page::History, window, cx);
                            v.pending_notice(window, cx);
                        })),
                )
            })
            .when_some(running, |bar, p| {
                let account = p.account.clone();
                let job = p.job.clone();
                bar.when(self.page != Page::History, |b| {
                    b.child(
                        Button::new("progress-history")
                            .inline_action()
                            .on_pine(cx)
                            .map(|b| {
                                if compact && (withdraw || service.stop_requested) {
                                    b.icon(IconName::Clock)
                                        .size(px(32.))
                                        .accessibility_label("View history")
                                        .tooltip("View history")
                                } else {
                                    b.label("View history")
                                }
                            })
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.exit_review();
                                v.navigate(Page::History, w, cx);
                            })),
                    )
                })
                .when(withdraw, |bar| {
                    bar.child(self.withdraw_button(cx).on_pine(cx))
                })
                .child(
                    Button::new("stop")
                        .command()
                        .on_pine(cx)
                        .h(px(32.))
                        .border_1()
                        .border_color(rgb(0x57867a))
                        .rounded(px(8.))
                        .label(if service.stop_requested {
                            "Stopping"
                        } else {
                            "Stop"
                        })
                        .disabled(service.stop_requested)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.controller.update(cx, |c, cx| c.stop(&account, &job, cx));
                        })),
                )
            });
        Some(
            div()
                .id("activity-card")
                .test_support()
                .absolute()
                .top(px(if on_map {
                    88.
                } else if compact {
                    10.
                } else {
                    24.
                }))
                .right(px(if beside_menu { 152. } else { 24. }))
                .w(text_units(if withdraw { 400. } else { 340. }))
                .when(compact, |card| {
                    card.max_w(px(if withdraw { 360. } else { 280. }))
                })
                .occlude()
                .rounded(px(12.))
                .shadow_md()
                .border_1()
                .border_color(rgb(0x467c70))
                .bg(rgb(PINE))
                .text_color(rgb(PAPER))
                .px(px(16.))
                .py(px(if compact { 6. } else { 12. }))
                .flex()
                .flex_col()
                .gap(px(if compact { 2. } else { 6. }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            Icon::new(if running.is_some() {
                                IconName::Clock
                            } else {
                                IconName::CircleAlert
                            })
                            .with_size(px(18.))
                            .text_color(rgb(ACCENT)),
                        )
                        .child(
                            div()
                                .id("activity")
                                .test_support()
                                .role(gpui_kit::Role::Status)
                                .aria_label(text.clone())
                                .line_height(text_units(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .max_h(text_units(if on_map && issue.is_some() {
                                    100.
                                } else {
                                    40.
                                }))
                                .overflow_y_scroll()
                                .flex_1()
                                .min_w_0()
                                .child(text),
                        )
                        .when_some(issue, |row, key| {
                            row.child(
                                Button::new("dismiss-activity")
                                    .on_pine(cx)
                                    .icon(IconName::X)
                                    .size(px(32.))
                                    .accessibility_label("Dismiss notification")
                                    .tooltip("Dismiss notification")
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.ops.dismissed_issue = Some(key.clone());
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .when_some(running.filter(|p| p.total > 0), |card, p| {
                    let fraction = p.completed.min(p.total) as f32 / p.total as f32;
                    card.child(
                        div()
                            .w_full()
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgb(0x37655d))
                            .child(
                                div()
                                    .id("activity-progress")
                                    .test_support()
                                    .h_full()
                                    .w(gpui_kit::relative(fraction))
                                    .rounded_full()
                                    .bg(rgb(ACCENT)),
                            ),
                    )
                })
                .when(running.is_some() || unfinished.is_some(), |card| {
                    card.child(actions)
                }),
        )
    }

    pub(super) fn withdraw_button(&self, cx: &Context<Self>) -> Button {
        Button::new("withdraw")
            .inline_action()
            .label("Turn off deletion")
            .disabled(self.controller.read(cx).revoking)
            .on_click(cx.listener(|v, _, _, cx| v.controller.update(cx, |c, cx| c.revoke(cx))))
    }

    pub(super) fn preview_button(
        &self,
        id: &'static str,
        label: &'static str,
        intent: Intent,
        trigger: &FocusHandle,
        cx: &Context<Self>,
    ) -> Button {
        let trigger = trigger.clone();
        Button::new(id)
            .label(label)
            .track_focus(&trigger)
            .on_click(cx.listener(move |v, _, window, cx| {
                v.preview_intent(intent.clone(), &trigger, window, cx);
            }))
    }
}

impl Library {
    fn verified_result(
        &self,
        intent: Intent,
        run: &routesmith_application::Run,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let applied: Vec<_> = run
            .changes
            .iter()
            .filter(|c| c.status == "applied")
            .collect();
        let fields = applied
            .iter()
            .map(|c| match c.field.as_str() {
                "stops" => "stop",
                other => other,
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut next = None;
        let (section, title, detail, foot) = match &intent {
            Intent::Edit { id, .. } if !applied.is_empty() => {
                if self.results.as_ref().is_some_and(|data| self.review.can_advance_after(id, &data.index.snapshot)) {
                    next = Some(id.clone());
                }
                (
                    "REVIEW   /   VERIFIED",
                    "Changes verified in Komoot".to_string(),
                    format!("{} · Saved {fields}. Previous values are available in History.", applied[0].title),
                    "Track and visibility verified".to_string(),
                )
            }
            Intent::Restore { .. } if !applied.is_empty() => {
                let skipped = run.changes.len() - applied.len();
                let summary = history::field_counts(run);
                let heading = if summary.contains(',') {
                    format!("{} edits restored", applied.len())
                } else {
                    format!("{summary} restored")
                };
                (
                    "HISTORY   /   VERIFIED",
                    heading,
                    format!(
                        "Restored {summary} on {} route{}. {}",
                        run.updated,
                        if run.updated == 1 { "" } else { "s" },
                        if skipped == 0 {
                            "No edits were skipped.".into()
                        } else {
                            format!("{skipped} skipped.")
                        }
                    ),
                    "Route IDs, tracks and visibility preserved".to_string(),
                )
            }
            Intent::Remove { keeper, .. } if run.deleted == 1 => (
                "DUPLICATES   /   VERIFIED",
                "Older copy deleted".into(),
                "The older copy was permanently removed from Komoot. It can’t be restored from History.".into(),
                self.results
                    .as_ref()
                    .and_then(|d| d.index.snapshot.inventory.routes.iter().find(|r| &r.id == keeper))
                    .map_or_else(|| format!("Kept route {keeper}"), |r| format!("Kept {} · Route {keeper}", r.title)),
            ),
            _ => return,
        };
        let run_id = run.id.clone();
        let restore = matches!(intent, Intent::Restore { .. });
        let focus = cx.focus_handle();
        let initial = focus.clone();
        self.notice(
            section,
            title,
            move |_| {
                div().child(detail.clone()).child(
                    div()
                        .mt(px(22.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Icon::new(IconName::CircleCheck))
                        .child(foot.clone()),
                )
            },
            move |cx| {
                if restore {
                    return sheet_footer().justify_end().child(
                        Button::new("result-done")
                            .main_action()
                            .min_w(px(96.))
                            .label("Done")
                            .track_focus(&focus)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    );
                }
                let target = run_id.clone();
                let route = next.clone();
                sheet_footer()
                    .when(next.is_some(), |b| {
                        b.child(
                            Button::new("result-library")
                                .inline_action()
                                .label("Library")
                                .on_click(cx.listener(|v, _, w, cx| {
                                    w.close_dialog(cx);
                                    v.exit_review();
                                    v.map.open = false;
                                    v.navigate(Page::Library, w, cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("result-history")
                            .secondary_action()
                            .label("View history")
                            .on_click(cx.listener(move |v, _, w, cx| {
                                w.close_dialog(cx);
                                v.ops.history_id = Some(target.clone());
                                v.exit_review();
                                v.navigate(Page::History, w, cx);
                            })),
                    )
                    .child(
                        Button::new("result-next")
                            .main_action()
                            .when(next.is_none(), |b| b.icon(IconName::ArrowLeft))
                            .track_focus(&focus)
                            .when(next.is_some(), |b| {
                                b.child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                            })
                            .label(if next.is_some() {
                                "Next route"
                            } else {
                                "Back to library"
                            })
                            .on_click(cx.listener(move |v, _, w, cx| {
                                w.close_dialog(cx);
                                if let Some(id) = &route {
                                    v.after_save(id, w, cx);
                                } else {
                                    v.exit_review();
                                    v.map.open = false;
                                    v.navigate(Page::Library, w, cx);
                                }
                            })),
                    )
            },
            w,
            cx,
        );
        w.focus(&initial, cx);
    }
}

impl Library {
    pub(super) fn retry_read(&mut self, cx: &mut Context<Self>) {
        let c = self.controller.read(cx);
        if c.busy || c.revoking {
            return;
        }
        self.ops.refreshing = !c.needs_record();
        self.controller.update(cx, Controller::retry);
    }

    fn record_issue(&self, message: String, w: &mut Window, cx: &mut Context<Self>) {
        self.notice(
            "HISTORY   /   LOCAL RECORD",
            "Check the local record",
            move |_| {
                div().child(message.clone()).child(style::detail_line(
                    "No changes will be resent",
                    "Retry reads local History only. New changes are paused until the run can be verified.",
                ))
            },
            |cx| {
                sheet_footer()
                    .child(style::dismiss("Close"))
                    .child(
                        Button::new("record-retry")
                            .main_action()
                            .label("Retry local record")
                            .on_click(cx.listener(|v, _, w, cx| {
                                w.close_dialog(cx);
                                if v.controller.read(cx).needs_record() {
                                    v.controller.update(cx, Controller::reload);
                                }
                            })),
                    )
            },
            w,
            cx,
        );
    }

    fn refresh_issue(&self, message: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = &self.results else { return };
        let heading = format!(
            "{} active routes · {} archived",
            data.index.shelf("all").count,
            data.index.shelf("archive").count
        );
        let focus = cx.focus_handle();
        let initial = focus.clone();
        self.notice(
            format!("LIBRARY   /   {}", self.refresh_time(cx)),
            "Couldn’t refresh your routes",
            move |cx| {
                div()
                    .child(
                        div()
                            .id("refresh-failure")
                            .role(gpui_kit::Role::Alert)
                            .aria_label(message.clone())
                            .child(message.clone()),
                    )
                    .child(style::detail_line(
                        heading.clone(),
                        "Your saved library and organization are still available. Sign in to the same account to reopen this library.",
                    ))
                    .child(
                        Button::new("sign-in-again")
                            .inline_action()
                            .label(if message.starts_with("Keychain access") { "Manage Komoot" } else { "Sign in again" })
                            .unavailable(crate::PREVIEW)
                            .on_click(cx.listener(|v, _, w, cx| {
                                w.close_dialog(cx);
                                v.connection_settings(w, cx);
                                v.manage_connection("manage-komoot", "Komoot account", w, cx);
                            })),
                    )
            },
            move |cx| {
                sheet_footer().child(style::dismiss("Stay offline").track_focus(&focus)).child(
                    Button::new("refresh-retry")
                        .main_action()
                        .label("Retry refresh")
                        .on_click(cx.listener(|v, _, w, cx| {
                            w.close_dialog(cx);
                            v.retry_read(cx);
                        })),
                )
            },
            w,
            cx,
        );
        w.focus(&initial, cx);
    }

    fn provider_issue(
        &self,
        message: String,
        mut request: routesmith_application::RouteUpdate,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        request.fields[0] = false;
        let title = if message.starts_with("Set up an AI key for this destination") {
            "Choose an AI provider"
        } else {
            "Suggestions unavailable"
        };
        self.notice(
            "UPDATE   /   CONNECTIONS",
            title,
            move |cx| {
                div()
                    .child(message.clone())
                    .child(style::detail_line(
                        "Check your AI provider",
                        "Review the model, endpoint and key. Place names can reveal where you ride and requests may incur charges.",
                    ))
                    .child(style::detail_line(
                        "Continue without AI",
                        "Descriptions, stops and route checks work without an AI key. You can change this update without changing your defaults.",
                    ))
                    .child(Button::new("change-update-options")
                        .inline_action()
                        .label("Change update options")
                        .on_click(cx.listener({
                            let request = request.clone();
                            move |v, _, w, cx| {
                                w.close_dialog(cx);
                                v.open_update(Some((request.clone(), "Titles are off for this update. Confirm your selection to continue.".into())), w, cx);
                            }
                        })))
            },
            |cx| {
                sheet_footer()
                    .child(style::dismiss("Back to library"))
                    .child(
                        Button::new("setup-ai")
                            .main_action()
                            .label("Set up AI")
                            .on_click(cx.listener(|v, _, w, cx| {
                                w.close_dialog(cx);
                                v.connection_settings(w, cx);
                                v.manage_connection("manage-ai", "AI provider", w, cx);
                            })),
                    )
            },
            w,
            cx,
        );
    }
}
