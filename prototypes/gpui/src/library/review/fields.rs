use super::*;
use gpui_kit::component::checkbox::Checkbox;

impl Library {
    fn verified_review(&self, route: &Route, cx: &Context<Self>) -> Option<Button> {
        let service = self.controller.read(cx);
        let run = service.snapshot()?.history.iter().find(|r| {
            r.source == "Review"
                && r.changes
                    .iter()
                    .any(|c| c.id == route.id && c.status == "applied" && c.restorable)
        })?;
        let mut applied = run
            .changes
            .iter()
            .filter(|c| c.id == route.id && c.status == "applied");
        let first = applied.next()?;
        let label = if first.field == "title" && applied.next().is_none() {
            "Title verified · View history"
        } else {
            "Edits verified · View history"
        };
        let id = run.id.clone();
        Some(
            Button::new("review-history")
                .ghost()
                .icon(IconName::Check)
                .label(label)
                .text_color(rgb(MOSS))
                .on_click(cx.listener(move |v, _, w, cx| {
                    v.ops.history_id = Some(id.clone());
                    v.exit_review();
                    v.navigate(Page::History, w, cx);
                })),
        )
    }

    pub(in crate::library) fn queue_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let data = self.results.as_ref().unwrap().clone();
        let pos = self.review.position(&data.index.snapshot).unwrap();
        let count = self.review.len();
        Button::new("queue")
            .floating()
            .track_focus(&self.review.origin.as_ref().unwrap().queue)
            .icon(IconName::List)
            .label(format!(
                "{} · {} of {}",
                if self.review.scope.is_some() {
                    "Selected"
                } else {
                    "Full queue"
                },
                pos + 1,
                count
            ))
            .on_click(cx.listener(|v, _, w, cx| v.open_queue(w, cx)))
    }
    pub(in crate::library) fn open_queue(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.results.clone() else {
            return;
        };
        let Some(pos) = self.review.position(&data.index.snapshot) else {
            return;
        };
        if !self.selection.current(&data) {
            return;
        }
        let Some(origin) = &self.review.origin else {
            return;
        };
        let queue = Rc::new(self.review.queue.clone());
        let count = queue.len();
        let scope = if self.review.scope.is_some() {
            "SELECTED"
        } else {
            "FULL QUEUE"
        };
        let owner = cx.weak_entity();
        w.focus(&origin.queue, cx);
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        w.open_dialog(cx, move |d, w, cx| {
            let height = (text_units(76.).to_pixels(w.rem_size()) * count as f32)
                .min((w.viewport_size().height - px(156.)).max(px(180.)));
            let source = data.clone();
            let owner = owner.clone();
            let queue = queue.clone();
            let list = gpui_kit::uniform_list("queue-list", count, move |range, _, cx| {
                range
                    .map(|n| {
                        let i = queue[n];
                        let data = &source;
                        let r = data.index.row(i);
                        let owner = owner.clone();
                        let source = data.clone();
                        Button::new(format!("queue-{n}"))
                            .on_pine(cx)
                            .w_full()
                            .h(text_units(76.))
                            .rounded(px(12.))
                            .px(px(14.))
                            .justify_start()
                            .accessibility_label(format!(
                                "{} · {} · {}",
                                r.title, r.distance, r.ascent
                            ))
                            .text_color(rgb(PAPER))
                            .when(pos == n, |b| b.bg(rgb(MOSS)))
                            .child(
                                div()
                                    .w(px(46.))
                                    .h(px(36.))
                                    .child(rows::queue_trace(r.trace, n == pos)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pl(px(10.))
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::BOLD)
                                            .child(r.title.to_owned()),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(MIST))
                                            .text_size(text_units(13.))
                                            .child(format!("{} · {} ascent", r.distance, r.ascent)),
                                    ),
                            )
                            .child(
                                caption(if pos == n {
                                    format!("HERE · {:02}", n + 1)
                                } else {
                                    format!("{:02}", n + 1)
                                })
                                .text_color(rgb(if pos == n {
                                    ACCENT
                                } else {
                                    MIST
                                })),
                            )
                            .on_click(move |_, w, cx| {
                                w.close_dialog(cx);
                                let _ = owner.update(cx, |v, cx| {
                                    if v.selection.current(&source) && v.review.editing() {
                                        v.queue_entry(n, w, cx);
                                    }
                                });
                            })
                    })
                    .collect()
            })
            .h(height)
            .w_full()
            .track_scroll(&scroll);
            d.centered()
                .close_button(false)
                .entrance(DialogEntrance::None)
                .p(px(24.))
                .rounded(px(18.))
                .border_0()
                .width(px(480. * text_scale(cx)))
                .bg(rgb(PINE))
                .text_color(rgb(PAPER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .mb(px(16.))
                        .child(
                            caption(format!(
                                "{scope}   /   {:02} OF {count:02}   /   ACCOUNT {}",
                                pos + 1,
                                data.index.snapshot.account
                            ))
                            .text_color(rgb(MIST)),
                        )
                        .child(
                            Button::new("close-queue")
                                .on_pine(cx)
                                .size(px(36.))
                                .mr(px(12.))
                                .text_color(rgb(PAPER))
                                .icon(IconName::X)
                                .accessibility_label("Close queue")
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        ),
                )
                .child(list)
        });
    }

    fn set_choice(
        &mut self,
        data: &Results,
        i: usize,
        edit: impl FnOnce(&mut Choices),
        cx: &mut Context<Self>,
    ) {
        let r = data.index.row(i).route;
        if !self.selection.current(data) || self.review.route.as_ref() != Some(&r.id) {
            return;
        }
        let Some(s) = data.index.snapshot.suggestions.get(&r.id) else {
            return;
        };
        let draft = self
            .review
            .drafts
            .entry(r.id.clone())
            .or_insert_with(|| Draft {
                revision: r.revision.clone(),
                suggestion: s.clone(),
                choices: Choices::available(r, s),
            });
        edit(&mut draft.choices);
        cx.notify();
    }

    fn apply_review(
        &mut self,
        data: &Results,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = data.index.row(i).route;
        if !self.selection.current(data)
            || self.review.route.as_ref() != Some(&r.id)
            || !self.review.editing()
            || self.controller.read(cx).busy
        {
            return;
        }
        let Some(s) = data.index.snapshot.suggestions.get(&r.id) else {
            return;
        };
        let choices = self.review.choices(r, s);
        let fields = choices.fields();
        if fields.is_empty() {
            return;
        }
        let trigger = self.review.origin.as_ref().unwrap().apply.clone();
        self.preview_intent(
            Intent::Edit {
                id: r.id.clone(),
                fields,
                alternate: choices.selected[0] && choices.alternate,
            },
            &trigger,
            window,
            cx,
        );
    }

    pub(in crate::library) fn review_info(
        &self,
        data: &Rc<Results>,
        large: bool,
        pad: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let snapshot = &data.index.snapshot;
        let pos = self.review.position(snapshot).unwrap();
        let i = self.review.queue[pos];
        let row = data.index.row(i);
        let r = row.route;
        let empty = Suggestion::default();
        let s = snapshot.suggestions.get(&r.id).unwrap_or(&empty);
        let choices = self.review.choices(r, s);
        let count = choices.selected.iter().filter(|&&b| b).count();
        let available = self.review.visible(Choices::available(r, s)).selected;
        let total = available.iter().filter(|&&b| b).count();
        let single = self.review.len() == 1;
        let status = format!("{count} of {total} selected · This route only");
        let handles = self.review.origin.as_ref().unwrap();
        let title = if choices.alternate {
            &s.alternate
        } else {
            &s.title
        };
        let alternatives = s.alternate.as_deref().is_some_and(|name| {
            !name.trim().is_empty() && name.trim() != r.title.trim() && s.alternate != s.title
        });
        let stop = s.stop.as_deref().unwrap_or_default();
        let before = [
            row.title,
            if r.description.trim().is_empty() {
                "Empty"
            } else {
                r.description.as_str()
            },
        ];
        let details = [
            title.clone().unwrap_or_default(),
            s.description.clone().unwrap_or_default(),
            format!("Add {stop} · Keep existing stops"),
        ];
        let stat = |label: &'static str, value: String| {
            div()
                .flex_none()
                .child(
                    div()
                        .text_size(text_units(13.))
                        .text_color(rgb(SLATE))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(text_units(if large { 26. } else { 22. }))
                        .font_weight(FontWeight::BOLD)
                        .child(value),
                )
        };
        let fields = ["Title", "Description", "Stop"]
            .into_iter()
            .enumerate()
            .filter(|(n, _)| available[*n])
            .map(|(n, label)| {
                let snapshot = data.clone();
                let id = format!("review-{}", label.to_lowercase());
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .py(px(if large { 12. } else { 8. }))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(
                        div().w(gpui_kit::rems(9.)).flex_none().child(
                            Checkbox::new(id)
                                .label(label)
                                .accessibility_label(label)
                                .checked(choices.selected[n])
                                .on_change(cx.listener(move |v, value: &bool, _, cx| {
                                    v.set_choice(&snapshot, i, |d| d.selected[n] = *value, cx);
                                })),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(large, |el| {
                                el.when_some(before.get(n), |el, old| {
                                    el.child(
                                        div()
                                            .text_color(rgb(SLATE))
                                            .when(n == 0, |el| el.line_through())
                                            .child((*old).to_owned()),
                                    )
                                })
                                .child(div().text_color(rgb(PINE)).child(details[n].clone()))
                            })
                            .when(!large, |el| {
                                el.child(if let Some(old) = before.get(n) {
                                    format!("{old}  →  {}", details[n])
                                } else {
                                    details[n].clone()
                                })
                            }),
                    )
            });
        let pair = self
            .review
            .pairs
            .iter()
            .find(|p| p.keeper == r.id || p.copy == r.id)
            .cloned();
        let title_label = format!("{} · Route {}", row.title, r.id);
        let finished = pos + 1 == self.review.len();
        let defer_copy = total == 0 && pair.as_ref().is_some_and(|p| p.copy == r.id);
        let for_apply = data.clone();
        let for_skip = data.clone();
        let busy = self.controller.read(cx).busy;
        let blocked = snapshot
            .history
            .iter()
            .any(|r| matches!(r.status.as_str(), "paused" | "unresolved"));

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(pad))
            .child(
                div()
                    .id("review-details")
                    .test_support()
                    .track_scroll(&self.review.scroll)
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .items_center()
                            .py(px(if large { 14. } else { 6. }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .id("review-route")
                                            .test_support()
                                            .role(Role::Label)
                                            .aria_label(title_label)
                                            .text_size(text_units(if large { 38. } else { 30. }))
                                            .font_weight(FontWeight::EXTRA_BOLD)
                                            .child(row.title.to_owned()),
                                    )
                                    .child(div().text_color(rgb(SLATE)).truncate().child(format!(
                                        "{} · {} · Route {} · Account {}",
                                        row.subtitle, r.visibility, r.id, snapshot.account
                                    ))),
                            )
                            .child(stat("Distance", row.distance.to_owned()))
                            .child(stat("Ascent", row.ascent.to_owned()))
                            .child(stat("Stops", r.stops.len().to_string())),
                    )
                    .when_some(
                        s.protection.as_ref().filter(|_| self.review.scope.as_ref().is_none_or(|u| u.fields[0])),
                        |el, reason| el.child(div().p(px(12.)).rounded_md().bg(rgb(TINT)).child(format!("Protected title · {reason}"))),
                    )
                    .when(total > 0, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.))
                                .py(px(8.))
                                .child(div().text_size(text_units(19.)).font_weight(FontWeight::BOLD).child("Suggested edits"))
                                .child(
                                    div()
                                        .id("review-status")
                                        .test_support()
                                        .role(Role::Status)
                                        .aria_label(status.clone())
                                        .text_color(rgb(SLATE))
                                        .child(status),
                                )
                    .when(alternatives, |el| {
                        let data = data.clone();
                        el.child(div().flex_1()).child(
                            Button::new("review-alternate")
                                .inline_action()
                                .label("Compare titles")
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.choose_title(data.clone(), i, w, cx);
                                })),
                        )
                    })
                        )
                    })
                    .children(fields)
                    .when_some(self.review.analysis_id.as_ref().and_then(|id| snapshot.history.iter().find(|run| &run.id == id)), |el, run| {
                        el.when_some(run.gaps.get(&r.id), |el, reasons| {
                            let text = reasons.join("\n");
                            el.child(div().id("review-reasons").test_support().role(Role::Label)
                                .aria_label(text.clone()).pt(px(8.)).text_color(rgb(SLATE)).child(text))
                        }).child(div().pt(px(8.)).text_color(rgb(SLATE)).child(update::summary(run)))
                    })
                    .when(!s.reason.is_empty() && s.protection.as_ref() != Some(&s.reason), |el| {
                        el.child(div().py(px(8.)).text_color(rgb(SLATE)).child(s.reason.clone()))
                    })
                    .when(total == 0 && s.protection.is_none(), |el| {
                        el.child(div().py(px(12.)).child(if pair.is_some() {
                            "This route is an exact copy. Compare both routes before deciding what to keep."
                        } else {
                            "No edits are available for this route."
                        }))
                    }),
            )
            .child(
                map::table::footer()
                    .when_some(pair, |el, pair| {
                        let trigger = handles.compare.clone();
                        el.child(
                            Button::new("quick-compare")
                                .inline_action()
                                .track_focus(&trigger)
                                .icon(IconName::Copy)
                                .label("Compare copies")
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    w.focus(&trigger, cx);
                                    v.quick_comparison(pair.clone(), w, cx);
                                })),
                        )
                    })
                    .child(div().flex_1().min_w_0().line_height(text_units(20.)).map(|el| {
                        if blocked {
                            el.child("Check History before making changes.")
                        } else if let Some(history) = self.verified_review(r, cx) {
                            el.child(history)
                        } else if finished {
                            el.child(if total > 0 { "Only selected edits will be saved." } else { "No edits selected." })
                        } else {
                            el.child("Next keeps your draft.")
                        }
                    }))
                    .when(pos > 0, |el| {
                        el.child(
                            Button::new("review-previous")
                                .ghost()
                                .icon(IconName::ArrowLeft)
                                .accessibility_label("Previous route")
                                .on_click(cx.listener(move |v, _, w, cx| v.show_entry(pos - 1, w, cx))),
                        )
                    })
                    .when(total > 0, |el| {
                        el.child(
                            Button::new("review-skip")
                                .map(|b| if single { b.secondary_action() } else { b.inline_action() })
                                .disabled(count == 0)
                                .label("Clear")
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.set_choice(&for_skip, i, |d| d.selected.fill(false), cx);
                                })),
                        )
                    })
                    .when(!single || total == 0, |el| el.child(
                        Button::new("review-next")
                            .secondary_action()
                            .label(if defer_copy { "Keep both for now" } else if finished { "Finish" } else { "Next route" })
                            .when(!finished, |b| b.child(Icon::new(IconName::ArrowRight).with_size(px(16.))))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                if defer_copy {
                                    v.defer_copy(pos + 1, w, cx);
                                } else {
                                    v.queue_entry(pos + 1, w, cx);
                                }
                            })),
                    ))
                    .when(total>0,|el|el
                        .child(
                            Button::new("review-apply")
                                .track_focus(&handles.apply)
                                .main_action()
                                .label(format!("Apply {count} edit{}", if count == 1 { "" } else { "s" }))
                                .unavailable(count == 0 || busy || blocked)
                                .on_click(cx.listener(move |v, _, w, cx| v.apply_review(&for_apply, i, w, cx))),
                        )
                    ),
            )
    }
}

impl Library {
    fn choose_title(&self, data: Rc<Results>, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let r = data.index.row(i).route;
        let s = &data.index.snapshot.suggestions[&r.id];
        let Some((first, other)) = s.title.clone().zip(s.alternate.clone()) else {
            return;
        };
        let choice = cx.new(|_| self.review.choices(r, s).alternate);
        let value = choice.clone();
        let reason = s.reason.clone();
        let previous = r.title.clone();
        let cancel = cx.focus_handle();
        let initial = cancel.clone();
        self.notice(
            format!("ACCOUNT {}   /   TITLE", data.index.snapshot.account),
            "Which name fits?",
            move |ctx| {
                div()
                    .child(format!(
                        "Replace “{previous}” with one of these titles. Other edits stay unapplied."
                    ))
                    .child(style::detail_line("Suggested title", reason.clone()))
                    .children([first.clone(), other.clone()].into_iter().enumerate().map(
                        |(n, name)| {
                            let choice = choice.clone();
                            div().mt(px(12.)).child(
                                gpui_kit::component::radio::Radio::new(if n == 0 {
                                    "title-first"
                                } else {
                                    "title-alternate"
                                })
                                .label(name)
                                .checked(*choice.read(ctx) == (n == 1))
                                .on_change(move |_, w, cx| {
                                    choice.update(cx, |v, _| *v = n == 1);
                                    w.refresh();
                                }),
                            )
                        },
                    ))
            },
            move |cx| {
                let data = data.clone();
                let value = value.clone();
                sheet_footer()
                    .child(style::dismiss("Cancel").track_focus(&cancel))
                    .child(
                        Button::new("choose-title")
                            .main_action()
                            .label("Apply title only")
                            .on_click(cx.listener(move |v, _, w, cx| {
                                let alternate = *value.read(cx);
                                w.close_dialog(cx);
                                let id = data.index.row(i).route.id.clone();
                                if v.selection.current(&data)
                                    && v.review.route.as_ref() == Some(&id)
                                    && let Some(origin) = &v.review.origin
                                {
                                    let trigger = origin.apply.clone();
                                    v.preview_intent(
                                        Intent::Edit {
                                            id,
                                            fields: vec!["title".into()],
                                            alternate,
                                        },
                                        &trigger,
                                        w,
                                        cx,
                                    );
                                }
                            })),
                    )
            },
            w,
            cx,
        );
        w.focus(&initial, cx);
    }
    pub(in crate::library) fn queue_entry(
        &mut self,
        at: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.review.editing() {
            return;
        }
        if at >= self.review.len() {
            self.finish_review(w, cx);
            return;
        }
        self.show_entry(at, w, cx);
    }
    fn finish_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let pairs = self
            .review
            .pairs
            .iter()
            .filter(|pair| {
                self.review
                    .scope
                    .as_ref()
                    .is_none_or(|scope| scope.ids.contains(&pair.copy))
            })
            .count();
        let enabled = self.controller.read(cx).deletion_enabled();
        self.back_from_review(w, cx);
        if pairs == 0 {
            return;
        }
        self.notice(
            "REVIEW QUEUE   /   END OF QUEUE",
            "Review complete",
            move |_| {
                div().child("You can compare the routes again in Duplicates.").child(style::detail_line(
                    "Automatic deletion",
                    if enabled {
                        "A permitted daily run can still delete older copies. Turn off automatic deletion to keep them."
                    } else {
                        "Automatic deletion is off. Both routes stay in your library."
                    },
                ))
            },
            |cx| {
                sheet_footer()
                    .child(
                        Button::new("end-preferences")
                            .secondary_action()
                            .label("Update preferences")
                            .on_click(cx.listener(|v, _, w, cx| {
                                w.close_dialog(cx);
                                v.update_settings(w, cx);
                            })),
                    )
                    .child(
                        Button::new("end-library")
                            .main_action().icon(IconName::ArrowLeft)
                            .label("Back to library")
                            .on_click(cx.listener(|v, _, w, cx| {
                                w.close_dialog(cx);
                                v.map.open = false;
                                v.navigate(Page::Library, w, cx);
                            })),
                    )
            },
            w,
            cx,
        );
    }
}
