use super::*;
use crate::model::ORDERS;
use gpui_kit::component::{
    checkbox::Checkbox,
    menu::{DropdownMenu, PopupMenuItem},
};

fn distances(imperial: bool) -> [(&'static str, &'static str); 4] {
    let distances = if imperial {
        ["Under 18.6 mi", "Under 31.1 mi", "31.1 mi or more"]
    } else {
        ["Under 30 km", "Under 50 km", "50 km or more"]
    };
    [
        ("", "Any distance"),
        ("lt30", distances[0]),
        ("lt50", distances[1]),
        ("ge50", distances[2]),
    ]
}

fn climbs(imperial: bool) -> [(&'static str, &'static str); 3] {
    let climbs = if imperial {
        ["Under 1,640 ft", "1,640 ft or more"]
    } else {
        ["Under 500 m", "500 m or more"]
    };
    [
        ("", "Any ascent"),
        ("lt500", climbs[0]),
        ("ge500", climbs[1]),
    ]
}

const STATUS: [(&str, &str); 5] = [
    ("", "All statuses"),
    ("suggestion", "Suggestions"),
    ("protected", "Protected titles"),
    ("duplicate", "Exact copies"),
    ("unanalyzed", "Not analyzed"),
];

impl Library {
    pub(super) fn reset_query(&mut self, base: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.collection = None;
        self.query = blank(base);
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.update_results(true, cx);
    }

    pub(super) fn toolbar(&self, height: f32, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let busy = service.busy;
        let available = width / text_scale(cx);
        let wide = available >= 890.;
        let padding = px(if wide && available < 1000. { 7. } else { 10. });
        let can_refresh = !self.empty_inventory() && self.ops.refresh_error.is_none();
        let q = &self.query;
        let imperial = service.snapshot().is_some_and(|s| s.preferences.imperial);
        let find = |opts: &[(&str, &'static str)], value: &str| {
            opts.iter()
                .find(|(k, _)| *k == value && !k.is_empty())
                .map(|(_, name)| *name)
        };
        let rules: Vec<_> = [
            (!q.sport.is_empty()).then_some(q.sport.as_str()),
            find(&distances(imperial), &q.distance),
            find(&climbs(imperial), &q.ascent),
            find(&STATUS, &q.status),
            q.near.then_some("Near home"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let active = self.filters || !rules.is_empty();
        let filter_label = if rules.is_empty() {
            "Filters".to_string()
        } else {
            format!("Filters · {}", rules.len())
        };
        let owner = cx.weak_entity();
        let sort = self.sort;
        div()
            .flex_none()
            .flex()
            .h(px(height))
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .map(|d| {
                        if wide {
                            d.w(px(if available < 1000. { 336. } else { 326. }))
                        } else {
                            d.flex_1()
                        }
                    })
                    .min_w_0()
                    .child(
                        Input::new(&self.search)
                            .id("search")
                            .aria_label("Search routes")
                            .prefix(Icon::new(IconName::Search))
                            .suffix(
                                div()
                                    .rounded(px(5.))
                                    .px(px(6.))
                                    .bg(rgb(PAPER))
                                    .text_color(rgb(SLATE))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .child("/"),
                            )
                            .cleanable(true)
                            .w_full()
                            .h_10()
                            .rounded(px(11.))
                            .border_0()
                            .bg(rgb(TINT)),
                    ),
            )
            .child(
                Button::new("filters")
                    .disabled(self.empty_inventory() && !active)
                    .track_focus(&self.filters_trigger)
                    .selected_view(active)
                    .icon(IconName::SlidersHorizontal)
                    .px(padding)
                    .h(px(40.))
                    .accessibility_label(filter_label)
                    .when(wide, |b| b.label("Filters"))
                    .tooltip(if rules.is_empty() {
                        "Filters".to_string()
                    } else {
                        rules.join(" · ")
                    })
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.collection = None;
                        view.filters = !view.filters;
                        cx.notify();
                    }))
                    .indicator(active)
                    .when(!rules.is_empty(), |b| {
                        b.child(
                            div()
                                .absolute()
                                .top(px(-6.))
                                .right(px(-4.))
                                .rounded_full()
                                .bg(rgb(PINE))
                                .text_color(rgb(PAPER))
                                .text_size(text_units(11.))
                                .line_height(text_units(16.))
                                .min_w(text_units(16.))
                                .text_center()
                                .child(rules.len().to_string()),
                        )
                    }),
            )
            .child(
                Button::new("sort")
                    .disabled(self.empty_inventory())
                    .selected_view(sort != 0)
                    .icon(IconName::ArrowDownUp)
                    .px(padding)
                    .h(px(40.))
                    .accessibility_label("Sort routes")
                    .when(wide, |b| b.label("Sort"))
                    .tooltip(ORDERS[sort])
                    .dropdown_menu(move |mut menu, _, _| {
                        for (n, name) in ORDERS.into_iter().enumerate() {
                            let owner = owner.clone();
                            menu = menu.item(PopupMenuItem::new(name).checked(sort == n).on_click(
                                move |_, _, cx| {
                                    let _ = owner.update(cx, |view, cx| {
                                        view.sort = n;
                                        view.update_results(true, cx);
                                    });
                                },
                            ));
                        }
                        menu
                    }),
            )
            .child(
                Button::new(if can_refresh {
                    "refresh"
                } else {
                    "refresh-space"
                })
                .command()
                .icon(IconName::RefreshCw)
                .px(padding)
                .accessibility_label("Refresh")
                .when(wide, |b| b.label("Refresh"))
                .tooltip("Refresh from Komoot without making edits or AI requests")
                .disabled(!can_refresh || busy || service.index.is_none())
                .when(!can_refresh, |b| b.invisible())
                .h(px(40.))
                .on_click(cx.listener(|view, _, _, cx| view.retry_read(cx))),
            )
            .child(self.organize(organize::Menu::Collections, wide, cx))
            .when(wide, |d| d.child(div().flex_grow(1.)))
            .child(self.modes(false, available >= 890., cx))
    }

    pub(super) fn modes(
        &self,
        map: bool,
        wide: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut modes = div()
            .flex()
            .gap(px(2.))
            .bg(rgb(TINT))
            .rounded(px(11.))
            .p(px(4.));
        for (grid, label, icon) in [
            (false, "List", IconName::List),
            (true, "Grid", IconName::LayoutGrid),
        ] {
            let selected = !map && grid == self.grid;
            modes = modes.child(
                Button::new(label)
                    .selected_view(selected)
                    .icon(icon)
                    .accessibility_label(label)
                    .when(wide, |b| b.label(label).w(text_units(84.)))
                    .when(!wide, |b| b.tooltip(label))
                    .h(px(36.))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.map.open = false;
                        view.set_grid(grid);
                        view.navigate(Page::Library, window, cx);
                    }))
                    .indicator(selected),
            );
        }
        modes.child(
            Button::new("Map")
                .track_focus(&self.map_trigger)
                .selected_view(map)
                .icon(IconName::Map)
                .accessibility_label("Map")
                .when(wide, |b| b.label("Map").w(text_units(84.)))
                .when_else(
                    !map && self.results.as_deref().is_some_and(map::uses_street_map),
                    |b| b.tooltip("Map · Shares the visible area with OpenStreetMap"),
                    |b| b.when(!wide, |b| b.tooltip("Map")),
                )
                .h(px(36.))
                .disabled(self.results.is_none())
                .on_click(cx.listener(|view, _, window, cx| {
                    view.map.open = true;
                    window.focus(&view.map_trigger, cx);
                    cx.notify();
                }))
                .indicator(map),
        )
    }

    fn criterion(
        &self,
        name: &'static str,
        field: fn(&mut Query) -> &mut String,
        options: &[(&str, &str)],
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let current = field(&mut self.query.clone()).clone();
        let options: Vec<_> = options
            .iter()
            .map(|(key, label)| (key.to_string(), label.to_string()))
            .collect();
        let label = options
            .iter()
            .find(|(key, _)| key == &current)
            .map_or(current.clone(), |(_, value)| value.clone());
        div().flex_1().min_w(text_units(142.)).child(
            Button::new(name)
                .when(name == "Sport", |b| b.track_focus(&self.sport_filter))
                .h(px(36.))
                .rounded(px(9.))
                .border_1()
                .border_color(rgb(RULE))
                .accessibility_label(format!("{name}, {label}"))
                .child(div().flex_1().truncate().child(label))
                .child(Icon::new(IconName::ChevronDown).with_size(px(14.)))
                .w_full()
                .dropdown_menu(move |mut menu, _, _| {
                    for (key, option) in &options {
                        let owner = owner.clone();
                        let key = key.clone();
                        menu = menu.item(
                            PopupMenuItem::new(option.clone())
                                .checked(current == key)
                                .on_click(move |_, _, cx| {
                                    let _ = owner.update(cx, |view, cx| {
                                        field(&mut view.query).clone_from(&key);
                                        view.update_results(true, cx);
                                    });
                                }),
                        );
                    }
                    menu
                }),
        )
    }

    pub(super) fn filter_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let imperial = service.snapshot().is_some_and(|s| s.preferences.imperial);
        let mut sports = vec![("", "All sports")];
        if let Some(data) = &self.results {
            sports.extend(
                data.index
                    .sports
                    .iter()
                    .map(|sport| (sport.as_str(), sport.as_str())),
            );
        }
        let distances = distances(imperial);
        let climbs = climbs(imperial);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_wrap()
            .bg(rgb(TINT))
            .rounded(px(12.))
            .py(px(10.))
            .px(px(14.))
            .mb(px(8.))
            .child(self.criterion("Sport", |q| &mut q.sport, &sports, cx))
            .child(self.criterion("Distance", |q| &mut q.distance, &distances, cx))
            .child(self.criterion("Ascent", |q| &mut q.ascent, &climbs, cx))
            .child(self.criterion("Review status", |q| &mut q.status, &STATUS, cx))
            .child(
                Checkbox::new("near")
                    .checked(self.query.near)
                    .label("Near home")
                    .on_change(cx.listener(|view, checked: &bool, _, cx| {
                        view.query.near = *checked;
                        view.update_results(true, cx);
                    })),
            )
            .child(
                Button::new("save-smart")
                    .inline_action()
                    .label("Save smart folder")
                    .disabled(service.busy || service.index.is_none())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.new_collection(
                            "Save smart folder",
                            routesmith_domain::library::Kind::Smart,
                            false,
                            window,
                            cx,
                        )
                    })),
            )
            .child(
                Button::new("reset")
                    .command()
                    .px(px(13.))
                    .icon(IconName::X)
                    .label("Reset")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.reset_query(&view.query.base.clone(), window, cx);
                    })),
            )
    }
}

pub(super) fn validate_collection(
    org: &routesmith_domain::library::Organization,
    edit: routesmith_domain::library::Edit,
) -> Result<(), String> {
    use routesmith_domain::library::Organization;
    let definitions = Organization {
        collections: org.collections.clone(),
        ..Default::default()
    };
    let id = (0..)
        .map(|n| format!("draft-{n}"))
        .find(|id| !definitions.collections.iter().any(|c| c.id == *id))
        .unwrap();
    definitions.edited(edit, &[], id).map(|_| ())
}

#[cfg(test)]
mod tests;
