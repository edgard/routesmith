//! One modal per prepared intent. The service owns the token and the worker
//! lifetime. A button can only submit the preview currently on screen.
use super::*;
use crate::controller::Intent;
use gpui_kit::component::dialog::DialogId;

#[cfg(test)]
mod tests;

pub(super) struct Operations {
    dialog: Option<(u64, DialogId)>,
    pub(super) analyzing: bool,
    analyze: FocusHandle,
    review: FocusHandle,
    duplicates: FocusHandle,
    pub(super) restore: FocusHandle,
    pub(super) grant: FocusHandle,
    pub(super) auto: FocusHandle,
    pub(super) history_focus: FocusHandle,
    pub(super) history_id: Option<String>,
    pub(super) restore_selection: history::RestoreSelection,
}

impl Operations {
    pub(super) fn new(cx: &App) -> Self {
        let button = || cx.focus_handle().tab_stop(true);
        Self {
            dialog: None,
            analyzing: false,
            analyze: button(),
            review: button(),
            duplicates: button(),
            restore: button(),
            grant: button(),
            auto: button(),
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
        if !self.selection.ids().is_empty()
            || self
                .results
                .as_ref()
                .is_some_and(|data| data.index.shelf(&self.query.base).archived)
        {
            return buttons;
        }
        if self.review.pair_count() > 0 {
            buttons.push(
                Button::new("duplicates")
                    .label("Duplicates")
                    .h(px(44.))
                    .track_focus(&self.ops.duplicates)
                    .on_click(cx.listener(|v, _, window, cx| {
                        window.focus(&v.ops.duplicates, cx);
                        v.enter_duplicates(window, cx);
                    })),
            );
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
        buttons.push(
            Button::new("analyze")
                .label("Analyze")
                .track_focus(&self.ops.analyze)
                .h(px(44.))
                .disabled(
                    service.busy
                        || self
                            .results
                            .as_ref()
                            .is_none_or(|d| d.index.shelf("all").count == 0),
                )
                .when(count == 0, |b| b.primary().bg(rgb(PINE)).min_w(px(122.)))
                .on_click(cx.listener(|v, _, window, cx| {
                    window.focus(&v.ops.analyze, cx);
                    if crate::PREVIEW {
                        v.ops.analyzing = true;
                        v.controller.update(cx, |c, cx| c.analyze(cx));
                    } else if let Some(s) = v.controller.read(cx).snapshot() {
                        v.prompt(
                            Prompt {
                                title: "Analyze routes?",
                                action: "Analyze routes",
                                danger: false,
                            },
                            format!(
                                "Suggestions only. No edits or deletions. {}",
                                crate::controller::disclosure(s, true)
                            ),
                            [],
                            window,
                            cx,
                            |v, [], cx| {
                                v.ops.analyzing = true;
                                v.controller.update(cx, Controller::analyze);
                                Ok(())
                            },
                        );
                    }
                })),
        );
        if count > 0 {
            buttons.push(
                Button::new("review")
                    .primary()
                    .bg(rgb(PINE))
                    .label(format!("Review · {count}"))
                    .h(px(44.))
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
        if let Some((id, dialog)) = self.ops.dialog {
            if service.pending.as_ref().is_some_and(|p| p.id == id) {
                window.refresh();
            } else if !service.preparing(id) {
                self.ops.dialog = None;
                window.close_dialog_by_id(dialog, cx);
            }
        }
        let service = self.controller.read(cx);
        if service.busy {
            return;
        }
        if let Some(run) = &service.last_run {
            self.ops.history_id = Some(run.clone());
            if self.page == Page::History && self.ops.restore.is_focused(window) {
                window.focus(&self.ops.history_focus, cx);
                return;
            }
        }
        if std::mem::take(&mut self.ops.analyzing)
            && self.page == Page::Library
            && !self.map.open
            && self.ops.analyze.is_focused(window)
            && service.snapshot().is_some_and(|s| {
                s.history.iter().any(|r| {
                    Some(&r.id) == service.last_run.as_ref()
                        && r.source == "Analysis"
                        && r.status == "completed"
                })
            })
        {
            self.enter_review(window, cx);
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
        let controller = self.controller.clone();
        let Some(id) = controller.update(cx, |c, cx| c.prepare(intent, cx)) else {
            return;
        };
        window.focus(trigger, cx);
        let cancel_focus = cx.focus_handle();
        let initial = cancel_focus.clone();
        let details_focus = cx.focus_handle().tab_stop(true);
        let scroll = gpui_kit::ScrollHandle::new();
        let dialog = window.open_dialog(cx, move |dialog, _, cx| {
            let ready = controller.read(cx).pending.as_ref().filter(|p| p.id == id);
            let close = controller.clone();
            let cancel = controller.clone();
            let cancel_button = Button::new("cancel-change")
                .track_focus(&cancel_focus)
                .label("Cancel")
                .on_click(move |_, window, cx| {
                    cancel.update(cx, |c, cx| c.cancel(id, cx));
                    window.close_dialog(cx);
                });
            let mut footer = DialogFooter::new().gap(px(12.)).child(cancel_button);
            let mut details = div()
                .id("change-details")
                .map(|el| prompt::keyboard_scroll(el, &scroll))
                .test_support()
                .track_focus(&details_focus)
                .max_h(px(240.))
                .overflow_y_scroll()
                .text_size(text_units(15.))
                .line_height(text_units(23.));
            if let Some(p) = ready {
                let submit = controller.clone();
                let (action, danger) = match p.intent {
                    Intent::Edit { .. } => ("Apply changes", false),
                    Intent::Remove { .. } => ("Remove copy", true),
                    Intent::Restore { .. } => ("Restore", false),
                    Intent::Grant => ("Allow automatic deletion", true),
                    Intent::Replace(_) => ("Replace organization", true),
                    Intent::Export(..) => ("Export GPX", false),
                    Intent::Auto => ("Run Full Auto", controller.read(cx).deletion_enabled()),
                };
                footer = footer.child(
                    Button::new("confirm-change")
                        .primary()
                        .when(danger, |b| b.danger())
                        .label(action)
                        .on_click(move |_, window, cx| {
                            submit.update(cx, |c, cx| c.confirm(id, cx));
                            window.close_dialog(cx);
                        }),
                );
                if !matches!(p.intent, Intent::Restore { .. }) {
                    details = details.child(
                        div()
                            .mb(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Account {}", p.account)),
                    );
                }
                details = details
                    .role(gpui_kit::Role::Label)
                    .aria_label(p.message.clone())
                    .child(
                        div()
                            .id("change-message")
                            .test_support()
                            .child(p.message.clone()),
                    );
            } else {
                details = details.child("Preparing preview…");
            }
            dialog
                .title(ready.map_or("Preparing preview".into(), |p| p.title.clone()))
                .width(px(560. * text_scale(cx)))
                .centered()
                .close_button(false)
                .entrance(DialogEntrance::None)
                .on_close(move |_, _, cx| close.update(cx, |c, cx| c.cancel(id, cx)))
                .child(div().id("change-dialog").test_support().child(details))
                .footer(footer)
        });
        window.focus(&initial, cx);
        self.ops.dialog = Some((id, dialog));
    }

    pub(super) fn operation_status(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let service = self.controller.read(cx);
        let running = service.progress.as_ref().filter(|p| !p.finished);
        let unfinished = service
            .snapshot()
            .and_then(|s| s.history.iter().find(|r| history::pending(r)))
            .filter(|_| self.page != Page::History && !service.busy);
        let text = if let Some(p) = running {
            if p.total == 0 {
                format!("{}…", p.phase)
            } else {
                format!(
                    "{} · {} of {} · {} verified",
                    p.phase, p.completed, p.total, p.verified
                )
            }
        } else if let Some(run) = unfinished {
            format!(
                "{} needs verification. Check its status in History.",
                run.source
            )
        } else if self.page == Page::Library && self.map.open {
            service.error.clone()?
        } else {
            return None;
        };
        Some(
            div()
                .flex_none()
                .min_h(px(48.))
                .px(px(24.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(12.))
                .bg(rgb(TINT))
                .border_b_1()
                .border_color(rgb(RULE))
                .when(cfg!(target_os = "macos"), |bar| bar.pl(px(90.)))
                .child(
                    div()
                        .id("activity")
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(text.clone())
                        .flex_1()
                        .child(text),
                )
                .when_some(unfinished, |bar, run| {
                    let id = run.id.clone();
                    bar.child(
                        Button::new("open-run")
                            .label("Open History")
                            .on_click(cx.listener(move |v, _, window, cx| {
                                v.ops.history_id = Some(id.clone());
                                v.exit_review();
                                v.navigate(Page::History, window, cx);
                            })),
                    )
                })
                .when_some(running, |bar, p| {
                    let account = p.account.clone();
                    let job = p.job.clone();
                    bar.when(service.deletion_enabled(), |bar| {
                        bar.child(self.withdraw_button(cx))
                    })
                    .child(
                        Button::new("stop")
                            .label(if service.stop_requested {
                                "Stopping…"
                            } else {
                                "Stop"
                            })
                            .disabled(service.stop_requested)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.controller.update(cx, |c, cx| c.stop(&account, &job, cx));
                            })),
                    )
                }),
        )
    }

    pub(super) fn withdraw_button(&self, cx: &Context<Self>) -> Button {
        Button::new("withdraw")
            .label("Withdraw permission")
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
