use super::*;
use gpui_kit::component::{
    checkbox::Checkbox,
    menu::{DropdownMenu, PopupMenuItem},
};

impl Library {
    fn verified_review(&self, route: &Route, cx: &Context<Self>) -> Option<Button> {
        let service = self.controller.read(cx);
        let id = service.last_run.as_ref()?;
        let run = service
            .snapshot()?
            .history
            .iter()
            .find(|r| r.source == "Review" && &r.id == id)?;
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
        let id = id.clone();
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
        let owner = cx.weak_entity();
        let queue = self.review.queue.clone();
        Button::new("queue")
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
                queue.len()
            ))
            .dropdown_menu(move |mut menu, _, _| {
                for (n, &i) in queue.iter().enumerate() {
                    let row = data.index.row(i);
                    let label = format!("{:02}   {} · {}", n + 1, row.title, row.route.id);
                    let owner = owner.clone();
                    let data = data.clone();
                    menu = menu.item(PopupMenuItem::new(label).checked(n == pos).on_click(
                        move |_, window, cx| {
                            let _ = owner.update(cx, |v, cx| {
                                if v.selection.current(&data) && v.review.editing() {
                                    v.show_entry(n, window, cx);
                                }
                            });
                        },
                    ));
                }
                menu
            })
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
        let details = [
            format!("{}  →  {}", row.title, title.as_deref().unwrap_or_default()),
            s.description.clone().unwrap_or_default(),
            format!("Add {stop} · Keep existing stops"),
        ];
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
                    .child(div().flex_1().min_w_0().child(details[n].clone()))
                    .when(n == 0 && alternatives, |el| {
                        let data = data.clone();
                        el.child(
                            Button::new("review-alternate")
                                .ghost()
                                .small()
                                .label(if choices.alternate {
                                    "Use first title"
                                } else {
                                    "Use alternate"
                                })
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.set_choice(
                                        &data,
                                        i,
                                        |d| {
                                            d.alternate = !d.alternate;
                                            d.selected[0] = true;
                                        },
                                        cx,
                                    )
                                })),
                        )
                    })
            });
        let pair = self
            .review
            .pairs
            .iter()
            .find(|p| p.keeper == r.id || p.copy == r.id)
            .cloned();
        let title_label = format!("{} · Route {}", row.title, r.id);
        let finished = pos + 1 == self.review.len();
        let for_apply = data.clone();
        let for_skip = data.clone();
        let busy = self.controller.read(cx).busy;
        let blocked = snapshot
            .history
            .iter()
            .any(|r| matches!(r.status.as_str(), "paused" | "unresolved"));

        div().flex_1().min_h_0().flex().flex_col().px(px(pad))
            .child(div().id("review-details").test_support()
                .track_scroll(&self.review.scroll).overflow_y_scroll().flex_1().min_h_0()
                .child(div().flex().gap(px(16.)).items_center().py(px(if large { 14. } else { 9. }))
                    .child(div().flex_1().min_w_0()
                        .child(div().id("review-route").test_support().role(Role::Label)
                            .aria_label(title_label)
                            .text_size(text_units(if large { 30. } else { 22. }))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(row.title.to_owned()))
                        .child(div().text_color(rgb(SLATE)).truncate()
                            .child(format!("{} · {} · Route {} · Account {}", row.subtitle, r.visibility, r.id, snapshot.account))))
                    .child(div().child(caption("DISTANCE")).child(row.distance.to_owned()))
                    .child(div().child(caption("ASCENT")).child(row.ascent.to_owned()))
                    .child(div().child(caption("STOPS")).child(r.stops.len().to_string())))
                .when_some(s.protection.as_ref().filter(|_|self.review.scope.as_ref().is_none_or(|u|u.fields[0])), |el, reason| el.child(
                    div().p(px(12.)).rounded_md().bg(rgb(TINT)).child(format!("Protected title · {reason}"))
                ))
                .when(total > 0, |el| el.child(div().flex().items_center().justify_between().py(px(6.))
                    .child(div().font_weight(FontWeight::BOLD).child("Suggested edits"))
                    .child(div().id("review-status").test_support().role(Role::Status)
                        .aria_label(status.clone()).text_color(rgb(SLATE)).child(status))))
                .children(fields)
                .when(!s.reason.is_empty() && s.protection.as_ref() != Some(&s.reason), |el| el.child(
                    div().py(px(8.)).text_color(rgb(SLATE)).child(s.reason.clone())
                ))
                .when(total == 0 && s.protection.is_none(), |el| el.child(
                    div().py(px(12.)).child(if pair.is_some() {
                        "This route is an exact copy. Compare both routes before deciding what to keep."
                    } else { "No edits are available for this route." })
                )))
            .child(map::table::footer(large)
                .when_some(pair, |el, pair| {
                    let trigger = handles.compare.clone();
                    el.child(Button::new("quick-compare").track_focus(&trigger)
                        .icon(IconName::Copy).label("Compare copies")
                        .on_click(cx.listener(move |v, _, w, cx| {
                            w.focus(&trigger, cx);
                            v.quick_comparison(pair.clone(), w, cx);
                        })))
                })
                .child(div().flex_1().min_w_0().line_height(text_units(20.)).map(|el| {
                    if blocked {
                        el.child("Check History before making changes.")
                    } else if let Some(history) = self.verified_review(r, cx) {
                        el.child(history)
                    } else {
                        el.child("Next keeps your draft.")
                    }
                }))
                .when(pos > 0, |el| el.child(Button::new("review-previous")
                    .ghost().icon(IconName::ArrowLeft).accessibility_label("Previous route")
                    .on_click(cx.listener(move |v, _, w, cx| v.show_entry(pos - 1, w, cx)))))
                .child(Button::new("review-next").ghost()
                    .label(if finished { "Finish" } else { "Next route" })
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if finished { v.back_from_review(w, cx); } else { v.show_entry(pos + 1, w, cx); }
                    })))
                .when(total > 0, |el| el
                    .child(Button::new("review-skip").ghost().label("Skip")
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.set_choice(&for_skip, i, |d| d.selected.fill(false), cx);
                            if finished { v.back_from_review(w, cx); } else { v.show_entry(pos + 1, w, cx); }
                        })))
                    .child(Button::new("review-apply").track_focus(&handles.apply).primary()
                        .label("Apply selected…").disabled(count == 0 || busy || blocked)
                        .on_click(cx.listener(move |v, _, w, cx| v.apply_review(&for_apply, i, w, cx))))))
    }
}
