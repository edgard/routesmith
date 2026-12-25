use super::*;

pub(super) struct Login {
    entering: bool,
    email: Entity<InputState>,
    password: Entity<InputState>,
}

impl Login {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("Email"));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Password")
        });
        for input in [&email, &password] {
            cx.subscribe_in(input, window, |v, input, event, w, cx| {
                if matches!(
                    event,
                    InputEvent::PressEnter {
                        secondary: false,
                        shift: false
                    }
                ) && !input.read(cx).is_composing()
                    && v.account.entering
                {
                    if input == &v.account.email {
                        w.focus(&v.account.password.focus_handle(cx), cx);
                    } else if input == &v.account.password {
                        v.sign_in(w, cx);
                    }
                }
            })
            .detach();
        }
        Self {
            entering: false,
            email,
            password,
        }
    }
}

impl Library {
    fn show_login(&mut self, entering: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.controller.read(cx).busy {
            return;
        }
        if entering {
            self.account.entering = true;
            w.focus(&self.account.email.focus_handle(cx), cx);
        } else {
            // Discard both the credential and the input's undo history.
            self.account = Login::new(w, cx);
            w.focus(&self.trigger, cx);
        }
        cx.notify();
    }

    fn sign_in(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = self.controller.read(cx);
        if state.busy || !state.signed_out() {
            return;
        }
        let email = self.account.email.read(cx).value().trim().to_owned();
        let password = self.account.password.read(cx).value().to_string();
        if email.is_empty() || password.is_empty() {
            let input = if email.is_empty() {
                &self.account.email
            } else {
                &self.account.password
            };
            w.focus(&input.focus_handle(cx), cx);
        } else {
            self.account = Login::new(w, cx);
            self.account.entering = true;
            self.ops.connecting = true;
        }
        self.controller
            .update(cx, |c, cx| c.connect(email, password, cx));
    }

    pub(super) fn welcome(&self, height: f32, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy;
        let enabled = state.signed_out();
        let entering = enabled && self.account.entering;
        let compact = height < 800. || text_scale(cx) > 1.;
        let pad = px(if compact { 20. } else { 32. });
        let intro=div().flex().flex_col().gap(px(if compact {10.}else{16.}))
            .child(caption("KOMOOT   /   SIGN IN").text_color(rgb(SLATE)))
            .child(div().font_weight(FontWeight::EXTRA_BOLD).text_size(text_units(26.))
                .child("Connect your Komoot account"))
            .child(div().text_color(rgb(SLATE)).child(if crate::PREVIEW {
                "Offline sample only. Use dummy data here."
            } else {
                "Use your Komoot email and password to load planned rides, including private routes. The first refresh makes no edits or paid requests."
            }));
        let body = if entering {
            intro
                .child(
                    Input::new(&self.account.email)
                        .h_10()
                        .id("email")
                        .aria_label("Komoot email")
                        .disabled(busy),
                )
                .child(
                    Input::new(&self.account.password)
                        .h_10()
                        .id("password")
                        .aria_label("Komoot password")
                        .disabled(busy),
                )
        } else {
            intro.children([
                ("Your library stays personal","Folders, tags, favorites and Archive stay on this device. Other apps and their scheduled jobs can still change Komoot."),
                ("You control every connection","Only Komoot is required. Choose optional services in Settings → Connections. Daily sync and deletion stay off."),
            ].into_iter().map(|(title,detail)|div().border_t_1().border_color(rgb(RULE)).pt(px(14.))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(div().mt(px(6.)).text_size(text_units(14.)).text_color(rgb(SLATE)).child(detail))))
        };
        let cancel = Button::new("cancel-login")
            .secondary_action()
            .unavailable(busy)
            .label(if entering { "Back" } else { "Cancel" })
            .on_click(cx.listener(move |v, _, w, cx| {
                if entering {
                    v.show_login(false, w, cx)
                } else {
                    w.remove_window()
                }
            }));
        let connect = Button::new(if entering {
            "sign-in"
        } else {
            "connect-komoot"
        })
        .main_action()
        .unavailable(busy)
        .when(!entering, |b| b.track_focus(&self.trigger))
        .label(if !enabled && busy {
            "Opening"
        } else if !enabled {
            "Retry"
        } else if entering {
            "Sign in"
        } else {
            "Connect Komoot"
        })
        .when(!entering && enabled && !busy, |b| {
            b.child(Icon::new(IconName::ArrowRight).with_size(px(16.)))
        })
        .on_click(cx.listener(move |v, _, w, cx| {
            if !enabled {
                v.controller.update(cx, Controller::retry);
            } else if entering {
                v.sign_in(w, cx)
            } else {
                v.show_login(true, w, cx)
            }
        }));
        div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(linear_gradient(
                120.,
                linear_color_stop(rgb(PINE), 0.),
                linear_color_stop(rgb(MOSS), 1.),
            ))
            .text_color(rgb(INK))
            .font_family(SANS)
            .track_focus(&self.root)
            .when(entering, |el| {
                el.on_key_down(cx.listener(|v, event: &gpui_kit::KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape"
                        && event.keystroke.modifiers == gpui_kit::Modifiers::default()
                        && !v.account.email.read(cx).is_composing()
                        && !v.account.password.read(cx).is_composing()
                    {
                        v.show_login(false, w, cx);
                        cx.stop_propagation();
                    }
                }))
            })
            .when(cfg!(target_os = "macos"), |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(24.))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
                )
            })
            .child(
                div()
                    .w(px(672.))
                    .max_h(px(height - 48.))
                    .flex()
                    .flex_col()
                    .rounded(px(18.))
                    .overflow_hidden()
                    .bg(rgb(PAPER))
                    .child(self.header(
                        672.,
                        !compact,
                        cx,
                        40.,
                        "Routesmith".into(),
                        "Your planned rides, together.".into(),
                    ))
                    .child(
                        div()
                            .id("welcome")
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(pad)
                            .pt(pad)
                            .child(body),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .justify_between()
                            .items_center()
                            .gap(px(12.))
                            .p(pad)
                            .child(cancel)
                            .when_some(
                                state.error.clone().filter(|_| entering || !enabled),
                                |bar, msg| bar.child(prompt::feedback("login-error", msg)),
                            )
                            .child(connect),
                    ),
            )
    }

    pub(super) fn connections(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy || state.revoking;
        let snapshot = state.snapshot().unwrap();
        let prefs = &snapshot.preferences;
        use super::settings::controls::{row, section};
        let action = |id: &'static str, label: &'static str, title: &'static str| {
            Button::new(id)
                .inline_action()
                .label(label)
                .disabled(busy)
                .on_click(cx.listener(move |v, _, w, cx| v.manage_connection(id, title, w, cx)))
        };
        let service_row =
            |service: &'static str, name: &'static str, mut detail: String, control: Button| {
                use crate::controller::CredentialState::*;
                let status = state.credential_state(service);
                let (label, background, color) = if crate::PREVIEW {
                    ("Offline sample", TINT, SLATE)
                } else {
                    match status {
                        Available => (status.label(), SOFT, MOSS),
                        Unavailable(message) => {
                            detail = format!("{message} · {detail}");
                            (status.label(), 0xffefd0, 0x754408)
                        }
                        _ => (status.label(), TINT, SLATE),
                    }
                };
                let heading = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(name)
                    .child(
                        div()
                            .id(format!("access-{service}"))
                            .test_support()
                            .role(gpui_kit::Role::Label)
                            .aria_label(format!("{name} · {label}"))
                            .rounded(px(7.))
                            .px(px(8.))
                            .py(px(2.))
                            .bg(rgb(background))
                            .text_color(rgb(color))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(text_units(13.))
                            .child(label),
                    );
                row(heading, detail, control)
            };
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section("Connected services"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                Button::new("setup-services")
                                    .inline_action()
                                    .label("Service setup")
                                    .disabled(busy)
                                    .on_click(cx.listener(|v, _, w, cx| v.service_setup(w, cx))),
                            )
                            .child(action("advanced", "Advanced", "Advanced preferences")),
                    ),
            )
            .when(!crate::PREVIEW, |el| {
                el.child(row(
                    "Saved credentials",
                    "Local check only. Your device may ask per item. No requests or charges.",
                    Button::new("check-all-credentials")
                        .secondary_action()
                        .label(if state.checking_credentials() {
                            "Checking…"
                        } else {
                            "Check all"
                        })
                        .disabled(busy)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.controller.update(cx, |c, cx| c.check_all_credentials(cx))
                        })),
                ))
            })
            .child(service_row(
                "komoot",
                "Komoot",
                if crate::PREVIEW {
                    format!("Account {}", snapshot.account)
                } else {
                    format!(
                        "Account {} · Includes your private planned routes.",
                        snapshot.account
                    )
                },
                action("manage-komoot", "Manage", "Komoot account"),
            ))
            .child(service_row(
                "ai",
                "AI provider",
                format!(
                    "{} · {} · Route details and place names may be shared. Charges may apply.",
                    prefs.ai,
                    prefs.ai_models()
                ),
                action("manage-ai", "Configure", "AI provider"),
            ))
            .child(service_row(
                "nextgis",
                "NextGIS",
                "Optional fallback. May receive approximate areas, including private routes."
                    .into(),
                action(
                    "manage-nextgis",
                    if prefs.nextgis {
                        "Configure"
                    } else {
                        "Connect"
                    },
                    "NextGIS",
                ),
            ))
            .child(Self::street_map_setting(prefs.disable_online_map, busy, cx))
            .child(section("Privacy and access"))
            .child(row(
                "Credentials",
                "Tokens and keys stay in your device’s secure storage.",
                Icon::new(IconName::Key),
            ))
            .child(row(
                "Private locations",
                if prefs.private_points {
                    "Reverse geocoding includes private points. Manage in Advanced."
                } else {
                    "Reverse geocoding excludes private points. Manage in Advanced."
                },
                Icon::new(IconName::MapPin),
            ))
            .child(row(
                "Request history",
                "AI requests and estimated costs by run.",
                Button::new("request-history")
                    .inline_action()
                    .label("View history")
                    .on_click(cx.listener(|v, _, w, cx| v.navigate(Page::History, w, cx))),
            ))
    }

    pub(super) fn manage_connection(
        &self,
        id: &'static str,
        title: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::settings::controls::compact_row as row;
        let advanced = cx.new(|_| false);
        let advanced_focus = cx.focus_handle().tab_stop(true);
        let owner = cx.entity();
        let scroll = gpui_kit::ScrollHandle::new();
        let close = cx.focus_handle();
        let initial = close.clone();
        w.open_dialog(cx, move |dialog, w, cx| {
            owner.update(cx, |v, cx| {
                let state = v.controller.read(cx);
                let busy = state.busy || state.revoking;
                let dialog = sheet(dialog, "SETTINGS   /   CONNECTIONS", title).width(px(610. * text_scale(cx)));
                let Some(snapshot) = state.snapshot() else { return dialog };
                let prefs = &snapshot.preferences;
                let body = super::prompt::keyboard_scroll(div().id("connection-body").max_h((w.viewport_size().height - px(280.)).max(px(180.))).overflow_y_scroll(), &scroll);
                let footer = sheet_footer().child(Button::new("close-service").secondary_action().track_focus(&close).label("Close").on_click(|_, w, cx| w.close_dialog(cx)));
                let disabled = busy || crate::PREVIEW;
                let show_advanced=*advanced.read(cx);
                let toggle=advanced.clone();
                let enter_advanced=advanced.clone();
                let focused=advanced_focus.clone();
                let dialog=dialog.when(id=="manage-ai",|dialog|dialog.on_ok(move |_,w,cx|{
                    if focused.is_focused(w) {
                        enter_advanced.update(cx,|value,_|*value = !show_advanced);
                        w.refresh();
                        return false;
                    }
                    true
                }));
                let credential = |service: &'static str, name: &'static str| {
                    let check = Button::new("check-credential")
                        .inline_action()
                        .label("Check")
                        .disabled(disabled)
                        .on_click(cx.listener(move |v, _, _, cx| v.controller.update(cx, |c, cx| c.provider(service, false, None, cx))));
                    let status = if crate::PREVIEW { "Offline sample".into() } else {
                        state.error.as_ref().filter(|s| s.starts_with(&format!("{name} · ")))
                            .or_else(|| state.notice.as_ref().filter(|s| s.starts_with(&format!("{name} credential "))))
                            .cloned().unwrap_or_else(|| state.credential_status(service))
                    };
                    row("Saved credential", status.clone(), check).id("credential-state").test_support().role(gpui_kit::Role::Status).aria_label(status)
                };
                match id {
                    "manage-komoot" => dialog
                        .child(
                            body.child(
                                div()
                                    .pb(px(20.))
                                    .child(format!("Komoot account {} · Routesmith reads your planned routes, including private rides. Edits and deletions you approve apply to Komoot.", snapshot.account)),
                            )
                            .when(!crate::PREVIEW, |body| body.child(credential("komoot", "Komoot")))
                            .child(row("Switching accounts", "Each account keeps its own library and History. Switching turns off daily sync and automatic deletion.", div()))
                            .child(row(
                                "Disconnect",
                                "Remove this account’s session on this device.",
                                Button::new("sign-out").inline_action().label("Disconnect").disabled(busy).on_click(cx.listener(|v, _, window, cx| {
                                    v.prompt(
                                        Prompt {
                                            title: "Disconnect Komoot?",
                                            action: "Disconnect",
                                            danger: true,
                                        },
                                        "Remove the Komoot session, suspend daily sync and revoke automatic deletion. Local records and optional provider keys stay on this device. Remote tours stay unchanged.",
                                        [],
                                        window,
                                        cx,
                                        |v, [], cx| {
                                            v.controller.update(cx, Controller::disconnect);
                                            Ok(())
                                        },
                                    )
                                })),
                            )),
                        )
                        .footer(footer.child(Button::new("switch-account").main_action().label("Switch account").unavailable(busy || crate::PREVIEW).on_click(cx.listener(|v, _, window, cx| {
                            v.prompt(
                                Prompt {
                                    title: "Switch Komoot account",
                                    action: "Switch account",
                                    danger: false,
                                },
                                "Switching suspends daily sync and automatic deletion. Folders, tags and History stay with this account. Sign in again to return to its library.",
                                [("Email", String::new(), false), ("Password", String::new(), true)],
                                window,
                                cx,
                                |v, [email, password], cx| {
                                    if email.trim().is_empty() || password.is_empty() {
                                        return Err("Enter your email and password.".into());
                                    }
                                    v.controller.update(cx, |c, cx| c.connect(email.trim().into(), password, cx));
                                    Ok(())
                                },
                            )
                        })))),
                    "advanced" => dialog
                        .child(
                            body.child(div().pb(px(20.)).child("Changing map services or location sharing can pause daily sync."))
                                .child(v.advanced(cx))
                                .child(row("Library and History", snapshot.data.clone(), div()))
                                .child(row("Downloads", snapshot.cache.clone(), div())),
                        )
                        .footer(sheet_footer().justify_end().child(Button::new("done").main_action().track_focus(&close).label("Done").on_click(|_, w, cx| w.close_dialog(cx)))),
                    _ => {
                        let (service, name, label, detail) = if id == "manage-ai" {
                            ("ai", "AI", "API key", format!("Titles send route facts and place names to {} ({}). Charges may apply. Change provider in Advanced before entering its key.", prefs.ai, prefs.ai_models()))
                        } else {
                            (
                                "nextgis",
                                "NextGIS",
                                "Personal NextGIS link",
                                "Paste the full HTTPS link with the key from NextGIS ID → Software and services → Overpass API. If Overpass fails, NextGIS may receive approximate areas around private and public rides.".to_owned(),
                            )
                        };
                        let key_page = match service {
                            "ai" if prefs.ai.trim_end_matches('/') == "https://api.openai.com/v1" =>
                                Some(("Open OpenAI API keys", "https://platform.openai.com/api-keys")),
                            "nextgis" => Some(("Open NextGIS ID", "https://my.nextgis.com/software?tab=api-keys")),
                            _ => None,
                        };
                        dialog
                            .child(body.child(div().pb(px(20.)).child(detail.clone())
                                .when_some(key_page, |el, (label, url)| el.child(
                                    div().mt(px(8.)).child(Button::new("get-key").inline_action()
                                        .label(label).disabled(disabled)
                                        .on_click(move |_, _, cx| cx.open_url(url))))))
                            .when(id=="manage-ai",|el|el.child(row("Endpoint and models",format!("{} · {}",prefs.ai,prefs.ai_models()),
                                Button::new("ai-advanced").track_focus(&advanced_focus).inline_action().label(if show_advanced {"Hide advanced"}else{"Advanced"})
                                    .on_click(move |_,w,cx|{toggle.update(cx,|value,_|*value = !show_advanced);w.refresh();})))
                                .when(show_advanced,|el|el.child(row("AI provider","Each endpoint needs its own key.",
                                    Button::new("provider-endpoint").inline_action().label("Edit provider").disabled(busy).on_click(cx.listener(|v,_,w,cx|{
                                        let prefs=&v.controller.read(cx).snapshot().unwrap().preferences;
                                        v.prompt(Prompt{title:"AI provider",action:"Save settings",danger:false},"Use an HTTPS address without secrets. Each endpoint needs its own API key. Route facts and place names can reveal where you ride. Changes may pause daily sync. Requests can incur charges.",
                                            [("Service endpoint",prefs.ai.clone(),false),("Model",prefs.model.clone(),false)],w,cx,|v,[ai,model],cx|v.save_section(cx,|p|{p.ai=ai;p.model=model;}))
                                    }))))
                                    .child(row("Optional overrides","Title analyst and custom token rates.",v.pricing_button(busy,cx)))))
 .when(id=="manage-nextgis",|el|el.child(row("Optional service","Your personal link stays in the operating system’s secure storage.",div())))
.child(credential(service, name)).child(row(
                                "Remove credential",
                                "Remove only this service’s key and pause daily sync.",
                                Button::new(service).inline_action().label("Remove").disabled(disabled).on_click(cx.listener(move |v, _, window, cx| {
                                    v.prompt(
                                        Prompt {
                                            title: if service=="ai" {"Remove AI key?"}else{"Remove NextGIS key?"},
                                            action: "Remove",
                                            danger: true,
                                        },
                                        format!("Remove the {name} credential and pause daily sync. Other services, local records and remote tours stay unchanged."),
                                        [],
                                        window,
                                        cx,
                                        move |v, [], cx| {
                                            v.controller.update(cx, |c, cx| c.provider(service, true, None, cx));
                                            Ok(())
                                        },
                                    )
                                })),
                            )))
                            .footer(footer.child(Button::new(label).main_action().label(if service=="ai" {"Set API key"} else {"Connect NextGIS"}).unavailable(disabled).on_click(cx.listener(move |v, _, window, cx| {
                                v.prompt(
                                    Prompt {
                                        title: label,
                                        action: "Save credential",
                                        danger: false,
                                    },
                                    format!("{detail} Leave blank to keep the saved key. Changes pause daily sync."),
                                    [(label, String::new(), true)],
                                    window,
                                    cx,
                                    move |v, [key], cx| {
                                        if !key.trim().is_empty() {
                                            v.controller.update(cx, |c, cx| c.provider(service, true, Some(key), cx));
                                        }
                                        Ok(())
                                    },
                                )
                            }))))
                    }
                }
            })
        });
        w.focus(&initial, cx);
    }
}

impl Library {
    fn street_map_setting(off: bool, busy: bool, cx: &Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{Side, Sizable, switch::Switch};
        super::settings::controls::compact_row(
            "OpenStreetMap",
            "Shares the visible map area, including private rides. Offline maps take priority.",
            Switch::new("street-map-setting")
                .checked(!off)
                .disabled(busy)
                .accessibility_label("OpenStreetMap on interactive maps")
                .label(if off { "Off" } else { "On" })
                .label_side(Side::Left)
                .large()
                .on_change(cx.listener(|v, on: &bool, _, cx| {
                    v.controller.update(cx, |c, cx| {
                        c.save_preferences(|p| p.disable_online_map = !*on, cx)
                    });
                })),
        )
    }

    fn service_setup(&self, w: &mut Window, cx: &mut Context<Self>) {
        use super::settings::controls::compact_row as row;
        let controller = self.controller.clone();
        let Some(s) = controller.read(cx).snapshot() else {
            return;
        };
        let account = s.account.clone();
        self.notice(
            "SETTINGS   /   CONNECTIONS",
            "Choose your services",
            move |cx| {
                let state = controller.read(cx);
                let Some(s) = state.snapshot().filter(|s| s.account == account) else { return div() };
                let p = &s.preferences;
                let busy = state.busy || state.revoking;
                let configure = |id: &'static str, label: &'static str, title: &'static str| {
                    Button::new(id).inline_action().label(label).disabled(busy)
                        .on_click(cx.listener(move |v, _, w, cx| v.manage_connection(id, title, w, cx)))
                };
                let geocoder = !p.geocoder.is_empty();
                let provider = if p.ai.trim_end_matches('/') == "https://api.openai.com/v1" {
                    "OpenAI"
                } else { &p.ai };
                div()
                    .child(div().pb(px(16.)).child("Only Komoot is required. Other services are optional."))
                    .child(row("AI titles", format!(
                        "Use an API key to suggest titles with {}. {provider} receives route facts and place names. Charges may apply.", p.model),
                        configure("manage-ai", "Set up AI", "AI provider")))
                    .child(Self::street_map_setting(p.disable_online_map, busy, cx))
                    .child(row("NextGIS", if p.nextgis {
                        "Connected as a fallback for place searches."
                    } else {
                        "Back up place searches with a personal Overpass link. Approximate areas can include private rides."
                    }, configure("manage-nextgis", if p.nextgis { "Manage" } else { "Add link" }, "NextGIS")))
                    .child(row(if geocoder && p.geocoder != "https://nominatim.openstreetmap.org/reverse" { "Reverse geocoding" } else { "Nominatim" }, if geocoder {
                        "Reverse geocoding is on. Manage the destination and private point sharing in Advanced."
                    } else {
                        "Look up names using precise points on public rides. Manual reviews of up to five routes only. No key needed."
                    }, Button::new("setup-geocoder").inline_action().label(if geocoder { "Turn off" } else { "Enable" }).disabled(busy)
                        .on_click(cx.listener(move |v,_,_,cx| {
                            v.controller.update(cx, |c,cx| c.save_preferences(|p| {
                                p.geocoder = if geocoder { String::new() } else { "https://nominatim.openstreetmap.org/reverse".into() };
                                p.private_points = false;
                            },cx));
                        }))))
                    .child(row("Overpass and Wikidata", "Find features by area and verify names by ID. No keys needed.",
                        configure("advanced", "Advanced", "Advanced preferences")))
                    .when_some(state.error.clone(), |el, msg| el.child(prompt::feedback("setup-error", msg)))
                    .when_some(state.notice.clone().filter(|msg| msg.contains("credential")), |el, msg| el.child(msg))
            },
            |cx| sheet_footer().justify_end().child(
                Button::new("open-routes").main_action().label("Open library")
                    .on_click(cx.listener(|v,_,w,cx| {
                        w.close_dialog(cx);
                        if v.page != Page::Library { v.navigate(Page::Library,w,cx); }
                    }))),
            w,cx,
        );
    }
}
