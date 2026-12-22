use super::*;
use crate::tiles::Raster;
use gpui_kit::{
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, RenderImage, fill, size,
};
use std::cell::Cell;

type Rect = Bounds<Pixels>;
type Pixel = Point<Pixels>;

fn local(bounds: Rect, p: Pixel) -> XY {
    XY {
        x: f32::from(p.x - bounds.left()) as f64,
        y: f32::from(p.y - bounds.top()) as f64,
    }
}

fn project(bounds: Rect, p: XY) -> Pixel {
    bounds.origin + point(px(p.x as f32), px(p.y as f32))
}

// A single screen-space texture keeps the cost of scrolling independent of
// the number of segments. Active and small comparisons stay vector paths.
pub(super) struct Overlay {
    layout: Layout,
    shown: Rc<HashSet<usize>>,
    reference: Option<usize>,
    pub image: Arc<RenderImage>,
}

impl Overlay {
    fn new(p: &Panel, geo: &Geo, layout: Layout) -> Self {
        let scale = layout.scale.min(4096. / layout.width.max(layout.height));
        let width = (layout.width * scale).ceil() as i32;
        let height = (layout.height * scale).ceil() as i32;
        let mut pixels = image::RgbaImage::new(width as u32, height as u32);
        for (pos, &i) in p.rows.iter().enumerate().rev() {
            if Some(i) == p.reference || !p.shown.contains(&i) {
                continue;
            }
            let color = table::color(pos);
            let ink = image::Rgba([color as u8, (color >> 8) as u8, (color >> 16) as u8, 255]);
            for segment in geo.paths(i, layout).iter() {
                let mut last = segment[0];
                for &next in segment {
                    let a = last;
                    last = next;
                    // Sample the dominant axis once per physical pixel. Clip
                    // the interval before stepping, even at maximum zoom.
                    let dx = (next.x - a.x) * scale;
                    let dy = (next.y - a.y) * scale;
                    let count = dx.abs().max(dy.abs()).ceil().max(1.);
                    let x = a.x * scale;
                    let y = a.y * scale;
                    let (origin, step, limit) = if dx.abs() > dy.abs() {
                        (x, dx, width)
                    } else {
                        (y, dy, height)
                    };
                    let (start, end) = if step == 0. {
                        (0, 0)
                    } else {
                        let a = -origin * count / step;
                        let b = (limit as f64 - origin) * count / step;
                        (
                            a.min(b).floor().max(0.) as usize,
                            a.max(b).ceil().min(count) as usize,
                        )
                    };
                    for n in start..=end {
                        let f = n as f64 / count;
                        let (x, y) = ((x + dx * f).floor() as i32, (y + dy * f).floor() as i32);
                        if x >= 0 && y >= 0 && x < width && y < height {
                            pixels.put_pixel(x as u32, y as u32, ink);
                        }
                    }
                }
            }
        }
        let image = Arc::new(RenderImage::new([image::Frame::new(pixels)]));
        Self {
            layout,
            shown: p.shown.clone(),
            reference: p.reference,
            image,
        }
    }
}

fn line(points: &[XY], width: f32, color: u32, bounds: Rect, window: &mut Window) {
    let Some((&start, rest)) = points.split_first() else {
        return;
    };
    let mut path = PathBuilder::stroke(px(width));
    let origin = project(bounds, start);
    path.move_to(origin);
    if rest.is_empty() {
        path.line_to(origin + point(px(1.), px(0.)));
    }
    for &p in rest {
        path.line_to(project(bounds, p));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}

fn grid(bounds: Rect, window: &mut Window) {
    let w = f32::from(bounds.size.width) as i32;
    let h = f32::from(bounds.size.height) as i32;
    for x in (0..w).step_by(64) {
        window.paint_quad(fill(
            Bounds::new(
                bounds.origin + point(px(x as f32), px(0.)),
                size(px(1.), bounds.size.height),
            ),
            rgba(0x50776912),
        ));
    }
    for y in (0..h).step_by(64) {
        window.paint_quad(fill(
            Bounds::new(
                bounds.origin + point(px(0.), px(y as f32)),
                size(bounds.size.width, px(1.)),
            ),
            rgba(0x50776912),
        ));
    }
}

type Stroke = (Arc<Vec<Vec<XY>>>, u32, bool);

fn strokes(data: &Results, p: &Panel, layout: Layout, dense: bool) -> Vec<Stroke> {
    let mut lines = Vec::new();
    if p.hide_tracks {
        return lines;
    }
    if !dense {
        for (n, &i) in p.rows.iter().enumerate().rev() {
            if p.shown.contains(&i) && Some(i) != p.reference {
                lines.push((
                    data.index.geo.paths(i, layout.detailed()),
                    table::color(n),
                    false,
                ));
            }
        }
    }
    if let Some(i) = p.reference {
        lines.push((data.index.geo.paths(i, layout.detailed()), ACCENT, true));
    }
    lines
}

impl Library {
    pub(super) fn map_surface(
        &mut self,
        data: Rc<Results>,
        raster: Raster,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let layout = self.map.current().layout.unwrap();
        let dense = self.map.current().shown.len() > 80;
        if self.map.overlay.as_ref().is_some_and(|o| {
            o.layout != layout
                || o.reference != self.map.current().reference
                || !Rc::ptr_eq(&o.shown, &self.map.current().shown)
        }) {
            self.map.discard_overlay(cx);
        }
        if dense && self.map.overlay.is_none() {
            self.map.overlay = Some(Overlay::new(self.map.current(), &data.index.geo, layout));
        }
        let p = self.map.current();
        let texture = self
            .map
            .overlay
            .as_ref()
            .filter(|_| !p.hide_tracks)
            .map(|o| o.image.clone());
        let paths = strokes(&data, p, layout, dense);
        let bounds = Rc::new(Cell::new(Rect::default()));
        let target = bounds.clone();
        let canvas = canvas(
            move |b, _, _| target.set(b),
            move |bounds, _, w, _| {
                grid(bounds, w);
                raster.paint(bounds, w);
                if let Some(image) = texture {
                    let _ = w.paint_image(bounds, bounds, Default::default(), image, 0, false);
                }
                for (paths, ink, primary) in paths {
                    for points in paths.iter() {
                        line(points, if primary { 10. } else { 7. }, PAPER, bounds, w);
                        if primary {
                            line(points, 7., PINE, bounds, w);
                        }
                        line(points, 4., ink, bounds, w);
                    }
                }
            },
        )
        .size_full();
        let start = bounds.clone();
        let update = bounds.clone();
        let finish = || {
            let bounds = bounds.clone();
            cx.listener(move |v, e: &MouseUpEvent, _, cx| {
                if v.map.current().drag.is_some() {
                    v.map.current_mut().drag_to(
                        local(bounds.get(), e.position),
                        &v.results.as_ref().unwrap().index.geo,
                        true,
                    );
                    cx.notify();
                }
            })
        };
        let marker = p
            .cursor(&data.index.geo)
            .filter(|_| !p.hide_tracks)
            .map(|(_, sample)| layout.project(sample.lat, sample.lon));
        let detail = self.map.detail.is_some();
        let suggested = self
            .review
            .waypoint(&data.index.snapshot)
            .filter(|_| detail && !p.hide_tracks)
            .map(|s| layout.project(s.lat, s.lon));
        let hit = div()
            .id("map-surface")
            .test_support()
            .role(Role::Image)
            .aria_label("Route comparison map")
            .absolute()
            .inset_0()
            .map(|el| {
                if p.panning || detail {
                    el.cursor_grab()
                } else {
                    el.cursor_crosshair()
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                    w.focus(&v.root, cx);
                    let p = v.map.current_mut();
                    p.cancel();
                    p.drag = Some((local(start.get(), e.position), p.pan));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                if v.map.current().drag.is_some() {
                    v.map.current_mut().drag_to(
                        local(update.get(), e.position),
                        &v.results.as_ref().unwrap().index.geo,
                        false,
                    );
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, finish())
            .on_mouse_up_out(MouseButton::Left, finish());
        div()
            .absolute()
            .inset_0()
            .child(canvas)
            .when_some(suggested, |el, pos| {
                el.child(
                    div()
                        .id("suggested-stop")
                        .test_support()
                        .role(Role::Image)
                        .aria_label("Suggested stop")
                        .absolute()
                        .left(px(pos.x as f32 - 11.))
                        .top(px(pos.y as f32 - 11.))
                        .size(px(22.))
                        .rounded_full()
                        .border_color(rgb(PINE))
                        .border(px(2.))
                        .bg(rgb(PAPER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::MapPin).with_size(px(14.))),
                )
            })
            .when_some(marker, |el, pos| {
                el.child(
                    div()
                        .id("marker")
                        .test_support()
                        .absolute()
                        .left(px(pos.x as f32 - 9.))
                        .top(px(pos.y as f32 - 9.))
                        .size(px(18.))
                        .rounded_full()
                        .bg(rgb(PINE))
                        .border_color(rgb(PAPER))
                        .border(px(3.))
                        .shadow_md(),
                )
            })
            .when_some(p.rect(layout), |el, a| {
                el.child(
                    div()
                        .id("rectangle")
                        .test_support()
                        .absolute()
                        .left(px(a.left as f32))
                        .top(px(a.top as f32))
                        .w(px((a.right - a.left) as f32))
                        .h(px((a.bottom - a.top) as f32))
                        .border_2()
                        .border_color(rgb(PINE))
                        .bg(rgba(0xffd23446)),
                )
            })
            .child(hit)
    }

    pub(super) fn profile(
        &self,
        data: &Rc<Results>,
        pad: f32,
        chart_h: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.map.current();
        let geo = &data.index.geo;
        let imperial = data.index.snapshot.preferences.imperial;
        let Some((i, (n, sample))) = p.reference.zip(p.cursor(geo)) else {
            return div()
                .h(px(chart_h))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child("No track to inspect")
                .into_any_element();
        };
        let elevation = sample
            .ele
            .map_or_else(|| "Elevation unavailable".into(), |m| ascent(m, imperial));
        let label = format!("{} · {elevation}", distance(sample.km, imperial));
        let end = geo.track(i).km;
        let bounds = Rc::new(Cell::new(Rect::default()));
        let target = bounds.clone();
        let index = data.index.clone();
        let plot = canvas(
            move |b, _, _| target.set(b),
            move |b, _, w, _| {
                let point_at = |xy: XY| {
                    b.origin + point(b.size.width * xy.x as f32, b.size.height * xy.y as f32)
                };
                for segment in index.geo.track(i).profile() {
                    let Some((&start, rest)) = segment.split_first() else {
                        continue;
                    };
                    let mut fill = PathBuilder::fill();
                    let mut path = PathBuilder::stroke(px(2.));
                    fill.move_to(point(point_at(start).x, b.bottom()));
                    fill.line_to(point_at(start));
                    path.move_to(point_at(start));
                    for &p in rest {
                        fill.line_to(point_at(p));
                        path.line_to(point_at(p));
                    }
                    fill.line_to(point(point_at(*segment.last().unwrap()).x, b.bottom()));
                    fill.close();
                    if let Ok(path) = fill.build() {
                        w.paint_path(path, rgb(0xdce9d5));
                    }
                    if let Ok(path) = path.build() {
                        w.paint_path(path, rgb(MOSS));
                    }
                }
                let x = b.left() + b.size.width * sample.x as f32;
                w.paint_quad(fill(
                    Bounds::new(point(x, b.top()), size(px(1.), b.size.height)),
                    rgb(MOSS),
                ));
                if let Some(y) = sample.y {
                    let center = point_at(XY { x: sample.x, y });
                    for (radius, color) in [(5., PINE), (3., ACCENT)] {
                        w.paint_quad(
                            fill(
                                Bounds::new(
                                    center - point(px(radius), px(radius)),
                                    size(px(radius * 2.), px(radius * 2.)),
                                ),
                                rgb(color),
                            )
                            .corner_radii(px(radius)),
                        );
                    }
                }
            },
        )
        .size_full();
        let move_to = move |v: &mut Library, x: Pixels, cx: &mut Context<Library>| {
            let b = bounds.get();
            let km = (f32::from(x - b.left()) / f32::from(b.size.width)).clamp(0., 1.) as f64 * end;
            let p = v.map.current_mut();
            let previous = p.sample;
            p.inspect_km(&v.results.as_ref().unwrap().index.geo, km);
            if previous != p.sample {
                cx.notify();
            }
        };
        let down = move_to.clone();
        div()
            .id("profile")
            .test_support()
            .flex_none()
            .h(px(chart_h))
            .mx(px(pad))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .id("elevation")
                    .test_support()
                    .track_focus(&self.map.profile)
                    .role(Role::Slider)
                    .aria_label(format!(
                        "Elevation · sample {} of {} · {label}",
                        n + 1,
                        geo.track(i).len()
                    ))
                    .h(px(chart_h - 40.))
                    .w_full()
                    .cursor_crosshair()
                    .focus_visible(|s| s.bg(rgb(TINT)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                            w.focus(&v.map.profile, cx);
                            down(v, e.position.x, cx);
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                            move_to(v, e.position.x, cx)
                        }),
                    )
                    .child(plot),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .font_family(MONO)
                    .text_size(text_units(12.))
                    .text_color(rgb(SLATE))
                    .child(distance(0., imperial))
                    .child(
                        div()
                            .id("profile-readout")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(label.clone())
                            .text_color(rgb(PINE))
                            .child(label),
                    )
                    .child(distance(end, imperial)),
            )
            .into_any_element()
    }
}
