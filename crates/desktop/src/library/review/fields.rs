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
        // The current receipt already links here. Keep this route-specific shortcut
        // for when another operation supersedes it.
        if service
            .run_result()
            .is_some_and(|result| result.run.id == run.id)
        {
            return None;
        }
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
                                data.index.decision_title(i),
                                r.distance,
                                r.ascent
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
                                            .child(data.index.decision_title(i)),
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
        self.review.change(r, s, edit);
        self.review.advance = None;
        self.review.prepared = None;
        cx.notify();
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
        let alternatives = self.review.can_compare_titles(r, s);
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
            if Choices::personal(r, s) {
                format!(
                    "{} · Replaces your title",
                    title.as_deref().unwrap_or_default()
                )
            } else {
                title.clone().unwrap_or_default()
            },
            s.description.clone().unwrap_or_default(),
            format!("Add stop: {stop}"),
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
                                .accessibility_label(if n == 0 && Choices::personal(r, s) {
                                    "Replace my personal title"
                                } else {
                                    label
                                })
                                .disabled(
                                    self.review.masked[n] || self.review.excluded.contains(&r.id),
                                )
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
        let note = self.review.note(s, available, true);
        let finished = pos + 1 == self.review.len();
        let defer_copy = total == 0 && pair.as_ref().is_some_and(|p| p.copy == r.id);
        let (approval, issue, ready) = self.detail_approval();
        let edited_id = r.id.clone();
        let excluded = self.review.excluded.contains(&edited_id);
        let title_only = self.review.title_only;
        let save_label = if title_only {
            "Save title only".into()
        } else {
            format!(
                "{} · {ready} edit{}",
                if finished {
                    "Save changes"
                } else {
                    "Save & next"
                },
                if ready == 1 { "" } else { "s" }
            )
        };
        let destination = if snapshot.synthetic {
            "Offline sample"
        } else {
            "Komoot"
        };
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
                prompt::keyboard_scroll(div().id("review-details"), &self.review.scroll).test_support()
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
                                        "{destination} · Account {} · Route {} · {} · {}",
                                        snapshot.account, r.id, row.subtitle, r.visibility
                                    ))),
                            )
                            .child(stat("Distance", row.distance.to_owned()))
                            .child(stat("Ascent", row.ascent.to_owned()))
                            .child(stat("Stops", r.stops.len().to_string())),
                    )
                    .when_some(
                        s.protection.as_ref().filter(|_| self.review.titles_in_scope()),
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
                        el.child(div().flex_1()).child(
                            Button::new("review-alternate")
                                .inline_action()
                                .label(if title_only {"Done"}else{"Compare titles"})
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.review.title_only = !title_only;
                                    v.review.prepared = None;
                                    cx.notify();
                                })),
                        )
                    })
                        )
                    })
                    .when(title_only && alternatives,|el|el.child(self.title_choices(data,i,cx)))
                    .children(fields)
                    .when(!issue.is_empty(),|el|el.child(div().text_color(rgb(SLATE)).child(issue)))
                    .when_some(self.review.analysis_id.as_ref().and_then(|id| snapshot.history.iter().find(|run| &run.id == id)), |el, run| {
                        el.when_some(run.gaps.get(&r.id), |el, reasons| {
                            let text = reasons.join("\n");
                            el.child(div().id("review-reasons").test_support().role(Role::Label)
                                .aria_label(text.clone()).pt(px(8.)).text_color(rgb(SLATE)).child(text))
                        }).when(!self.shows_update_summary(&run.id, cx), |el| el.child(div().pt(px(8.)).text_color(rgb(SLATE)).child(update::summary(run))))
                    })
                    .when(!note.is_empty(), |el| {
                        el.child(div().id("review-note").test_support().role(Role::Label).aria_label(note.clone()).py(px(8.)).text_size(text_units(13.)).text_color(rgb(SLATE)).child(note))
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
                                    v.open_pair(pair.clone(), w, cx);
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
                            el.child(if cfg!(target_os="macos"){"← → Browse · ⌘ Enter Save"}else{"← → Browse · Ctrl Enter Save"})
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
                                .label(if excluded {"Include"}else{"Skip"})
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    if excluded {v.review.excluded.remove(&edited_id);} else {v.review.excluded.insert(edited_id.clone());}
                                    v.review.prepared=None;
                                    if !excluded {v.queue_entry(pos+1,w,cx);}
                                    cx.notify();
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
                            Button::new(if title_only {"choose-title"}else{"review-apply"})
                                .track_focus(&handles.apply)
                                .main_action()
                                .accessibility_label(format!("{save_label} · Route {} · {destination}",r.id))
                                .label(save_label)
                                .unavailable(approval.is_none() || busy || blocked)
                                .on_click(cx.listener(move |v, event:&gpui_kit::ClickEvent, w, cx| {
                                    if event.click_count()==1 && let Some(key)=&approval {v.save_detail(key,w,cx)}
                                })),
                        )
                    ),
            )
    }
}

impl Library {
    fn title_choices(
        &self,
        data: &Rc<Results>,
        i: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let r = data.index.row(i).route;
        let q = &data.index.snapshot.suggestions[&r.id];
        let alternate = self.review.choices(r, q).alternate;
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child("Choose a name, then select Title. Other edits stay in your draft.")
            .children(
                [&q.title, &q.alternate]
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(n, name)| {
                        let data = data.clone();
                        gpui_kit::component::radio::Radio::new(if n == 0 {
                            "title-first"
                        } else {
                            "title-alternate"
                        })
                        .label(name.clone())
                        .checked(alternate == (n == 1))
                        .on_change(cx.listener(move |v, _, _, cx| {
                            v.set_choice(&data, i, |d| d.alternate = n == 1, cx)
                        }))
                    }),
            )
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
            self.back_from_review(w, cx);
            return;
        }
        self.show_entry(at, w, cx);
    }
}
