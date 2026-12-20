use super::{Library, Results, caption};
use crate::{
    model::{Row, Thumbnail},
    theme::*,
};
use gpui_kit::{
    Context, FocusHandle, FontWeight, PathBuilder, Role, TestSupportExt, WeakEntity, canvas,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        scroll::Scrollbar,
    },
    div, point,
    prelude::*,
    px, rgb, svg, uniform_list,
};
use std::{collections::HashSet, rc::Rc, sync::Arc};

// Count actual row callbacks retained across frames, including the measurement row.
#[cfg(any(test, feature = "window-check"))]
#[derive(Default, Clone)]
pub(crate) struct RowStats {
    live: Rc<std::cell::Cell<usize>>,
    pub peak: Rc<std::cell::Cell<usize>>,
}

#[cfg(any(test, feature = "window-check"))]
impl RowStats {
    pub(super) fn enter(&self) -> impl Drop + use<> {
        struct RowGuard(Rc<std::cell::Cell<usize>>);
        impl Drop for RowGuard {
            fn drop(&mut self) {
                self.0.set(self.0.get() - 1);
            }
        }
        let live = self.live.get() + 1;
        self.live.set(live);
        self.peak.set(live.max(self.peak.get()));
        RowGuard(self.live.clone())
    }
}

pub(super) fn drawing(
    strokes: &Thumbnail,
    profile: bool,
    selected: bool,
) -> impl IntoElement + use<> {
    // Only copy the reduced strokes for visible rows. Track data stays on the snapshot.
    let strokes = strokes.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let map = |(x, y): (f32, f32)| {
                point(
                    bounds.left() + bounds.size.width * x,
                    bounds.top() + bounds.size.height * y,
                )
            };
            for stroke in strokes {
                let Some((&start, rest)) = stroke.split_first() else {
                    continue;
                };
                let mut line = PathBuilder::stroke(px(if profile { 1.5 } else { 1.9 }));
                line.move_to(map(start));
                let mut area = PathBuilder::fill();
                if profile {
                    area.move_to(map((start.0, 1.)));
                    area.line_to(map(start));
                }
                for &sample in rest {
                    line.line_to(map(sample));
                    if profile {
                        area.line_to(map(sample));
                    }
                }
                if profile {
                    area.line_to(map((stroke.last().unwrap().0, 1.)));
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, rgb(0xe4eddf));
                    }
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(if selected { ACCENT } else { MOSS }));
                }
            }
        },
    )
    .size_full()
}

fn name(row: &Row, checked: bool) -> impl IntoElement + use<> {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .gap(px(14.))
        .items_center()
        .pr(px(10.))
        .child(
            div()
                .w(px(54.))
                .h(px(42.))
                .px(px(2.))
                .py(px(3.))
                .flex_none()
                .rounded(px(9.))
                .bg(rgb(if checked { PINE } else { TINT }))
                .child(drawing(row.trace, false, checked)),
        )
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
                        .font_weight(FontWeight::BOLD)
                        .text_size(text_units(16.))
                        .child(row.title.to_owned()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(text_units(13.))
                        .text_color(rgb(SLATE))
                        .child(row.subtitle.to_owned()),
                ),
        )
}

fn tags(tag: &str) -> impl IntoElement + use<> {
    div().flex().pr(px(8.)).when(!tag.is_empty(), |el| {
        el.child(
            div()
                .truncate()
                .px(px(10.))
                .py(px(4.))
                .rounded(px(8.))
                .text_size(text_units(13.))
                .bg(rgb(0xe4ede0))
                .text_color(rgb(MOSS))
                .font_weight(FontWeight::MEDIUM)
                .child(tag.to_owned()),
        )
    })
}

// Use the same widths for labels and virtual rows. The name takes the remaining space.
#[derive(Clone, Copy)]
struct Columns {
    distance: f32,
    ascent: f32,
    profile: f32,
    tags: f32,
}

impl Columns {
    fn new(width: f32, scale: f32) -> Self {
        Self {
            distance: 112.,
            ascent: 110.,
            profile: (width * 0.24 / scale).clamp(128., 254.),
            tags: (if width < 900. { 112. } else { 148. }) * scale,
        }
    }

    fn header(self, select: Checkbox, grid: bool, count: usize) -> impl IntoElement {
        div()
            .h(text_units(32.))
            .flex_none()
            .flex()
            .items_center()
            .text_color(rgb(SLATE))
            .child(div().w(px(40.)).child(select))
            .map(|header| {
                if grid {
                    header.child(format!("Select all · {count} routes"))
                } else {
                    header
                        .child(div().flex_1().child(caption("ROUTE")))
                        .child(div().w(px(self.distance)).child(caption("DISTANCE")))
                        .child(div().w(px(self.ascent)).child(caption("ASCENT")))
                        .child(div().w(px(self.profile)).child(caption("PROFILE")))
                        .child(div().w(px(self.tags)).child(caption("TAGS")))
                        .child(div().w(px(40.)))
                }
            })
    }
}

struct List {
    owner: WeakEntity<Library>,
    selected: Arc<HashSet<String>>,
    origin: Option<(String, FocusHandle)>,
    grid: bool,
    results: Rc<Results>,
    columns: Columns,
    height: f32,
    busy: bool,
    #[cfg(any(test, feature = "window-check"))]
    stats: RowStats,
}

impl List {
    fn row(&self, position: usize) -> impl IntoElement + use<> {
        let row = self.results.index.row(self.results.matches.rows[position]);
        let id = row.route.id.clone();
        let columns = self.columns;
        let owner = self.owner.clone();
        let data = self.results.clone();
        let checked = self.selected.contains(&id);
        let action = if row.favorite {
            "Unfavorite"
        } else {
            "Favorite"
        };
        let label = format!("{action} {}", row.title);
        let heart = if row.favorite {
            svg().data(include_bytes!("../../assets/heart-solid.svg"))
        } else {
            svg().path("icons/heart.svg")
        };
        #[cfg(any(test, feature = "window-check"))]
        let guard = self.stats.enter();
        let favorite = Button::new(format!("favorite-{id}"))
            .ghost()
            .disabled(self.busy)
            .accessibility_label(label.clone())
            .tooltip(label)
            .toggled(row.favorite)
            .w(px(40.))
            .h(px(40.))
            .p_0()
            .child(
                heart
                    .size(px(19.))
                    .text_color(rgb(if row.favorite { MOSS } else { 0x72978c })),
            )
            .on_click(move |_, _, cx| {
                #[cfg(any(test, feature = "window-check"))]
                let _ = &guard;
                let _ = owner.update(cx, |v, cx| {
                    if v.selection.current(&data) {
                        v.controller
                            .update(cx, |service, cx| service.favorite(&id, cx));
                    }
                });
            });
        let owner = self.owner.clone();
        let id = row.route.id.clone();
        let data = self.results.clone();
        let select = Checkbox::new(format!("select-{id}"))
            .accessibility_label(format!("Select {}", row.title))
            .checked(checked)
            .on_change(move |_, _, cx| {
                let _ = owner.update(cx, |v, cx| {
                    if v.selection.toggle(&data, &id) {
                        cx.notify();
                    }
                });
            });
        let owner = self.owner.clone();
        let id = row.route.id.clone();
        let data = self.results.clone();
        let details = Button::new(format!("details-{id}"))
            .ghost()
            .p_0()
            .accessibility_label(format!("View {} {}", row.title, row.subtitle))
            .when_some(
                self.origin.as_ref().filter(|(route, _)| *route == id),
                |b, (_, handle)| b.track_focus(handle),
            )
            .on_click(move |_, window, cx| {
                let _ = owner.update(cx, |v, cx| {
                    if v.selection.current(&data) {
                        v.details(&id, window, cx);
                    }
                });
            });
        let mut label = format!(
            "{}, {}, {}, {} ascent",
            row.title, row.subtitle, row.distance, row.ascent
        );
        if !row.tag.is_empty() {
            label.push_str(", ");
            label.push_str(row.tag);
        }
        let item = div()
            .id(format!("route-{}", row.route.id))
            .test_support()
            .role(Role::ListItem)
            .aria_label(label)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.results.matches.rows.len())
            .flex()
            .when(checked, |el| el.bg(rgb(0xedf4e9)));
        if self.grid {
            return item
                .h(px(self.height - 14.))
                .flex_1()
                .min_w_0()
                .flex_col()
                .relative()
                .rounded(px(16.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(if checked { PINE } else { RULE }))
                .child(
                    details.w_full().h(px(self.height - 60.)).child(
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .rounded_t(px(15.))
                                    .bg(rgb(if checked { PINE } else { TINT }))
                                    .py(px(6.))
                                    .flex()
                                    .justify_center()
                                    .child(
                                        div()
                                            .aspect_ratio(58. / 42.)
                                            .h_full()
                                            .child(drawing(row.trace, false, checked)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .h(text_units(64.))
                                    .px(px(16.))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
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
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_size(text_units(16.))
                                                    .child(row.title.to_owned()),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_color(rgb(SLATE))
                                                    .text_size(text_units(13.))
                                                    .child(row.subtitle.to_owned()),
                                            ),
                                    )
                                    .when(!row.tag.is_empty(), |el| {
                                        el.child(div().max_w(text_units(96.)).child(tags(row.tag)))
                                    }),
                            ),
                    ),
                )
                .child(
                    div()
                        .px(px(16.))
                        .h(px(44.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .child(row.distance.to_owned())
                        .child(row.ascent.to_owned())
                        .child(div().flex_1().min_w_0().h(px(24.)).child(drawing(
                            row.profile,
                            true,
                            false,
                        ))),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .top(px(12.))
                        .bg(rgb(PAPER))
                        .rounded(px(6.))
                        .p(px(4.))
                        .child(select),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(8.))
                        .top(px(8.))
                        .bg(rgb(PAPER))
                        .rounded_full()
                        .child(favorite),
                );
        }
        item.w_full()
            .h(px(self.height))
            .items_center()
            .border_t_1()
            .border_color(rgb(RULE))
            .child(div().w(px(40.)).child(select))
            .child(
                details
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(name(&row, checked)),
            )
            .child(
                div()
                    .w(px(columns.distance))
                    .font_weight(FontWeight::BOLD)
                    .child(row.distance.to_owned()),
            )
            .child(
                div()
                    .w(px(columns.ascent))
                    .font_weight(FontWeight::BOLD)
                    .child(row.ascent.to_owned()),
            )
            .child(
                div()
                    .w(px(columns.profile))
                    .pr(px((columns.profile - 146.).max(20.)))
                    .h(px(24.))
                    .child(drawing(row.profile, true, false)),
            )
            .child(div().w(px(columns.tags)).child(tags(row.tag)))
            .child(favorite)
    }
}

impl Library {
    pub(super) fn list(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let area = div().flex_1().min_h_0().flex().flex_col();
        let service = self.controller.read(cx);
        let data = self.results.as_ref();
        let Some(results) = data.filter(|data| !data.matches.rows.is_empty()) else {
            let message = match data {
                None if service.error.is_some() => "Couldn’t open the library. Try again.",
                None => "Opening library…",
                Some(_)
                    if (self.query.near || self.query.base == "near")
                        && service
                            .snapshot()
                            .is_some_and(|s| s.preferences.home.is_none()) =>
                {
                    "Set a home location in Settings to see nearby routes."
                }
                Some(data) if data.index.snapshot.inventory.refreshed.is_none() => {
                    "No downloads available. Refresh to load your Komoot library."
                }
                Some(data) if data.index.snapshot.inventory.routes.is_empty() => {
                    "Save a planned route in Komoot, then choose Refresh."
                }
                Some(_) if self.query != super::blank(&self.query.base) => {
                    "No matching routes. Clear the search or reset your filters."
                }
                Some(_) if self.query.base == "favorites" => {
                    "Pick a heart in All routes to add a favorite."
                }
                Some(data) if data.index.shelf(&self.query.base).archived => {
                    "No archived routes in this collection."
                }
                Some(_) => "No routes in this collection.",
            };
            return area
                .items_center()
                .justify_center()
                .text_color(rgb(SLATE))
                .child(
                    div()
                        .id("empty")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(message)
                        .child(message),
                );
        };
        let columns = Columns::new(width, text_scale(cx));
        let count = results.matches.rows.len();
        let selected = self.selection.ids().clone();
        let data = results.clone();
        let select = Checkbox::new("select-all")
            .accessibility_label("Select all matching routes")
            .checked(selected.len() == count)
            .indeterminate(!selected.is_empty() && selected.len() < count)
            .on_change(cx.listener(move |view, checked: &bool, _, cx| {
                if view.selection.select_all(&data, *checked) {
                    cx.notify();
                }
            }));
        let list = List {
            owner: cx.weak_entity(),
            origin: self.position.origin.clone(),
            selected,
            grid: self.grid,
            results: results.clone(),
            columns,
            height: self.position.stride,
            busy: service.busy,
            #[cfg(any(test, feature = "window-check"))]
            stats: self.rows.clone(),
        };
        let cols = self.position.columns;
        let rows = uniform_list(
            if self.grid { "cards" } else { "rides" },
            count.div_ceil(cols),
            move |range, _, _| {
                range
                    .map(|i| {
                        let start = i * cols;
                        let mut line = div().w_full().h(px(list.height)).flex().gap(px(14.));
                        for j in start..start + cols {
                            line = if j < count {
                                line.child(list.row(j))
                            } else {
                                line.child(div().flex_1())
                            };
                        }
                        line
                    })
                    .collect()
            },
        )
        .track_scroll(&self.position.scroll)
        .size_full();
        area.child(columns.header(select, self.grid, count)).child(
            div()
                .id("list-area")
                .test_support()
                .role(Role::List)
                .aria_label("Matching routes")
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .relative()
                .child(rows)
                .child(Scrollbar::vertical(&self.position.scroll).viewport_from_layout()),
        )
    }
}
