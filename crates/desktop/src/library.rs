mod account;
mod style;
use style::{ActionStyle, sheet, sheet_footer};
#[cfg(feature = "window-check")]
pub(crate) mod benchmark;
mod browse;
mod filters;
mod history;
mod map;
mod notes;
mod operations;
mod organize;
mod prompt;
mod review;
mod rows;
mod settings;
mod sidebar;
#[cfg(test)]
mod tests;
mod update;

use crate::{
    Search,
    controller::Controller,
    model::{Query, Results, Selection, blank},
    theme::*,
};
use browse::Position;
use gpui_kit::{
    App, AppContext, ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight,
    MouseButton, ScrollStrategy, TestSupportExt, UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        Disableable, Icon, Sizable, WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogFooter},
        input::{Input, InputEvent, InputState},
    },
    div, img, linear_color_stop, linear_gradient,
    prelude::*,
    px, rgb, rgba,
};
use prompt::Prompt;
use std::{rc::Rc, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Library,
    Duplicates,
    History,
    Settings,
}

pub(crate) struct Library {
    pub(crate) controller: Entity<Controller>,
    pub(crate) search: Entity<InputState>,
    account: account::Login,
    page: Page,
    settings_section: settings::Section,
    query: Query,
    sort: usize,
    filters: bool,
    collection: Option<organize::CollectionForm>,
    selection: Selection,
    grid: bool,
    position: Position,
    other: Position,
    map: map::Map,
    review: review::Review,
    ops: operations::Operations,
    results: Option<Rc<Results>>,
    cover: Arc<gpui_kit::Image>,
    work_cover: Arc<gpui_kit::Image>,
    trigger: FocusHandle,
    navigation: FocusHandle,
    map_trigger: FocusHandle,
    filters_trigger: FocusHandle,
    sport_filter: FocusHandle,
    pub(crate) root: FocusHandle,
    #[cfg(any(test, feature = "window-check"))]
    pub(crate) rows: rows::RowStats,
    #[cfg(feature = "window-check")]
    marker: Option<usize>,
}

fn caption(text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div()
        .font_family(MONO)
        .text_size(text_units(11.))
        .line_height(text_units(16.))
        .child(text.into())
}

impl Library {
    pub(crate) fn new(
        controller: Entity<Controller>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search routes, places or tags"));
        cx.subscribe(&search, |view, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.update_results(true, cx);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |view, window, cx| {
            if content_size(window).width >= px(SIDEBAR_WIDTH) && window.has_active_sheet(cx) {
                window.close_sheet(cx);
                window.focus(&view.navigation, cx);
            }
        })
        .detach();
        cx.observe_in(&controller, window, |view, controller, window, cx| {
            if view.results.as_ref().is_some_and(|old| {
                controller
                    .read(cx)
                    .snapshot()
                    .is_none_or(|s| old.index.snapshot.account != s.account)
            }) {
                view.results = None;
                view.map.reset(cx);
                view.account = account::Login::new(window, cx);
                view.page = Page::Library;
                view.query = blank("all");
                view.sort = 0;
                view.filters = false;
                view.collection = None;
                view.settings_section = Default::default();
                view.review = Default::default();
                view.ops = operations::Operations::new(cx);
                view.selection.clear();
                view.search
                    .update(cx, |input, cx| input.set_value("", window, cx));
                view.position = Position::default();
                view.other = Position::default();
                if window.has_active_dialog(cx) {
                    window.close_dialog(cx);
                }
                if window.has_active_sheet(cx) {
                    window.close_sheet(cx);
                }
                window.focus(&view.root, cx);
            }
            let current = controller.read(cx).index.as_ref();
            let previous = view.results.as_ref().map(|r| &r.index);
            if previous
                .zip(current)
                .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
            {
                cx.notify();
            } else {
                use crate::controller::SelectionEffect;
                let state = controller.read(cx);
                match state.selection_effect {
                    SelectionEffect::OrganizationReplaced => view.selection.clear(),
                    SelectionEffect::ExportFinished => {
                        if let Some(report) = &state.export_report
                            && view
                                .ops
                                .export_selection
                                .take()
                                .is_some_and(|origin| Arc::ptr_eq(&origin, view.selection.ids()))
                        {
                            view.selection.retain_failed(&report.failed);
                        }
                    }
                    SelectionEffect::Reconcile => {}
                }
                if let Some(result) = state.run_result()
                    && let Some(s) = state.snapshot()
                {
                    view.review.rebase_verified(s, result.run);
                }
                view.update_results(false, cx);
                if controller.read(cx).undo.as_ref().is_some_and(|change| {
                    change.bulk_message.is_none()
                        && (!view.selection.ids().is_empty()
                            || view.ids().any(|id| id == change.first))
                }) {
                    view.dismiss_undo(cx);
                }
                let restored = controller
                    .read(cx)
                    .restored_route
                    .as_ref()
                    .and_then(|id| view.ids().position(|x| x == id).map(|i| (id.clone(), i)));
                if let Some((id, i)) = restored
                    && view.page == Page::Library
                    && !view.map.open
                {
                    let handle = cx.focus_handle().tab_stop(true);
                    window.focus(&handle, cx);
                    view.position
                        .scroll
                        .scroll_to_item(i / view.position.columns, ScrollStrategy::Nearest);
                    view.position.origin = Some((id, handle));
                }
            }
            view.operation_changed(window, cx);
        })
        .detach();

        let root = cx.focus_handle();
        window.focus(&root, cx);
        let mut view = Self {
            controller,
            search,
            root,
            account: account::Login::new(window, cx),
            page: Page::Library,
            settings_section: Default::default(),
            query: blank("all"),
            sort: 0,
            filters: false,
            collection: None,
            selection: Selection::default(),
            grid: false,
            position: Position::default(),
            other: Position::default(),
            map: map::Map::new(cx),
            review: Default::default(),
            ops: operations::Operations::new(cx),
            results: None,
            trigger: cx.focus_handle().tab_stop(true),
            navigation: cx.focus_handle().tab_stop(true),
            map_trigger: cx.focus_handle().tab_stop(true),
            filters_trigger: cx.focus_handle().tab_stop(true),
            sport_filter: cx.focus_handle().tab_stop(true),
            work_cover: Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Svg,
                include_bytes!("../assets/work-cover.svg").to_vec(),
            )),
            cover: Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Png,
                include_bytes!("../assets/cycling.png").to_vec(),
            )),
            #[cfg(any(test, feature = "window-check"))]
            rows: rows::RowStats::default(),
            #[cfg(feature = "window-check")]
            marker: None,
        };
        view.update_results(true, cx);
        view
    }

    fn dismiss_undo(&self, cx: &mut Context<Self>) {
        if self.controller.read(cx).undo.is_some() {
            self.controller.update(cx, |c, _| {
                c.undo = None;
                c.notice = None;
            });
        }
    }

    fn update_results(&mut self, reset_scroll: bool, cx: &mut Context<Self>) {
        if reset_scroll {
            self.dismiss_undo(cx);
        }
        let Some(index) = self.controller.read(cx).index.clone() else {
            self.map.reset(cx);
            self.results = None;
            self.selection.clear();
            cx.notify();
            return;
        };
        let default_view = &index.snapshot.preferences.view;
        if self
            .results
            .as_ref()
            .is_none_or(|r| r.index.snapshot.preferences.view != *default_view)
        {
            if self.results.is_none() {
                self.map.open = default_view == "map";
            }
            self.set_grid(default_view == "grid");
        }
        let shelf = index.shelf(&self.query.base);
        if shelf.id != self.query.base
            && self
                .results
                .as_ref()
                .is_some_and(|r| r.index.shelf(&self.query.base).archived)
        {
            self.query.base = "archive".into();
        } else {
            self.query.base = shelf.id.clone();
        }
        self.query.search = self.search.read(cx).value().to_string();
        let data = self.selection.query(index, &self.query, self.sort);
        for position in [&mut self.position, &mut self.other] {
            if let Some(old) = &self.results
                && !reset_scroll
            {
                position.reconcile(old, &data);
            } else {
                position.reset();
            }
        }
        self.map
            .reconcile(self.results.as_deref(), &data, reset_scroll, cx);
        self.review.reconcile(&data.index.snapshot);
        self.results = Some(Rc::new(data));
        self.sync_review();
        cx.notify();
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = &str> {
        self.results.iter().flat_map(|data| {
            data.matches
                .rows
                .iter()
                .map(|&i| data.index.snapshot.inventory.routes[i].id.as_str())
        })
    }

    fn scroll_keys(
        &mut self,
        event: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Library || window.has_active_dialog(cx) || window.has_active_sheet(cx)
        {
            return;
        }
        if self.review.in_batch() {
            self.batch_keys(event, window, cx);
            return;
        }
        if self.map.open {
            self.map_keys(event, window, cx);
            return;
        }
        if let Some(form) = &self.collection {
            if form.input.read(cx).is_composing() {
                return;
            }
            if event.keystroke.key == "escape"
                && event.keystroke.modifiers == gpui_kit::Modifiers::default()
            {
                self.close_collection(window, cx);
                cx.stop_propagation();
                return;
            }
            if form.input.focus_handle(cx).is_focused(window) {
                return;
            }
        }
        let editing = self.search.focus_handle(cx).is_focused(window);
        if editing && self.search.read(cx).is_composing() {
            return;
        }
        let select = if cfg!(target_os = "macos") {
            gpui_kit::Modifiers::command()
        } else {
            gpui_kit::Modifiers::control()
        };
        if !editing && event.keystroke.key == "a" && event.keystroke.modifiers == select {
            if let Some(results) = &self.results {
                self.selection.select_all(results, true);
                self.dismiss_undo(cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if event.keystroke.key == "escape"
            && event.keystroke.modifiers == gpui_kit::Modifiers::default()
        {
            if editing && !self.search.read(cx).value().is_empty() {
                self.search
                    .update(cx, |input, cx| input.set_value("", window, cx));
            } else if self.filters {
                self.filters = false;
                window.focus(&self.filters_trigger, cx);
            } else if self.query != blank(&self.query.base) {
                self.reset_query(&self.query.base.clone(), window, cx);
            } else if let Some(results) = &self.results {
                self.selection.select_all(results, false);
            }
            cx.notify();
            return;
        }
        if event.keystroke.modifiers != gpui_kit::Modifiers::default() || editing {
            return;
        }
        let Some(last) = self.results.as_ref().and_then(|r| {
            r.matches
                .rows
                .len()
                .div_ceil(self.position.columns)
                .checked_sub(1)
        }) else {
            return;
        };
        match event.keystroke.key.as_str() {
            "home" => self
                .position
                .scroll
                .scroll_to_item_strict(0, ScrollStrategy::Top),
            "end" => self
                .position
                .scroll
                .scroll_to_item_strict(last, ScrollStrategy::Bottom),
            "pageup" | "pagedown" => {
                let scroll = &self.position.scroll.0.borrow().base_handle;
                let step = scroll.bounds().size.height;
                let mut offset = scroll.offset();
                offset.y += if event.keystroke.key == "pageup" {
                    step
                } else {
                    -step
                };
                offset.y = offset.y.clamp(-scroll.max_offset().y, px(0.));
                scroll.set_offset(offset);
            }
            _ => return,
        }
        // A virtual row can leave the window on the next frame.
        window.focus(&self.root, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn focus_search(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Library
            || self.map.open
            || window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
            || self.search.focus_handle(cx).is_focused(window)
            || self
                .collection
                .as_ref()
                .is_some_and(|form| form.input.focus_handle(cx).is_focused(window))
        {
            cx.propagate();
        } else {
            window.focus(&self.search.focus_handle(cx), cx);
        }
    }

    fn header(
        &self,
        width: f32,
        large: bool,
        cx: &App,
        pad: f32,
        title: String,
        summary: String,
    ) -> impl IntoElement + use<> {
        let scale = text_scale(cx);
        let height = (if large { 168. } else { 144. }) + 72. * (scale - 1.);
        let library = self.page == Page::Library || self.results.is_none();
        let can_copy = self.page == Page::Library
            && self.results.is_some()
            && self.selection.ids().is_empty()
            && !self.empty_inventory();
        let trigger = self.trigger.clone();
        let image_height = width * 763. / 2061.;
        div()
            .id("cover")
            .test_support()
            .relative()
            .flex_none()
            .h(px(height))
            .w_full()
            .bg(rgb(PINE))
            .text_color(rgb(0xffffff))
            .overflow_hidden()
            .map(|el| {
                if library {
                    el.child(
                        img(self.cover.clone())
                            .absolute()
                            .top(px((height - image_height) * 0.73))
                            .w(px(width))
                            .h(px(image_height)),
                    )
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        90.,
                        linear_color_stop(rgba(0x04352ef2), if scale > 1. { 0.26 } else { 0. }),
                        linear_color_stop(rgba(0x04352e00), 0.68),
                    )))
                } else {
                    el.bg(linear_gradient(
                        90.,
                        linear_color_stop(rgb(PINE), 0.4),
                        linear_color_stop(rgb(MOSS), 1.),
                    ))
                    .child(
                        img(self.work_cover.clone())
                            .absolute()
                            .right_0()
                            .top_0()
                            .w(px(width * 0.6))
                            .when(scale > 1., |img| img.opacity(0.28))
                            .h_full(),
                    )
                }
            })
            .child(
                div()
                    .absolute()
                    .left(px(pad))
                    .top(px((if large { 34. } else { 28. }) - 12. * (scale - 1.)))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(24.)).h(px(3.)).bg(rgb(ACCENT)))
                    .child(caption(if self.results.is_none() {
                        "WELCOME / LIBRARY"
                    } else if !crate::PREVIEW {
                        if library {
                            "KOMOOT / LIBRARY"
                        } else {
                            "ROUTESMITH / THIS DEVICE"
                        }
                    } else {
                        match self.page {
                            Page::Library => "OFFLINE PREVIEW / LIBRARY",
                            Page::Duplicates => "OFFLINE PREVIEW / DUPLICATES",
                            Page::History => "OFFLINE PREVIEW / ACTIVITY",
                            Page::Settings => "OFFLINE PREVIEW / PREFERENCES",
                        }
                    })),
            )
            .child(
                div()
                    .id("heading")
                    .test_support()
                    .role(gpui_kit::Role::Heading)
                    .aria_label(title.clone())
                    .max_w(px(width - 2. * pad - if pad < 40. { 128. } else { 0. }))
                    .truncate()
                    .absolute()
                    .left(px(pad))
                    .top(px(if large { 60. } else { 50. }))
                    .text_size(text_units(44.))
                    .line_height(text_units(48.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(title),
            )
            .child(
                div()
                    .absolute()
                    .left(px(pad))
                    .bottom(px(if large { 30. } else { 20. }))
                    .text_size(text_units(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(text_units(22.))
                    .id("totals")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .aria_label(if self.page == Page::Library && self.results.is_some() {
                        format!("{} · {} selected", summary, self.selection.ids().len())
                    } else {
                        summary.clone()
                    })
                    .text_color(rgb(if library { 0xffffff } else { MIST }))
                    .map(|el| {
                        if can_copy {
                            let text = summary.clone();
                            el.child(
                                Button::new("summary")
                                    .on_pine(cx)
                                    .px_0()
                                    .h(text_units(22.))
                                    .text_size(text_units(15.))
                                    .text_color(rgb(PAPER))
                                    .accessibility_label("Route summary")
                                    .tooltip("Copy route summary")
                                    .track_focus(&self.trigger)
                                    .label(summary)
                                    .on_click(move |_, w, cx| {
                                        w.focus(&trigger, cx);
                                        show_summary(text.clone(), w, cx)
                                    }),
                            )
                        } else {
                            el.child(summary)
                        }
                    }),
            )
    }

    fn empty_inventory(&self) -> bool {
        self.results
            .as_ref()
            .is_some_and(|r| r.index.snapshot.inventory.routes.is_empty())
    }

    fn refresh_time(&self, cx: &App) -> String {
        match self
            .controller
            .read(cx)
            .snapshot()
            .and_then(|s| s.inventory.refreshed)
        {
            None => "No downloads · Refresh to load your library".into(),
            Some(at) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64;
                let delta = now.saturating_sub(at).max(0) / 60_000;
                if delta == 0 {
                    "Refreshed just now".into()
                } else {
                    format!("Last refresh · {delta} min ago")
                }
            }
        }
    }

    fn footer(&self, height: f32, inner: f32, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let offline = self.ops.refresh_error.is_some() && !service.needs_record();
        let failed = service.error.is_some() || offline;
        let selected = !self.selection.ids().is_empty();
        let undo = service.undo.as_ref().filter(|_| !failed && !service.busy);
        let status = match (&service.error, service.busy, self.results.is_some()) {
            (_, true, false) => "Opening library".to_string(),
            (_, true, true) if self.ops.updating.is_some() && selected => {
                self.selection.summary(self.results.as_ref().unwrap())
            }
            (_, true, true) if crate::PREVIEW => "Updating offline library".to_string(),
            (_, true, true) => "Updating library".to_string(),
            _ if offline
                && (service.error.is_none() || service.error == self.ops.refresh_error) =>
            {
                if selected {
                    format!("Offline · {} selected", self.selection.ids().len())
                } else {
                    format!("Offline · {}", self.refresh_time(cx))
                }
            }
            (Some(message), false, _) => message.clone(),
            _ if selected
                && matches!(
                    service.selection_effect,
                    crate::controller::SelectionEffect::ExportFinished
                ) =>
            {
                format!(
                    "{} · {} selected",
                    service.notice.as_deref().unwrap_or_default(),
                    self.selection.ids().len()
                )
            }
            _ if selected => {
                let totals = self.selection.summary(self.results.as_ref().unwrap());
                match undo.and_then(|change| change.bulk_message.as_ref()) {
                    Some(message) => format!("{message} · {totals}"),
                    None => totals,
                }
            }
            _ if undo.is_some() => undo
                .and_then(|change| change.bulk_message.clone())
                .unwrap_or_else(|| "Removed 1 favorite.".into()),
            _ if self.empty_inventory()
                && self
                    .results
                    .as_ref()
                    .is_some_and(|r| r.index.snapshot.inventory.refreshed.is_some()) =>
            {
                "Komoot checked · No planned routes".into()
            }
            _ if self.filters && self.query == blank(&self.query.base) => {
                "Choose a filter or search, then save the smart folder.".into()
            }
            _ if service.checking_profile() => "Checking saved credentials…".into(),
            _ if service.notice.is_some() => service.notice.clone().unwrap(),
            _ if crate::PREVIEW => "Offline preview · Changes last until you quit".to_string(),
            _ => self.refresh_time(cx),
        };
        let footer = div()
            .id("footer")
            .test_support()
            .flex_none()
            .h(px(height))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_t_1()
            .border_color(rgb(RULE));
        if self.page == Page::History {
            return footer.child(self.history_actions(cx));
        }
        if self.page != Page::Library {
            return footer.child(self.form_actions(cx));
        }
        footer
            .when_some(
                self.results
                    .as_ref()
                    .filter(|r| self.grid && !r.matches.rows.is_empty()),
                |bar, results| {
                    bar.child(
                        self.select_all(results, cx)
                            .when(!selected, |b| b.label("Select all")),
                    )
                },
            )
            .text_color(rgb(if failed { 0x983925 } else { SLATE }))
            .child(
                Icon::new(if failed {
                    IconName::CircleAlert
                } else if selected {
                    IconName::Check
                } else if crate::PREVIEW {
                    IconName::WifiOff
                } else {
                    IconName::CircleCheck
                })
                .with_size(px(17.)),
            )
            .child(
                div()
                    .id("status")
                    .test_support()
                    .role(
                        if selected
                            && !matches!(
                                service.selection_effect,
                                crate::controller::SelectionEffect::ExportFinished
                            )
                        {
                            gpui_kit::Role::Label
                        } else {
                            gpui_kit::Role::Status
                        },
                    )
                    .aria_label(status.clone())
                    .flex_1()
                    .min_w_0()
                    .max_h(px(height - 8.))
                    .overflow_y_scroll()
                    .child(status),
            )
            .when(service.export_report.is_some(), |bar| {
                bar.child(
                    Button::new("export-details")
                        .track_focus(&self.ops.report)
                        .inline_action()
                        .map(|b| {
                            if selected || inner < 760. {
                                b.icon(IconName::ArrowDown).tooltip("GPX details")
                            } else {
                                b.label("GPX details")
                            }
                        })
                        .accessibility_label("GPX details")
                        .on_click(cx.listener(|v, _, w, cx| v.export_details(w, cx))),
                )
            })
            .when(undo.is_some(), |bar| {
                bar.child(
                    Button::new("undo-local")
                        .inline_action()
                        .label("Undo")
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.controller.update(cx, |c, cx| c.undo_local(cx))
                        })),
                )
            })
            .when(selected, |bar| {
                bar.child(
                    Button::new("clear-selection")
                        .command()
                        .icon(IconName::X)
                        .label(if inner < 1100. {
                            "Clear"
                        } else {
                            "Clear selection"
                        })
                        .accessibility_label("Clear selection")
                        .on_click(cx.listener(|view, _, _, cx| {
                            if let Some(results) = &view.results {
                                view.selection.select_all(results, false);
                                cx.notify();
                            }
                        })),
                )
                .child(self.selection_actions(
                    inner
                        >= if undo.is_some() || service.export_report.is_some() {
                            1030.
                        } else {
                            930.
                        }
                        && !failed,
                    cx,
                ))
            })
            .when(
                failed && !(offline && selected && self.query.base != "archive"),
                |bar| {
                    bar.child(
                        Button::new("retry")
                            .map(|b| {
                                if offline {
                                    b.main_action()
                                } else {
                                    b.command()
                                }
                            })
                            .label(if service.needs_record() {
                                "Retry local record"
                            } else if offline {
                                "Retry refresh"
                            } else {
                                "Retry"
                            })
                            .disabled(service.busy)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.retry_read(cx);
                            })),
                    )
                },
            )
            .when(self.empty_inventory() && !failed, |bar| {
                let checked = service
                    .snapshot()
                    .is_some_and(|s| s.inventory.refreshed.is_some());
                bar.child(
                    Button::new("refresh")
                        .main_action()
                        .label(if checked {
                            "Retry refresh"
                        } else {
                            "Refresh from Komoot"
                        })
                        .unavailable(service.busy)
                        .on_click(cx.listener(|v, _, _, cx| v.retry_read(cx))),
                )
            })
            .when(!offline || selected, |bar| {
                bar.children(self.operation_buttons(cx))
            })
    }
}

fn show_summary(summary: String, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, _| {
        let text = summary.clone();
        let cancel = Button::new("cancel")
            .secondary_action()
            .label("Cancel")
            .on_click(|_, window, cx| window.close_dialog(cx));
        let copy = Button::new("copy")
            .main_action()
            .label("Copy summary")
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                window.close_dialog(cx);
            });
        sheet(dialog, "Library", "Route summary")
            .child(
                div()
                    .id("summary-text")
                    .role(gpui_kit::Role::Label)
                    .aria_label(summary.clone())
                    .child(summary.clone()),
            )
            .footer(sheet_footer().child(cancel).child(copy))
    });
}

// On Linux a compositor may request a Kit title bar inside the viewport.
// Kit 1.0 adds a 1px border beyond the shadow on each untiled edge.
#[cfg(any(target_os = "linux", test))]
pub(super) fn client_area(
    viewport: gpui_kit::Size<gpui_kit::Pixels>,
    padding: gpui_kit::Edges<gpui_kit::Pixels>,
    tiling: gpui_kit::Tiling,
) -> gpui_kit::Size<gpui_kit::Pixels> {
    let border = |tiled| if tiled { px(0.) } else { px(1.) };
    gpui_kit::size(
        viewport.width - padding.left - padding.right - border(tiling.left) - border(tiling.right),
        viewport.height
            - padding.top
            - padding.bottom
            - border(tiling.top)
            - border(tiling.bottom)
            - gpui_kit::component::TITLE_BAR_HEIGHT,
    )
}

fn content_size(window: &Window) -> gpui_kit::Size<gpui_kit::Pixels> {
    let viewport = window.viewport_size();
    #[cfg(target_os = "linux")]
    let frame = match window.window_decorations() {
        gpui_kit::Decorations::Client { tiling } => Some(tiling),
        gpui_kit::Decorations::Server => None,
    };
    #[cfg(target_os = "linux")]
    let viewport = frame.map_or(viewport, |tiling| {
        client_area(
            viewport,
            gpui_kit::component::window_paddings(window),
            tiling,
        )
    });
    viewport
}

const SIDEBAR_WIDTH: f32 = 1200.;

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = content_size(window);
        if self.results.is_none() && (!crate::PREVIEW || self.controller.read(cx).signed_out()) {
            return self.welcome(viewport.height.into(), cx).into_any_element();
        }
        let large = viewport.width >= px(1440.) && viewport.height > px(850.);
        let rail = if large {
            320.
        } else if viewport.width >= px(SIDEBAR_WIDTH) {
            264.
        } else {
            0.
        };
        let scale = text_scale(cx);
        let (pad, tools, row_height, library_foot) = if large {
            (40., 80., 64., 84.)
        } else {
            (24., 72., 60., 72.)
        };

        let foot = if self.page == Page::Library {
            library_foot
        } else {
            84.
        };
        let (title, summary) = match (&self.results, self.page) {
            (_, Page::Duplicates) => (
                "Duplicates".into(),
                "Compare exact matches before deciding which copies to keep.".into(),
            ),
            (_, Page::History) => (
                "History".into(),
                "Review changes to your Komoot routes and restore earlier values.".into(),
            ),
            (_, Page::Settings) => (
                "Settings".into(),
                "Manage your library, updates and connected services.".into(),
            ),
            (Some(data), _) => (
                data.index.shelf(&self.query.base).label.clone(),
                data.matches.summary.clone(),
            ),
            (None, _) => ("Library".into(), "Offline preview".into()),
        };
        let width = f32::from(viewport.width) - rail;
        let inner = width - 2. * pad;
        if self.grid {
            let columns = ((inner + 14.) / (335. + 200. * (scale - 1.))).clamp(1., 3.) as usize;
            let stride = (if large { 204. } else { 219. }) + 84. * (scale - 1.);
            self.position.layout(columns, stride);
        } else {
            self.position.layout(1, row_height * scale);
        }
        let on_map = self.page == Page::Library && self.map.open && self.results.is_some();
        if !on_map && self.controller.read(cx).tiles.online_active() {
            self.controller.update(cx, |c, cx| c.tiles.stop_online(cx));
        }
        self.prepare_batch(cx);
        let mut line = self.result_line(cx);
        let body = if self.review.in_batch() {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(self.batch_body(cx))
                .children(line.take())
                .into_any_element()
        } else if on_map {
            self.map_body(rail, large, line.is_some(), window, cx)
                .into_any_element()
        } else {
            let results = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .px(px(pad))
                .map(|column| {
                    if self.page == Page::Library {
                        column
                            .child(self.toolbar(tools, inner, cx))
                            .when(self.filters && self.collection.is_none(), |el| {
                                el.child(self.filter_bar(cx))
                            })
                            .when_some(self.collection.as_ref(), |el, form| {
                                el.child(self.collection_bar(form, inner, cx))
                            })
                            .child(self.list(inner, cx))
                    } else if self.page == Page::Duplicates {
                        column.child(self.duplicate_state(cx))
                    } else if self.page == Page::History {
                        column.child(self.history(cx))
                    } else {
                        column.child(self.form(large, inner, cx))
                    }
                })
                .children(line.take())
                .when(self.page != Page::Duplicates, |d| {
                    d.child(self.footer(foot, inner / scale, cx))
                });
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child(self.header(width, large, cx, pad, title, summary))
                        .when(cfg!(target_os = "macos"), |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .bottom(px(56. * scale))
                                    .when(rail == 0., |d| d.right(px(pad + 130.)))
                                    .on_mouse_down(MouseButton::Left, |_, w, _| {
                                        w.start_window_move()
                                    }),
                            )
                        })
                        .when(rail == 0., |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(24.))
                                    .occlude()
                                    .right(px(pad))
                                    .child(self.drawer_button(cx)),
                            )
                        }),
                )
                .child(results)
                .into_any_element()
        };
        let content = div()
            .size_full()
            .flex()
            .font_family(SANS)
            .text_size(text_units(14.))
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .track_focus(&self.root)
            .key_context("Library")
            .on_action(cx.listener(Self::focus_search))
            .capture_key_down(cx.listener(Self::review_down))
            .capture_key_up(cx.listener(Self::review_up))
            .on_key_down(cx.listener(Self::scroll_keys))
            .when(
                rail > 0. && !(self.page == Page::Library && self.map.open && self.map.expanded),
                |el| el.child(self.rail(rail, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .relative()
                    .child(body)
                    .children(line)
                    .children(self.operation_status(on_map, rail == 0., cx)),
            );
        #[cfg(feature = "window-check")]
        let content = content.when_some(self.marker, |el, value| {
            // The ready marker must share the exact render that enables Save.
            let ready = (201..=232).contains(&value)
                && self.review.in_batch()
                && self.review_probe().1.is_some();
            el.child(benchmark::marker(if ready { value + 1000 } else { value }))
        });
        #[cfg(target_os = "linux")]
        if matches!(
            window.window_decorations(),
            gpui_kit::Decorations::Client { .. }
        ) {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(gpui_kit::component::TitleBar::new().child(crate::NAME))
                .child(div().flex_1().min_h_0().child(content))
                .into_any_element();
        }
        content.into_any_element()
    }
}
