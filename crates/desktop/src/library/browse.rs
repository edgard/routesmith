use super::*;

/// A retained handle per layout preserves the fractional scroll offset. When a
/// refresh reorders the snapshot, find the same top route in the new order.
pub(super) struct Position {
    pub scroll: UniformListScrollHandle,
    pub columns: usize,
    pub stride: f32,
    pub origin: Option<(String, FocusHandle)>,
    reveal: Option<usize>,
}

impl Default for Position {
    fn default() -> Self {
        Self {
            scroll: UniformListScrollHandle::new(),
            columns: 1,
            stride: 64.,
            origin: None,
            reveal: None,
        }
    }
}

impl Position {
    pub fn reset(&mut self) {
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        self.origin = None;
        self.reveal = None;
    }

    fn top(&self) -> (usize, f32) {
        let handle = self.scroll.0.borrow();
        let pixels = (-f32::from(handle.base_handle.offset().y)).max(0.);
        (
            (pixels / self.stride) as usize * self.columns,
            pixels % self.stride,
        )
    }

    pub(super) fn restore(&self, index: usize, inset: f32) {
        let state = self.scroll.0.borrow();
        let scroll = &state.base_handle;
        let mut offset = scroll.offset();
        offset.y = -px((index / self.columns) as f32 * self.stride + inset);
        scroll.set_offset(offset);
    }

    pub fn layout(&mut self, columns: usize, stride: f32) {
        if (columns, stride) != (self.columns, self.stride) {
            let (top, inset) = self.top();
            let fraction = inset / self.stride;
            self.columns = columns;
            self.stride = stride;
            self.restore(top, fraction * stride);
        }
        // A hidden view may have changed column count since the user left it.
        if let Some(position) = self.reveal.take() {
            self.scroll
                .scroll_to_item(position / columns, ScrollStrategy::Nearest);
        }
    }

    pub fn reconcile(&mut self, previous: &Results, next: &Results) {
        if next.matches.rows.is_empty()
            || previous.index.snapshot.account != next.index.snapshot.account
        {
            self.reset();
            return;
        }
        let (position, inset) = self.top();
        let locate = |id: &str| {
            next.matches
                .rows
                .iter()
                .position(|&i| next.index.snapshot.inventory.routes[i].id == id)
        };
        if let Some(&i) = previous.matches.rows.get(position) {
            let id = &previous.index.snapshot.inventory.routes[i].id;
            let target = locate(id).unwrap_or_else(|| position.min(next.matches.rows.len() - 1));
            self.restore(target, inset);
        }
        if self
            .origin
            .as_ref()
            .is_some_and(|(id, _)| locate(id).is_none())
        {
            self.origin = None;
        }
    }

    fn focus(&mut self, results: &Results, window: &mut Window, cx: &mut App) {
        let Some((id, focus)) = &self.origin else {
            return;
        };
        let (top, inset) = self.top();
        let height = f32::from(self.scroll.0.borrow().base_handle.bounds().size.height);
        let count = ((height + inset) / self.stride).ceil() as usize * self.columns;
        // Preserve the last details button only while it is still in view.
        // Scrolling elsewhere supersedes that choice.
        if let Some(index) = results
            .matches
            .rows
            .iter()
            .skip(top)
            .take(count)
            .position(|&i| results.index.snapshot.inventory.routes[i].id == *id)
        {
            window.focus(focus, cx);
            self.reveal = Some(top + index);
        }
    }
}

impl Library {
    pub(super) fn set_grid(&mut self, grid: bool) {
        if grid != self.grid {
            std::mem::swap(&mut self.position, &mut self.other);
            self.grid = grid;
        }
    }

    pub(super) fn navigate(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_undo(cx);
        self.collection = None;
        self.page = page;
        if page == Page::Settings {
            self.controller.update(cx, |c, cx| c.measure_cache(cx));
        }
        if page == Page::Settings && self.settings_section == super::settings::Section::Updates {
            self.controller.update(cx, |c, cx| c.inspect_daily(cx));
        }
        if page == Page::History
            && self
                .controller
                .read(cx)
                .snapshot()
                .is_some_and(|s| !s.history.is_empty())
        {
            window.focus(&self.ops.history_focus, cx);
        } else {
            window.focus(&self.navigation, cx);
        }
        if let (Page::Library, Some(data)) = (self.page, &self.results)
            && !self.map.open
        {
            self.position.focus(data, window, cx);
        }
        cx.notify();
    }

    pub(super) fn details(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = cx.focus_handle().tab_stop(true);
        self.position.origin = Some((id.to_owned(), trigger.clone()));
        window.focus(&trigger, cx);
        let owner = cx.weak_entity();
        let id = id.to_owned();
        let scroll = gpui_kit::ScrollHandle::new();
        cx.notify();
        window.open_dialog(cx, move |dialog, window, cx| {
            let dialog = sheet(dialog, "LIBRARY", "Route details").width(px(560. * text_scale(cx)));
            let dialog = dialog.footer(
                DialogFooter::new().child(
                    Button::new("back")
                        .main_action()
                        .label("Back")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            );
            let Some(view) = owner.upgrade() else {
                return dialog;
            };
            let Some(data) = &view.read(cx).results else {
                return dialog;
            };
            let Some(i) = data.index.snapshot.inventory.routes.iter().position(|r| r.id == id).filter(|i| data.matches.rows.contains(i)) else {
                return dialog.child("This route is no longer available.");
            };
            let row = data.index.row(i);
            let route = row.route;
            let a = data.index.snapshot.organization.assignments.get(&id);
            let folder = a.and_then(|a| a.folder.as_ref()).map_or("No folder", |key| &data.index.shelf(key).label);
            let tags = a
                .into_iter()
                .flat_map(|a| &a.tags)
                .map(|key| data.index.shelf(key).label.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let stops = route.stops.iter().map(|stop| stop.name.as_str()).collect::<Vec<_>>().join(" · ");
            let s = &data.index.snapshot;
            let archived = a.is_some_and(|a| a.archived);
            let meta = format!(
                "{} · {} stop{} · {folder} · {}{}",
                route.visibility,
                route.stops.len(),
                if route.stops.len() == 1 { "" } else { "s" },
                if tags.is_empty() { "No tags" } else { &tags },
                if row.favorite { " · Favorite" } else { "" }
            );
            let status = data.index.review_status(i);
            let suggestion = s.suggestions.get(&id);
            let protection = suggestion.and_then(|s| s.protection.as_ref());
            let proposal = suggestion.and_then(|s| {
                if let Some(t) = s
                    .title
                    .as_ref()
                    .filter(|t| protection.is_none() && !t.trim().is_empty() && **t != route.title)
                {
                    Some(("title", "Suggested title", t))
                } else {
                    s.description
                        .as_ref()
                        .filter(|d| route.description.is_empty() && !d.trim().is_empty())
                        .map(|d| ("description", "Add a description · Currently empty", d))
                }
            });
            let mut actions = None;
            let origin = trigger.clone();
            let source = data.clone();
            let target = owner.clone();
            let history = s.history.iter().find(|r| r.changes.iter().any(|c| c.id == id && matches!(c.status.as_str(), "applied" | "restored")));
            let pair = s.pairs.iter().find(|p| p.copy == id || p.keeper == id).cloned();
            let mut copy = div().flex_none();
            let mut note = String::new();
            let mut compared = false;

            if archived {
                copy = copy.child(style::detail_line(
                    "Archived in Routesmith",
                    "Updates skip archived routes. To return it to All routes, select it in Archive and choose Return from Archive.",
                ).mt_0().min_h(px(90.)));
                note = "The route and its stops remain unchanged in Komoot.".into();
            } else if let Some((field, heading, value)) = proposal {
                let route_id = id.clone();
                copy = copy.child(style::detail_line(heading, value.clone()).mt_0().min_h(px(90.)));
                if let Some(s) = suggestion.filter(|s| !s.reason.is_empty()) {
                    note.clone_from(&s.reason);
                }
                actions = Some(
                    Button::new("detail-apply")
                        .main_action().px(px(24.))
                        .label(format!("Apply {field}"))
                        .disabled(view.read(cx).controller.read(cx).busy || s.history.iter().any(history::pending))
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = target.update(cx, |v, cx| {
                                if v.selection.current(&source) {
                                    v.preview_intent(
                                        crate::controller::Intent::Edit {
                                            id: route_id.clone(),
                                            fields: vec![field.to_string()],
                                            alternate: false,
                                        },
                                        &origin,
                                        w,
                                        cx,
                                    );
                                }
                            });
                        }),
                );
            } else if let Some(reason) = protection {
                let (heading, explanation) = match reason.as_str() {
                    "Manual title" => {
                        note = "This manual title stays protected until the track or sport changes.".into();
                        ("Manually named route","You renamed this ride in Komoot. Updates keep this name.")
                    }
                    "Restored title" => {
                        note = "Restoring the title protects it even after the history entry expires.".into();
                        ("Restored title","You restored this title. It stays protected until the track or sport changes.")
                    }
                    other => ("Protected title", other),
                };
                copy = copy.child(style::detail_line(heading, explanation).mt_0().min_h(px(90.)));
            } else if let Some(other) = view.read(cx).map.panel.reference.filter(|&j| j != i)
            {
                let reference = data.index.row(other);
                copy = copy.child(style::detail_line(
                    format!("Compared with {}", reference.title),
                    map::table::difference(data, i, other).replace('\n'," · "),
                ).mt_0().min_h(px(90.)));
                compared = true;
                note = "Choose Map in your current results to compare matching tracks.".into();
            }
            if !route.description.is_empty() {
                copy = copy.child(style::detail_line("Description", route.description.clone()));
            }
            if !stops.is_empty() && note.is_empty() {
                copy = copy.child(style::detail_line("Stops", stops.clone()));
            }
            let mut more = div().flex().flex_wrap().gap(px(8.));
            if !archived && suggestion.is_some_and(|s| review::Review::has_more(route, s)) {
                let target = owner.clone();
                let source = data.clone();
                let origin = trigger.clone();
                more = more.child(
                    Button::new("detail-review")
                        .inline_action()
                        .label("Review suggestions")
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = target.update(cx, |v, cx| {
                                if v.selection.current(&source) {
                                    v.review_from_map(&[i], origin.clone(), w, cx);
                                }
                            });
                        }),
                );
            }
            if let Some(pair) = pair.clone().filter(|_| !archived) {
                let target = owner.clone();
                more = more.child(
                    Button::new("detail-duplicates")
                        .inline_action()
                        .label("Compare copies")
                        .on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = target.update(cx, |v, cx| v.open_pair(pair.clone(), w, cx));
                        }),
                );
            }
            let mut primary = proposal.is_some() && !archived;
            if let Some(run) = history {
                let run = run.id.clone();
                let target = owner.clone();
                let button = Button::new("detail-history").label("View history").on_click(move |_, w, cx| {
                    w.close_dialog(cx);
                    let _ = target.update(cx, |v, cx| {
                        v.ops.history_id = Some(run.clone());
                        v.exit_review();
                        v.navigate(Page::History, w, cx);
                    });
                });
                if !primary && !archived {
                    actions = Some(button.main_action().child(Icon::new(IconName::ArrowRight).with_size(px(16.))));
                    primary = true;
                } else {
                    more = more.child(button.inline_action());
                }
            }
            let target = owner.clone();
            let source = data.clone();
            let back = Button::new("back").on_click(|_, w, cx| w.close_dialog(cx));
            let close = if primary {
                back.secondary_action().min_w(px(80.)).label(if proposal.is_some() { "Keep current" } else { "Close" })
            } else {
                back.main_action().min_w(px(96.)).when(compared, |b| b.icon(IconName::ArrowLeft)).label(if compared {"Back to results"} else {"Done"})
            };
            let category = if archived { "ARCHIVE" } else { "PLANNED ROUTE" };
            let body = prompt::keyboard_scroll(div().id("route-details"), &scroll)
                .test_support()
                .max_h((window.viewport_size().height - px(300.)).max(px(150.)))
                .overflow_y_scroll()
                .text_color(rgb(SLATE))
                .child(div().id("route-meta").child(meta).when(!stops.is_empty(),|el|el.tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(stops.clone()).build(w,cx))))
                .child(
                    div()
                        .mt(px(22.))
                        .pt(px(16.))
                        .pb(px(6.))
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .w(px(70.))
                                .h(px(54.))
                                .rounded(px(10.))
                                .p(px(8.))
                                .bg(rgb(PINE))
                                .child(rows::drawing(row.trace, false, true)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().font_weight(FontWeight::BOLD).text_color(rgb(INK)).child(row.subtitle.to_owned()))
                                .child(format!("{} · {} ascent", row.distance, row.ascent)),
                        )
                        .child(
                            div()
                                .w(px(148.))
                                .child(div().h(px(24.)).child(rows::drawing(row.profile, true, false)))
                                .child(
                                    Button::new("detail-map")
                                        .inline_action()
                                        .label(if row.trace.is_empty() { "No track" } else { "Inspect track" })
                                        .disabled(row.trace.is_empty())
                                        .when(!row.trace.is_empty() && map::uses_street_map(data), |b| {
                                            b.tooltip("Inspect track · Shares the visible area with OpenStreetMap")
                                        })
                                        .on_click(move |_, w, cx| {
                                            w.close_dialog(cx);
                                            let _ = target.update(cx, |v, cx| {
                                                if v.selection.current(&source)
                                                    && let Some(n) = source.matches.rows.iter().position(|&j| j == i) {
                                                    v.map.open = true;
                                                    v.open_detail(map::Origin::Row(n), vec![i], w, cx);
                                                }
                                            });
                                        }),
                                ),
                        ),
                )
                .child(copy)
                .child(
                    div()
                        .id("review-status")
                        .test_support()
                        .role(gpui_kit::Role::Label)
                        .aria_label(status.clone())
                        .when(!note.is_empty(), |el| el.mt(px(16.)).pt(px(13.)).border_t_1().border_color(rgb(RULE)).child(note.clone()))
                        .when(note.is_empty() && !archived, |el| el.mt(px(14.)).child(status)),
                )
                .child(more);
            sheet(dialog, &format!("LIBRARY   /   {category}   ·   ACCOUNT {}", s.account), row.title)
                .child(body)
                .footer(sheet_footer().when(!primary, |b| b.justify_end()).child(close).children(actions))
        });
    }
}
