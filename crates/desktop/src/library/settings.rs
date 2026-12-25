mod advanced;
pub(super) mod controls;

use super::{ActionStyle, Library};
use crate::theme::*;
use gpui_kit::{
    Context, Role, TestSupportExt,
    component::{Disableable, button::Button},
    div,
    prelude::*,
    px, rgb,
};
use routesmith_application::{Home, Preferences, Snapshot};

#[cfg(test)]
mod tests;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Section {
    #[default]
    Library,
    Updates,
    Connections,
}

impl Library {
    pub(super) fn connection_settings(&mut self, w: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        self.settings_section = Section::Connections;
        self.navigate(super::Page::Settings, w, cx);
    }
    pub(super) fn update_settings(&mut self, w: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        self.settings_section = Section::Updates;
        self.navigate(super::Page::Settings, w, cx);
    }
    pub(super) fn form(&self, large: bool, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let mut page = div().flex_1().min_h_0().flex().flex_col();
        let Some(snapshot) = service.snapshot() else {
            return page;
        };
        let disabled = service.busy || service.revoking;
        let compact = width / text_scale(cx) < 650.;
        let mut sections = div()
            .id("scope")
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap(px(if text_scale(cx) == 1. { 38. } else { 6. }));
        for (id, label, section) in [
            ("library-data", "Library & data", Section::Library),
            ("update-preferences", "Update preferences", Section::Updates),
            ("connections", "Connections", Section::Connections),
        ] {
            let active = self.settings_section == section;
            sections = sections.child(
                Button::new(id)
                    .label(label)
                    .command()
                    .text_color(rgb(if active { PINE } else { SLATE }))
                    .rounded(px(0.))
                    .h(px(71.))
                    .when(!compact, |b| {
                        b.icon(match section {
                            Section::Library => gpui_kit::assets::IconName::Library,
                            Section::Updates => gpui_kit::assets::IconName::Zap,
                            Section::Connections => gpui_kit::assets::IconName::Link,
                        })
                    })
                    .disabled(disabled)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.settings_section = section;
                        if section == Section::Library {
                            v.controller.update(cx, |c, cx| c.measure_cache(cx));
                        }
                        if section == Section::Updates {
                            v.controller.update(cx, |c, cx| c.inspect_daily(cx));
                        }
                        cx.notify();
                    }))
                    .indicator(active),
            );
        }
        page = page.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(14.))
                .min_h(px(72.))
                .border_b_1()
                .border_color(rgb(RULE))
                .child(sections)
                .child(
                    div()
                        .id("account")
                        .test_support()
                        .flex_none()
                        .text_color(rgb(SLATE))
                        .aria_label(format!("Komoot account {}", snapshot.account))
                        .child(if compact {
                            format!("Komoot {}", snapshot.account)
                        } else {
                            format!("Komoot account {}", snapshot.account)
                        }),
                ),
        );
        let content = div()
            .id(match self.settings_section {
                Section::Library => "settings-form",
                Section::Updates => "update-form",
                Section::Connections => "connections-form",
            })
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        page.child(if self.settings_section == Section::Connections {
            content.child(self.connections(cx))
        } else {
            content.child(self.preference_controls(
                snapshot,
                self.settings_section == Section::Updates,
                disabled,
                large,
                cx,
            ))
        })
    }

    pub(super) fn form_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let message = if let Some(error) = &service.error {
            error.as_str()
        } else if service.busy || service.revoking {
            "Updating settings"
        } else if let Some(message) = &service.notice {
            message.as_str()
        } else if self.settings_section == Section::Connections {
            "Manage each service independently."
        } else if crate::PREVIEW {
            "Preferences save automatically in this preview."
        } else {
            "Preferences save automatically."
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .id("status")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(message.to_owned())
                    .flex_1()
                    .min_w_0()
                    .max_h(px(64.))
                    .overflow_y_scroll()
                    .text_color(rgb(if service.error.is_some() {
                        0x983925
                    } else {
                        SLATE
                    }))
                    .child(message.to_owned()),
            )
            .when(service.error.is_some(), |bar| {
                bar.child(
                    Button::new("retry")
                        .command()
                        .label("Reload settings")
                        .disabled(service.busy || service.revoking)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.controller
                                .update(cx, crate::controller::Controller::reload);
                        })),
                )
            })
            .child(
                Button::new("back-library")
                    .main_action()
                    .icon(gpui_kit::assets::IconName::ArrowLeft)
                    .label("Back to library")
                    .on_click(cx.listener(|v, _, w, cx| v.navigate(super::Page::Library, w, cx))),
            )
    }
}
