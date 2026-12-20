use super::*;
use crate::controller::Intent;
use gpui_kit::component::Selectable;
use gpui_kit::component::checkbox::Checkbox;
use routesmith_application::Run;
use std::collections::{BTreeSet, HashSet};

#[derive(Default)]
pub(super) struct RestoreSelection {
    run: String,
    version: String,
    skip_ids: BTreeSet<String>,
    skip_fields: BTreeSet<String>,
    archive: bool,
}

impl RestoreSelection {
    fn matches(&self, s: &routesmith_application::Snapshot, r: &Run) -> bool {
        self.run == r.id && self.version == s.version
    }
    fn candidates(
        s: &routesmith_application::Snapshot,
        r: &Run,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        let tracks: HashSet<_> = s
            .inventory
            .routes
            .iter()
            .filter(|r| r.segments.iter().any(|segment| segment.len() >= 2))
            .map(|r| &r.id)
            .collect();
        r.changes
            .iter()
            .filter(|c| {
                tracks.contains(&c.id)
                    && c.field != "deletion"
                    && if r.status == "paused" {
                        c.status == "prepared"
                    } else {
                        c.restorable
                    }
            })
            .map(|c| (c.id.clone(), c.field.clone()))
            .unzip()
    }
    fn selected(
        &self,
        s: &routesmith_application::Snapshot,
        r: &Run,
    ) -> (Vec<String>, Vec<String>, bool) {
        let (mut ids, mut fields) = Self::candidates(s, r);
        if self.matches(s, r) {
            ids.retain(|id| !self.skip_ids.contains(id));
            fields.retain(|field| !self.skip_fields.contains(field));
        }
        ids.retain(|id| {
            r.changes.iter().any(|c| {
                c.id == *id
                    && fields.contains(&c.field)
                    && if r.status == "paused" {
                        c.status == "prepared"
                    } else {
                        c.restorable
                    }
            })
        });
        let needs_archive = ids.iter().any(|id| {
            s.organization
                .assignments
                .get(id)
                .is_some_and(|a| a.archived)
        }) && !(self.matches(s, r) && self.archive);
        (
            ids.into_iter().collect(),
            fields.into_iter().collect(),
            needs_archive,
        )
    }
}

pub(super) fn pending(run: &Run) -> bool {
    matches!(run.status.as_str(), "unresolved" | "paused")
}

fn counts(run: &Run) -> String {
    format!(
        "{} checked · {} updated · {} deleted",
        run.checked, run.updated, run.deleted
    )
}

impl Library {
    fn selected_run<'a>(&self, runs: &'a [Run]) -> Option<&'a Run> {
        runs.iter()
            .find(|r| self.ops.history_id.as_ref() == Some(&r.id))
            .or_else(|| runs.iter().find(|r| pending(r)))
            .or_else(|| runs.first())
    }

    pub(super) fn history(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement {
        let mut page = div().flex_1().min_h_0().flex().flex_col();
        let Some(snapshot) = self.controller.read(cx).snapshot() else {
            return page;
        };
        page = page.child(
            div()
                .flex_none()
                .h(px(72.))
                .flex()
                .items_center()
                .gap(px(14.))
                .border_b_1()
                .border_color(rgb(RULE))
                .when(compact, |bar| bar.child(self.drawer_button(cx)))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Recent runs · {}", snapshot.history.len())),
                )
                .child(
                    div()
                        .text_color(rgb(SLATE))
                        .child(format!("Account {}", snapshot.account)),
                ),
        );
        let Some(run) = self.selected_run(&snapshot.history) else {
            return page.child(
                div()
                    .pt(px(32.))
                    .child("Select routes and choose Update to see your first run here."),
            );
        };
        let mut runs = div()
            .id("runs")
            .w(text_units(290.))
            .flex_none()
            .pr(px(16.))
            .overflow_y_scroll();
        for r in &snapshot.history {
            let active = r.id == run.id;
            let id = r.id.clone();
            runs = runs.child(
                Button::new(format!("run-{id}"))
                    .ghost()
                    .w_full()
                    .h(text_units(86.))
                    .toggled(active)
                    .selected(active)
                    .justify_start()
                    .accessibility_label(format!("{} · {} · {}", r.source, r.status, id))
                    .when(active, |b| {
                        b.bg(rgb(TINT)).track_focus(&self.ops.history_focus)
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .text_color(rgb(INK))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{} · {}", r.source, r.status)),
                            )
                            .child(
                                div()
                                    .text_size(text_units(13.))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(rgb(SLATE))
                                    .child(counts(r)),
                            )
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(text_units(11.))
                                    .text_color(rgb(SLATE))
                                    .child(format!("Run {:.8}", r.id)),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, window, cx| {
                        window.focus(&v.ops.history_focus, cx);
                        v.ops.history_id = Some(id.clone());
                        cx.notify();
                    })),
            );
        }
        let mut detail = div()
            .id(format!("run-details-{}", run.id))
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .pl(px(28.))
            .border_l_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .text_size(text_units(26.))
                    .font_weight(FontWeight::BOLD)
                    .child(run.source.clone()),
            )
            .child(
                div()
                    .id("run-id")
                    .test_support()
                    .role(gpui_kit::Role::Label)
                    .aria_label(run.id.clone())
                    .mt(px(6.))
                    .text_color(rgb(SLATE))
                    .child(format!("Run {}", run.id)),
            )
            .when_some(run.parent.as_ref(), |el, parent| {
                let parent = parent.clone();
                el.child(
                    Button::new("source-run")
                        .ghost()
                        .justify_start()
                        .px_0()
                        .text_color(rgb(MOSS))
                        .label(format!("Restored from {parent}"))
                        .on_click(cx.listener(move |v, _, window, cx| {
                            window.focus(&v.ops.history_focus, cx);
                            v.ops.history_id = Some(parent.clone());
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .my(px(14.))
                    .font_weight(FontWeight::BOLD)
                    .child(counts(run)),
            )
            .when(
                !run.message.is_empty()
                    && (run.status != "completed"
                        || run.changes.is_empty()
                        || run.changes.iter().any(|c| c.status != "applied")),
                |el| el.child(div().mb(px(14.)).child(run.message.clone())),
            );
        let cost = run
            .cost
            .map_or_else(|| "unknown".into(), |v| format!("USD {v:.4}"));
        detail=detail.child(format!("{} archived · {} pairs · {} proposed · {} deferred · {} requests · {} input / {} output tokens · Cost {cost}",run.archived,run.pairs,run.proposed,run.deferred,run.requests,run.input_tokens,run.output_tokens));
        for (reason, ids) in &run.gaps {
            detail = detail.child(format!("{reason} · {}", ids.join(", ")))
        }
        if run.status != "unresolved" {
            let (ids, fields) = RestoreSelection::candidates(snapshot, run);
            let selection = &self.ops.restore_selection;
            let active = selection.matches(snapshot, run);
            let archived = ids.iter().any(|id| {
                snapshot
                    .organization
                    .assignments
                    .get(id)
                    .is_some_and(|a| a.archived)
            });
            if !ids.is_empty() {
                detail=detail.child(div().mt(px(12.)).child("Restore selected routes and fields · Changed values and conflicting titles are skipped. Deleted routes cannot be restored."));
            }
            for (group, items) in [
                ("Field", fields),
                ("Route", ids),
                (
                    "Archive",
                    if archived {
                        BTreeSet::from(["Allow selected archived routes".into()])
                    } else {
                        BTreeSet::new()
                    },
                ),
            ] {
                for item in items {
                    let checked = match group {
                        "Route" => !active || !selection.skip_ids.contains(&item),
                        "Field" => !active || !selection.skip_fields.contains(&item),
                        _ => active && selection.archive,
                    };
                    let (id, version) = (run.id.clone(), snapshot.version.clone());
                    let label = format!("{group} · {item}");
                    detail = detail.child(
                        div().py(px(4.)).child(
                            Checkbox::new(label.clone())
                                .label(label)
                                .checked(checked)
                                .on_change(cx.listener(move |v, checked: &bool, _, cx| {
                                    let choice = &mut v.ops.restore_selection;
                                    if choice.run != id || choice.version != version {
                                        *choice = RestoreSelection {
                                            run: id.clone(),
                                            version: version.clone(),
                                            ..Default::default()
                                        };
                                    }
                                    if group == "Archive" {
                                        choice.archive = *checked;
                                    } else {
                                        let skipped = if group == "Route" {
                                            &mut choice.skip_ids
                                        } else {
                                            &mut choice.skip_fields
                                        };
                                        if *checked {
                                            skipped.remove(&item);
                                        } else {
                                            skipped.insert(item.clone());
                                        }
                                        choice.archive = false;
                                    }
                                    cx.notify();
                                })),
                        ),
                    );
                }
            }
        }
        for change in &run.changes {
            detail = detail.child(
                div()
                    .py(px(16.))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} · Route {}", change.title, change.id)),
                    )
                    .child(
                        div()
                            .my(px(8.))
                            .text_color(rgb(SLATE))
                            .child(format!("{} · {}", change.field, change.status)),
                    )
                    .child(div().child(format!("Before · {}", change.before)))
                    .child(div().child(format!("After · {}", change.after))),
            );
        }
        page.child(
            div()
                .flex_1()
                .min_h_0()
                .py(px(20.))
                .flex()
                .child(runs)
                .child(detail),
        )
    }

    pub(super) fn history_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let mut bar = div().flex_1().flex().items_center().gap(px(12.));
        let Some(snapshot) = service.snapshot() else {
            return bar;
        };
        let selected = self.selected_run(&snapshot.history);
        let mut message = "No edits available to restore.".to_string();
        if let Some(run) = selected {
            if run.status == "unresolved" {
                let id = run.id.clone();
                message = "Checking status never submits the changes again.".into();
                bar = bar.child(
                    Button::new("check-status")
                        .label("Check status")
                        .primary()
                        .h(px(44.))
                        .disabled(service.busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.controller.update(cx, |c, cx| c.resolve(&id, false, cx));
                        })),
                );
            } else {
                let resume = run.status == "paused";
                if resume {
                    let id = run.id.clone();
                    bar = bar.child(
                        Button::new("end-remaining")
                            .label("End remaining work…")
                            .disabled(service.busy)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                let id = id.clone();
                                v.prompt(
                                    Prompt {
                                        title: "End remaining work?",
                                        action: "End remaining work",
                                        danger: true,
                                    },
                                    "Keep verified changes and abandon unsent restore steps.",
                                    [],
                                    w,
                                    cx,
                                    move |v, [], cx| {
                                        v.controller.update(cx, |c, cx| c.resolve(&id, true, cx));
                                        Ok(())
                                    },
                                );
                            })),
                    );
                }
                let (ids, fields, needs_archive) =
                    self.ops.restore_selection.selected(snapshot, run);
                if !ids.is_empty() && !fields.is_empty() {
                    let intent = Intent::Restore {
                        run: run.id.clone(),
                        ids,
                        fields,
                    };
                    message = if needs_archive {
                        "Allow selected archived routes first."
                    } else {
                        "Preview selected edits from this run."
                    }
                    .into();
                    bar = bar.child(
                        self.preview_button(
                            "restore",
                            if resume {
                                "Resume restore…"
                            } else {
                                "Preview restore…"
                            },
                            intent,
                            &self.ops.restore,
                            cx,
                        )
                        .primary()
                        .h(px(44.))
                        .disabled(
                            service.busy
                                || needs_archive
                                || snapshot
                                    .history
                                    .iter()
                                    .any(|r| r.id != run.id && pending(r)),
                        ),
                    );
                }
            }
        }
        if service.busy {
            message = "Checking the library…".into();
        }
        if let Some(error) = &service.error {
            message.clone_from(error);
        }
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .id("status")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .aria_label(message.clone())
                    .flex_1()
                    .text_color(rgb(if service.error.is_some() {
                        0x983925
                    } else {
                        SLATE
                    }))
                    .child(message),
            )
            .child(bar.flex_none())
    }
}
