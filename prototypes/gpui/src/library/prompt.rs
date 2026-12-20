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
        let detail = format!("Account {account} · {}", detail.into());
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
        let initial = cancel_focus.clone();
        let scroll = gpui_kit::ScrollHandle::new();
        window.open_dialog(cx, move |dialog,window,cx|{
            let mut body=div().id("prompt").max_h(px(310.)).overflow_y_scroll()
              .map(|el| if N == 0 { keyboard_scroll(el,&scroll) } else { el.track_scroll(&scroll) })
              .test_support()
              .when(N == 0, |el|el.role(gpui_kit::Role::Label).aria_label(detail.clone()))
              .child(detail.clone());
            for (i,(label,input)) in inputs.iter().enumerate() {
                if input.focus_handle(cx).is_focused(window) {
                    scroll.scroll_to_item(2*i+2);
                }
                body=body.child(div().mt(px(10.)).child(*label))
                    .child(Input::new(input).id(*label).aria_label(*label));
            }
            let (inputs,apply,owner,account,version,error)=(inputs.clone(),apply.clone(),owner.clone(),account.clone(),version.clone(),error.clone());
            dialog.title(title).centered().close_button(false).entrance(DialogEntrance::None)
                .width(px(540.*text_scale(cx))).child(body)
                .when_some(error.read(cx).clone(),|d,message| d.child(div().id("validation-error").test_support().role(gpui_kit::Role::Alert).text_color(rgb(0x983925)).child(message)))
                .footer(DialogFooter::new().gap(px(12.))
                   .child(Button::new("cancel").track_focus(&cancel_focus).label("Cancel").on_click(|_,window,cx|window.close_dialog(cx)))
                   .child(Button::new("submit").label(action).primary().when(danger,|b|b.danger())
                     .on_click(move |_,window,cx|{
                        let result=owner.update(cx,|v,cx| {
                            let state=v.controller.read(cx);
                            if state.busy || state.revoking || state.snapshot().is_none_or(|s|s.account!=account || s.version!=version){
                                return Err("Library busy or changed. Cancel and reopen this form.".into());
                            }
                            apply(v,inputs.each_ref().map(|(_,i)|i.read(cx).value().to_string()),cx)
                        });
                        if let Ok(Err(message))=result{
                            error.update(cx,|e,cx|{*e=Some(message);cx.notify();});
                        }else{window.close_dialog(cx);}
                     })))
        });
        if danger {
            window.focus(&initial, cx);
        }
    }
}
