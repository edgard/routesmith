use super::*;
use gpui_kit::{
    WeakEntity,
    component::{
        checkbox::Checkbox,
        menu::{DropdownMenu, PopupMenuItem},
        scroll::Scrollbar,
    },
    uniform_list,
};

pub(super) fn color(pos: usize) -> u32 {
    [MOSS, 0x855338, 0x5c4681, 0x146f80][pos % 4]
}

pub(in crate::library) fn difference(data: &Results, i: usize, reference: usize) -> String {
    let tracks = &data.index.snapshot.inventory.routes;
    let imperial = data.index.snapshot.preferences.imperial;
    let km = tracks[i].distance - tracks[reference].distance;
    let m = tracks[i].ascent - tracks[reference].ascent;
    let length = if km == 0. {
        "Same distance".to_owned()
    } else {
        format!(
            "{} {}",
            distance(km.abs(), imperial),
            if km < 0. { "shorter" } else { "longer" }
        )
    };
    let gain = if m == 0. {
        "Same ascent".to_owned()
    } else {
        format!(
            "{}{} ascent",
            if m < 0. { "−" } else { "+" },
            ascent(m.abs(), imperial)
        )
    };
    format!("{length}\n{gain}")
}

fn comparison_column() -> gpui_kit::Div {
    div().w(px(206.)).min_w(text_units(176.)).flex_none()
}

struct Table {
    data: Rc<Results>,
    owner: WeakEntity<Library>,
    shown: Rc<HashSet<usize>>,
    reference: Option<usize>,
    stride: f32,
    origin: Option<Origin>,
    trigger: FocusHandle,
    #[cfg(any(test, feature = "window-check"))]
    stats: rows::RowStats,
}

impl Table {
    fn row(&self, n: usize, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let i = self.data.matches.rows[n];
        let row = self.data.index.row(i);
        let id = &row.route.id;
        let available = self.data.index.geo.track(i).len() != 0;
        let shown = self.shown.contains(&i);
        let alone = shown && self.shown.len() == 1;
        let reference = self.reference == Some(i);
        let status = match self.reference {
            _ if !available => "Track unavailable".to_string(),
            _ if !shown => "Hidden".into(),
            Some(r) if r != i => difference(&self.data, i, r),
            _ => "Reference route".into(),
        };
        let change = |action| {
            let owner = self.owner.clone();
            let data = self.data.clone();
            move |cx: &mut App| {
                let _ = owner.update(cx, |v, cx| {
                    if v.selection.current(&data) {
                        v.map.panel.show(action, i, &data.index.geo);
                        cx.notify();
                    }
                });
            }
        };
        let toggle = change(Change::Toggle);
        let isolate = change(Change::Only);
        let prefer = change(Change::Reference);
        let label = if alone {
            "Show all tracks".to_string()
        } else {
            format!("Show only {}", row.title)
        };
        let owner = self.owner.clone();
        let data = self.data.clone();
        #[cfg(any(test, feature = "window-check"))]
        let guard = self.stats.enter();
        div()
            .id(format!("route-{id}"))
            .test_support()
            .role(Role::ListItem)
            .aria_label(format!(
                "{}, {}, {}, {status}",
                row.title, row.distance, row.ascent
            ))
            .aria_position_in_set(n + 1)
            .aria_size_of_set(self.data.matches.rows.len())
            .w_full()
            .h(px(self.stride))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(
                div().w(px(34.)).child(
                    Checkbox::new(format!("visible-{id}"))
                        .accessibility_label(format!("Show {}", row.title))
                        .disabled(!available)
                        .checked(shown)
                        .on_change(move |_, _, cx| toggle(cx)),
                ),
            )
            .child(
                div().w(px(54.)).child(
                    Button::new(format!("only-{id}"))
                        .ghost()
                        .accessibility_label(label.clone())
                        .tooltip(label)
                        .disabled(!available)
                        .toggled(alone)
                        .p_0()
                        .size(px(42.))
                        .child(
                            div()
                                .w(px(32.))
                                .h(px(7.))
                                .rounded_full()
                                .bg(rgb(if reference { ACCENT } else { color(n) }))
                                .when(reference, |l| l.border_2().border_color(rgb(PINE))),
                        )
                        .on_click(move |_, _, cx| isolate(cx)),
                ),
            )
            .child(
                div().flex_1().min_w_0().pr(px(10.)).child(
                    rows::route_button(
                        format!("inspect-{id}"),
                        &row,
                        (self.origin == Some(Origin::Row(n))).then_some(&self.trigger),
                        window,
                        cx,
                    )
                    .w_full()
                    .h(text_units(56.))
                    .accessibility_label(format!("Inspect {}", row.title))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text_units(17.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(row.title.to_owned()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(SLATE))
                                    .child(row.subtitle.to_owned()),
                            ),
                    )
                    .on_click(move |_, window, cx| {
                        #[cfg(any(test, feature = "window-check"))]
                        let _ = &guard;
                        let _ = owner.update(cx, |v, cx| {
                            if v.selection.current(&data) {
                                v.open_detail(Origin::Row(n), vec![i], window, cx);
                            }
                        });
                    }),
                ),
            )
            .child(
                div()
                    .w(px(104.))
                    .min_w(text_units(80.))
                    .text_size(text_units(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(row.distance.to_owned()),
            )
            .child(
                div()
                    .w(px(94.))
                    .min_w(text_units(76.))
                    .text_size(text_units(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(row.ascent.to_owned()),
            )
            .child(
                div()
                    .w(px(156. / text_scale(cx)))
                    .pr(px(16.))
                    .h(px(38.))
                    .child(rows::drawing(row.profile, true, false)),
            )
            .child(
                comparison_column()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(rgb(SLATE))
                            .text_right()
                            .pr(px(6.))
                            .child(status),
                    )
                    .child(
                        Button::new(format!("reference-{id}"))
                            .ghost()
                            .icon(IconName::Target)
                            .accessibility_label(format!("Use {} as reference", row.title))
                            .tooltip("Use as reference")
                            .toggled(reference)
                            .disabled(!available)
                            .when(reference, |b| b.bg(rgb(TINT)))
                            .on_click(move |_, _, cx| prefer(cx)),
                    ),
            )
    }
}

pub(in crate::library) fn footer() -> impl IntoElement + ParentElement + Styled {
    div()
        .id("footer")
        .test_support()
        .flex_none()
        .h(px(84.))
        .flex()
        .items_center()
        .gap(px(12.))
        .text_color(rgb(SLATE))
        .border_t_1()
        .border_color(rgb(RULE))
}

impl Library {
    pub(super) fn comparison(
        &self,
        data: Rc<Results>,
        large: bool,
        pad: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = &self.map.panel;
        let count = p.rows.len();
        let tracks = p.available.len();
        let snapshot = &data.index.snapshot;
        let shelf = data.index.shelf(&self.query.base);
        let pair = snapshot.pairs.iter().find_map(|pair| {
            let find = |id: &str| snapshot.inventory.routes.iter().position(|r| r.id == id);
            let rows = [find(&pair.keeper)?, find(&pair.copy)?];
            (!shelf.archived
                && rows.iter().any(|i| p.shown.contains(i))
                && self.review.has_pair(pair))
            .then_some(rows)
        });
        let other = if large
            && text_scale(cx) == 1.
            && self.selection.ids().is_empty()
            && !shelf.archived
        {
            p.rows.iter().copied().find(|i| {
                Some(*i) != p.reference
                    && !pair.is_some_and(|rows| rows.contains(i))
                    && p.shown.contains(i)
                    && data.index.row(*i).title.chars().count() <= 22
            })
        } else {
            None
        };
        let mut status = format!("{} of {tracks} tracks shown", p.shown.len());
        if tracks < count {
            status.push_str(&format!(" · {} unavailable", count - tracks));
        }
        let title = p.reference.filter(|_| !shelf.archived).map_or_else(
            || shelf.label.clone(),
            |i| data.index.row(i).title.to_string(),
        );
        let vs = p
            .reference
            .map(|i| format!("vs. {}", data.index.row(i).title))
            .unwrap_or_else(|| "Comparison".into());
        let table = Table {
            data: data.clone(),
            owner: cx.weak_entity(),
            shown: p.shown.clone(),
            reference: p.reference,
            stride: self.map.position.stride,
            origin: self.map.origin,
            trigger: self.map.trigger.clone(),
            #[cfg(any(test, feature = "window-check"))]
            stats: self.rows.clone(),
        };
        let scroll = &self.map.position.scroll;
        let rows = uniform_list("map-rows", count, move |range, window, cx| {
            range.map(|n| table.row(n, window, cx)).collect()
        })
        .track_scroll(scroll)
        .size_full();
        let reference = p.reference;
        let owner = cx.weak_entity();
        let displayed = data.clone();
        let picker = Button::new("compare-against")
            .h(px(32.))
            .w_full()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(RULE))
            .accessibility_label(vs.clone())
            .tooltip(vs.clone())
            .child(div().flex_1().truncate().child(vs))
            .child(Icon::new(IconName::ChevronDown).with_size(px(14.)))
            .disabled(p.shown.len() < 2)
            .dropdown_menu(move |mut menu, _, cx| {
                let Some(view) = owner.upgrade() else {
                    return menu;
                };
                let v = view.read(cx);
                if !v.selection.current(&displayed) {
                    return menu;
                }
                let panel = &v.map.panel;
                for &i in panel.rows.iter().filter(|i| panel.shown.contains(i)) {
                    let owner = owner.clone();
                    let data = displayed.clone();
                    menu = menu.item(
                        PopupMenuItem::new(data.index.row(i).title.to_string())
                            .checked(panel.reference == Some(i))
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |v, cx| {
                                    if v.selection.current(&data) && v.map.panel.shown.contains(&i)
                                    {
                                        v.map.panel.show(Change::Reference, i, &data.index.geo);
                                        cx.notify();
                                    }
                                });
                            }),
                    );
                }
                menu
            });
        let service = self.controller.read(cx);
        let message = if service.busy {
            "Updating library".into()
        } else if let Some(text) = service.notice.as_ref().filter(|s| s.starts_with("Update ")) {
            text.clone()
        } else if shelf.archived {
            "This view is for comparison only.".into()
        } else if let Some(rows) = pair {
            let i = if p.shown.contains(&rows[0]) {
                rows[0]
            } else {
                rows[1]
            };
            format!("{} has an exact copy.", data.index.row(i).title)
        } else if let Some(i) = reference {
            format!("{} is the reference route.", data.index.row(i).title)
        } else {
            "Choose a track to inspect it.".into()
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(pad))
            .child(
                div()
                    .flex_none()
                    .h(px(if large { 120. } else { 88. }))
                    .min_h(text_units(76.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(caption("LIBRARY MAP"))
                            .child(
                                div()
                                    .id("heading")
                                    .test_support()
                                    .role(Role::Heading)
                                    .aria_label(title.clone())
                                    .truncate()
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_size(text_units(if large { 38. } else { 30. }))
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .id("shown")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .text_color(rgb(SLATE))
                            .child(status),
                    )
                    .when(!self.selection.ids().is_empty(), |el| {
                        el.child(
                            div()
                                .id("map-selected")
                                .test_support()
                                .role(Role::Label)
                                .aria_label(format!("{} selected", self.selection.ids().len()))
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{} selected", self.selection.ids().len())),
                        )
                    })
                    .child(
                        Button::new("refresh-map")
                            .command()
                            .icon(IconName::RefreshCw)
                            .accessibility_label("Refresh")
                            .disabled(service.busy)
                            .on_click(cx.listener(|v, _, _, cx| v.retry_read(cx))),
                    )
                    .child(
                        Button::new("show-all")
                            .command()
                            .label("Show all")
                            .icon(IconName::Layers)
                            .disabled(
                                p.shown.len() == tracks && p.area.is_none() && p.draft.is_none(),
                            )
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.map.panel.clear(&v.results.as_ref().unwrap().index.geo);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(36.))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(SLATE))
                    .child(div().w(px(88.)).child(caption("SHOW")))
                    .child(div().flex_1().child(caption("ROUTE")))
                    .child(
                        div()
                            .w(px(104.))
                            .min_w(text_units(80.))
                            .child(caption("DISTANCE")),
                    )
                    .child(
                        div()
                            .w(px(94.))
                            .min_w(text_units(76.))
                            .child(caption("ASCENT")),
                    )
                    .child(div().w(px(156. / text_scale(cx))).child(caption("PROFILE")))
                    .child(comparison_column().child(picker)),
            )
            .child(
                div()
                    .id("list-area")
                    .test_support()
                    .role(Role::List)
                    .aria_label("Matching routes")
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .relative()
                    .map(|el| {
                        if count == 0 {
                            el.pt(px(14.)).child(
                                "No matching routes. Return to List or Grid to change your search.",
                            )
                        } else {
                            el.child(rows)
                                .child(Scrollbar::vertical(scroll).viewport_from_layout())
                        }
                    }),
            )
            .child(
                footer()
                    .when(pair.is_some(), |bar| {
                        bar.gap(px(8.))
                            .child(Icon::new(IconName::Copy).with_size(px(16.)))
                    })
                    .child(
                        div()
                            .id("map-status")
                            .flex_shrink(1.)
                            .min_w_0()
                            .max_h(px(64.))
                            .overflow_y_scroll()
                            .line_height(text_units(20.))
                            .child(message),
                    )
                    .when_some(pair, |el, rows| {
                        el.child(
                            Button::new("copies")
                                .when(self.map.origin == Some(Origin::Copies), |b| {
                                    b.track_focus(&self.map.trigger)
                                })
                                .inline_action()
                                .label("Compare copies")
                                .on_click(cx.listener(move |v, _, window, cx| {
                                    v.open_detail(Origin::Copies, rows.to_vec(), window, cx);
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .when(
                        !shelf.archived && data.index.shelf("all").count > 0,
                        |bar| {
                            bar.child(if self.selection.ids().is_empty() {
                                self.all_active_button(cx)
                            } else {
                                self.update_button(cx)
                            })
                        },
                    )
                    .when_some(other, |el, i| {
                        el.child(
                            Button::new("review-other")
                                .secondary_action()
                                .when(self.map.origin == Some(Origin::Other), |b| {
                                    b.track_focus(&self.map.trigger)
                                })
                                .label(format!("Review {}", data.index.row(i).title))
                                .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    v.open_detail(Origin::Other, vec![i], w, cx)
                                })),
                        )
                    })
                    .when_some(reference.filter(|_| !shelf.archived), |el, i| {
                        el.child(
                            Button::new("review")
                                .when(self.map.origin == Some(Origin::Review), |b| {
                                    b.track_focus(&self.map.trigger)
                                })
                                .map(|b| {
                                    if self.selection.ids().is_empty() {
                                        b.main_action()
                                    } else {
                                        b.secondary_action()
                                    }
                                })
                                .label(
                                    if large
                                        && self.selection.ids().is_empty()
                                        && data.index.row(i).title.chars().count() <= 28
                                    {
                                        format!("Review {}", data.index.row(i).title)
                                    } else {
                                        "Review route".to_string()
                                    },
                                )
                                .child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
                                .on_click(cx.listener(move |v, _, window, cx| {
                                    v.open_detail(Origin::Review, vec![i], window, cx);
                                })),
                        )
                    }),
            )
    }

    pub(super) fn detail_info(
        &self,
        data: Rc<Results>,
        large: bool,
        pad: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.map.detail.as_ref().unwrap();
        let pair = p.rows.len() == 2;
        let entries = p
            .rows
            .iter()
            .enumerate()
            .map(|(pos, &i)| {
                let r = data.index.row(i);
                let role = if !pair {
                    "REVIEW"
                } else if pos == 0 {
                    "KEEPER"
                } else {
                    "EXACT COPY"
                };
                let reference = p.reference == Some(i);
                div()
                    .flex_none()
                    .py(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(caption(role))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(text_units(if large { 30. } else { 22. }))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child(r.title.to_owned()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(SLATE))
                                    .child(format!("{} · Route {}", r.subtitle, r.route.id)),
                            ),
                    )
                    .child(
                        div()
                            .child(caption("DISTANCE"))
                            .child(r.distance.to_owned()),
                    )
                    .child(div().child(caption("ASCENT")).child(r.ascent.to_owned()))
                    .when(pair, |el| {
                        el.child(
                            Button::new(format!("trace-{pos}"))
                                .inline_action()
                                .label(if reference { "Reference" } else { "Compare" })
                                .icon(IconName::Target)
                                .disabled(reference)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.map.current_mut().show(
                                        Change::Reference,
                                        i,
                                        &v.results.as_ref().unwrap().index.geo,
                                    );
                                    cx.notify();
                                })),
                        )
                        .child(
                            Checkbox::new(format!("trace-visible-{pos}"))
                                .checked(p.shown.contains(&i))
                                .accessibility_label(format!("Show {}", r.title))
                                .on_change(cx.listener(move |v, _, _, cx| {
                                    v.map.current_mut().show(
                                        Change::Toggle,
                                        i,
                                        &v.results.as_ref().unwrap().index.geo,
                                    );
                                    cx.notify();
                                })),
                        )
                    })
            })
            .collect::<Vec<_>>();
        let detail = (!pair).then(|| {
            let r = data.index.row(p.rows[0]).route;
            div()
                .py(px(12.))
                .text_color(rgb(SLATE))
                .child(r.description.clone())
                .children(
                    r.stops
                        .iter()
                        .map(|s| div().pt(px(6.)).child(format!("Stop · {}", s.name))),
                )
        });

        div()
            .flex_1()
            .min_h_0()
            .px(px(pad))
            .flex()
            .flex_col()
            .child(
                div()
                    .id("comparison-details")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(!self.review.comparing(), |el| el.children(entries))
                    .when(self.review.comparing(), |el| {
                        el.child(self.duplicate_info(&data, &p.rows, cx))
                    })
                    .children(detail),
            )
            .when(self.review.comparing(), |el| {
                el.child(self.duplicate_footer(cx))
            })
            .when(!self.review.comparing(), |el| {
                el.child(
                    footer()
                        .child(if pair {
                            "Duplicates · Read-only comparison"
                        } else {
                            "Review · Read-only route inspection"
                        })
                        .child(div().flex_1())
                        .child(
                            Button::new("return-map")
                                .main_action()
                                .label("Back to Map")
                                .on_click(cx.listener(Self::back_to_map)),
                        ),
                )
            })
    }
}
