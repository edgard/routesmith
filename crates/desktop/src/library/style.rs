use super::*;
use gpui_kit::component::dialog::Dialog;

/// Doop Action, Command and ViewButton, on Kit's focusable buttons.
pub(super) trait ActionStyle {
    fn main_action(self) -> Button;
    fn secondary_action(self) -> Button;
    fn inline_action(self) -> Button;
    fn on_pine(self, cx: &App) -> Button;
    fn command(self) -> Button;
    fn floating(self) -> Button;
    fn selected_view(self, current: bool) -> Button;
    fn indicator(self, current: bool) -> gpui_kit::Div;
    fn unavailable(self, disabled: bool) -> Button;
}

impl ActionStyle for Button {
    fn main_action(self) -> Button {
        self.primary()
            .h(px(48.))
            .px(px(22.))
            .rounded(px(12.))
            .font_weight(FontWeight::BOLD)
            .text_size(text_units(15.))
    }

    fn secondary_action(self) -> Button {
        self.h(px(48.))
            .px(px(20.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(0xbccfc7))
            .bg(rgb(PAPER))
            .text_color(rgb(PINE))
            .font_weight(FontWeight::BOLD)
            .text_size(text_units(15.))
    }

    fn on_pine(self, cx: &App) -> Button {
        self.custom(
            gpui_kit::component::button::ButtonCustomVariant::new(cx)
                .foreground(rgb(PAPER).into())
                .hover(rgb(0x196254).into())
                .active(rgb(MOSS).into()),
        )
    }

    fn inline_action(self) -> Button {
        self.ghost()
            .h(px(32.))
            .px(px(6.))
            .text_size(text_units(14.))
            .font_weight(FontWeight::BOLD)
    }

    fn command(self) -> Button {
        self.ghost()
            .h(px(40.))
            .px(px(10.))
            .rounded(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(text_units(14.))
    }

    fn floating(self) -> Button {
        self.command().bg(rgb(PAPER)).shadow_sm()
    }

    fn selected_view(self, current: bool) -> Button {
        self.command()
            .toggled(current)
            .rounded(px(8.))
            .text_color(rgb(if current { PINE } else { SLATE }))
            .when(current, |b| b.bg(rgb(SOFT)))
    }

    fn indicator(self, current: bool) -> gpui_kit::Div {
        div().relative().child(self).when(current, |el| {
            el.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(10.))
                    .right(px(10.))
                    .h(px(3.))
                    .bg(rgb(PINE)),
            )
        })
    }

    fn unavailable(self, disabled: bool) -> Button {
        self.disabled(disabled).when(disabled, |b| {
            b.bg(rgb(0xeef0ef))
                .text_color(rgb(SLATE))
                .border_color(rgb(RULE))
        })
    }
}

pub(super) fn sheet(dialog: Dialog, section: &str, title: impl Into<String>) -> Dialog {
    let title = title.into();
    dialog
        .centered()
        .close_button(false)
        .entrance(DialogEntrance::None)
        .p(px(32.))
        .gap(px(22.))
        .rounded(px(18.))
        .border_0()
        .bg(rgb(PAPER))
        .text_color(rgb(INK))
        .text_size(text_units(15.))
        .line_height(text_units(23.))
        .title(
            div()
                .id("sheet-heading")
                .test_support()
                .role(gpui_kit::Role::Heading)
                .aria_label(title.clone())
                .flex()
                .flex_col()
                .gap(px(10.))
                .pb(px(6.))
                .child(
                    caption(section.to_owned())
                        .text_color(rgb(SLATE))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    div()
                        .text_size(text_units(28.))
                        .line_height(text_units(32.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(title),
                ),
        )
}

pub(super) fn sheet_footer() -> DialogFooter {
    DialogFooter::new().w_full().justify_between().gap(px(12.))
}

pub(super) fn detail_line(heading: impl Into<String>, text: impl Into<String>) -> gpui_kit::Div {
    div()
        .mt(px(22.))
        .pt(px(16.))
        .border_t_1()
        .border_color(rgb(RULE))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(INK))
                .mb(px(4.))
                .child(heading.into()),
        )
        .child(text.into())
}

pub(super) fn dismiss(label: &'static str) -> Button {
    Button::new("dismiss")
        .secondary_action()
        .label(label)
        .on_click(|_, w, cx| w.close_dialog(cx))
}

impl Library {
    pub(super) fn notice(
        &self,
        section: impl Into<String>,
        title: impl Into<String>,
        body: impl Fn(&mut Context<Self>) -> gpui_kit::Div + 'static,
        actions: impl Fn(&mut Context<Self>) -> DialogFooter + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (section, title) = (section.into(), title.into());
        let owner = cx.weak_entity();
        let scroll = gpui_kit::ScrollHandle::new();
        let content_focus = cx.focus_handle().tab_stop(true);
        w.open_dialog(cx, move |dialog, w, cx| {
            let d = sheet(dialog, &section, title.clone()).width(px(560. * text_scale(cx)));
            let Some(view) = owner.upgrade() else {
                return d;
            };
            view.update(cx, |_, cx| {
                let available =
                    (w.viewport_size().height - px(268. * text_scale(cx))).max(px(112.));
                d.child(
                    prompt::keyboard_scroll(
                        div()
                            .id("notice-content")
                            .w_full()
                            .overflow_x_hidden()
                            .max_h(available)
                            .overflow_y_scroll(),
                        &scroll,
                    )
                    .test_support()
                    .track_focus(&content_focus)
                    .text_color(rgb(SLATE))
                    .child(body(cx).w_full().min_w_0()),
                )
                .footer(actions(cx))
            })
        });
    }
}
