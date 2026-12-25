use super::*;

impl Library {
    pub(in crate::library) fn enter_duplicates(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pair) = self
            .review
            .pairs
            .first()
            .filter(|_| self.duplicates_current(cx))
        {
            self.open_pair(pair.clone(), window, cx);
        } else {
            self.exit_review();
            self.navigate(Page::Duplicates, window, cx);
        }
    }

    pub(in crate::library) fn duplicates_current(&self, cx: &App) -> bool {
        self.ops.refresh_error.is_none()
            && self.controller.read(cx).snapshot().is_some_and(|s| {
                s.inventory.refreshed.is_some()
                    && s.inventory
                        .routes
                        .iter()
                        .all(|route| !route.segments.is_empty())
            })
    }

    pub(in crate::library) fn duplicate_state(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.duplicates_current(cx);
        let pairs = self.review.pair_count();
        let text = if !current {
            "Refresh to verify the current routes before comparing copies."
        } else if pairs == 0 {
            "No exact copies await review."
        } else {
            "Exact copies are ready to compare."
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .child(
                div()
                    .id("duplicate-state")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(text)
                    .child(text),
            )
            .when(!current, |el| {
                el.child(
                    Button::new("refresh-duplicates")
                        .main_action()
                        .label("Refresh")
                        .disabled(self.controller.read(cx).busy)
                        .on_click(cx.listener(|v, _, _, cx| v.retry_read(cx))),
                )
            })
            .when(current && pairs > 0, |el| {
                el.child(
                    Button::new("open-comparison")
                        .main_action()
                        .label("Compare copies")
                        .on_click(cx.listener(|v, _, w, cx| v.enter_duplicates(w, cx))),
                )
            })
            .child(
                Button::new("back-library")
                    .inline_action()
                    .label("Back to library")
                    .on_click(cx.listener(|v, _, w, cx| v.navigate(Page::Library, w, cx))),
            )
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
            let (id, role) = if r.id == routes[0].id {
                ("quick-keeper", "Keep")
            } else {
                ("quick-copy", "Older copy")
            };
            div().child(
                div()
                    .id(id)
                    .test_support()
                    .role(Role::Label)
                    .aria_label(format!("{role} · {} · Route {}", r.title, r.id))
                    .my(px(6.))
                    .text_size(text_units(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(r.title.clone()),
            )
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
                    .child("Its link, stops and notes will be lost.")
                    .child(
                        div()
                            .id("pair-policy")
                            .test_support()
                            .role(Role::Label)
                            .aria_label(risk)
                            .child(risk),
                    )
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
        let blocked = !self.duplicates_current(cx)
            || data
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
                    v.keep_both(None, w, cx);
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
            self.keep_both(Some(next), w, cx);
        } else {
            self.queue_entry(next, w, cx);
        }
    }
    fn keep_both(&mut self, next: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.controller.read(cx).snapshot() else {
            return;
        };
        let full = next.is_none();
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
                sheet_footer().child(Button::new("dismiss").secondary_action().label("Back")
                    .icon(IconName::ArrowLeft).track_focus(&trigger)
                    .on_click(|_, w, cx| w.close_dialog(cx))).child(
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
