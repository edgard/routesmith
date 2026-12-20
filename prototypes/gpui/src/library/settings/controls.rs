use super::{Fields, Library};
use crate::{
    model::{ascent, distance},
    theme::*,
};
use gpui_kit::{
    Context, FontWeight,
    component::{Disableable, Selectable, Side, Sizable, button::Button, switch::Switch},
    div,
    prelude::*,
    px, rgb,
};
use routesmith_application::{Home, Snapshot};

impl Fields {
    pub(super) fn controls(
        &self,
        library: &Library,
        snapshot: &Snapshot,
        disabled: bool,
        cx: &Context<Library>,
    ) -> impl IntoElement {
        let content = div();
        match self {
            Fields::Browsing {
                view,
                imperial,
                home,
            } => {
                let browsing = |mode: &str, imperial: bool, home| Fields::Browsing {
                    view: mode.into(),
                    imperial,
                    home,
                };
                let choice = |name: &'static str, label: String, next: Fields| {
                    let active = self == &next;
                    Button::new(name)
                        .label(label)
                        .toggled(active)
                        .selected(active)
                        .disabled(disabled)
                        .h(px(40.))
                        .px(px(15.))
                        .when(active, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                        .on_click(
                            cx.listener(move |view, _, _, cx| view.edit_form(next.clone(), cx)),
                        )
                };
                let modes = options().children(
                    [("list", "List"), ("grid", "Grid"), ("map", "Map")].map(|(key, name)| {
                        choice(key, name.into(), browsing(key, *imperial, home.clone()))
                    }),
                );
                let units = options().children(
                    [
                        ("metric", "Kilometers & meters", false),
                        ("imperial", "Miles & feet", true),
                    ]
                    .map(|(id, name, miles)| {
                        choice(id, name.into(), browsing(view, miles, home.clone()))
                    }),
                );
                let radius = options().children(
                    [
                        ("home-off", 0),
                        ("home-5", 5),
                        ("home-10", 10),
                        ("home-20", 20),
                        ("home-30", 30),
                        ("home-50", 50),
                    ]
                    .map(|(id, radius)| {
                        let label = if radius == 0 {
                            "Off".to_string()
                        } else if *imperial {
                            distance(radius.into(), true)
                        } else {
                            format!("{radius} km")
                        };
                        let home = (radius != 0).then(|| Home {
                            radius,
                            ..home.clone().unwrap_or(Home {
                                name: "Kraków".into(),
                                lat: 50.061,
                                lon: 19.937,
                                radius,
                            })
                        });
                        choice(id, label, browsing(view, *imperial, home))
                    }),
                );
                content
                    .child(section("Browsing"))
                    .child(row(
                        "Opening view",
                        "Start with a list, cards or a map.",
                        modes,
                    ))
                    .child(row(
                        "Distance and elevation",
                        example(snapshot, *imperial),
                        units,
                    ))
                    .child(row(
                        "Near home",
                        format!(
                            "Choose a radius around {} for Near home.",
                            home.as_ref().map_or("Kraków", |h| &h.name)
                        ),
                        radius,
                    ))
                    .child(library.home_button(self.clone(), disabled, cx))
                    .child(library.data_controls(snapshot, disabled, cx))
            }
            Fields::Automatic {
                titles,
                descriptions,
                stops,
                automatic: approval,
                notifications,
                time,
            } => {
                let service = library.controller.read(cx);
                let deletion = service.deletion_enabled();
                let (titles, descriptions, stops) = (*titles, *descriptions, *stops);
                let automatic = |titles, descriptions, stops| Fields::Automatic {
                    titles,
                    descriptions,
                    stops,
                    automatic: *approval,
                    notifications: *notifications,
                    time: time.clone(),
                };
                let toggle = |label: &'static str, detail: &'static str, on: bool, next: Fields| {
                    let switch = Switch::new(label)
                        .checked(on)
                        .disabled(disabled)
                        .accessibility_label(label)
                        .label(if on { "On" } else { "Off" })
                        .label_side(Side::Left)
                        .large()
                        .on_change(
                            cx.listener(move |view, _, _, cx| view.edit_form(next.clone(), cx)),
                        );
                    row(label, detail, switch)
                };
                content
                    .child(section("Default changes"))
                    .child("Update starts with these categories. Daily sync uses the saved categories for every active route.")
                    .child(toggle(
                        "Route titles",
                        "Keep manual and restored titles protected.",
                        titles,
                        automatic(!titles, descriptions, stops),
                    ))
                    .child(toggle(
                        "Descriptions",
                        "Fill gaps and refresh generated text. Keep handwritten notes.",
                        descriptions,
                        automatic(titles, !descriptions, stops),
                    ))
                    .child(toggle(
                        "Stops",
                        "Add points of interest while preserving stops you’ve edited.",
                        stops,
                        automatic(titles, descriptions, !stops),
                    ))
                    .when(!titles && !descriptions && !stops, |el|el.child("Inventory and duplicate checks only. Only separately permitted daily removals can still change Komoot."))
                    .child(toggle("Apply automatically","Start Update with automatic approval selected. You still confirm each run.",*approval,{
                        let mut next = self.clone();
                        if let Fields::Automatic { automatic, .. } = &mut next {
                            *automatic = !*approval;
                        }
                        next
                    }))
                    .child(section("Daily sync"))
                    .child(toggle("Run notifications","Show a notification when the scheduled job finishes.",*notifications,{
                        let mut next = self.clone();
                        if let Fields::Automatic { notifications, .. } = &mut next {
                            *notifications = !*notifications;
                        }
                        next
                    }))
                    .child(library.schedule_controls(snapshot, self, disabled, cx))
                    .child(row(
                        "Scheduled deletion",
                        "Only daily sync may automatically remove exact copies. Update never deletes routes.",
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .child(status(deletion))
                            .map(|el| {
                                if deletion
                                    && service.progress.as_ref().is_some_and(|p| !p.finished)
                                {
                                    el
                                } else if deletion {
                                    el.child(library.withdraw_button(cx))
                                } else {
                                    el.child(
                                        library
                                            .preview_button(
                                                "grant",
                                                "Review permission…",
                                                crate::controller::Intent::Grant,
                                                &library.ops.grant,
                                                cx,
                                            )
                                            .disabled(disabled),
                                    )
                                }
                            }),
                    ))
            }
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

fn options() -> impl IntoElement + ParentElement {
    div().flex().flex_wrap().gap(px(6.))
}

fn section(title: &'static str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .min_h(px(68.))
        .pt(px(8.))
        .text_size(text_units(21.))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

fn row(
    title: &'static str,
    detail: impl Into<String>,
    control: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(80.))
        .py(px(12.))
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
