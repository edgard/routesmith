use super::*;
use crate::controller::RunDisposition;
use routesmith_application::Run;

// Only presentation context lives in the view. Never hold a confirmation token.
pub(super) struct Receipt {
    id: String,
    title: String,
    details: Details,
}

enum Details {
    Update(bool),
    Verified(Intent),
}

impl Receipt {
    pub(super) fn edit_title(synthetic: bool) -> &'static str {
        if synthetic {
            "Changes verified in offline sample"
        } else {
            "Changes verified in Komoot"
        }
    }

    pub(super) fn verified(intent: Intent, run: &Run, synthetic: bool) -> Option<Self> {
        let applied = run.changes.iter().filter(|c| c.status == "applied").count();
        let title = match &intent {
            Intent::Remove { keeper, .. } if run.deleted == 1 => {
                format!("Older copy deleted · Kept route {keeper}")
            }
            Intent::Restore { .. } if applied > 0 => {
                format!("{} restored", history::field_counts(run))
            }
            Intent::Edit { .. } if applied > 0 => Self::edit_title(synthetic).into(),
            _ => return None,
        };
        Some(Self {
            id: run.id.clone(),
            title,
            details: Details::Verified(intent),
        })
    }

    pub(super) fn update(run: &Run, check_only: bool) -> Self {
        Self {
            id: run.id.clone(),
            title: Library::update_heading(run, check_only),
            details: Details::Update(check_only),
        }
    }
}

pub(super) struct ProgressDelay {
    pub(super) job: (String, String),
    pub(super) details: bool,
    pub(super) expanded: bool,
    _timer: gpui_kit::Task<()>,
}

impl Library {
    pub(super) fn sync_progress_delay(&mut self, cx: &mut Context<Self>) {
        let state = self.controller.read(cx);
        let Some(p) = state
            .progress
            .as_ref()
            .filter(|p| state.busy && !p.finished)
        else {
            self.ops.progress_delay = None;
            return;
        };
        if self
            .ops
            .progress_delay
            .as_ref()
            .is_some_and(|d| d.job.0 == p.account && d.job.1 == p.job)
        {
            return;
        }
        let job = (p.account.clone(), p.job.clone());
        let expected = job.clone();
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(200));
        self.ops.progress_delay = Some(ProgressDelay {
            job,
            details: false,
            expanded: false,
            _timer: cx.spawn(async move |owner, cx| {
                timer.await;
                let _ = owner.update(cx, |view, cx| {
                    if let Some(delay) = &mut view.ops.progress_delay
                        && delay.job == expected
                    {
                        delay.expanded = true;
                        cx.notify();
                    }
                });
            }),
        });
    }

    pub(in crate::library) fn shows_update_summary(&self, id: &str, cx: &App) -> bool {
        self.ops.receipt.as_ref().is_some_and(|receipt| {
            receipt.id == id
                && matches!(receipt.details, Details::Update(_))
                && self.controller.read(cx).run_result().is_some_and(|result| {
                    result.run.id == id && result.disposition != RunDisposition::Recovery
                })
        })
    }

    fn attention_details(&self, ids: &[String], w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.controller.read(cx).snapshot().cloned() else {
            return;
        };
        let rows = ids
            .iter()
            .filter_map(|id| s.history.iter().find(|r| &r.id == id))
            .map(|r| {
                let reason = if !r.message.is_empty() {
                    r.message.clone()
                } else if !r.gaps.is_empty() {
                    r.gaps
                        .iter()
                        .map(|(id, g)| format!("Route {id}: {}", g.join(" · ")))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    "Review the verified and remaining fields in History before retrying.".into()
                };
                (
                    r.id.clone(),
                    format!(
                        "{} · {} · {} verified\n{reason}",
                        history::run_title(r),
                        r.status,
                        history::counted(r.updated as u64, "route")
                    ),
                )
            })
            .collect::<Vec<_>>();
        let dismiss = ids.to_owned();
        self.notice(
            format!("ACCOUNT {}   /   HISTORY", s.account),
            "Needs attention",
            move |cx| {
                div().children(rows.iter().enumerate().map(|(n, (id, text))| {
                    let id = id.clone();
                    div().py(px(8.)).child(div().child(text.clone())).child(
                        Button::new(format!("attention-run-{n}"))
                            .inline_action()
                            .label("View history")
                            .accessibility_label(format!("View history · {id}"))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                w.close_dialog(cx);
                                v.ops.history_id = Some(id.clone());
                                v.exit_review();
                                v.navigate(Page::History, w, cx);
                            })),
                    )
                }))
            },
            move |cx| {
                let dismiss = dismiss.clone();
                sheet_footer().child(style::dismiss("Close")).child(
                    Button::new("clear-attention")
                        .secondary_action()
                        .label("Dismiss reminders")
                        .on_click(cx.listener(move |v, _, w, cx| {
                            for id in &dismiss {
                                v.ops.attention.remove(id);
                            }
                            w.close_dialog(cx);
                            cx.notify();
                        })),
                )
            },
            w,
            cx,
        );
    }

    pub(in crate::library) fn result_line(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let controller = self.controller.read(cx);
        let visible = self
            .ops
            .receipt
            .as_ref()
            .zip(controller.run_result())
            .filter(|(receipt, result)| {
                receipt.id == result.run.id && result.disposition != RunDisposition::Recovery
            });
        let attention = controller
            .snapshot()?
            .history
            .iter()
            .filter(|r| {
                self.ops.attention.contains(&r.id)
                    && !history::pending(r)
                    && !visible
                        .as_ref()
                        .is_some_and(|(receipt, _)| receipt.id == r.id)
            })
            .map(|r| r.id.clone())
            .collect::<Vec<_>>();
        let strip = div()
            .id("result-strip")
            .test_support()
            .flex_none()
            .h(px(RESULT_HEIGHT))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .border_t_1()
            .border_color(rgb(RULE))
            .bg(rgb(TINT));
        let button = (!attention.is_empty()).then(|| {
            let count = attention.len();
            let scope = if visible.is_some() { " earlier" } else { "" };
            let label = if count == 1 {
                format!("1{scope} run needs attention")
            } else {
                format!("{count}{scope} runs need attention")
            };
            Button::new("attention-results")
                .inline_action()
                .icon(IconName::TriangleAlert)
                .rounded(px(8.))
                .px(px(10.))
                .bg(rgb(0xffefd0))
                .text_color(rgb(0x754408))
                .label(label)
                .on_click(cx.listener(move |v, _, w, cx| v.attention_details(&attention, w, cx)))
        });
        let Some((receipt, result)) = visible else {
            let access = controller
                .access_warning()
                .filter(|_| self.page == Page::Library)
                .map(|warning| {
                    Button::new("access-warning")
                        .inline_action()
                        .icon(IconName::CircleAlert)
                        .text_color(rgb(0x754408))
                        .label(format!("{warning} · Open Connections"))
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.exit_review();
                            v.connection_settings(w, cx);
                        }))
                });
            if button.is_none() && access.is_none() {
                return None;
            }
            return Some(strip.children(access).children(button));
        };
        let mut title = receipt.title.clone();
        let run = result.run;
        if matches!(receipt.details, Details::Update(_)) {
            title.push_str(" · ");
            title.push_str(&update::summary(run));
        } else if matches!(receipt.details, Details::Verified(Intent::Edit { .. })) {
            title.push_str(" · ");
            title.push_str(&history::field_counts(run));
        }
        if result.disposition == RunDisposition::Partial && run.deferred == 0 {
            let skipped = run.changes.iter().filter(|c| c.status == "skipped").count();
            if skipped > 0 {
                title.push_str(&format!(" · {skipped} skipped"));
            } else {
                title.push_str(" · Check details");
            }
        }
        let target = receipt.id.clone();
        let (icon, color) = match result.disposition {
            RunDisposition::Clean | RunDisposition::Unchanged => (IconName::CircleCheck, MOSS),
            RunDisposition::Partial | RunDisposition::Stopped => (IconName::CircleAlert, 0x754408),
            RunDisposition::Failed | RunDisposition::Recovery => (IconName::TriangleAlert, RISK),
        };
        Some(
            strip
                .child(Icon::new(icon).with_size(px(18.)).text_color(rgb(color)))
                .child(
                    div()
                        .id("result-status")
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(title.clone())
                        .text_size(text_units(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(title),
                )
                .when(
                    matches!(receipt.details, Details::Verified(Intent::Remove { .. }))
                        && self.review.pair_count() > 0
                        && !self.review.comparing()
                        && self.duplicates_current(cx),
                    |bar| {
                        bar.child(
                            Button::new("result-compare")
                                .inline_action()
                                .label("Next pair")
                                .on_click(cx.listener(|v, _, w, cx| v.enter_duplicates(w, cx))),
                        )
                    },
                )
                .child(
                    Button::new("result-details")
                        .inline_action()
                        .label("Details")
                        .on_click(cx.listener(|v, _, w, cx| {
                            let Some(receipt) = &v.ops.receipt else {
                                return;
                            };
                            let Some(s) = v.controller.read(cx).snapshot().cloned() else {
                                return;
                            };
                            let Some(run) = s.history.iter().find(|r| r.id == receipt.id) else {
                                return;
                            };
                            match &receipt.details {
                                Details::Update(check) => v.update_result(run, *check, w, cx),
                                Details::Verified(intent) => {
                                    v.verified_result(intent.clone(), run, w, cx)
                                }
                            }
                        })),
                )
                .when(
                    self.page != Page::History || self.ops.history_id.as_ref() != Some(&target),
                    |bar| {
                        bar.child(
                            Button::new("result-history")
                                .inline_action()
                                .label("View history")
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.ops.history_id = Some(target.clone());
                                    v.exit_review();
                                    v.navigate(Page::History, w, cx);
                                })),
                        )
                    },
                )
                .children(button),
        )
    }
}
