use super::{ActionStyle, Library, Results, caption};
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
    colored_drawing(strokes, profile, if selected { ACCENT } else { MOSS })
}
pub(super) fn queue_trace(strokes: &Thumbnail, current: bool) -> impl IntoElement + use<> {
    colored_drawing(strokes, false, if current { ACCENT } else { MIST })
}
fn colored_drawing(strokes: &Thumbnail, profile: bool, color: u32) -> impl IntoElement + use<> {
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
                let mut line = PathBuilder::stroke(px(if profile {
                    1.5
                } else {
                    (f32::from(bounds.size.height) * 0.052).clamp(2., 4.)
                }));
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
                    window.paint_path(path, rgb(color));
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
                .bg(rgb(SOFT))
                .text_color(rgb(MOSS))
                .font_weight(FontWeight::MEDIUM)
                .child(tag.to_owned()),
        )
    })
}

// Use the same widths for labels and virtual rows. The name takes the remaining space.
#[derive(Clone, Copy)]
struct Columns {
    compact: bool,
    distance: f32,
    ascent: f32,
    profile: f32,
    tags: f32,
}

impl Columns {
    fn new(width: f32, scale: f32) -> Self {
        Self {
            compact: width < 1040.,
            distance: 112.,
            ascent: 112.,
            profile: (width * 0.244 / scale).clamp(128., 254.),
            tags: (if width < 900. { 112. } else { 146. }) * scale,
        }
    }

    fn header(self, select: Checkbox) -> impl IntoElement {
        div()
            .h(text_units(32.))
            .flex_none()
            .flex()
            .items_center()
            .text_color(rgb(SLATE))
            .child(div().w(px(40.)).child(select))
            .child(div().flex_1().child(caption("ROUTE")))
            .child(div().w(px(self.distance)).child(caption("DISTANCE")))
            .child(div().w(px(self.ascent)).child(caption("ASCENT")))
            .child(div().w(px(self.profile)).child(caption("PROFILE")))
            .child(div().w(px(self.tags)).child(caption("TAGS")))
            .child(div().w(px(40.)))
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

pub(super) fn route_button(
    key: String,
    row: &Row,
    origin: Option<&FocusHandle>,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) -> Button {
    let focus = origin.cloned().unwrap_or_else(|| {
        window
            .use_keyed_state(key.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone()
    });
    let label = format!("{} · {}", row.title, row.subtitle);
    Button::new(key)
        .ghost()
        .p_0()
        .track_focus(&focus)
        .tooltip(label.clone())
        .when(
            focus.is_focused(window) && window.last_input_was_keyboard(),
            |b| {
                b.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_full()
                        .child(gpui_kit::deferred(
                            gpui_kit::anchored()
                                .snap_to_window_with_margin(px(10.))
                                .child(
                                    div()
                                        .id("focused-route-name")
                                        .test_support()
                                        .role(Role::Label)
                                        .aria_label(label.clone())
                                        .bg(rgb(PAPER))
                                        .text_color(rgb(INK))
                                        .border_1()
                                        .border_color(rgb(RULE))
                                        .shadow_md()
                                        .rounded(px(8.))
                                        .max_w(px(480.))
                                        .p(px(10.))
                                        .text_size(text_units(14.))
                                        .whitespace_normal()
                                        .child(label),
                                ),
                        )),
                )
            },
        )
}

impl List {
    fn row(
        &self,
        position: usize,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> impl IntoElement + use<> {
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
                        v.dismiss_undo(cx);
                        cx.notify();
                    }
                });
            });
        let owner = self.owner.clone();
        let id = row.route.id.clone();
        let data = self.results.clone();
        let origin = self
            .origin
            .as_ref()
            .filter(|(route, _)| *route == id)
            .map(|(_, handle)| handle);
        let details = route_button(format!("details-{id}"), &row, origin, window, cx)
            .accessibility_label(format!("View {} {}", row.title, row.subtitle))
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
            .when(checked, |el| el.bg(rgb(SOFT)));
        if self.grid {
            let extra = if self.columns.compact { 15. } else { 0. };
            return item
                .h(px(self.height - 14.))
                .flex_1()
                .min_w_0()
                .flex_col()
                .relative()
                .rounded(px(14.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(if checked { PINE } else { RULE }))
                .child(
                    details.w_full().h(px(self.height - 56. - extra)).child(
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
                                    .h(text_units(56.))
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
                        .h(px(40. + extra))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .child(div().flex_1().min_w_0().child(row.distance.to_owned()))
                        .child(
                            div()
                                .id(format!("grid-ascent-{}", row.route.id))
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .child(row.ascent.to_owned()),
                        )
                        .child(
                            div()
                                .w(gpui_kit::relative(0.32))
                                .min_w_0()
                                .h(px(24.))
                                .child(drawing(row.profile, true, false)),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .top(px(8.))
                        .h(px(40.))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .occlude()
                                .bg(rgb(PAPER))
                                .rounded(px(6.))
                                .p(px(4.))
                                .child(select),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        // The star sits over the route-details button. A single
                        // press must not also open the inspection dialog.
                        .occlude()
                        .right(px(8.))
                        .top(px(8.))
                        .when(checked, |el| el.bg(rgb(PAPER)))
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
    pub(super) fn select_all(&self, results: &Rc<Results>, cx: &Context<Self>) -> Checkbox {
        let count = results.matches.rows.len();
        let selected = self.selection.ids();
        let data = results.clone();
        Checkbox::new("select-all")
            .accessibility_label("Select all matching routes")
            .checked(selected.len() == count)
            .indeterminate(!selected.is_empty() && selected.len() < count)
            .on_change(cx.listener(move |view, checked: &bool, _, cx| {
                if view.selection.select_all(&data, *checked) {
                    view.dismiss_undo(cx);
                    cx.notify();
                }
            }))
    }

    pub(super) fn list(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let area = div().flex_1().min_h_0().flex().flex_col();
        let service = self.controller.read(cx);
        let data = self.results.as_ref();
        let Some(results) = data.filter(|data| !data.matches.rows.is_empty()) else {
            let filtered = self.query != super::blank(&self.query.base);
            let needs_home = data.is_some_and(|data| {
                let snapshot = &data.index.snapshot;
                snapshot.inventory.refreshed.is_some()
                    && !self.empty_inventory()
                    && snapshot.preferences.home.is_none()
                    && (self.query.near || data.index.shelf(&self.query.base).requires_home)
            });
            let (heading, message) = match data {
                None if service.error.is_some() => (
                    "Couldn’t open the library",
                    "Try again to reload your routes.",
                ),
                None => ("Opening library", ""),
                Some(data) if data.index.snapshot.inventory.refreshed.is_none() => (
                    "Connected to Komoot",
                    "Refresh to load your planned routes. This only reads Komoot. You can set up AI later.",
                ),
                Some(_) if self.empty_inventory() => (
                    "No planned routes yet",
                    "Save a route in Komoot, then refresh your library to see it here.",
                ),
                Some(_) if needs_home => (
                    "Choose a home location",
                    "Choose a town or coordinates to find routes that pass nearby.",
                ),
                Some(_) if filtered => (
                    "No matching routes",
                    "Try another search or clear the filters in this collection.",
                ),
                Some(_) if self.query.base == "favorites" => (
                    "No favorites yet",
                    "Pick a heart in All routes to add a favorite.",
                ),
                Some(data)
                    if data.index.shelf(&self.query.base).archived
                        && data.index.shelf("archive").count > 0 =>
                {
                    (
                        "No matching routes",
                        "No archived routes match this smart folder. Edit its criteria or choose another collection.",
                    )
                }
                Some(data) if data.index.shelf(&self.query.base).archived => (
                    "No archived routes",
                    "Archived routes stay in Komoot and are excluded from updates.",
                ),
                Some(_) => (
                    "No routes in this collection",
                    "Choose another collection or return to All routes.",
                ),
            };
            let mut content = div()
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .gap(px(12.))
                .py(px(20.))
                .child(
                    div()
                        .id("empty-heading")
                        .test_support()
                        .role(Role::Heading)
                        .aria_label(heading)
                        .text_size(text_units(26.))
                        .font_weight(FontWeight::BOLD)
                        .child(heading),
                )
                .child(
                    div()
                        .id("empty")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(message)
                        .text_color(rgb(SLATE))
                        .child(message),
                );
            let actions = div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(px(12.))
                .when(needs_home, |el| {
                    el.child(
                        Button::new("home-settings")
                            .main_action()
                            .label("Choose home")
                            .disabled(service.busy || service.revoking)
                            .on_click(cx.listener(|v, _, w, cx| v.setup_home(w, cx))),
                    )
                })
                .when(filtered && data.is_some(), |el| {
                    el.child(
                        Button::new("clear-filters")
                            .secondary_action()
                            .label("Clear search and filters")
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.reset_query(&v.query.base.clone(), w, cx)
                            })),
                    )
                })
                .when(self.query.base != "all", |el| {
                    el.child(
                        Button::new("all-routes")
                            .inline_action()
                            .label("Back to all routes")
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.sort = 0;
                                v.reset_query("all", w, cx)
                            })),
                    )
                });
            content = content.child(actions);
            return area.child(
                div()
                    .id("empty-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content.pt(px(48.))),
            );
        };
        let columns = Columns::new(width, text_scale(cx));
        let count = results.matches.rows.len();
        let selected = self.selection.ids().clone();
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
            move |range, window, cx| {
                range
                    .map(|i| {
                        let start = i * cols;
                        let mut line = div().w_full().h(px(list.height)).flex().gap(px(14.));
                        for j in start..start + cols {
                            line = if j < count {
                                line.child(list.row(j, window, cx))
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
        area.when(!self.grid, |area| {
            area.child(columns.header(self.select_all(results, cx)))
        })
        .when(self.grid, |area| area.pt(px(4.)))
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
                .child(rows)
                .child(Scrollbar::vertical(&self.position.scroll).viewport_from_layout()),
        )
    }
}
