use super::*;

fn policy(enabled: bool) -> &'static str {
    if enabled {
        "Automatic deletion is on. Keeping both now only defers this decision. Daily sync can still permanently remove the older copy."
    } else {
        "Automatic deletion is off. Both routes stay in your library until you confirm a removal."
    }
}

fn notes(r: &Route) -> String {
    let stops = r
        .stops
        .iter()
        .map(|s| s.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{} · Stops · {}\n{}",
        r.visibility,
        if stops.is_empty() { "None" } else { &stops },
        if r.description.is_empty() {
            "No description"
        } else {
            &r.description
        }
    )
}

impl Library {
    pub(in crate::library) fn enter_duplicates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.review.pairs.as_slice() {
            [] => (),
            [pair] => self.quick_comparison(pair.clone(), window, cx),
            [pair, ..] => self.open_pair(pair.clone(), window, cx),
        }
    }

    pub(in crate::library) fn open_pair(
        &mut self,
        pair: Pair,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.review.has_pair(&pair) {
            return;
        }
        self.start_review(window, cx);
        self.review.pair = Some(pair);
        self.sync_review();
        self.map.focus_back(window, cx);
        cx.notify();
    }

    pub(super) fn quick_comparison(&self, pair: Pair, window: &mut Window, cx: &mut Context<Self>) {
        if !self.review.has_pair(&pair) || window.has_active_dialog(cx) {
            return;
        }
        let owner = cx.weak_entity();
        let account = self.review.account.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let close = Button::new("keep-both")
                .label("Keep both for now")
                .on_click(|_, w, cx| w.close_dialog(cx));
            let dialog = dialog
                .centered()
                .width(px(560. * text_scale(cx)))
                .entrance(DialogEntrance::None)
                .title("Same track, two copies")
                .close_button(false);
            let Some(view) = owner.upgrade() else {
                return dialog;
            };
            let review = &view.read(cx).review;
            let Some(data) = view
                .read(cx)
                .results
                .as_ref()
                .filter(|_| review.account == account && review.has_pair(&pair))
            else {
                return dialog
                    .child("This pair is no longer available. No other pair was selected.")
                    .footer(DialogFooter::new().child(close));
            };
            let s = &data.index.snapshot;
            let keep = s
                .inventory
                .routes
                .iter()
                .find(|r| r.id == pair.keeper)
                .unwrap();
            let copy = s
                .inventory
                .routes
                .iter()
                .find(|r| r.id == pair.copy)
                .unwrap();
            let summary = |id: &'static str, role: &str, r: &Route| {
                let name = format!("{role} · {} · Route {}", r.title, r.id);
                div()
                    .id(id)
                    .test_support()
                    .role(Role::Label)
                    .aria_label(name.clone())
                    .py(px(12.))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(div().font_weight(FontWeight::BOLD).child(name))
                    .child(div().text_color(rgb(SLATE)).child(notes(r)))
            };
            let selected = pair.clone();
            let account = account.clone();
            dialog
                .child(
                    div()
                        .id("quick-details")
                        .test_support()
                        .overflow_y_scroll()
                        .max_h(px(288.))
                        .text_size(text_units(15.))
                        .line_height(text_units(22.))
                        .child(div().pb(px(10.)).child(format!(
                            "Both routes share the same {} track, sport, direction and segments.",
                            crate::model::distance(keep.distance, s.preferences.imperial)
                        )))
                        .child(summary("quick-keeper", "Keep", keep))
                        .child(summary("quick-copy", "Older copy", copy)),
                )
                .child(
                    div()
                        .id("quick-policy")
                        .test_support()
                        .flex_none()
                        .role(Role::Label)
                        .aria_label(policy(s.policy.enabled))
                        .p(px(12.))
                        .rounded_md()
                        .bg(rgb(TINT))
                        .text_size(text_units(15.))
                        .line_height(text_units(22.))
                        .child(policy(s.policy.enabled)),
                )
                .footer(
                    DialogFooter::new().child(close).child(
                        Button::new("full-compare")
                            .label("Compare copies")
                            .primary()
                            .on_click(move |_, w, cx| {
                                w.close_dialog(cx);
                                view.update(cx, |v, cx| {
                                    if v.review.account == account {
                                        v.open_pair(selected.clone(), w, cx);
                                    }
                                });
                            }),
                    ),
                )
        });
    }

    pub(in crate::library) fn duplicate_info(
        &self,
        data: &Results,
        rows: &[usize],
    ) -> impl IntoElement + use<> {
        let cols = rows.iter().map(|&i| {
            let r = data.index.row(i).route;
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{} · Route {}", r.title, r.id)),
                )
                .child(div().text_color(rgb(SLATE)).child(notes(r)))
        });
        div()
            .py(px(12.))
            .child("The sport, direction, coordinates and track segments match exactly.")
            .child(div().py(px(12.)).flex().gap(px(18.)).children(cols))
            .child(
                div()
                    .bg(rgb(TINT))
                    .rounded_md()
                    .p(px(12.))
                    .child(policy(data.index.snapshot.policy.enabled)),
            )
    }

    pub(in crate::library) fn duplicate_footer(
        &self,
        large: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let pair = self.review.pair.as_ref().unwrap();
        let pos = self.review.pairs.iter().position(|p| p == pair).unwrap();
        let count = self.review.pair_count();
        let trigger = self.review.origin.as_ref().unwrap().remove.clone();
        let label = format!(
            "Exact pair {} of {count} · Keep {} · Copy {}",
            pos + 1,
            pair.keeper,
            pair.copy
        );
        let selected = pair.clone();
        let data = self.results.as_ref().unwrap().clone();
        let blocked = data
            .index
            .snapshot
            .history
            .iter()
            .any(|r| matches!(r.status.as_str(), "paused" | "unresolved"));
        map::table::footer(large)
            .child(
                div()
                    .id("pair-summary")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(label.clone())
                    .flex_1()
                    .min_w_0()
                    .line_height(text_units(20.))
                    .child(label),
            )
            .when_some(
                pos.checked_sub(1).map(|p| self.review.pairs[p].clone()),
                |el, previous| {
                    el.child(
                        Button::new("previous-pair")
                            .ghost()
                            .icon(IconName::ArrowLeft)
                            .accessibility_label("Previous pair")
                            .on_click(
                                cx.listener(move |v, _, w, cx| {
                                    v.open_pair(previous.clone(), w, cx)
                                }),
                            ),
                    )
                },
            )
            .when_some(self.review.pairs.get(pos + 1).cloned(), |el, next| {
                el.child(
                    Button::new("next-pair")
                        .ghost()
                        .icon(IconName::ArrowRight)
                        .accessibility_label("Next pair")
                        .on_click(cx.listener(move |v, _, w, cx| v.open_pair(next.clone(), w, cx))),
                )
            })
            .child(
                Button::new("defer-pair")
                    .label("Keep both for now")
                    .ghost()
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.back_from_review(w, cx);
                    })),
            )
            .child(
                Button::new("review-removal")
                    .label("Review deletion…")
                    .primary()
                    .track_focus(&trigger)
                    .disabled(self.controller.read(cx).busy || blocked)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if v.selection.current(&data) && v.review.pair.as_ref() == Some(&selected) {
                            v.preview_intent(
                                Intent::Remove {
                                    copy: selected.copy.clone(),
                                    keeper: selected.keeper.clone(),
                                },
                                &trigger,
                                w,
                                cx,
                            );
                        }
                    })),
            )
    }
}
