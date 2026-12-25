use super::{ActionStyle, Library, Page, caption};
use crate::{
    model::{Group, Shelf},
    theme::*,
};
use gpui_kit::{
    App, Context, FontWeight, MouseButton, TestSupportExt, WeakEntity,
    assets::IconName,
    component::{Icon, Placement, Selectable, Sizable, WindowExt, button::Button},
    div,
    prelude::*,
    px, rgb, rgba, svg,
};
use routesmith_domain::library::Kind;

// Counts and section actions share the same centerline.
const TRAILING: f32 = 36.;
const INSET: f32 = 4.;

fn icon(shelf: &Shelf) -> IconName {
    match shelf.id.as_str() {
        "all" => IconName::Route,
        "favorites" => IconName::Heart,
        "archive" => IconName::Archive,
        "near" => IconName::MapPin,
        "unfiled" => IconName::FolderX,
        _ if shelf.group == Group::Tag => IconName::Tag,
        _ => IconName::Folder,
    }
}

impl Library {
    fn links(
        &self,
        owner: WeakEntity<Self>,
        drawer: bool,
        compact: bool,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let mut nav = div()
            .id("navigation")
            .role(gpui_kit::Role::Navigation)
            .aria_label("Library")
            .w_full()
            .flex()
            .flex_col()
            .gap_0()
            .pt(px(if compact { 8. } else { 14. }))
            .pb(px(12.))
            .text_color(rgb(MIST));
        let Some(results) = &self.results else {
            return nav;
        };
        for (group, heading, create) in [
            (Group::Library, "", None),
            (
                Group::Smart,
                "SMART FOLDERS",
                Some(("New smart folder", Kind::Smart)),
            ),
            (Group::Folder, "FOLDERS", Some(("New folder", Kind::Folder))),
            (Group::Tag, "TAGS", Some(("New tag", Kind::Tag))),
        ] {
            if group != Group::Library {
                let mut header = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .mt(px(if compact { 0. } else { 12. }))
                    .pr(px(INSET))
                    .h(px(36.))
                    .pl(px(12.))
                    .child(caption(heading).text_color(rgb(FAINT)));
                if let Some((label, kind)) = create {
                    let view = owner.clone();
                    header = header.child(
                        Button::new(label)
                            .on_pine(cx)
                            .icon(IconName::Plus)
                            .size(px(TRAILING))
                            .w(text_units(TRAILING))
                            .accessibility_label(label)
                            .tooltip(label)
                            .text_color(rgb(MIST))
                            .on_click(move |_, w, cx| {
                                if drawer {
                                    w.close_sheet(cx);
                                }
                                let _ = view.update(cx, |v, cx| {
                                    if kind == Kind::Smart {
                                        v.exit_review();
                                        v.map.open = false;
                                        v.page = Page::Library;
                                        v.collection = None;
                                        v.filters = true;
                                        w.focus(&v.sport_filter, cx);
                                        cx.notify();
                                    } else {
                                        v.new_collection(label, kind.clone(), false, w, cx)
                                    }
                                });
                            }),
                    );
                }
                nav = nav.child(header);
            }
            for shelf in results.index.shelves.iter().filter(|s| s.group == group) {
                nav = nav.child(self.shelf_button(shelf, owner.clone(), drawer, compact, cx));
            }
        }
        nav
    }

    fn shelf_button(
        &self,
        shelf: &Shelf,
        view: WeakEntity<Self>,
        drawer: bool,
        compact: bool,
        cx: &App,
    ) -> Button {
        let active =
            self.page == Page::Library && !self.review.comparing() && self.query.base == shelf.id;
        let name = format!("{}, {}", shelf.label, shelf.count);
        let id = shelf.id.clone();
        Button::new(format!("shelf-{id}"))
            .when(active && !drawer, |b| b.track_focus(&self.navigation))
            .on_pine(cx)
            .w_full()
            .flex_none()
            .h(px(if compact { 34. } else { 40. }))
            .justify_start()
            .accessibility_label(name)
            .tooltip(shelf.label.clone())
            .toggled(active)
            .selected(active)
            .text_color(rgb(PAPER))
            .rounded(px(9.))
            .pl(px(12.))
            .pr(px(INSET))
            .text_size(text_units(15.))
            .font_weight(if active {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            })
            .when(active, |el| el.bg(rgb(MOSS)))
            .child(
                Icon::new(icon(shelf))
                    .with_size(px(18.))
                    .text_color(rgb(if active { ACCENT } else { MIST })),
            )
            .child(
                div()
                    .pl(px(6.))
                    .flex_1()
                    .truncate()
                    .child(shelf.label.clone()),
            )
            .child(
                div()
                    .id(format!("count-{id}"))
                    .test_support()
                    .flex_none()
                    .min_w(text_units(TRAILING))
                    .text_center()
                    .whitespace_nowrap()
                    .font_family(MONO)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if active { PAPER } else { FAINT }))
                    .text_size(text_units(12.))
                    .child(shelf.count.to_string()),
            )
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.exit_review();
                    view.ops.left_update = view.ops.updating.is_some();
                    if view.page != Page::Library && view.query.base == id {
                        view.navigate(Page::Library, window, cx);
                        return;
                    }
                    view.page = Page::Library;
                    view.filters = false;
                    view.sort = 0;
                    view.selection.clear();
                    view.reset_query(&id, window, cx);
                    if !drawer {
                        window.focus(&view.navigation, cx);
                    }
                });
                if drawer {
                    window.close_sheet(cx);
                }
            })
    }

    fn destinations(
        &self,
        owner: WeakEntity<Self>,
        drawer: bool,
        compact: bool,
        cx: &App,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .border_t_1()
            .border_color(rgba(0xffffff33))
            .pt(px(14.))
            .gap(px(2.))
            .pb(px(if compact { 8. } else { 20. }))
            .child(self.duplicate_link(owner.clone(), drawer, compact, cx))
            .children(
                [
                    (Page::History, "History", IconName::Clock),
                    (Page::Settings, "Settings", IconName::Settings),
                ]
                .into_iter()
                .map(|(page, label, icon)| {
                    let view = owner.clone();
                    let active = self.page == page;
                    Button::new(label)
                        .when(active && !drawer, |b| b.track_focus(&self.navigation))
                        .on_pine(cx)
                        .w_full()
                        .h(px(if compact { 40. } else { 44. }))
                        .rounded(px(9.))
                        .px(px(12.))
                        .text_size(text_units(15.))
                        .child(
                            Icon::new(icon)
                                .with_size(px(18.))
                                .text_color(rgb(if active { ACCENT } else { MIST })),
                        )
                        .child(div().pl(px(6.)).flex_1().child(label))
                        .accessibility_label(label)
                        .toggled(active)
                        .selected(active)
                        .justify_start()
                        .text_color(rgb(MIST))
                        .when(active, |b| b.bg(rgb(MOSS)))
                        .on_click(move |_, window, cx| {
                            if drawer {
                                window.close_sheet(cx);
                            }
                            let _ = view.update(cx, |v, cx| {
                                v.exit_review();
                                v.ops.left_update = v.ops.updating.is_some();
                                v.navigate(page, window, cx);
                            });
                        })
                }),
            )
    }

    pub(super) fn rail(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let compact = width < 320. && text_scale(cx) == 1.;
        div()
            .id("rail")
            .test_support()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(if width < 320. { 12. } else { 18. }))
            .bg(rgb(PINE))
            .text_color(rgb(MIST))
            .child(
                div()
                    .h(px(if compact { 80. } else { 96. }))
                    .flex_none()
                    .flex()
                    .items_center()
                    .pl(px(12.))
                    .gap(px(10.))
                    .when(text_scale(cx) > 1., |brand| {
                        brand.flex_col().justify_center().gap_0().pl_0().h(px(132.))
                    })
                    .text_color(rgb(0xffffff))
                    .when(cfg!(target_os = "macos"), |el| {
                        el.on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.start_window_move()
                        })
                    })
                    .child(
                        svg()
                            .data(include_bytes!("../../assets/mark.svg"))
                            .w(px(41.))
                            .h(px(37.))
                            .text_color(rgb(ACCENT)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .italic()
                            .id("wordmark")
                            .test_support()
                            .whitespace_nowrap()
                            .text_size(text_units(27.))
                            .child("Routesmith"),
                    ),
            )
            .child(
                div()
                    .id("rail-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.links(cx.weak_entity(), false, compact, cx)),
            )
            .child(self.destinations(cx.weak_entity(), false, compact, cx))
    }

    fn duplicate_link(
        &self,
        view: WeakEntity<Self>,
        drawer: bool,
        compact: bool,
        cx: &App,
    ) -> Button {
        let count = self.review.pair_count();
        Button::new("duplicates")
            .on_pine(cx)
            .w_full()
            .h(px(if compact { 40. } else { 44. }))
            .rounded(px(9.))
            .pl(px(12.))
            .pr(px(INSET))
            .justify_start()
            .text_color(rgb(MIST))
            .text_size(text_units(15.))
            .accessibility_label("Duplicates")
            .when(self.review.comparing(), |b| b.bg(rgb(MOSS)))
            .track_focus(&self.ops.duplicates)
            .when(count == 0, |b| b.text_color(rgb(FAINT)))
            .child(Icon::new(IconName::Copy).with_size(px(18.)))
            .child(
                div()
                    .pl(px(6.))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child("Duplicates"),
            )
            .when(count > 0, |b| {
                b.child(
                    div()
                        .flex_none()
                        .min_w(text_units(TRAILING))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("duplicate-count")
                                .test_support()
                                .rounded_full()
                                .bg(rgb(ACCENT))
                                .text_color(rgb(PINE))
                                .text_size(text_units(12.))
                                .font_weight(FontWeight::BOLD)
                                .px(px(6.))
                                .child(count.to_string()),
                        ),
                )
            })
            .on_click(move |_, w, cx| {
                if drawer {
                    w.close_sheet(cx);
                }
                let _ = view.update(cx, |v, cx| {
                    w.focus(
                        if drawer {
                            &v.navigation
                        } else {
                            &v.ops.duplicates
                        },
                        cx,
                    );
                    v.enter_duplicates(w, cx);
                });
            })
    }

    pub(super) fn drawer_button(&self, cx: &Context<Self>) -> Button {
        let library = cx.weak_entity();
        let trigger = self.navigation.clone();
        Button::new("browse")
            .floating()
            .accessibility_label("Browse")
            .icon(IconName::Menu)
            .label("Menu")
            .h(px(40.))
            .track_focus(&trigger)
            .on_click(move |_, window, cx| {
                window.focus(&trigger, cx);
                let library = library.clone();
                window.open_sheet_at(Placement::Left, cx, move |sheet, _, cx| {
                    let sheet = sheet
                        .title("Library")
                        .size(px(304.))
                        .resizable(false)
                        .p_0()
                        .bg(rgb(PINE))
                        .text_color(rgb(MIST));
                    if let Some(view) = library.upgrade() {
                        sheet
                            .footer(view.read(cx).destinations(library.clone(), true, false, cx))
                            .child(div().px_4().child(view.read(cx).links(
                                library.clone(),
                                true,
                                false,
                                cx,
                            )))
                    } else {
                        sheet
                    }
                });
            })
    }
}
