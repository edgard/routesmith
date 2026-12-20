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
        self.page = page;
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
        cx.notify();
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog
                .title("Route details")
                .width(px(556.))
                .centered()
                .close_button(false)
                .entrance(DialogEntrance::None)
                .footer(
                    DialogFooter::new().child(
                        Button::new("back")
                            .primary()
                            .bg(rgb(PINE))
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
            let Some(&i) = data
                .matches
                .rows
                .iter()
                .find(|&&i| data.index.snapshot.inventory.routes[i].id == id)
            else {
                return dialog.child("This route is no longer in the results.");
            };
            let row = data.index.row(i);
            let route = row.route;
            let a = data.index.snapshot.organization.assignments.get(&id);
            let folder = a
                .and_then(|a| a.folder.as_ref())
                .map_or("No folder", |key| &data.index.shelf(key).label);
            let tags = a
                .into_iter()
                .flat_map(|a| &a.tags)
                .map(|key| data.index.shelf(key).label.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let stops = route
                .stops
                .iter()
                .map(|stop| stop.name.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let mut meta = vec![row.subtitle, &route.visibility];
            if row.favorite {
                meta.push("Favorite");
            }
            if a.is_some_and(|a| a.archived) {
                meta.push("Archived");
            }
            let stats = format!("{} · {} ascent", row.distance, row.ascent);
            let status = data.index.review_status(i);
            let mut links = div().flex().flex_wrap().gap(px(8.));
            if !row.trace.is_empty() {
                let target = owner.clone();
                let source = data.clone();
                links = links.child(Button::new("detail-map").label("Compare on map").on_click(
                    move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = target.update(cx, |v, cx| {
                            if !v.selection.current(&source) {
                                return;
                            }
                            v.map.open = true;
                            v.map.panel.compare_from(i, &source.index.geo);
                            w.focus(&v.map_trigger, cx);
                            cx.notify();
                        });
                    },
                ));
            }
            if a.is_some_and(|a| a.archived) {
                links = links.child(
                    "Select in Archive and choose Actions to return this route to your library.",
                );
            } else {
                if data.index.snapshot.suggestions.contains_key(&id) {
                    let target = owner.clone();
                    let source = data.clone();
                    let origin = trigger.clone();
                    links = links.child(
                        Button::new("detail-review")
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
                if let Some(pair) = data
                    .index
                    .snapshot
                    .pairs
                    .iter()
                    .find(|p| p.copy == id || p.keeper == id)
                    .cloned()
                {
                    let target = owner.clone();
                    links = links.child(
                        Button::new("detail-duplicates")
                            .label("Compare copies")
                            .on_click(move |_, w, cx| {
                                w.close_dialog(cx);
                                let _ = target.update(cx, |v, cx| v.open_pair(pair.clone(), w, cx));
                            }),
                    );
                }
            }
            if let Some(run) = data
                .index
                .snapshot
                .history
                .iter()
                .find(|r| r.changes.iter().any(|c| c.id == id))
            {
                let run = run.id.clone();
                let target = owner.clone();
                links = links.child(Button::new("detail-history").label("View run").on_click(
                    move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = target.update(cx, |v, cx| {
                            v.ops.history_id = Some(run.clone());
                            v.navigate(Page::History, w, cx);
                        });
                    },
                ));
            }
            dialog.title(row.title.to_owned()).child(
                div()
                    .id("route-details")
                    .test_support()
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .text_color(rgb(SLATE))
                    .child(meta.join(" · "))
                    .child(links)
                    .child(
                        div()
                            .id("review-status")
                            .test_support()
                            .role(gpui_kit::Role::Label)
                            .aria_label(status.clone())
                            .child(status),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(24.))
                            .child(
                                div()
                                    .w(px(150.))
                                    .h(px(104.))
                                    .rounded(px(10.))
                                    .p(px(8.))
                                    .bg(rgb(PINE))
                                    .text_color(rgb(PAPER))
                                    .map(|trace| {
                                        if row.trace.is_empty() {
                                            trace.child("Track unavailable")
                                        } else {
                                            trace.child(rows::drawing(row.trace, false, true))
                                        }
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(INK))
                                            .child(stats),
                                    )
                                    .child(div().h(px(44.)).map(|profile| {
                                        if row.profile.is_empty() {
                                            profile.child("Elevation unavailable")
                                        } else {
                                            profile.child(rows::drawing(row.profile, true, false))
                                        }
                                    })),
                            ),
                    )
                    .child(format!(
                        "{} · {}",
                        folder,
                        if tags.is_empty() { "No tags" } else { &tags }
                    ))
                    .child(if stops.is_empty() {
                        "No stops recorded".to_string()
                    } else {
                        format!("Stops · {stops}")
                    })
                    .when(!route.description.is_empty(), |d| {
                        d.child(route.description.clone())
                    })
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(text_units(12.))
                            .child(format!("ROUTE {id}")),
                    ),
            )
        });
    }
}
