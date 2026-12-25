//! One map panel for the Library, a single route, or a duplicate pair.
//! Rows are snapshot indices. Changing the overlay never issues a library query.
mod controls;
mod paint;
pub(super) mod table;
#[cfg(test)]
mod tests;

use super::*;
use crate::{
    geo::{Area, Geo, Layout, Sample, XY},
    model::{ascent, distance},
};
use gpui_kit::{Bounds, Pixels, Point, Role, canvas, point};
use std::collections::HashSet;

pub(super) fn uses_street_map(data: &Results) -> bool {
    let s = &data.index.snapshot;
    !s.synthetic && s.preferences.map_path.is_empty() && !s.preferences.disable_online_map
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Row(usize),
    Review,
    Other,
    Copies,
}

pub(super) struct Map {
    pub open: bool,
    pub expanded: bool,
    pub position: Position,
    pub panel: Panel,
    detail: Option<Panel>,
    profile: FocusHandle,
    expand: FocusHandle,
    back: FocusHandle,
    origin: Option<Origin>,
    trigger: FocusHandle,
    overlay: Option<paint::Overlay>,
}

impl Map {
    pub fn new(cx: &App) -> Self {
        Self {
            open: false,
            expanded: false,
            position: Position::default(),
            panel: Panel::default(),
            detail: None,
            overlay: None,
            profile: cx.focus_handle().tab_stop(true),
            expand: cx.focus_handle().tab_stop(true),
            back: cx.focus_handle().tab_stop(true),
            origin: None,
            trigger: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn reset(&mut self, cx: &mut App) {
        self.discard_overlay(cx);
        *self = Self::new(cx);
    }

    fn discard_overlay(&mut self, cx: &mut App) {
        if let Some(old) = self.overlay.take() {
            cx.drop_image(old.image, None);
        }
    }

    pub fn reconcile(&mut self, old: Option<&Results>, next: &Results, reset: bool, cx: &mut App) {
        if reset {
            self.position.reset();
        } else if let Some(old) = old {
            self.position.reconcile(old, next);
            // Retain camera, area and sample over metadata-only updates. An ID
            // match by itself says nothing about a route's actual geometry.
            let unchanged = |&i: &usize| {
                let before = old.index.snapshot.inventory.routes.get(i);
                let after = next.index.snapshot.inventory.routes.get(i);
                before.zip(after).is_some_and(|(a, b)| a.id == b.id)
                    && std::ptr::eq(old.index.geo.track(i), next.index.geo.track(i))
            };
            if old.matches.rows == next.matches.rows
                && next.matches.rows.iter().all(unchanged)
                && self
                    .detail
                    .as_ref()
                    .is_none_or(|p| p.rows.iter().all(unchanged))
            {
                return;
            }
        }
        self.discard_overlay(cx);
        self.panel = Panel::new(next.matches.rows.clone(), &next.index.geo);
        self.detail = None;
        self.origin = None;
        self.expanded = false;
    }

    pub fn inspect(&mut self, rows: Vec<usize>, geo: &Geo) {
        let mut detail = Panel::new(rows, geo);
        detail.panning = true;
        if detail.reference == self.panel.reference {
            detail.sample = self.panel.sample;
        }
        self.detail = Some(detail);
    }

    pub fn sync_detail(&mut self, rows: Vec<usize>, geo: &Geo) {
        if self.detail.as_ref().is_none_or(|p| p.rows != rows) {
            self.inspect(rows, geo);
        }
    }

    pub fn end_detail(&mut self) {
        self.expanded = false;
        self.detail = None;
    }

    pub fn focus_back(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.back, cx);
    }

    fn current(&self) -> &Panel {
        self.detail.as_ref().unwrap_or(&self.panel)
    }

    pub fn current_mut(&mut self) -> &mut Panel {
        self.detail.as_mut().unwrap_or(&mut self.panel)
    }
}

#[derive(Default)]
pub(super) struct Panel {
    rows: Vec<usize>,
    available: Rc<HashSet<usize>>,
    pub shown: Rc<HashSet<usize>>,
    preferred: Option<usize>,
    pub(super) reference: Option<usize>,
    sample: Option<usize>,
    zoom: f64,
    pan: XY,
    pub layout: Option<Layout>,
    panning: bool,
    hide_tracks: bool,
    drag: Option<(XY, XY)>,
    pub(super) draft: Option<(Area, Vec<usize>)>,
    // Store accepted corners in geographic units across camera changes.
    area: Option<[(f64, f64); 2]>,
}

impl Panel {
    fn new(rows: Vec<usize>, geo: &Geo) -> Self {
        let available: Rc<HashSet<_>> = Rc::new(
            rows.iter()
                .copied()
                .filter(|&i| geo.track(i).len() > 0)
                .collect(),
        );
        let mut p = Self {
            rows,
            shown: available.clone(),
            available,
            zoom: 1.,
            ..Default::default()
        };
        p.choose_reference(geo);
        p
    }

    fn choose_reference(&mut self, geo: &Geo) {
        let reference = self
            .preferred
            .filter(|i| self.shown.contains(i))
            .or_else(|| self.rows.iter().find(|i| self.shown.contains(i)).copied());
        if self.reference != reference {
            self.reference = reference;
            self.sample = reference.and_then(|i| {
                let track = geo.track(i);
                track.nearest(track.km * 0.5)
            });
        }
    }

    fn show(&mut self, change: Change, i: usize, geo: &Geo) {
        self.cancel();
        match change {
            Change::Reference => {
                self.preferred = Some(i);
                if !self.shown.contains(&i) {
                    self.area = None;
                    Rc::make_mut(&mut self.shown).insert(i);
                }
            }
            Change::Only if self.shown.len() == 1 && self.shown.contains(&i) => self.clear(geo),
            Change::Only => {
                self.area = None;
                self.shown = Rc::new(HashSet::from([i]));
            }
            Change::Toggle => {
                self.area = None;
                let visible = Rc::make_mut(&mut self.shown);
                if !visible.remove(&i) {
                    visible.insert(i);
                }
            }
        }
        self.choose_reference(geo);
    }

    fn cancel(&mut self) {
        self.draft = None;
        self.drag = None;
    }

    pub fn clear(&mut self, geo: &Geo) {
        self.cancel();
        self.area = None;
        self.shown = self.available.clone();
        self.choose_reference(geo);
    }

    pub fn preview(&mut self, geo: &Geo, area: Area) {
        self.draft = (area.right - area.left > 3. && area.bottom - area.top > 3.)
            .then(|| (area, geo.crossing(&self.rows, self.layout.unwrap(), area)));
    }

    pub fn apply(&mut self, geo: &Geo) {
        self.drag = None;
        if let Some((area, matches)) = self.draft.take() {
            let layout = self.layout.unwrap();
            self.area = Some([
                layout.unproject(XY {
                    x: area.left,
                    y: area.top,
                }),
                layout.unproject(XY {
                    x: area.right,
                    y: area.bottom,
                }),
            ]);
            self.shown = Rc::new(matches.into_iter().collect());
            self.choose_reference(geo);
        }
    }

    pub(super) fn rect(&self, layout: Layout) -> Option<Area> {
        self.draft.as_ref().map(|p| p.0).or_else(|| {
            let [a, b] = self.area?;
            Some(Area::new(
                layout.project(a.0, a.1),
                layout.project(b.0, b.1),
            ))
        })
    }

    pub fn inspect_km(&mut self, geo: &Geo, km: f64) {
        self.sample = self.reference.and_then(|i| geo.track(i).nearest(km));
    }

    pub fn cursor(&self, geo: &Geo) -> Option<(usize, Sample)> {
        let n = self.sample?;
        Some((n, geo.sample(self.reference?, n)?))
    }

    fn fit(&mut self, geo: &Geo, width: f32, height: f32, scale: f32) -> Layout {
        let layout = geo
            .layout(&self.rows, width.into(), height.into(), scale.into())
            .transformed(self.zoom, self.pan);
        if self.layout.is_some_and(|l| {
            (l.width, l.height, l.scale) != (layout.width, layout.height, layout.scale)
        }) {
            self.cancel();
        }
        self.layout = Some(layout);
        layout
    }
}

#[derive(Clone, Copy)]
enum Change {
    Reference,
    Only,
    Toggle,
}

impl Library {
    pub(super) fn map_body(
        &mut self,
        rail: f32,
        large: bool,
        has_result: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let expanded = self.map.expanded;
        let detail = self.map.detail.is_some();
        let size = content_size(window);
        let width = f32::from(size.width) - if expanded { 0. } else { rail };
        let height = f32::from(size.height);
        let chart_h = if large { 94. } else { 84. };
        let scale = text_scale(cx);
        let row_min = 72. * scale;
        let table_chrome = (if large { 120_f32 } else { 88_f32 }).max(76. * scale) + 36. + 84.;
        let map_h = if expanded {
            height - chart_h
        } else if large {
            412.
        } else {
            // Keep at least one complete comparison row visible, even at 150% text.
            (height * 0.41)
                .clamp(280., 412.)
                .min(height - table_chrome - row_min)
        } - if has_result {
            super::operations::RESULT_HEIGHT
        } else {
            0.
        };
        let pad = if large { 40. } else { 24. };
        let data = self.results.as_ref().unwrap().clone();
        let geo = &data.index.geo;
        let layout = self
            .map
            .current_mut()
            .fit(geo, width, map_h, window.scale_factor());
        let raster = self.controller.update(cx, |c, cx| c.raster(layout, cx));
        let controls = self.map_controls(rail == 0., raster.credit.as_deref(), cx);
        let chart = (expanded || (detail && !self.review.comparing()))
            .then(|| self.profile(&data, pad, chart_h, cx));
        let surface = self.map_surface(data.clone(), raster, cx);
        let map = div()
            .id("map")
            .test_support()
            .relative()
            .flex_none()
            .w_full()
            .h(px(map_h))
            .overflow_hidden()
            .bg(linear_gradient(
                140.,
                linear_color_stop(rgb(0xf4f5e9), 0.),
                linear_color_stop(rgb(0xd0e6dc), 1.),
            ))
            .child(surface)
            .child(controls);
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(map)
            .children(chart)
            .when(!expanded, |col| {
                if detail && self.review.editing() {
                    col.child(self.review_info(&data, large, pad, cx))
                } else if detail {
                    col.child(self.detail_info(data, large, pad, cx))
                } else {
                    let row = if large {
                        96.
                    } else {
                        ((height - map_h - table_chrome) / 3.).min(96.)
                    };
                    self.map.position.layout(1, row.max(row_min));
                    col.child(self.comparison(data, large, pad, cx))
                }
            })
    }
}
