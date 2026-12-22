use super::{Library, Preferences};
use crate::library::ActionStyle;
use crate::{
    model::{ascent, distance},
    theme::*,
};
use gpui_kit::{
    Context, FontWeight, Role, TestSupportExt,
    component::{
        Disableable, Side, Sizable,
        button::Button,
        menu::{DropdownMenu, PopupMenuItem},
        radio::Radio,
        switch::Switch,
    },
    div,
    prelude::*,
    px, rgb,
};
use routesmith_application::Snapshot;

impl Library {
    pub(super) fn preference_controls(
        &self,
        snapshot: &Snapshot,
        updates: bool,
        disabled: bool,
        large: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let p = &snapshot.preferences;
        let content = div();
        if !updates {
            let home = p.home.as_ref();
            let choice = |name: &'static str,
                          current: String,
                          choices: Vec<String>,
                          apply: fn(&mut Preferences, usize)| {
                let controller = self.controller.downgrade();
                let version = (snapshot.account.clone(), snapshot.version.clone());
                Button::new(name)
                    .accessibility_label(format!("{name}, {current}"))
                    .child(div().flex_1().truncate().child(current))
                    .child(
                        gpui_kit::component::Icon::new(gpui_kit::assets::IconName::ChevronDown)
                            .with_size(px(15.)),
                    )
                    .w(text_units(if name == "Radius" { 106. } else { 212. }))
                    .h(px(40.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(rgb(RULE))
                    .disabled(disabled || (name == "Radius" && home.is_none()))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (i, label) in choices.iter().enumerate() {
                            let controller = controller.clone();
                            let version = version.clone();
                            menu = menu.item(PopupMenuItem::new(label.clone()).on_click(
                                move |_, _, cx| {
                                    let _ = controller.update(cx, |c, cx| {
                                        if c.snapshot().is_some_and(|s| {
                                            s.account == version.0 && s.version == version.1
                                        }) {
                                            c.save_preferences(|p| apply(p, i), cx);
                                        } else {
                                            c.error = Some(
                                                "Settings changed. Reload and choose again.".into(),
                                            );
                                            cx.notify();
                                        }
                                    });
                                },
                            ));
                        }
                        menu
                    })
            };
            const MODES: [(&str, &str); 3] = [("list", "List"), ("grid", "Grid"), ("map", "Map")];
            let mode = MODES
                .iter()
                .find(|(k, _)| *k == p.view)
                .map_or("List", |(_, v)| *v);
            let modes = choice(
                "Opening view",
                mode.into(),
                MODES.iter().map(|(_, label)| (*label).into()).collect(),
                |p, i| p.view = MODES[i].0.into(),
            );
            let units = ["Kilometers & meters", "Miles & feet"];
            let units = choice(
                "Units",
                units[p.imperial as usize].into(),
                units.into_iter().map(String::from).collect(),
                |p, i| p.imperial = i == 1,
            );
            let radius_label = |r: u8| {
                if r == 0 {
                    "Off".to_string()
                } else if p.imperial {
                    distance(r.into(), true)
                } else {
                    format!("{r} km")
                }
            };
            const RADII: [u8; 6] = [0, 5, 10, 20, 30, 50];
            let radius = choice(
                "Radius",
                radius_label(home.map_or(0, |h| h.radius)),
                RADII.into_iter().map(radius_label).collect(),
                |p, i| {
                    if RADII[i] == 0 {
                        p.home = None;
                    } else if let Some(home) = &mut p.home {
                        home.radius = RADII[i];
                    }
                },
            );
            let height = if large { 80. } else { 68. };
            content
                .child(section("Browsing"))
                .child(
                    compact_row(
                        "Opening view",
                        format!(
                            "Show routes {} when you open the library.",
                            match mode {
                                "Grid" => "in a grid",
                                "Map" => "on the map",
                                _ => "in a list",
                            }
                        ),
                        modes,
                    )
                    .min_h(px(height)),
                )
                .child(
                    compact_row(
                        "Distance and elevation",
                        example(snapshot, p.imperial),
                        units,
                    )
                    .min_h(px(height)),
                )
                .child(
                    compact_row(
                        "Near home",
                        home.as_ref().map_or_else(
                            || "Choose a home location to set a radius.".to_string(),
                            |h| {
                                format!(
                                    "Find routes passing near {}. Off removes your home location.",
                                    h.name
                                )
                            },
                        ),
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(self.home_button(home, disabled, cx))
                            .child(radius),
                    )
                    .min_h(px(height)),
                )
                .child(self.data_controls(snapshot, disabled, height, cx))
        } else {
            let service = self.controller.read(cx);
            let deletion = service.deletion_enabled();
            let toggle = |label: &'static str,
                          detail: &'static str,
                          on: bool,
                          apply: fn(&mut Preferences, bool)| {
                let switch = Switch::new(label)
                    .checked(on)
                    .disabled(disabled)
                    .accessibility_label(label)
                    .label(if on { "On" } else { "Off" })
                    .label_side(Side::Left)
                    .large()
                    .on_change(cx.listener(move |view, value: &bool, _, cx| {
                        view.controller
                            .update(cx, |c, cx| c.save_preferences(|p| apply(p, *value), cx))
                    }));
                compact_row(label, detail, switch)
            };
            let check_only = !p.titles && !p.descriptions && !p.stops;
            let mut modes = div().flex().flex_wrap().items_center().gap(px(16.));
            for (label, on) in [
                ("Review before applying", false),
                ("Apply automatically", true),
            ] {
                modes = modes.child(
                    Radio::new(label)
                        .label(label)
                        .accessibility_label(label)
                        .disabled(disabled || check_only)
                        .checked(!check_only && p.automatic_updates == on)
                        .on_change(cx.listener(move |view, _, _, cx| {
                            view.controller.update(cx, |c, cx| {
                                c.save_preferences(|p| p.automatic_updates = on, cx)
                            })
                        })),
                );
            }
            let summary = saved_defaults(&snapshot.preferences);
            content
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(section("Update defaults"))
                        .child(
                            div()
                                .id("settings-summary")
                                .test_support()
                                .role(Role::Label)
                                .aria_label(summary.clone())
                                .text_color(rgb(SLATE))
                                .text_size(text_units(14.))
                                .child(summary),
                        ),
                )
                .child(toggle(
                    "Route titles",
                    "Suggest distinctive names. Keep manual and restored titles protected.",
                    p.titles,
                    |p, value| p.titles = value,
                ))
                .child(toggle(
                    "Descriptions",
                    "Fill empty descriptions. Keep existing notes.",
                    p.descriptions,
                    |p, value| p.descriptions = value,
                ))
                .child(toggle(
                    "Stops",
                    "Add points of interest while preserving stops you’ve edited.",
                    p.stops,
                    |p, value| p.stops = value,
                ))
                .child(compact_row(
                    "When you choose Update",
                    if check_only && snapshot.synthetic {
                        "Checks only. Daily sync can still remove exact copies with permission."
                    } else if check_only {
                        "Checks only. No routes will be changed."
                    } else {
                        "You confirm this choice for each selection."
                    },
                    modes,
                ))
                .child(self.schedule_controls(snapshot, disabled, cx))
                .child(toggle(
                    "Run notifications",
                    "Notify me when daily sync finishes.",
                    p.notifications,
                    |p, value| p.notifications = value,
                ))
                .child(compact_row(
                    "Remove older exact duplicates",
                    if snapshot.synthetic {
                        "Daily sync only. Permanent removal requires separate permission."
                    } else if service.deletion_granted() {
                        "Previous permission is inactive. Review removals in Duplicates."
                    } else {
                        "Automatic deletion is unavailable. Review removals in Duplicates."
                    },
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(status(deletion))
                        .map(|el| {
                            if service.deletion_granted() {
                                if deletion
                                    && service.progress.as_ref().is_some_and(|p| !p.finished)
                                {
                                    return el;
                                }
                                el.child(self.withdraw_button(cx))
                            } else if snapshot.synthetic {
                                el.child(
                                    self.preview_button(
                                        "grant",
                                        "Review permission",
                                        crate::controller::Intent::Grant,
                                        &self.ops.grant,
                                        cx,
                                    )
                                    .inline_action()
                                    .disabled(disabled),
                                )
                            } else {
                                el
                            }
                        }),
                ))
        }
    }
}

fn example(snapshot: &Snapshot, imperial: bool) -> String {
    let sample = snapshot.inventory.routes.iter().find(|r| {
        !snapshot
            .organization
            .assignments
            .get(&r.id)
            .is_some_and(|a| a.archived)
    });
    let (title, km, meters) = sample.map_or(("Example route", 20., 150.), |r| {
        (r.title.as_str(), r.distance, r.ascent)
    });
    format!(
        "{title} · {} · {} ascent",
        distance(km, imperial),
        ascent(meters, imperial)
    )
}

pub(in crate::library) fn section(title: &'static str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .min_h(px(68.))
        .pt(px(8.))
        .text_size(text_units(19.))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

pub(in crate::library) fn row(
    title: &'static str,
    detail: impl Into<String>,
    control: impl IntoElement,
) -> impl IntoElement {
    compact_row(title, detail, control).min_h(px(80.))
}

pub(in crate::library) fn compact_row(
    title: &'static str,
    detail: impl Into<String>,
    control: impl IntoElement,
) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(68.))
        .py(px(8.))
        .border_t_1()
        .border_color(rgb(RULE))
        .child(
            div()
                .flex_1()
                .min_w(px(180.))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(text_units(16.))
                        .child(title),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .text_size(text_units(14.))
                        .line_height(text_units(20.))
                        .text_color(rgb(SLATE))
                        .child(detail.into()),
                ),
        )
        .child(control)
}

fn status(on: bool) -> impl IntoElement {
    div()
        .font_weight(FontWeight::BOLD)
        .child(if on { "On" } else { "Off" })
}

fn saved_defaults(p: &routesmith_application::Preferences) -> String {
    let names = [
        ("Route titles", p.titles),
        ("Descriptions", p.descriptions),
        ("Stops", p.stops),
    ]
    .into_iter()
    .filter_map(|(name, on)| on.then_some(name))
    .collect::<Vec<_>>();
    let summary = if names.is_empty() {
        "Check inventory and duplicates only".to_owned()
    } else {
        let mode = if p.automatic_updates {
            "Apply automatically"
        } else {
            "Review before applying"
        };
        format!("{} · {mode}", names.join(", "))
    };
    format!("Saved · {summary}")
}
