use super::*;
use crate::model::ORDERS;
use gpui_kit::component::{
    Selectable,
    checkbox::Checkbox,
    menu::{DropdownMenu, PopupMenuItem},
};

impl Library {
    pub(super) fn reset_query(&mut self, base: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.query = blank(base);
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.update_results(true, cx);
    }

    pub(super) fn toolbar(
        &self,
        height: f32,
        compact: bool,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let service = self.controller.read(cx);
        let busy = service.busy;
        let available = width / text_scale(cx);
        let wide = available >= 890.;
        let refresh = if busy { "Refreshing…" } else { "Refresh" };
        let q = &self.query;
        let active = self.filters
            || q.near
            || !q.sport.is_empty()
            || !q.status.is_empty()
            || !q.distance.is_empty()
            || !q.ascent.is_empty();
        let owner = cx.weak_entity();
        let sort = self.sort;
        div()
            .flex_none()
            .flex()
            .h(px(height))
            .items_center()
            .gap(px(8.))
            .when(compact, |bar| bar.child(self.drawer_button(cx)))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .id("search")
                        .aria_label("Search routes")
                        .prefix(Icon::new(IconName::Search))
                        .cleanable(true)
                        .w_full()
                        .h_10()
                        .bg(rgb(TINT)),
                ),
            )
            .child(
                Button::new("filters")
                    .track_focus(&self.filters_trigger)
                    .ghost()
                    .icon(IconName::SlidersHorizontal)
                    .h(px(40.))
                    .accessibility_label("Filters")
                    .when(wide, |b| b.label("Filters"))
                    .when(!wide, |b| b.tooltip("Filters"))
                    .toggled(active)
                    .selected(active)
                    .when(active, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.filters = !view.filters;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("sort")
                    .ghost()
                    .icon(IconName::ArrowDownUp)
                    .h(px(40.))
                    .accessibility_label("Sort routes")
                    .when(wide, |b| {
                        b.label(if sort == 0 { "Sort" } else { ORDERS[sort] })
                    })
                    .when(!wide, |b| b.tooltip(ORDERS[sort]))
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
                Button::new("refresh")
                    .ghost()
                    .icon(IconName::RefreshCw)
                    .accessibility_label(refresh)
                    .when(wide, |b| b.label(refresh))
                    .when(!wide, |b| b.tooltip(refresh))
                    .disabled(busy || service.index.is_none())
                    .h(px(40.))
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.controller
                            .update(cx, |service, cx| service.refresh(cx));
                    })),
            )
            .when(self.selection.ids().is_empty(), |el| {
                el.child(self.organize(false, cx))
            })
            .child(self.modes(false, available >= 1060., cx))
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
                    .ghost()
                    .icon(icon)
                    .accessibility_label(label)
                    .when(wide, |b| b.label(label))
                    .toggled(selected)
                    .selected(selected)
                    .h(px(36.))
                    .when(selected, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.map.open = false;
                        view.set_grid(grid);
                        view.navigate(Page::Library, window, cx);
                    })),
            );
        }
        modes.child(
            Button::new("Map")
                .track_focus(&self.map_trigger)
                .ghost()
                .icon(IconName::Map)
                .accessibility_label("Map")
                .when(wide, |b| b.label("Map"))
                .toggled(map)
                .selected(map)
                .h(px(36.))
                .disabled(self.results.is_none())
                .when(map, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                .on_click(cx.listener(|view, _, window, cx| {
                    view.map.open = true;
                    window.focus(&view.map_trigger, cx);
                    cx.notify();
                })),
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
                .accessibility_label(format!("{name}, {label}"))
                .label(label)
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
        let distances = if imperial {
            ["Under 18.6 mi", "Under 31.1 mi", "31.1 mi or more"]
        } else {
            ["Under 30 km", "Under 50 km", "50 km or more"]
        };
        let climbs = if imperial {
            ["Under 1,640 ft", "1,640 ft or more"]
        } else {
            ["Under 500 m", "500 m or more"]
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_wrap()
            .pb(px(10.))
            .child(self.criterion("Sport", |q| &mut q.sport, &sports, cx))
            .child(self.criterion(
                "Distance",
                |q| &mut q.distance,
                &[
                    ("", "Any distance"),
                    ("lt30", distances[0]),
                    ("lt50", distances[1]),
                    ("ge50", distances[2]),
                ],
                cx,
            ))
            .child(self.criterion(
                "Ascent",
                |q| &mut q.ascent,
                &[
                    ("", "Any ascent"),
                    ("lt500", climbs[0]),
                    ("ge500", climbs[1]),
                ],
                cx,
            ))
            .child(self.criterion(
                "Review status",
                |q| &mut q.status,
                &[
                    ("", "All statuses"),
                    ("suggestion", "Suggestions"),
                    ("protected", "Protected titles"),
                    ("duplicate", "Exact copies"),
                    ("unanalyzed", "Not analyzed"),
                ],
                cx,
            ))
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
                Button::new("reset")
                    .ghost()
                    .label("Reset")
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.reset_query(&view.query.base.clone(), window, cx);
                    })),
            )
            .child(
                Button::new("save-smart")
                    .ghost()
                    .icon(IconName::FolderPlus)
                    .tooltip("Save smart folder")
                    .disabled(service.busy || service.index.is_none())
                    .on_click(cx.listener(|view, _, window, cx| view.save_folder(window, cx))),
            )
    }

    fn save_folder(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Folder name"));
        let error = cx.new(|cx| {
            cx.subscribe(&name, |error: &mut Option<String>, _, event, cx| {
                if matches!(event, InputEvent::Change) && error.take().is_some() {
                    cx.notify();
                }
            })
            .detach();
            None
        });
        let query = self.query.clone();
        let controller = self.controller.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let input = name.clone();
            let error = error.clone();
            let query = query.clone();
            let controller = controller.clone();
            dialog
                .title("Save smart folder")
                .centered()
                .close_button(false)
                .entrance(DialogEntrance::None)
                .child(
                    Input::new(&name)
                        .id("folder-name")
                        .aria_label("Folder name"),
                )
                .when_some(error.read(cx).clone(), |dialog, message| {
                    dialog.child(
                        div()
                            .id("folder-error")
                            .test_support()
                            .role(gpui_kit::Role::Alert)
                            .aria_label(message.clone())
                            .text_color(rgb(0x983925))
                            .child(message),
                    )
                })
                .footer(
                    DialogFooter::new()
                        .gap(px(12.))
                        .child(
                            Button::new("cancel")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("save-folder")
                                .primary()
                                .label("Save folder")
                                .disabled(controller.read(cx).busy)
                                .on_click(move |_, window, cx| {
                                    let name = input.read(cx).value().trim().to_owned();
                                    let Some(snapshot) = controller.read(cx).snapshot() else {
                                        return;
                                    };
                                    if let Err(message) =
                                        validate_folder(&snapshot.organization, &name, &query)
                                    {
                                        error.update(cx, |error, cx| {
                                            *error = Some(message);
                                            cx.notify();
                                        });
                                        window.focus(&input.focus_handle(cx), cx);
                                        return;
                                    }
                                    controller.update(cx, |service, cx| {
                                        service.save_search(name, query.clone(), cx)
                                    });
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }
}

fn validate_folder(
    org: &routesmith_domain::library::Organization,
    name: &str,
    query: &Query,
) -> Result<(), String> {
    use routesmith_domain::library::{Edit, Kind};

    // Creating a collection depends only on the other definitions. Keep tracks
    // and assignments out of the dialog. The worker validates the complete edit.
    validate_collection(
        org,
        Edit::Create {
            name: name.into(),
            kind: Kind::Smart,
            query: Some(query.clone()),
        },
    )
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
