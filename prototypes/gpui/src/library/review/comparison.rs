use super::*;

fn policy(enabled: bool) -> &'static str {
    if enabled {
        "Automatic deletion is on. Keeping both now only defers this decision. Daily sync can still permanently remove the older copy."
    } else {
        "Automatic deletion is off. Both routes stay in your library until you confirm a removal."
    }
}

impl Library {
    pub(in crate::library) fn enter_duplicates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.review.pairs.as_slice() {
            [] => self.notice(
                "DUPLICATES   /   ALL CLEAR",
                "No exact duplicates",
                |_| div().child("No older copies are waiting for review. Routes with different tracks are kept."),
                |_| sheet_footer().justify_end().child(style::dismiss("Done").main_action()),
                window,
                cx,
            ),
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
            let target = owner.clone();
            let previous = pair.clone();
            let close = Button::new("keep-both")
                .secondary_action()
                .label("Keep both for now")
                .on_click(move |_, w, cx| {
                    w.close_dialog(cx);
                    let _ =
                        target.update(cx, |v, cx| v.keep_both(Some(previous.clone()), None, w, cx));
                });
            let dialog = sheet(
                dialog,
                "DUPLICATES   /   ONE MATCH",
                "Two copies of the same track",
            )
            .width(px(520. * text_scale(cx)));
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
                    .footer(sheet_footer().justify_end().child(style::dismiss("Close")));
            };
            let s = &data.index.snapshot;
            let deletion = view.read(cx).controller.read(cx).deletion_enabled();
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
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::BOLD).child(r.title.clone()))
                            .child(div().text_color(rgb(SLATE)).child(format!(
                                "ID {} · {} · {} stop{} · {}",
                                r.id,
                                r.visibility,
                                r.stops.len(),
                                if r.stops.len() == 1 { "" } else { "s" },
                                if r.description.is_empty() {
                                    "No note"
                                } else {
                                    "Personal note"
                                }
                            ))),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(PINE))
                            .child(role.to_owned()),
                    )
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
                        .aria_label(policy(deletion))
                        .p(px(12.))
                        .rounded_md()
                        .bg(rgb(TINT))
                        .text_size(text_units(15.))
                        .line_height(text_units(22.))
                        .child(policy(deletion)),
                )
                .footer(
                    sheet_footer().child(close).child(
                        Button::new("full-compare")
                            .label("Compare copies")
                            .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                            .main_action()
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
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let s = &data.index.snapshot;
        let first = data.index.row(rows[0]);
        let routes = [first.route, data.index.row(rows[1]).route];
        // Each pair of cells shares a row, including when a title or a stop wraps.
        let pair = |cells: [gpui_kit::Div; 2]| {
            div()
                .flex()
                .gap(px(24.))
                .children(cells.map(|cell| cell.flex_1().min_w_0()))
        };
        let field = |label: &'static str, values: [String; 2]| {
            pair(values.map(|value| {
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(5.))
                    .child(
                        div()
                            .w(text_units(112.))
                            .text_color(rgb(SLATE))
                            .child(label),
                    )
                    .child(div().flex_1().min_w_0().child(value))
            }))
        };
        let headings = pair([
            caption(format!("KEEP · HIGHER ID   /   ID {}", routes[0].id)).text_color(rgb(SLATE)),
            caption(format!("OLDER COPY   /   ID {}", routes[1].id)).text_color(rgb(SLATE)),
        ]);
        let titles = pair(routes.map(|r| {
            div()
                .my(px(6.))
                .text_size(text_units(20.))
                .font_weight(FontWeight::BOLD)
                .child(r.title.clone())
        }));
        let visibility = field("Visibility", routes.map(|r| r.visibility.clone()));
        let stops = field(
            "Stops",
            routes.map(|r| {
                if r.stops.is_empty() {
                    "None".into()
                } else {
                    r.stops
                        .iter()
                        .map(|stop| stop.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }),
        );
        let notes = field(
            "Personal note",
            routes.map(|r| {
                if r.description.is_empty() {
                    "None".into()
                } else {
                    r.description.clone()
                }
            }),
        );
        let copy = &routes[1].id;
        let mut losses = Vec::new();
        if let Some(a) = s.organization.assignments.get(copy) {
            if a.favorite {
                losses.push("Favorite".to_owned());
            }
            for collection in &s.organization.collections {
                if a.folder.as_ref() == Some(&collection.id) || a.tags.contains(&collection.id) {
                    losses.push(format!("{:?} · {}", collection.kind, collection.name));
                }
            }
        }
        if s.history
            .iter()
            .flat_map(|run| &run.changes)
            .any(|c| &c.id == copy && c.restorable)
        {
            losses.push("Ability to restore earlier edits".into());
        }
        let risk = if self.controller.read(cx).deletion_enabled() {
            if s.schedule.enabled {
                "Automatic deletion is on. The next daily run can remove this copy."
            } else {
                "Automatic deletion is permitted. Daily sync is off."
            }
        } else {
            "Automatic deletion is off. You decide whether to remove this copy."
        };
        div()
            .py(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(text_units(28.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child("Exact duplicates"),
                    )
                    .child(format!("{} · {} ascent", first.distance, first.ascent)),
            )
            .child(
                div().text_color(rgb(SLATE)).mb(px(14.)).child(
                    "Both routes have the same sport, coordinates, direction and GPX segments.",
                ),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .py(px(16.))
                    .child(headings)
                    .child(titles)
                    .child(visibility)
                    .child(stops)
                    .child(notes),
            )
            .child(
                div()
                    .rounded(px(10.))
                    .p(px(12.))
                    .bg(rgb(0xf8efea))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_color(rgb(RISK))
                            .child(Icon::new(IconName::TriangleAlert).with_size(px(18.)))
                            .font_weight(FontWeight::BOLD)
                            .child("Removing the older copy is permanent."),
                    )
                    .child(format!("Its link, stops and notes will be lost. {risk}"))
                    .when(!losses.is_empty(), |el| {
                        let text = format!(
                            "Also lost · {}. Nothing transfers to the keeper.",
                            losses.join(", ")
                        );
                        el.child(
                            div()
                                .id("copy-losses")
                                .test_support()
                                .role(Role::Label)
                                .aria_label(text.clone())
                                .child(text),
                        )
                    }),
            )
    }

    pub(in crate::library) fn duplicate_footer(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let pair = self.review.pair.as_ref().unwrap();
        let pos = self.review.pair_position().unwrap();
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
        let keeper = self
            .review
            .queue
            .iter()
            .position(|&i| data.index.row(i).route.id == pair.keeper);
        let large_text = text_scale(cx) > 1.;
        let action = |button: Button, label: &'static str, lines: &'static str, width| {
            button.min_w(px(width)).map(|button| {
                if large_text {
                    button
                        .h(px(56.))
                        .px(px(8.))
                        .accessibility_label(label)
                        .child(div().text_center().line_height(px(23.)).child(lines))
                } else {
                    button.label(label)
                }
            })
        };
        map::table::footer()
            .child(
                div()
                    .id("pair-summary")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(label.clone())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .line_height(text_units(20.))
                    .when_some(keeper, |el, n| {
                        el.child(
                            Button::new("review-keeper")
                                .inline_action()
                                .label(format!(
                                    "Review {}",
                                    data.index.row(self.review.queue[n]).title
                                ))
                                .on_click(cx.listener(move |v, _, w, cx| v.show_entry(n, w, cx))),
                        )
                    })
                    .when(keeper.is_none(), |el| el.child(label)),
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
                action(
                    Button::new("defer-pair").secondary_action(),
                    "Keep both for now",
                    "Keep both\nfor now",
                    169.,
                )
                .on_click(cx.listener(|v, _, w, cx| {
                    v.keep_both(None, None, w, cx);
                })),
            )
            .child(
                action(
                    Button::new("review-removal").main_action(),
                    "Review deletion",
                    "Review\ndeletion",
                    184.,
                )
                .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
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

impl Library {
    pub(super) fn defer_copy(&mut self, next: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.controller.read(cx).deletion_enabled() {
            self.keep_both(None, Some(next), w, cx);
        } else {
            self.queue_entry(next, w, cx);
        }
    }
    fn keep_both(
        &mut self,
        quick: Option<Pair>,
        next: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.controller.read(cx).snapshot() else {
            return;
        };
        let full = quick.is_none() && next.is_none();
        if !self.controller.read(cx).deletion_enabled() {
            if full {
                self.back_from_review(w, cx);
            }
            return;
        }
        let (account, revision) = (s.account.clone(), s.policy.revision);
        let timing = if s.schedule.enabled {
            format!(
                "Daily sync is on at {} local time. Deferring only ends this review.",
                s.preferences.time
            )
        } else {
            "Daily sync is off. Deferring only ends this review.".to_string()
        };
        let trigger = cx.focus_handle();
        let initial = trigger.clone();
        self.notice(
            "DUPLICATES   /   AUTOMATIC DELETION",
            "Keep both for now?",
            move |cx| {
                let expected = account.clone();
                div()
                    .child(timing.clone())
                    .child(style::detail_line(
                        "One older copy may disappear",
                        "A permitted daily run can permanently remove the older copy. Its link, stops and notes will be lost.",
                    ))
                    .child(
                        div()
                            .mt(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_color(rgb(INK)).font_weight(FontWeight::BOLD).child("Keep both safely"))
                                    .child("Turn off deletion for this account. Daily sync stays as it is."),
                            )
                            .child(
                                Button::new("keep-permanent")
                                    .inline_action()
                                    .label("Turn off deletion")
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        w.close_dialog(cx);
                                        if v.controller
                                            .read(cx)
                                            .snapshot()
                                            .is_some_and(|s| s.account == expected && s.policy.revision == revision && s.policy.enabled)
                                        {
                                            v.controller.update(cx, Controller::revoke);
                                        }
                                    })),
                            ),
                    )
            },
            move |cx| {
                let quick = quick.clone();
                sheet_footer().child(Button::new("dismiss").secondary_action().label("Back")
                    .icon(IconName::ArrowLeft).track_focus(&trigger)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        w.close_dialog(cx);
                        if let Some(pair) = &quick {
                            v.quick_comparison(pair.clone(), w, cx);
                        }
                    }))).child(
                    Button::new("defer-only")
                        .main_action()
                        .label("Defer only")
                        .on_click(cx.listener(move |v, _, w, cx| {
                            w.close_dialog(cx);
                            if full {
                                v.back_from_review(w, cx);
                            } else if let Some(at) = next {
                                if at >= v.review.len() {
                                    v.back_from_review(w, cx);
                                } else {
                                    v.queue_entry(at, w, cx);
                                }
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
