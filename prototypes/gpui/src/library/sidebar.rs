use super::{Library, Page, caption};
use crate::{
    model::{Group, Shelf},
    theme::*,
};
use gpui_kit::{
    Context, FontWeight, MouseButton, TestSupportExt, WeakEntity,
    assets::IconName,
    component::{
        Icon, Placement, Selectable, Sizable, WindowExt,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb, rgba, svg,
};

fn icon(shelf: &Shelf) -> IconName {
    match shelf.id.as_str() {
        "all" => IconName::Route,
        "favorites" => IconName::Heart,
        "archive" => IconName::Archive,
        "near" => IconName::MapPin,
        "gravel" => IconName::Mountain,
        "unfiled" => IconName::FolderX,
        _ if shelf.group == Group::Tag => IconName::Tag,
        _ => IconName::Folder,
    }
}

impl Library {
    fn links(&self, owner: WeakEntity<Self>, drawer: bool) -> impl IntoElement + use<> {
        let mut nav = div()
            .id("navigation")
            .role(gpui_kit::Role::Navigation)
            .aria_label("Library")
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pt(px(16.))
            .pb(px(12.))
            .text_color(rgb(MIST));
        let Some(results) = &self.results else {
            return nav;
        };
        if drawer {
            nav = nav.children(self.destinations(owner.clone(), true));
        }
        let mut previous = Group::Library;
        for shelf in &results.index.shelves {
            if previous != shelf.group {
                previous = shelf.group;
                let group = match previous {
                    Group::Library => "LIBRARY",
                    Group::Smart => "SMART FOLDERS",
                    Group::Folder => "FOLDERS",
                    Group::Tag => "TAGS",
                };
                nav = nav.child(
                    div()
                        .mt(px(17.))
                        .mb(px(8.))
                        .pl(px(12.))
                        .child(caption(group)),
                );
            }
            let active = self.page == Page::Library && self.query.base == shelf.id;
            let name = format!("{}, {}", shelf.label, shelf.count);
            let id = shelf.id.clone();
            let view = owner.clone();
            nav = nav.child(
                Button::new(format!("shelf-{id}"))
                    .ghost()
                    .w_full()
                    .flex_none()
                    .h(px(40.))
                    .justify_start()
                    .accessibility_label(name)
                    .toggled(active)
                    .selected(active)
                    .text_color(rgb(if active { 0xffffff } else { MIST }))
                    .when(active, |el| el.bg(rgb(MOSS)))
                    .child(
                        Icon::new(icon(shelf))
                            .with_size(px(18.))
                            .text_color(rgb(if active { ACCENT } else { MIST })),
                    )
                    .child(div().flex_1().truncate().child(shelf.label.clone()))
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(text_units(12.))
                            .child(shelf.count.to_string()),
                    )
                    .on_click(move |_, window, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.exit_review();
                            view.ops.analyzing = false;
                            view.page = Page::Library;
                            view.filters = false;
                            view.sort = 0;
                            view.selection.clear();
                            view.reset_query(&id, window, cx);
                        });
                        if drawer {
                            window.close_sheet(cx);
                        }
                    }),
            );
        }
        for (label, kind) in [
            ("New folder", routesmith_domain::library::Kind::Folder),
            ("New tag", routesmith_domain::library::Kind::Tag),
        ] {
            let view = owner.clone();
            nav = nav.child(
                Button::new(label)
                    .ghost()
                    .label(label)
                    .justify_start()
                    .text_color(rgb(MIST))
                    .on_click(move |_, w, cx| {
                        if drawer {
                            w.close_sheet(cx);
                        }
                        let _ =
                            view.update(cx, |v, cx| v.new_collection(label, kind.clone(), w, cx));
                    }),
            );
        }
        nav
    }

    fn destinations(&self, owner: WeakEntity<Self>, drawer: bool) -> Vec<Button> {
        [
            (Page::Library, "Library", IconName::Library),
            (Page::Auto, "Full Auto", IconName::Zap),
            (Page::History, "History", IconName::Clock),
            (Page::Settings, "Settings", IconName::Settings),
        ]
        .into_iter()
        .map(|(page, label, icon)| {
            let view = owner.clone();
            let active = self.page == page;
            Button::new(label)
                .when(active && !drawer, |b| b.track_focus(&self.navigation))
                .ghost()
                .w_full()
                .h(px(42.))
                .icon(icon)
                .label(label)
                .toggled(active)
                .selected(active)
                .justify_start()
                .text_color(rgb(if active { PINE } else { MIST }))
                .when(active, |b| b.bg(rgb(PAPER)))
                .on_click(move |_, window, cx| {
                    if drawer {
                        window.close_sheet(cx);
                    }
                    let _ = view.update(cx, |v, cx| {
                        v.exit_review();
                        v.ops.analyzing = false;
                        v.navigate(page, window, cx);
                    });
                })
        })
        .collect()
    }

    pub(super) fn rail(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("rail")
            .test_support()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(if text_scale(cx) > 1. && width < 320. {
                12.
            } else {
                18.
            }))
            .bg(rgb(PINE))
            .text_color(rgb(MIST))
            .child(
                div()
                    .h(px(96.))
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
            .children(self.destinations(cx.weak_entity(), false))
            .child(
                div()
                    .id("rail-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.links(cx.weak_entity(), false)),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(rgba(0xffffff33))
                    .h(px(68.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(12.))
                    .gap(px(10.))
                    .child(Icon::new(IconName::WifiOff).with_size(px(16.)))
                    .child(if crate::PREVIEW {
                        "Offline preview"
                    } else {
                        "Komoot"
                    }),
            )
    }

    pub(super) fn drawer_button(&self, cx: &Context<Self>) -> Button {
        let library = cx.weak_entity();
        let trigger = self.navigation.clone();
        Button::new("browse")
            .icon(IconName::PanelLeft)
            .label("Browse")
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
                        sheet.child(
                            div()
                                .px(px(14.))
                                .child(view.read(cx).links(library.clone(), true)),
                        )
                    } else {
                        sheet
                    }
                });
            })
    }
}
