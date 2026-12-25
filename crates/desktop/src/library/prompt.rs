use super::*;

pub(super) struct Prompt {
    pub title: &'static str,
    pub action: &'static str,
    pub danger: bool,
}

pub(super) fn keyboard_scroll(
    area: gpui_kit::Stateful<gpui_kit::Div>,
    scroll: &gpui_kit::ScrollHandle,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let scroll = scroll.clone();
    area.track_scroll(&scroll)
        .tab_stop(true)
        .focusable()
        .border_2()
        .border_color(rgba(0))
        .focus_visible(|s| s.border_color(rgb(ACCENT)))
        .on_key_down(move |event, window, cx| {
            if event.keystroke.modifiers != gpui_kit::Modifiers::default() {
                return;
            }
            let mut offset = scroll.offset();
            offset.y = match event.keystroke.key.as_str() {
                "home" => px(0.),
                "end" => -scroll.max_offset().y,
                "up" => offset.y + px(36.),
                "down" => offset.y - px(36.),
                _ => return,
            };
            scroll.set_offset(offset);
            cx.stop_propagation();
            window.refresh();
        })
}

// Use the space between the two actions so a validation error cannot move them.
pub(super) fn feedback(id: &'static str, message: String) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .role(gpui_kit::Role::Alert)
        .aria_label(message.clone())
        .text_size(text_units(13.))
        .line_height(text_units(16.))
        .text_color(rgb(RISK))
        .flex_1()
        .min_w_0()
        .max_h(px(48.))
        .overflow_y_scroll()
        .child(message)
}

// Keep typed text local to this dialog. Never rebind an open form to a new snapshot.
impl Library {
    pub(super) fn prompt<const N: usize>(
        &self,
        prompt: Prompt,
        detail: impl Into<String>,
        fields: [(&'static str, String, bool); N],
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut Self, [String; N], &mut Context<Self>) -> Result<(), String> + 'static,
    ) {
        let Prompt {
            title,
            action,
            danger,
        } = prompt;
        let Some(snapshot) = self.controller.read(cx).snapshot() else {
            return;
        };
        let version = snapshot.version.clone();
        let account = snapshot.account.clone();
        let detail = detail.into();
        let area = if self.page == Page::Settings {
            "SETTINGS"
        } else {
            "LIBRARY"
        };
        let section = format!("{area}   /   ACCOUNT {account}");
        if window.has_active_dialog(cx) {
            window.close_dialog(cx);
        }
        let inputs = fields.map(|(label, value, secret)| {
            let input = cx.new(|cx| {
                let mut input = InputState::new(window, cx).masked(secret);
                if !value.is_empty() {
                    input.set_value(value, window, cx);
                }
                input
            });
            (label, input)
        });
        let owner = cx.weak_entity();
        let apply = Rc::new(apply);
        let error = cx.new(|_| None::<String>);
        let cancel_focus = cx.focus_handle();
        let initial = if !danger && let Some((_, input)) = inputs.first() {
            input.focus_handle(cx)
        } else {
            cancel_focus.clone()
        };
        let scroll = gpui_kit::ScrollHandle::new();
        window.open_dialog(cx, move |dialog, window, cx| {
            let mut body = div()
                .id("prompt")
                .max_h((window.viewport_size().height - px(268. * text_scale(cx))).clamp(px(126.), px(464.)))
                .overflow_y_scroll()
                .map(|el| {
                    if N == 0 {
                        keyboard_scroll(el, &scroll)
                    } else {
                        el.track_scroll(&scroll)
                    }
                })
                .test_support()
                .when(N == 0, |el| {
                    el.role(gpui_kit::Role::Label).aria_label(format!("Account {account} · {detail}"))
                })
                .text_color(rgb(SLATE))
                .child(div().mb(px(if N == 0 { 0. } else { 18. })).child(detail.clone()));
            // Long dependency lists need the keyboard-scrollable body, not the footer.
            if N == 0 && let Some(message) = error.read(cx).clone() {
                body = body.child(div().id("validation-error").test_support()
                    .role(gpui_kit::Role::Alert).aria_label(message.clone())
                    .mt(px(12.)).text_color(rgb(RISK)).child(message));
            }
            for (i, (label, input)) in inputs.iter().enumerate() {
                if input.focus_handle(cx).is_focused(window) {
                    scroll.scroll_to_item(i + 1);
                }
                body = body.child(
                    div()
                        .py(px(14.))
                        .border_t_1()
                        .border_color(rgb(RULE))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .w(px(150. * text_scale(cx)))
                                .flex_none()
                                .text_color(rgb(INK))
                                .font_weight(FontWeight::BOLD)
                                .child(*label),
                        )
                        .child(div().flex_1().min_w_0().child(Input::new(input).id(*label).aria_label(*label))),
                );
            }
            let (inputs, apply, owner, account, version, error) = (
                inputs.clone(),
                apply.clone(),
                owner.clone(),
                account.clone(),
                version.clone(),
                error.clone(),
            );
            sheet(dialog, &section, title)
                .width(px(600. * text_scale(cx)))
                .child(body)
                .footer(
                    sheet_footer()
                        .child(
                            Button::new("cancel")
                                .secondary_action()
                                .track_focus(&cancel_focus)
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .when_some(error.read(cx).clone().filter(|_| N != 0), |bar, msg| bar.child(feedback("validation-error", msg)))
                        .child(
                            Button::new("submit")
                                .label(action)
                                .main_action()
                                .when(danger, |b| b.danger())
                                .on_click(move |_, window, cx| {
                                    let result = owner.update(cx, |v, cx| {
                                        let state = v.controller.read(cx);
                                        if state.busy
                                            || state.revoking
                                            || state.snapshot().is_none_or(|s| s.account != account || s.version != version)
                                        {
                                            return Err("Library busy or changed. Cancel and reopen this form.".into());
                                        }
                                        apply(v, inputs.each_ref().map(|(_, i)| i.read(cx).value().to_string()), cx)
                                    });
                                    if let Ok(Err(message)) = result {
                                        error.update(cx, |e, cx| {
                                            *e = Some(message);
                                            cx.notify();
                                        });
                                    } else {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
        window.focus(&initial, cx);
    }
}
