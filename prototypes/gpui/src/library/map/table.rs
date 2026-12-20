use super::*;
use gpui_kit::{
    WeakEntity,
    component::{checkbox::Checkbox, scroll::Scrollbar},
    uniform_list,
};

pub(super) fn color(pos: usize) -> u32 {
    [MOSS, 0x855338, 0x5c4681, 0x146f80][pos % 4]
}

fn difference(data: &Results, i: usize, reference: usize) -> String {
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
    fn row(&self, n: usize) -> impl IntoElement + use<> {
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
                    Button::new(format!("inspect-{id}"))
                        .when(self.origin == Some(Origin::Row(n)), |b| {
                            b.track_focus(&self.trigger)
                        })
                        .ghost()
                        .p_0()
                        .w_full()
                        .h(text_units(56.))
                        .accessibility_label(format!("Inspect {}", row.title))
                        .tooltip(row.title.to_owned())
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
                    .w(px(156.))
                    .pr(px(16.))
                    .h(px(38.))
                    .child(rows::drawing(row.profile, true, false)),
            )
            .child(
                div()
                    .w(px(172.))
                    .min_w(text_units(142.))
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
            )
    }
}

pub(in crate::library) fn footer(large: bool) -> impl IntoElement + ParentElement {
    div()
        .id("footer")
        .test_support()
        .flex_none()
        .h(px(if large { 84. } else { 72. }))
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
        let pair = snapshot.pairs.iter().find_map(|pair| {
            let find = |id: &str| snapshot.inventory.routes.iter().position(|r| r.id == id);
            let rows = [find(&pair.keeper)?, find(&pair.copy)?];
            (rows.iter().any(|i| p.shown.contains(i)) && self.review.has_pair(pair)).then_some(rows)
        });
        let mut status = format!("{} of {tracks} tracks shown", p.shown.len());
        if tracks < count {
            status.push_str(&format!(" · {} unavailable", count - tracks));
        }
        let title = data.index.shelf(&self.query.base).label.clone();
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
        let rows = uniform_list("map-rows", count, move |range, _, _| {
            range.map(|n| table.row(n)).collect()
        })
        .track_scroll(scroll)
        .size_full();
        let reference = p.reference;
        let service = self.controller.read(cx);
        let message = if let Some(error) = &service.error {
            error.clone()
        } else if service.busy {
            "Updating library…".into()
        } else if let Some(text) = service.notice.as_ref().filter(|s| s.starts_with("Update ")) {
            text.clone()
        } else if let Some([a, _]) = pair {
            format!("{} has one exact copy.", data.index.row(a).title)
        } else if reference.is_none() {
            "Choose a track to inspect it.".into()
        } else {
            "Map visibility leaves your Library selection unchanged.".into()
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
                    .child(
                        Button::new("refresh-map")
                            .icon(IconName::RefreshCw)
                            .accessibility_label("Refresh")
                            .disabled(service.busy)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.controller.update(cx, |c, cx| c.refresh(cx))
                            })),
                    )
                    .child(
                        Button::new("show-all")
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
                    .child(div().w(px(156.)).child(caption("PROFILE")))
                    .child(
                        div()
                            .w(px(206.))
                            .min_w(text_units(176.))
                            .truncate()
                            .text_right()
                            .child(vs),
                    ),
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
                footer(large)
                    .child(
                        div()
                            .id("map-status")
                            .flex_1()
                            .min_w_0()
                            .max_h(px(64.))
                            .overflow_y_scroll()
                            .line_height(text_units(20.))
                            .child(message),
                    )
                    .when(
                        !self.selection.ids().is_empty()
                            && !data.index.shelf(&self.query.base).archived,
                        |bar| bar.child(self.update_button(cx)),
                    )
                    .when_some(pair, |el, rows| {
                        el.child(
                            Button::new("copies")
                                .when(self.map.origin == Some(Origin::Copies), |b| {
                                    b.track_focus(&self.map.trigger)
                                })
                                .ghost()
                                .icon(IconName::Copy)
                                .label("Compare copies")
                                .on_click(cx.listener(move |v, _, window, cx| {
                                    v.open_detail(Origin::Copies, rows.to_vec(), window, cx);
                                })),
                        )
                    })
                    .when_some(
                        reference.filter(|_| !data.index.shelf(&self.query.base).archived),
                        |el, i| {
                            el.child(
                                Button::new("review")
                                    .when(self.map.origin == Some(Origin::Review), |b| {
                                        b.track_focus(&self.map.trigger)
                                    })
                                    .primary()
                                    .label("Review route")
                                    .icon(IconName::ArrowRight)
                                    .on_click(cx.listener(move |v, _, window, cx| {
                                        v.open_detail(Origin::Review, vec![i], window, cx);
                                    })),
                            )
                        },
                    ),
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
                    .children(entries)
                    .when(self.review.comparing(), |el| {
                        el.child(self.duplicate_info(&data, &p.rows))
                    })
                    .children(detail),
            )
            .when(self.review.comparing(), |el| {
                el.child(self.duplicate_footer(large, cx))
            })
            .when(!self.review.comparing(), |el| {
                el.child(
                    footer(large)
                        .child(if pair {
                            "Duplicates · Read-only comparison"
                        } else {
                            "Review · Read-only route inspection"
                        })
                        .child(div().flex_1())
                        .child(
                            Button::new("return-map")
                                .primary()
                                .label("Back to Map")
                                .on_click(cx.listener(Self::back_to_map)),
                        ),
                )
            })
    }
}
