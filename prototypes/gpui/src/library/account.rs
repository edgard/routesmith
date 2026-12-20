use super::*;

pub(super) struct Login {
    email: Entity<InputState>,
    password: Entity<InputState>,
}

impl Login {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Library>) -> Self {
        Self {
            email: cx.new(|cx| InputState::new(window, cx).placeholder("Email")),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("Password")
            }),
        }
    }

    fn take(&mut self, window: &mut Window, cx: &mut Context<Library>) -> (String, String) {
        let email = self.email.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value().to_string();
        // Drop the input's undo history along with the credential.
        *self = Self::new(window, cx);
        (email, password)
    }
}

impl Library {
    pub(super) fn welcome(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy;
        let error = state.error.clone();
        let enabled = state.signed_out();
        div().size_full().flex().flex_col().bg(rgb(PAPER)).text_color(rgb(INK)).font_family(SANS)
            .track_focus(&self.root)
            .child(self.header(width, width >= 1440., text_scale(cx), 40., "Routesmith".into(), "Your planned rides, in one library.".into()))
            .child(div().id("welcome").flex_1().min_h_0().overflow_y_scroll().p(px(32.))
              .child(div().max_w(px(560.)).flex().flex_col().gap(px(14.))
                .child(div().font_weight(FontWeight::BOLD).text_size(text_units(24.)).child("Connect Komoot"))
                .child(if crate::PREVIEW {"Offline sample only. Use dummy data here."}else{"Load your owned planned tours. Sign-in reads your library without editing rides or starting paid analysis. Other tools can still change Komoot independently."})
                .child(Input::new(&self.account.email).id("email").aria_label("Komoot email").disabled(busy || !enabled))
                .child(Input::new(&self.account.password).id("password").aria_label("Komoot password").disabled(busy || !enabled))
                .when_some(error, |el,msg|el.child(div().id("login-error").role(gpui_kit::Role::Alert).text_color(rgb(0x983925)).child(msg)))
                .child(Button::new("sign-in").primary().disabled(busy)
                    .label(if busy { "Opening…" } else if enabled { "Connect Komoot" } else { "Retry" })
                    .on_click(cx.listener(|v,_,window,cx| {
                        if v.controller.read(cx).signed_out() {
                            let (email,password)=v.account.take(window,cx);
                            v.controller.update(cx,|c,cx| c.connect(email,password,cx));
                        } else { v.controller.update(cx, Controller::retry); }
                    })))))
    }
}

impl Library {
    pub(super) fn connections(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy || state.revoking;
        let snapshot = state.snapshot().unwrap();
        let prefs = &snapshot.preferences;
        let buttons=div().flex().flex_wrap().gap(px(8.))
            .child(Button::new("switch-account").label("Switch account…").disabled(busy || crate::PREVIEW)
              .on_click(cx.listener(|v,_,window,cx| v.prompt(Prompt{title:"Switch Komoot account",action:"Switch account",danger:false},"A different account suspends daily sync and automatic deletion. Local records stay with each account.",[("Email",String::new(),false),("Password",String::new(),true)],window,cx,
                 |v,[email,password],cx|{
                    if email.trim().is_empty()||password.is_empty(){return Err("Enter your email and password.".into());}
                    v.controller.update(cx,|c,cx|c.connect(email.trim().into(),password,cx));Ok(())
                 }))))
            .child(Button::new("sign-out").label("Sign out…").disabled(busy)
              .on_click(cx.listener(|v,_,window,cx|v.prompt(Prompt{title:"Sign out of Komoot?",action:"Sign out",danger:true},"Remove the Komoot session, suspend daily sync and revoke automatic deletion. Local records and optional provider keys stay on this Mac. Remote tours stay unchanged.",[],window,cx,
                |v,[],cx|{v.controller.update(cx,Controller::disconnect);Ok(())}))));
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .py(px(20.))
            .when(!crate::PREVIEW, |section| {
                section
                    .child(format!(
                        "Komoot account {} · Your own planned routes, including private rides.",
                        snapshot.account
                    ))
                    .child(
                        Button::new("request-history")
                            .label("Request history")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.navigate(Page::History, window, cx)
                            })),
                    )
            })
            .child(buttons);
        for (service, name, label, detail) in [
            (
                "ai",
                "AI",
                "API key",
                format!(
                    "{} · {} · Optional analysis can send route information, including place names, and incur charges.",
                    prefs.ai, prefs.model
                ),
            ),
            (
                "nextgis",
                "NextGIS",
                "Personal NextGIS link",
                format!(
                    "{} · When the primary map service fails, NextGIS can receive approximate areas, including private routes. Saving a link authorizes sharing. Removing it withdraws consent.",
                    if prefs.nextgis { "Enabled" } else { "Off" }
                ),
            ),
        ] {
            let disabled = busy || crate::PREVIEW;
            let status = state
                .notice
                .as_deref()
                .and_then(|message| {
                    message
                        .strip_prefix(name)
                        .and_then(|s| s.strip_prefix(" credential "))
                })
                .unwrap_or(if crate::PREVIEW {
                    "Offline sample"
                } else {
                    "Credential not checked"
                });
            content=content.child(div().font_weight(FontWeight::BOLD).child(format!("{name} · {status}"))).child(detail.clone())
             .child(div().flex().flex_wrap().gap(px(8.))
               .child(Button::new(("status",if service=="ai"{0usize}else{1})).label(format!("Check {name}")).disabled(disabled)
                  .on_click(cx.listener(move |v,_,_,cx|v.controller.update(cx,|c,cx|c.provider(service,false,None,cx)))))
               .child(Button::new(label).label(format!("Set {name}…")).disabled(disabled)
                  .on_click(cx.listener(move |v,_,window,cx|v.prompt(Prompt{title:label,action:"Save credential",danger:false},format!("{detail} Blank leaves the saved credential unchanged. Changing credentials pauses daily sync."),[(label,String::new(),true)],window,cx,
                      move |v,[key],cx|{if !key.trim().is_empty(){v.controller.update(cx,|c,cx|c.provider(service,true,Some(key),cx));} Ok(())}))))
               .child(Button::new(service).label(format!("Remove {name}…")).disabled(disabled)
                  .on_click(cx.listener(move |v,_,window,cx|v.prompt(Prompt{title:"Remove credential?",action:"Remove",danger:true},format!("Remove the {name} credential and pause daily sync. Other services, local records and remote tours stay unchanged."),[],window,cx,
                      move |v,[],cx|{v.controller.update(cx,|c,cx|c.provider(service,true,None,cx));Ok(())})))));
        }
        content.child(self.advanced(cx))
    }
}
