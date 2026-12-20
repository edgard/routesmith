//! Each form edits only its own fields. Saving projects that draft onto the
//! current preferences, preserving the other form and hidden service options.

mod advanced;
mod controls;

use super::Library;
use crate::theme::*;
use gpui_kit::{
    Context, FontWeight, Role, TestSupportExt,
    component::{
        Disableable,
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
    },
}

impl Fields {
    fn saved(p: &Preferences, auto: bool) -> Self {
        if auto {
            Self::Automatic {
                titles: p.titles,
                descriptions: p.descriptions,
                stops: p.stops,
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
            } => {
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

#[derive(Default)]
pub(super) struct Drafts {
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

    pub(super) fn form(&self, auto: bool, compact: bool, cx: &Context<Self>) -> impl IntoElement {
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
        let scope = if auto {
            "All active routes · Library filters and selections don’t apply"
        } else {
            "Library & data"
        };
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
                .child(
                    div()
                        .id("scope")
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::BOLD)
                        .child(scope),
                )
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
            .id(if auto {
                "full-auto-form"
            } else {
                "settings-form"
            })
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        page.child(
            content
                .child(fields.controls(self, snapshot, disabled, cx))
                .when(!auto, |el| el.child(self.connections(cx))),
        )
    }

    pub(super) fn form_actions(&self, auto: bool, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let saved = service
            .snapshot()
            .map(|s| Fields::saved(&s.preferences, auto));
        let draft = service.snapshot().and_then(|s| self.drafts.get(auto, s));
        let dirty = draft.is_some();
        let stale = draft.is_some_and(|d| Some(&d.base) != saved.as_ref());
        let can_run = service.snapshot().is_some_and(|s| {
            let p = &s.preferences;
            p.titles || p.descriptions || p.stops || service.deletion_enabled()
        });
        let result = service
            .snapshot()
            .and_then(|s| {
                s.history
                    .iter()
                    .find(|r| Some(&r.id) == service.last_run.as_ref() && r.source == "Full Auto")
            })
            .map(|r| {
                format!(
                    "Full Auto {} · {} updated · {} deleted",
                    r.status, r.updated, r.deleted
                )
            });
        let message = if let Some(error) = &service.error {
            error.as_str()
        } else if service.busy {
            "Updating library…"
        } else if stale {
            "These preferences changed. Revert to load the latest settings."
        } else if let Some(message) = &service.notice {
            message.as_str()
        } else if dirty {
            "Unsaved changes"
        } else if auto && let Some(result) = &result {
            result.as_str()
        } else if auto && !can_run {
            "All automatic changes are off."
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
            .when(auto, |bar| {
                bar.child(
                    self.preview_button(
                        "auto-run",
                        "Preview run…",
                        crate::controller::Intent::Auto,
                        &self.ops.auto,
                        cx,
                    )
                    .when(!dirty, |b| b.primary())
                    .h(px(48.))
                    .disabled(dirty || !can_run || service.busy || service.revoking),
                )
            })
            .child(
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
                    .label("Save changes")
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
    }
}
