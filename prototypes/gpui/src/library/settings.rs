//! Each form edits only its own fields. Saving projects that draft onto the
//! current preferences, preserving the other form and hidden service options.

mod advanced;
mod controls;

use super::Library;
use crate::theme::*;
use gpui_kit::{
    Context, Role, TestSupportExt,
    component::{
        Disableable, Selectable,
        button::{Button, ButtonVariants},
    },
    div,
    prelude::*,
    px, rgb,
};
use routesmith_application::{Home, Preferences, Snapshot};

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq)]
enum Fields {
    Browsing {
        view: String,
        imperial: bool,
        home: Option<Home>,
    },
    Automatic {
        titles: bool,
        descriptions: bool,
        stops: bool,
        automatic: bool,
        notifications: bool,
        time: String,
    },
}

impl Fields {
    fn saved(p: &Preferences, auto: bool) -> Self {
        if auto {
            Self::Automatic {
                titles: p.titles,
                descriptions: p.descriptions,
                stops: p.stops,
                automatic: p.automatic_updates,
                notifications: p.notifications,
                time: p.time.clone(),
            }
        } else {
            Self::Browsing {
                view: p.view.clone(),
                imperial: p.imperial,
                home: p.home.clone(),
            }
        }
    }

    fn apply(self, p: &mut Preferences) {
        match self {
            Self::Browsing {
                view,
                imperial,
                home,
            } => {
                (p.view, p.imperial, p.home) = (view, imperial, home);
            }
            Self::Automatic {
                titles,
                descriptions,
                stops,
                automatic,
                notifications,
                time,
            } => {
                p.automatic_updates = automatic;
                p.notifications = notifications;
                p.time = time;
                (p.titles, p.descriptions, p.stops) = (titles, descriptions, stops);
            }
        }
    }
}

struct Draft {
    account: String,
    base: Fields,
    edit: Fields,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Section {
    #[default]
    Library,
    Updates,
    Connections,
}

#[derive(Default)]
pub(super) struct Drafts {
    section: Section,
    browsing: Option<Draft>,
    automatic: Option<Draft>,
    last_saved: Option<Fields>,
}

impl Drafts {
    // Drop a committed draft even if the user left this page during the write.
    // Other sections keep their original baselines until saved or reverted.
    pub(super) fn reconcile(&mut self, snapshot: &Snapshot) {
        for auto in [false, true] {
            let slot = self.slot(auto);
            if let Some(draft) = slot {
                if draft.account != snapshot.account {
                    *slot = None;
                } else if draft.edit == Fields::saved(&snapshot.preferences, auto) {
                    self.last_saved = slot.take().map(|d| d.edit);
                }
            }
        }
    }

    fn slot(&mut self, auto: bool) -> &mut Option<Draft> {
        if auto {
            &mut self.automatic
        } else {
            &mut self.browsing
        }
    }

    fn get(&self, auto: bool, snapshot: &Snapshot) -> Option<&Draft> {
        let draft = if auto {
            &self.automatic
        } else {
            &self.browsing
        };
        draft.as_ref().filter(|d| d.account == snapshot.account)
    }
}

impl Library {
    fn edit_form(&mut self, edit: Fields, cx: &mut Context<Self>) {
        let service = self.controller.read(cx);
        let Some(snapshot) = service.snapshot() else {
            return;
        };
        let auto = matches!(edit, Fields::Automatic { .. });
        let base = Fields::saved(&snapshot.preferences, auto);
        if service.busy
            || self
                .drafts
                .get(auto, snapshot)
                .is_some_and(|d| d.base != base)
        {
            return;
        }
        self.drafts.last_saved = None;
        *self.drafts.slot(auto) = (edit != base).then(|| Draft {
            account: snapshot.account.clone(),
            base,
            edit,
        });
        cx.notify();
    }

    pub(super) fn form(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement {
        let auto = self.drafts.section == Section::Updates;
        let service = self.controller.read(cx);
        let mut page = div().flex_1().min_h_0().flex().flex_col();
        let Some(snapshot) = service.snapshot() else {
            return page;
        };
        let saved = Fields::saved(&snapshot.preferences, auto);
        let draft = self.drafts.get(auto, snapshot);
        let fields = draft.map_or(&saved, |d| &d.edit);
        let stale = draft.is_some_and(|d| d.base != saved);
        let disabled = service.busy || stale;
        let mut sections = div()
            .id("scope")
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap(px(6.));
        for (id, label, section) in [
            ("library-data", "Library & data", Section::Library),
            ("update-preferences", "Update preferences", Section::Updates),
            ("connections", "Connections", Section::Connections),
        ] {
            let active = self.drafts.section == section;
            sections = sections.child(
                Button::new(id)
                    .label(label)
                    .toggled(active)
                    .selected(active)
                    .disabled(service.busy)
                    .when(active, |b| b.bg(rgb(PINE)).text_color(rgb(0xffffff)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.drafts.section = section;
                        cx.notify();
                    })),
            );
        }
        page = page.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(14.))
                .min_h(px(72.))
                .py(px(8.))
                .border_b_1()
                .border_color(rgb(RULE))
                .when(compact, |bar| bar.child(self.drawer_button(cx)))
                .child(sections)
                .child(
                    div()
                        .id("account")
                        .test_support()
                        .flex_none()
                        .text_color(rgb(SLATE))
                        .child(format!("Account {}", snapshot.account)),
                ),
        );
        let content = div()
            .id(if auto { "update-form" } else { "settings-form" })
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        page.child(if self.drafts.section == Section::Connections {
            content.child(self.connections(cx))
        } else {
            content.child(fields.controls(self, snapshot, disabled, cx))
        })
    }

    pub(super) fn form_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        let auto = self.drafts.section == Section::Updates;
        let connections = self.drafts.section == Section::Connections;
        let service = self.controller.read(cx);
        let saved = service
            .snapshot()
            .map(|s| Fields::saved(&s.preferences, auto));
        let draft = service
            .snapshot()
            .filter(|_| !connections)
            .and_then(|s| self.drafts.get(auto, s));
        let dirty = draft.is_some();
        let stale = draft.is_some_and(|d| Some(&d.base) != saved.as_ref());
        let message = if let Some(error) = &service.error {
            error.as_str()
        } else if service.busy {
            "Updating library…"
        } else if stale {
            "These preferences changed. Revert to load the latest settings."
        } else if let Some(message) = &service.notice {
            message.as_str()
        } else if connections {
            "Manage each service independently."
        } else if dirty {
            "Unsaved changes"
        } else if saved.is_some() && self.drafts.last_saved == saved {
            if crate::PREVIEW {
                "Preferences saved for this preview."
            } else {
                "Preferences saved."
            }
        } else if auto {
            "Saving preferences won’t start a run."
        } else {
            "Browsing preferences leave your routes unchanged."
        };
        div()
            .flex_1()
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
                    .text_color(rgb(if stale || service.error.is_some() {
                        0x983925
                    } else {
                        SLATE
                    }))
                    .child(message.to_owned()),
            )
            .when(service.error.is_some(), |bar| {
                bar.child(
                    Button::new("retry")
                        .label("Refresh")
                        .disabled(service.busy)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.controller.update(cx, |state, cx| state.retry(cx));
                        })),
                )
            })
            .when(!connections, |bar| {
                bar.child(
                    Button::new("revert")
                        .ghost()
                        .label("Revert")
                        .disabled(service.busy || !dirty)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            *view.drafts.slot(auto) = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("save-settings")
                        .when(!auto || dirty, |b| b.primary())
                        .label(if service.busy && dirty {
                            "Saving…"
                        } else {
                            "Save changes"
                        })
                        .h(px(48.))
                        .min_w(px(171.))
                        .rounded(px(12.))
                        .disabled(service.busy || !dirty || stale)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.controller.update(cx, |state, cx| {
                                let Some(snapshot) = state.snapshot() else {
                                    return;
                                };
                                let Some(draft) = view.drafts.get(auto, snapshot) else {
                                    return;
                                };
                                if draft.base == Fields::saved(&snapshot.preferences, auto) {
                                    state.save_preferences(|p| draft.edit.clone().apply(p), cx);
                                }
                            });
                        })),
                )
            })
    }
}
