use super::*;
use gpui_kit::{ClickEvent, KeyDownEvent, Modifiers, component::Selectable};

fn scale(layout: Layout, imperial: bool) -> (f32, String) {
    let per_unit = layout.px_per_km * if imperial { 1.609344 } else { 1. };
    if per_unit <= 0. {
        return (0., String::new());
    }
    let units = 112. / per_unit;
    let power = 10f64.powf(units.log10().floor());
    let distance = [5., 2., 1.]
        .into_iter()
        .map(|n| n * power)
        .find(|&n| n <= units)
        .unwrap_or(power);
    let label = if imperial {
        format!("{distance} mi")
    } else if distance < 1. {
        format!("{} m", distance * 1000.)
    } else {
        format!("{distance} km")
    };
    ((distance * per_unit) as f32, label)
}

impl Panel {
    fn zoom(&mut self, ratio: f64) {
        self.cancel();
        let zoom = (self.zoom * ratio).clamp(0.5, 16.);
        self.pan.x *= zoom / self.zoom;
        self.pan.y *= zoom / self.zoom;
        self.zoom = zoom;
    }

    fn area_button(&mut self, geo: &Geo) {
        let l = self.layout.unwrap();
        self.panning = false;
        if self.draft.is_some() {
            self.apply(geo);
        } else if self.area.is_some() {
            self.clear(geo);
        } else {
            self.preview(
                geo,
                Area {
                    left: l.width * 0.4,
                    top: l.height * 0.35,
                    right: l.width * 0.6,
                    bottom: l.height * 0.65,
                },
            );
        }
    }

    pub(super) fn drag_to(&mut self, pos: XY, geo: &Geo, done: bool) {
        let Some((start, pan)) = self.drag else {
            return;
        };
        let layout = self.layout.unwrap();
        let end = XY {
            x: pos.x.clamp(0., layout.width),
            y: pos.y.clamp(0., layout.height),
        };
        if self.panning {
            self.pan = XY {
                x: pan.x + end.x - start.x,
                y: pan.y + end.y - start.y,
            };
        } else {
            let rect = Area::new(start, end);
            if self.draft.as_ref().is_none_or(|(a, _)| *a != rect) {
                self.preview(geo, rect);
            }
        }
        if done {
            if self.draft.is_none()
                && (end.x - start.x).hypot(end.y - start.y) < 3.
                && let Some(i) = self.reference
            {
                self.sample = geo.nearest(i, layout, end);
            }
            self.apply(geo);
        }
    }
}

impl Library {
    pub(in crate::library) fn open_detail(
        &mut self,
        origin: Origin,
        rows: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.map.origin = Some(origin);
        if !matches!(origin, Origin::Row(_))
            && self.review_from_map(&rows, self.map.trigger.clone(), window, cx)
        {
            return;
        }
        self.map
            .inspect(rows, &self.results.as_ref().unwrap().index.geo);
        let focus = if self.map.current().sample.is_some() {
            &self.map.profile
        } else {
            &self.map.back
        };
        window.focus(focus, cx);
        cx.notify();
    }

    fn leave_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.back_from_review(window, cx) {
            return;
        }
        self.map.detail = None;
        if let Some(Origin::Row(n)) = self.map.origin {
            self.map
                .position
                .scroll
                .scroll_to_item(n, ScrollStrategy::Nearest);
        }
        window.focus(&self.map.trigger, cx);
        cx.notify();
    }

    pub(super) fn back_to_map(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_detail(window, cx);
    }

    fn expand_map(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.map.expanded = !self.map.expanded;
        self.map.current_mut().cancel();
        window.focus(
            if self.map.expanded && self.map.current().sample.is_some() {
                &self.map.profile
            } else {
                &self.map.expand
            },
            cx,
        );
        cx.notify();
    }

    pub(in crate::library) fn map_keys(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform || mods.function {
            return;
        }
        let Some(data) = self.results.as_ref() else {
            return;
        };
        let geo = &data.index.geo;
        let profile = self.map.profile.is_focused(window);
        let expanded = self.map.expanded;
        let detail = self.map.detail.is_some();
        let p = self.map.current_mut();
        if key == "escape" && mods == Modifiers::default() {
            if p.drag.is_some() || p.draft.is_some() {
                p.cancel();
            } else if expanded {
                self.expand_map(window, cx);
            } else if detail {
                self.leave_detail(window, cx);
            } else if p.area.is_some() {
                p.clear(geo);
            } else {
                self.map.open = false;
                window.focus(&self.map_trigger, cx);
            }
        } else if let Some((area, _)) = p.draft {
            let (dx, dy) = match key {
                "up" => (0., -10.),
                "down" => (0., 10.),
                "left" => (-10., 0.),
                "right" => (10., 0.),
                "enter" => {
                    p.apply(geo);
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                _ => return,
            };
            let layout = p.layout.unwrap();
            p.preview(
                geo,
                area.moved(layout.width, layout.height, dx, dy, mods.shift),
            );
        } else if profile && let Some(i) = p.reference {
            let n = p.sample.unwrap_or(0);
            let end = geo.track(i).len() - 1;
            p.sample = Some(match key {
                "home" => 0,
                "end" => end,
                "left" | "down" => n.saturating_sub(1),
                "right" | "up" => (n + 1).min(end),
                _ => return,
            });
        } else if !expanded && !detail && !p.rows.is_empty() {
            let count = p.rows.len();
            let scroll = &self.map.position.scroll;
            match key {
                "home" => scroll.scroll_to_item_strict(0, ScrollStrategy::Top),
                "end" => scroll.scroll_to_item_strict(count - 1, ScrollStrategy::Bottom),
                "pageup" | "pagedown" => {
                    let handle = &scroll.0.borrow().base_handle;
                    let delta = handle.bounds().size.height;
                    let mut offset = handle.offset();
                    offset.y += if key == "pageup" { delta } else { -delta };
                    offset.y = offset.y.clamp(-handle.max_offset().y, px(0.));
                    handle.set_offset(offset);
                }
                _ => return,
            }
            window.focus(&self.root, cx);
        } else {
            return;
        }
        cx.notify();
        cx.stop_propagation();
    }

    pub(super) fn map_controls(
        &self,
        compact: bool,
        credit: Option<&str>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let expanded = self.map.expanded;
        let detail = self.map.detail.is_some();
        let p = self.map.current();
        let data = self.results.as_ref().unwrap();
        let prefs = &data.index.snapshot.preferences;
        let imperial = prefs.imperial;
        let local = !prefs.map_path.is_empty();
        let online = !local && !data.index.snapshot.synthetic;
        let enabled = !prefs.disable_online_map;
        let layout = p.layout.unwrap();
        let (bar, label) = scale(layout, imperial);
        // Keep attribution and both actions visible at larger text sizes.
        let show_scale = detail || !online || layout.width >= 760. * f64::from(text_scale(cx));
        let inset = if cfg!(target_os = "macos") && (compact || expanded) {
            30.
        } else {
            24.
        };
        let tool = |name: &'static str, icon: IconName, label: &'static str| {
            Button::new(name)
                .ghost()
                .icon(icon)
                .size(px(36.))
                .accessibility_label(label)
                .tooltip(label)
        };
        let top = div()
            .id("map-controls")
            .test_support()
            .absolute()
            .top(px(inset))
            .left(px(24.))
            .right(px(24.))
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .when(detail && !expanded, |el| {
                        el.child(
                            Button::new("back-map")
                                .floating()
                                .min_w(px(85.))
                                .track_focus(&self.map.back)
                                .label("Back")
                                .icon(IconName::ArrowLeft)
                                .on_click(cx.listener(Self::back_to_map)),
                        )
                    })
                    .when(detail && !expanded, |el| el.flex_1())
                    .when(self.review.editing() && !expanded, |el| {
                        el.child(self.queue_button(cx))
                    })
                    .when_some(
                        self.review.pair_position().filter(|_| !expanded),
                        |el, pos| {
                            let count = self.review.pair_count();
                            el.child(
                                div()
                                    .id("pair-position")
                                    .test_support()
                                    .role(Role::Label)
                                    .aria_label(format!("Exact pair {} of {count}", pos + 1))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .h(px(40.))
                                    .px(px(14.))
                                    .bg(rgb(PINE))
                                    .text_color(rgb(PAPER))
                                    .rounded(px(11.))
                                    .child(
                                        Icon::new(IconName::Copy)
                                            .with_size(px(16.))
                                            .text_color(rgb(ACCENT)),
                                    )
                                    .child(caption(format!(
                                        "EXACT MATCH  /  {:02} OF {count:02}",
                                        pos + 1
                                    ))),
                            )
                        },
                    )
                    .when(detail && !expanded, |el| el.child(div().flex_1()))
                    .when(compact && !expanded, |el| {
                        el.child(
                            div()
                                .bg(rgb(PAPER))
                                .rounded_lg()
                                .child(self.drawer_button(cx)),
                        )
                    })
                    .child(
                        div()
                            .occlude()
                            .flex()
                            .p(px(4.))
                            .gap(px(2.))
                            .bg(rgb(PAPER))
                            .rounded(px(11.))
                            .shadow_sm()
                            .child(
                                tool("zoom-out", IconName::Minus, "Zoom out")
                                    .disabled(p.zoom <= 0.5)
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.map.current_mut().zoom(1. / 1.5);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                tool("zoom-in", IconName::Plus, "Zoom in")
                                    .disabled(p.zoom >= 16.)
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.map.current_mut().zoom(1.5);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                tool("fit", IconName::Scan, "Fit routes").on_click(cx.listener(
                                    |v, _, _, cx| {
                                        let p = v.map.current_mut();
                                        p.cancel();
                                        p.pan = XY::default();
                                        p.zoom = 1.;
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(!detail, |tools| {
                                tools.child(
                                    tool("pan", IconName::Hand, "Pan map")
                                        .toggled(p.panning)
                                        .selected(p.panning)
                                        .when(p.panning, |b| b.bg(rgb(PINE)).text_color(rgb(PAPER)))
                                        .on_click(cx.listener(|v, _, _, cx| {
                                            let p = v.map.current_mut();
                                            p.cancel();
                                            p.panning = !p.panning;
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                tool("offline-map", IconName::Layers, "Choose offline MBTiles")
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        v.controller.update(cx, |c, cx| c.choose_map(cx));
                                    })),
                            )
                            .when(local, |tools| {
                                tools.child(
                                    tool("clear-background", IconName::X, "Remove offline map")
                                        .on_click(cx.listener(|v, _, _, cx| {
                                            v.controller.update(cx, |c, cx| c.clear_map(cx));
                                        })),
                                )
                            })
                            .child(
                                tool(
                                    "overlay",
                                    if p.hide_tracks {
                                        IconName::EyeOff
                                    } else {
                                        IconName::Eye
                                    },
                                    "Toggle tracks",
                                )
                                .toggled(!p.hide_tracks)
                                .on_click(cx.listener(
                                    |v, _, _, cx| {
                                        let p = v.map.current_mut();
                                        p.hide_tracks = !p.hide_tracks;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                tool(
                                    "expand",
                                    if expanded {
                                        IconName::Minimize2
                                    } else {
                                        IconName::Maximize2
                                    },
                                    if expanded {
                                        "Collapse map"
                                    } else {
                                        "Expand map"
                                    },
                                )
                                .track_focus(&self.map.expand)
                                .on_click(cx.listener(|v, _, w, cx| v.expand_map(w, cx))),
                            ),
                    ),
            )
            .when(!expanded && !detail, |el| {
                el.child(div().occlude().child(self.modes(true, true, cx)))
            });
        let area = if let Some((_, matches)) = &p.draft {
            format!("Apply area · {} tracks", matches.len())
        } else if p.area.is_some() {
            "Clear area".into()
        } else if p.panning {
            "Select area".into()
        } else {
            "Drag or select an area".into()
        };
        let action = Button::new("area")
            .icon(IconName::SquareDashed)
            .label(area)
            .main_action()
            .h(px(40.))
            .disabled(p.available.is_empty())
            .tooltip("Arrow keys move the box. Shift resizes it. Enter applies it.")
            .on_click(cx.listener(|v, _, w, cx| {
                v.map
                    .current_mut()
                    .area_button(&v.results.as_ref().unwrap().index.geo);
                w.focus(&v.root, cx);
                cx.notify();
            }));
        let bottom = div()
            .absolute()
            .bottom(px(24.))
            .left(px(24.))
            .right(px(24.))
            .flex()
            .items_center()
            .gap(px(12.))
            .when(!detail, |el| el.child(div().occlude().child(action)))
            .when(online, |el| el.child(div().occlude().child(
                Button::new("online-map")
                    .floating()
                    .label(if enabled { "Turn off street map" } else { "Show street map" })
                    .tooltip("OpenStreetMap receives visible map areas, including areas around private routes.")
                    .disabled(self.controller.read(cx).busy)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.controller.update(cx, |c, cx| c.save_preferences(|p| p.disable_online_map = enabled, cx));
                    }))
            )))
            .when(p.draft.is_some(), |el| {
                el.child(
                    div()
                        .when(online, |hint| hint.absolute().left_0().bottom(px(48.)))
                        .bg(rgb(PAPER))
                        .rounded_md()
                        .p(px(6.))
                        .child("Arrows move · Shift resizes"),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded_md()
                    .bg(rgb(PAPER))
                    .px(px(10.))
                    .py(px(6.))
                    .text_size(text_units(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(bar > 0. && show_scale, |el| {
                        el.child(
                            div()
                                .w(px(bar))
                                .h(px(9.))
                                .border_b_1()
                                .border_x_1()
                                .border_color(rgb(MOSS)),
                        )
                        .child(label)
                    })
                    .child(
                        div()
                            .id("credit")
                            .when(online && enabled && credit.is_some(), |el| el.cursor_pointer()
                                .on_click(|_, _, cx| cx.open_url("https://www.openstreetmap.org/copyright")))
                            .test_support()
                            .role(Role::Label)
                            .max_w(px(280.))
                            .aria_label(credit.unwrap_or("Track only").to_owned())
                            .child(credit.unwrap_or("Track only").to_owned()),
                    ),
            );
        div()
            .absolute()
            .inset_0()
            .children([top.into_any_element(), bottom.into_any_element()])
    }
}
