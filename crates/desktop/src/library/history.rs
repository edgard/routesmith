use super::*;
use crate::controller::Intent;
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
    fn candidates<'a>(
        s: &'a routesmith_application::Snapshot,
        r: &'a Run,
    ) -> impl Iterator<Item = (&'a String, &'a String)> {
        let tracks: HashSet<_> = s
            .inventory
            .routes
            .iter()
            .filter(|r| r.segments.iter().any(|segment| segment.len() >= 2))
            .map(|r| &r.id)
            .collect();
        r.changes
            .iter()
            .filter(move |c| {
                tracks.contains(&c.id)
                    && c.field != "deletion"
                    && if r.status == "paused" {
                        c.status == "prepared"
                    } else {
                        c.restorable
                    }
            })
            .map(|c| (&c.id, &c.field))
    }
    fn selected(
        &self,
        s: &routesmith_application::Snapshot,
        r: &Run,
    ) -> (Vec<String>, Vec<String>, bool, usize) {
        let active = self.matches(s, r);
        let mut ids = BTreeSet::new();
        let mut fields = BTreeSet::new();
        let mut count = 0;
        for (id, field) in Self::candidates(s, r) {
            if active && (self.skip_ids.contains(id) || self.skip_fields.contains(field)) {
                continue;
            }
            ids.insert(id.clone());
            fields.insert(field.clone());
            count += 1;
        }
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
            count,
        )
    }
}

pub(super) fn pending(run: &Run) -> bool {
    matches!(run.status.as_str(), "unresolved" | "paused")
}

fn run_title(run: &Run) -> String {
    if run.at > 0
        && let Some(time) = run.local_time()
    {
        return format!("{} · {}", time.format("%d %b %Y at %H:%M"), run.source);
    }
    format!("{} · Run {:.8}", run.source, run.id)
}

pub(super) fn estimated_cost(run: &Run) -> String {
    match run.cost {
        Some(cost) => format!("${cost:.4}"),
        None if run.missing_rates => match run.partial_cost {
            Some(amount) => format!("Rates missing · ${amount:.4} partial"),
            None => "Unavailable · rates missing".into(),
        },
        None if run.partial_cost.is_some() => {
            format!("Unavailable · ${:.4} partial", run.partial_cost.unwrap())
        }
        None if run.uncertain_request => "Unavailable".into(),
        None if run.requests == 0 && run.input_tokens == 0 && run.output_tokens == 0 => {
            "$0.0000".into()
        }
        None => "Unavailable".into(),
    }
}

fn field_status<'a>(run: &Run, status: &'a str) -> &'a str {
    match (run.source.as_str(), status) {
        ("Review", "prepared") => "not sent",
        ("Review", "skipped") => "skipped · not sent",
        ("Review", "pending" | "unresolved") => "needs verification",
        (_, "applied") if run.parent.is_some() => "restored",
        _ => status,
    }
}

fn restoration(run: &Run) -> Option<(usize, usize)> {
    if run.parent.is_some() {
        return None;
    }
    let mut verified = 0;
    let mut restored = 0;
    for row in &run.changes {
        if matches!(row.field.as_str(), "title" | "description" | "stops")
            && matches!(row.status.as_str(), "applied" | "restored")
        {
            verified += 1;
            restored += usize::from(row.status == "restored");
        }
    }
    (restored > 0).then_some((restored, verified))
}

fn outcome(run: &Run) -> &'static str {
    match run.status.as_str() {
        "unresolved" if run.parent.is_some() => "Check the last restore",
        "unresolved" => "Changes need verification",
        "paused" => "Restore paused",
        "active" => "Analysis in progress",
        "interrupted" => "Analysis interrupted",
        "unknown" => "Analysis status unknown",
        "failed" => "Run failed",
        "stopped" if run.deleted > 0 => "Stopped after deletion",
        "stopped" if run.parent.is_some() || run.source == "Restore" => "Remaining work ended",
        "stopped" => "Run stopped",
        "unchanged" | "completed" if run.parent.is_some() && run.updated > 0 => "Restored changes",
        "completed" if let Some((restored, verified)) = restoration(run) => {
            if restored == verified {
                "Edits restored"
            } else {
                "Partially restored"
            }
        }
        "completed" if run.deleted > 0 && run.updated > 0 => "Edits and deletion verified",
        "completed" if run.deleted > 0 => "Duplicate removed",
        "completed" if run.updated > 0 => "Changes verified",
        "completed" if run.proposed > 0 => "Suggestions prepared",
        "completed" | "unchanged" if run.deferred > 0 => "Some fields were skipped",
        "completed" | "unchanged" => "No edits due",
        _ => "Run details",
    }
}

fn badge(run: &Run) -> gpui_kit::Div {
    let (icon, label, color) = match run.status.as_str() {
        "completed" if run.parent.is_some() && run.updated > 0 => {
            (IconName::CircleCheck, "Restored", MOSS)
        }
        "completed" if run.updated + run.deleted > 0 => (IconName::CircleCheck, "Verified", MOSS),
        "unchanged" | "completed" => (IconName::CircleCheck, "Checked", SLATE),
        "unresolved" => (IconName::TriangleAlert, "Unverified", RISK),
        _ => (IconName::TriangleAlert, run.status.as_str(), RISK),
    };
    div()
        .flex()
        .gap(px(6.))
        .items_center()
        .text_color(rgb(color))
        .child(Icon::new(icon).with_size(px(16.)))
        .child(label.to_owned())
}

fn counts(run: &Run) -> String {
    format!(
        "{} checked · {} updated · {} deleted",
        run.checked, run.updated, run.deleted
    )
}

fn gap_lines(
    snapshot: &routesmith_application::Snapshot,
    run: &Run,
    prefix: &str,
) -> Vec<impl IntoElement> {
    let mut lines = Vec::new();
    if !run.gaps.is_empty() {
        let names: std::collections::HashMap<_, _> = snapshot
            .inventory
            .routes
            .iter()
            .map(|r| (&r.id, &r.title))
            .collect();
        for (id, reasons) in &run.gaps {
            let name = names
                .get(id)
                .map_or_else(|| format!("Route {id}"), |title| format!("{title} · {id}"));
            let text = reasons.join("\n");
            lines.push(
                style::detail_line(name.clone(), text.clone())
                    .id(format!("{prefix}-reasons-{id}"))
                    .test_support()
                    .role(gpui_kit::Role::Label)
                    .aria_label(format!("{name} · {text}")),
            );
        }
    }
    lines
}

impl Library {
    fn selected_run<'a>(&self, runs: &'a [Run]) -> Option<&'a Run> {
        runs.iter()
            .find(|r| self.ops.history_id.as_ref() == Some(&r.id))
            .or_else(|| runs.iter().find(|r| pending(r)))
            .or_else(|| runs.first())
    }

    pub(super) fn history(&self, cx: &Context<Self>) -> impl IntoElement {
        let page = div().flex_1().min_h_0().flex().flex_col();
        let Some(snapshot) = self.controller.read(cx).snapshot() else {
            return page;
        };
        let Some(run) = self.selected_run(&snapshot.history) else {
            return page
                .child(
                    div()
                        .pt(px(32.))
                        .text_size(text_units(19.))
                        .font_weight(FontWeight::BOLD)
                        .child("No runs yet"),
                )
                .child(
                    div()
                        .pt(px(8.))
                        .text_color(rgb(SLATE))
                        .child("Select routes and choose Update to see your first run here."),
                );
        };
        let latest = snapshot.history[0].id == run.id;
        let selection = &self.ops.restore_selection;
        let expanded = selection.matches(snapshot, run);
        let restorable = !pending(run)
            && !run.changes.is_empty()
            && RestoreSelection::candidates(snapshot, run).next().is_some();
        let pairs = self.review.pair_count();
        let (run_id, version) = (run.id.clone(), snapshot.version.clone());
        let id = run.id.clone();
        let stats = [
            ("Checked", run.checked.to_string()),
            ("Updated", run.updated.to_string()),
            ("Deleted", run.deleted.to_string()),
            (
                "AI requests",
                if run.uncertain_request {
                    format!("{} confirmed · 1 possible", run.requests)
                } else {
                    run.requests.to_string()
                },
            ),
            ("Estimated cost", estimated_cost(run)),
        ];
        let metrics = format!(
            "{} archived · {} · {} proposed · {} deferred",
            run.archived,
            counted(run.pairs as u64, "pair"),
            run.proposed,
            run.deferred
        );
        let mut tokens = format!(
            "{} · {}",
            counted(run.input_tokens, "input token"),
            counted(run.output_tokens, "output token")
        );
        if run.missing_rates {
            tokens.push_str("\nThis run lacked AI prices. For future estimates, set input and output rates in Connections → AI → Advanced → Analyst and pricing.");
        }
        let account = snapshot.account.clone();
        let source = snapshot.clone();
        let detail_id = id.clone();
        let section = |label: &'static str| {
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(text_units(19.))
                .child(label)
        };
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .min_h(px(68.))
            .child(section(outcome(run)))
            .child(
                Button::new(format!("run-{id}"))
                    .inline_action()
                    .label("Run details")
                    .accessibility_label(format!(
                        "Run details · {} · {} · {}",
                        run.source, run.status, id
                    ))
                    .track_focus(&self.ops.history_focus)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        let source = source.clone();
                        let key = detail_id.clone();
                        let info = format!("Account {account} · Run {id}");
                        let metrics = metrics.clone();
                        let tokens = tokens.clone();
                        v.notice(
                            "HISTORY",
                            "Run details",
                            move |_| {
                                let mut body = div().child(metrics.clone()).child(tokens.clone());
                                if let Some(run) = source.history.iter().find(|r| r.id == key) {
                                    body = body.children(gap_lines(&source, run, "detail"));
                                    for change in &run.changes {
                                        body = body.child(style::detail_line(
                                            format!(
                                                "{} · {} · {}",
                                                change.title,
                                                change.field,
                                                field_status(run, &change.status)
                                            ),
                                            format!(
                                                "Before · {}\nAfter · {}",
                                                change.before, change.after
                                            ),
                                        ));
                                    }
                                }
                                body.child(style::detail_line("Record", info.clone()))
                            },
                            |_| {
                                sheet_footer().justify_end().child(
                                    Button::new("done")
                                        .secondary_action()
                                        .label("Close")
                                        .on_click(|_, w, cx| w.close_dialog(cx)),
                                )
                            },
                            w,
                            cx,
                        )
                    })),
            );
        let summary = div()
            .flex()
            .items_center()
            .min_h(px(96.))
            .border_y_1()
            .border_color(rgb(RULE))
            .children(stats.into_iter().map(|(label, value)| {
                div()
                    .flex_1()
                    .child(
                        div()
                            .text_size(text_units(13.))
                            .text_color(rgb(SLATE))
                            .child(label),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(text_units(26.))
                            .child(value),
                    )
            }));
        let fields = field_counts(run);
        let batch = run.updated > 1 && !fields.is_empty();
        let activity = if batch {
            format!(
                "{fields} across {} routes · {} deferred",
                run.updated, run.deferred
            )
        } else {
            format!("{} · {} deferred", counts(run), run.deferred)
        };
        let mut detail = div()
            .id(format!("run-details-{}", run.id))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(heading)
            .child(summary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .min_h(px(80.))
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(text_units(16.))
                                    .child(run_title(run)),
                            )
                            .child(
                                div()
                                    .id("run-id")
                                    .test_support()
                                    .role(gpui_kit::Role::Label)
                                    .aria_label(run.id.clone())
                                    .mt(px(6.))
                                    .text_color(rgb(SLATE))
                                    .child(activity),
                            ),
                    )
                    .child(badge(run))
                    .when(!pending(run) && !run.changes.is_empty(), |el| {
                        el.child(
                            Button::new("show-changes")
                                .inline_action()
                                .label(if expanded {
                                    "Hide changes"
                                } else if restorable {
                                    "Choose what to restore"
                                } else {
                                    "View changes"
                                })
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.ops.restore_selection = if expanded {
                                        Default::default()
                                    } else {
                                        RestoreSelection {
                                            run: run_id.clone(),
                                            version: version.clone(),
                                            ..Default::default()
                                        }
                                    };
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when_some(
                run.parent
                    .as_ref()
                    .and_then(|id| snapshot.history.iter().find(|r| &r.id == id)),
                |el, original| {
                    let parent = original.id.clone();
                    let remaining = RestoreSelection::candidates(snapshot, original).count();
                    el.child(
                        Button::new("source-run")
                            .ghost()
                            .justify_start()
                            .px_0()
                            .text_color(rgb(MOSS))
                            .label(format!(
                                "Original run · {} · {remaining} remaining",
                                run_title(original)
                            ))
                            .on_click(cx.listener(move |v, _, window, cx| {
                                window.focus(&v.ops.history_focus, cx);
                                v.ops.restore_selection = Default::default();
                                v.ops.history_id = Some(parent.clone());
                                cx.notify();
                            })),
                    )
                },
            )
            .when(
                !run.message.is_empty()
                    && (run.status != "completed"
                        || run.changes.is_empty()
                        || run.changes.iter().any(|c| c.status != "applied")),
                |el| el.child(div().mb(px(14.)).child(run.message.clone())),
            );
        if let Some((restored, verified)) = restoration(run) {
            detail = detail.child(style::detail_line(
                "Verified restores",
                format!(
                    "{restored} of {verified} fields restored · {} permanent removals",
                    run.deleted
                ),
            ));
        }
        detail = detail.children(gap_lines(snapshot, run, "history"));
        if !expanded && !pending(run) {
            if !batch && !fields.is_empty() {
                let n = run.changes.iter().filter(|c| c.restorable).count();
                let suffix = if run.parent.is_some() {
                    "restored".to_string()
                } else {
                    format!("verified · {n} reversible")
                };
                detail = detail.child(
                    div()
                        .mb(px(12.))
                        .text_color(rgb(MOSS))
                        .child(format!("{fields} {suffix}")),
                );
            }
            if let Some(change) = run
                .changes
                .iter()
                .find(|c| c.field == "deletion" && c.status == "applied")
            {
                detail = detail.child(style::detail_line(
                    format!("{} · Cannot be restored", change.title),
                    change.after.clone(),
                ));
            }
        }
        if run.status == "unresolved" {
            let unknown = run
                .changes
                .iter()
                .filter(|c| matches!(c.status.as_str(), "pending" | "unresolved"))
                .count();
            let verified = run.changes.iter().filter(|c| c.status == "applied").count();
            detail = detail.child(style::detail_line(
                format!("{verified} verified · {unknown} awaiting verification"),
                "Check Komoot before making more changes. Checking status never repeats the save.",
            ));
        }
        if expanded || run.status == "paused" {
            let (ids, fields): (BTreeSet<_>, BTreeSet<_>) =
                RestoreSelection::candidates(snapshot, run)
                    .map(|(id, field)| (id.clone(), field.clone()))
                    .unzip();
            let titles: std::collections::HashMap<_, _> = run
                .changes
                .iter()
                .map(|change| (&change.id, &change.title))
                .collect();
            let archived = ids.iter().any(|id| {
                snapshot
                    .organization
                    .assignments
                    .get(id)
                    .is_some_and(|a| a.archived)
            });
            if archived {
                detail = detail.child(style::detail_line(
                    "Archived routes need permission",
                    "Restoring these fields leaves the routes in Archive. Exclude them or allow the selected archived routes below.",
                ));
            }
            if !ids.is_empty() {
                let (selected, _, _, count) = selection.selected(snapshot, run);
                let heading = if count == 0 {
                    "Choose fields and routes to restore".to_owned()
                } else {
                    format!(
                        "Restore {count} field{} on {} route{}",
                        if count == 1 { "" } else { "s" },
                        selected.len(),
                        if selected.len() == 1 { "" } else { "s" }
                    )
                };
                detail = detail
                    .child(
                        div()
                            .id("restore-scope")
                            .test_support()
                            .role(gpui_kit::Role::Heading)
                            .aria_label(heading.clone())
                            .mt(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .child(heading),
                    )
                    .child(
                        div()
                            .text_color(rgb(SLATE))
                            .child("Changed values and conflicting titles are skipped. Deleted routes cannot be restored."),
                    );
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
                        "Route" => !expanded || !selection.skip_ids.contains(&item),
                        "Field" => !expanded || !selection.skip_fields.contains(&item),
                        _ => expanded && selection.archive,
                    };
                    let (id, version) = (run.id.clone(), snapshot.version.clone());
                    let key = format!("{group} · {item}");
                    let label = match group {
                        "Route" => format!("{} · Route {item}", titles[&item]),
                        "Field" => match item.as_str() {
                            "title" => "Title".to_owned(),
                            "description" => "Description".to_owned(),
                            "stop" | "stops" => "Stops".to_owned(),
                            _ => item.clone(),
                        },
                        _ => item.clone(),
                    };
                    detail =
                        detail.child(div().py(px(4.)).child(
                            Checkbox::new(key).label(label).checked(checked).on_change(
                                cx.listener(move |v, checked: &bool, _, cx| {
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
                                }),
                            ),
                        ));
                }
            }
        }
        for change in run.changes.iter().filter(|_| {
            expanded
                || pending(run)
                || run.updated <= 1 && run.changes.len() <= 3 && run.deleted == 0
        }) {
            detail = detail.child(
                div()
                    .py(px(10.))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} · Route {}", change.title, change.id)),
                    )
                    .child(div().my(px(2.)).text_color(rgb(SLATE)).child(format!(
                        "{} · {}",
                        change.field,
                        field_status(run, &change.status)
                    )))
                    .when(
                        run.parent.is_none()
                            && change.status == "applied"
                            && change.field != "deletion"
                            && !change.restorable,
                        |el| el.child("Not restored · No verified inverse is currently available."),
                    )
                    .child(div().child(format!("Before · {}", change.before)))
                    .child(div().child(format!("After · {}", change.after))),
            );
        }
        if latest && pairs > 0 && !pending(run) && !expanded {
            let label = if pairs == 1 {
                "1 pair needs review".to_owned()
            } else {
                format!("{pairs} pairs need review")
            };
            detail = detail.child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(80.))
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(text_units(16.))
                                    .child(label),
                            )
                            .child(
                                div()
                                    .mt(px(6.))
                                    .text_color(rgb(SLATE))
                                    .child("Compare exact copies in the active library."),
                            ),
                    )
                    .child(
                        Button::new("history-compare")
                            .inline_action()
                            .label("Compare copies")
                            .on_click(cx.listener(|v, _, w, cx| v.enter_duplicates(w, cx))),
                    ),
            );
        }
        if snapshot.history.len() > 1 {
            detail = detail.child(div().id("runs").py(px(22.)).child(section(if latest {
                "Earlier runs"
            } else {
                "Other runs"
            })));
        }
        for r in snapshot.history.iter().filter(|r| r.id != run.id) {
            let id = r.id.clone();
            detail = detail.child(
                Button::new(format!("run-{id}"))
                    .ghost()
                    .w_full()
                    .h(text_units(80.))
                    .px_0()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .rounded(px(0.))
                    .accessibility_label(format!("{} · {} · {}", r.source, r.status, id))
                    .child(
                        div()
                            .flex_1()
                            .text_color(rgb(INK))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(text_units(16.))
                                    .child(run_title(r)),
                            )
                            .child(div().mt(px(6.)).text_color(rgb(SLATE)).child(counts(r))),
                    )
                    .child(badge(r))
                    .on_click(cx.listener(move |v, _, window, cx| {
                        window.focus(&v.ops.history_focus, cx);
                        v.ops.restore_selection = Default::default();
                        v.ops.history_id = Some(id.clone());
                        cx.notify();
                    })),
            );
        }
        page.child(detail)
    }

    pub(super) fn history_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        let service = self.controller.read(cx);
        let mut bar = div().flex_1().flex().items_center().gap(px(12.));
        let Some(snapshot) = service.snapshot() else {
            return bar;
        };
        let selected = self.selected_run(&snapshot.history);
        let mut message = "No edits available to restore.".to_string();
        let mut can_restore = false;
        let back = || {
            Button::new("back-library")
                .icon(IconName::ArrowLeft)
                .label("Back to library")
                .on_click(cx.listener(|v, _, w, cx| v.navigate(Page::Library, w, cx)))
        };
        if let Some(run) = selected {
            if run.status == "unresolved" {
                let id = run.id.clone();
                message = "Checking status never submits the changes again.".into();
                bar = bar.child(
                    Button::new("check-status")
                        .label("Check status")
                        .main_action()
                        .disabled(service.busy)
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.controller.update(cx, |c, cx| c.resolve(&id, false, cx));
                        })),
                );
            } else if run.status == "paused"
                || (run.changes.len() == 1 || self.ops.restore_selection.matches(snapshot, run))
                    && run.changes.iter().any(|change| change.restorable)
            {
                let resume = run.status == "paused";
                if resume {
                    let id = run.id.clone();
                    bar = bar.child(
                        Button::new("end-remaining")
                            .secondary_action()
                            .label("End remaining work")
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
                let (ids, fields, needs_archive, _) =
                    self.ops.restore_selection.selected(snapshot, run);
                if resume {
                    message = if RestoreSelection::candidates(snapshot, run).next().is_none() {
                        "Refresh from Komoot to check for missing tracks."
                    } else {
                        "Select at least one route and field to resume."
                    }
                    .into();
                }
                if !ids.is_empty() && !fields.is_empty() {
                    can_restore = true;
                    if !resume {
                        bar = bar.child(back().secondary_action());
                    }
                    let intent = Intent::Restore {
                        run: run.id.clone(),
                        ids,
                        fields,
                    };
                    let blocked = snapshot
                        .history
                        .iter()
                        .any(|r| r.id != run.id && pending(r));
                    message = if blocked {
                        "Resolve the unfinished run in History first."
                    } else if needs_archive && !self.ops.restore_selection.matches(snapshot, run) {
                        "Choose what to restore to include this archived route."
                    } else if needs_archive {
                        "Allow selected archived routes first."
                    } else {
                        "Preview selected edits from this run."
                    }
                    .into();
                    bar = bar.child(
                        self.preview_button(
                            "restore",
                            if resume {
                                "Resume restore"
                            } else {
                                "Preview restore"
                            },
                            intent,
                            &self.ops.restore,
                            cx,
                        )
                        .main_action()
                        .disabled(service.busy || service.revoking || needs_archive || blocked),
                    );
                }
            }
        }
        if !can_restore && !selected.is_some_and(pending) {
            if let Some(run) = selected {
                if run.parent.is_some() && run.status == "completed" && run.updated > 0 {
                    message = "Route IDs, tracks and visibility stayed the same.".into();
                } else if run.deleted > 0 && run.updated == 0 {
                    message = "Deleted routes can’t be restored from History.".into();
                } else if matches!(run.status.as_str(), "completed" | "unchanged")
                    && run.updated == 0
                    && run.deleted == 0
                    && run.changes.is_empty()
                {
                    message = "No changes were sent to Komoot.".into();
                } else if RestoreSelection::candidates(snapshot, run).next().is_some() {
                    message = if self.ops.restore_selection.matches(snapshot, run) {
                        "Select at least one route and field to restore."
                    } else {
                        "Choose what to restore to preview the changes."
                    }
                    .into();
                } else if run.changes.iter().any(|c| c.restorable) {
                    message = "Refresh from Komoot to check for missing tracks.".into();
                } else if run.updated > 0 {
                    message = "No reversible edits remain in this run.".into();
                }
            }
            bar = bar.child(back().main_action());
        }
        if service.busy {
            message = "Checking the library".into();
        }
        if let Some(error) = &service.error {
            message.clone_from(error);
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .id("status")
                    .min_w_0()
                    .max_h(px(64.))
                    .overflow_y_scroll()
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

pub(super) fn counted(n: u64, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

pub(super) fn field_counts(run: &Run) -> String {
    let mut labels = Vec::new();
    for (key, noun) in [
        ("title", "title"),
        ("description", "description"),
        ("stops", "stop"),
    ] {
        let n = run
            .changes
            .iter()
            .filter(|c| c.status == "applied" && c.field == key)
            .count();
        if n > 0 {
            labels.push(counted(n as u64, noun));
        }
    }
    labels.join(", ")
}

impl Library {
    pub(super) fn pending_notice(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.controller.read(cx).snapshot() else {
            return;
        };
        let Some(run) = self
            .selected_run(&s.history)
            .filter(|r| r.status == "unresolved")
        else {
            return;
        };
        let (id, account, version) = (run.id.clone(), s.account.clone(), s.version.clone());
        let verified = run.changes.iter().filter(|c| c.status == "applied").count();
        let unknown = run
            .changes
            .iter()
            .filter(|c| matches!(c.status.as_str(), "pending" | "unresolved"))
            .count();
        let changes = run
            .changes
            .iter()
            .filter(|c| matches!(c.status.as_str(), "pending" | "unresolved"))
            .map(|c| format!("{} · {}", c.title, c.field))
            .collect::<Vec<_>>()
            .join("\n");
        let title = if run.parent.is_some() {
            "Check the last restore"
        } else {
            "Check the last save"
        };
        let focus = cx.focus_handle();
        let initial = focus.clone();
        self.notice(
            format!("HISTORY   /   ACCOUNT {account}"),
            title,
            move |_| {
                div()
                    .child("Komoot may already have saved the change. Check status before continuing. Nothing will be sent again.")
                    .child(style::detail_line(
                        format!("{verified} verified · {unknown} awaiting verification"),
                        changes.clone(),
                    ))
            },
            move |cx| {
                let (account, version, id) = (account.clone(), version.clone(), id.clone());
                sheet_footer().child(style::dismiss("Close").track_focus(&focus)).child(
                    Button::new("verify-now")
                        .main_action()
                        .label("Check status")
                        .on_click(cx.listener(move |v, _, w, cx| {
                            w.close_dialog(cx);
                            v.controller.update(cx, |c, cx| {
                                if !c.busy
                                    && c.snapshot().is_some_and(|s| {
                                        s.account == account
                                            && s.version == version
                                            && s.history.iter().any(|r| r.id == id && r.status == "unresolved")
                                    })
                                {
                                    c.resolve(&id, false, cx)
                                }
                            });
                        })),
                )
            },
            w,
            cx,
        );
        w.focus(&initial, cx);
    }
}

#[test]
fn inverse_count_is_independent_of_eligibility() {
    use routesmith_application::mutations::Change;
    let row = |field: &str, status: &str| Change {
        field: field.into(),
        status: status.into(),
        ..Default::default()
    };
    let mut run = Run {
        status: "completed".into(),
        deleted: 1,
        changes: vec![
            row("deletion", "applied"),
            row("title", "failed"),
            row("stops", "skipped"),
            row("title", "unresolved"),
        ],
        ..Default::default()
    };
    assert_eq!(restoration(&run), None);
    assert_eq!(outcome(&run), "Duplicate removed");
    run.changes
        .extend([row("title", "restored"), row("description", "applied")]);
    assert_eq!(restoration(&run), Some((1, 2)));
    assert_eq!(outcome(&run), "Partially restored");
    run.changes.last_mut().unwrap().status = "restored".into();
    assert_eq!(restoration(&run), Some((2, 2)));
    assert_eq!(outcome(&run), "Edits restored");
}

#[test]
fn run_details_pluralize_counts() {
    assert_eq!(counted(1, "pair"), "1 pair");
    assert_eq!(counted(0, "input token"), "0 input tokens");
    assert_eq!(counted(2, "title"), "2 titles");
}

#[test]
fn restored_fields_and_unpriced_requests_are_distinct() {
    let mut run = Run {
        parent: Some("original".into()),
        ..Default::default()
    };
    assert_eq!(field_status(&run, "applied"), "restored");
    assert_eq!(field_status(&run, "skipped"), "skipped");
    assert_eq!(estimated_cost(&run), "$0.0000");
    run.parent = None;
    run.source = "Review".into();
    assert_eq!(field_status(&run, "prepared"), "not sent");
    assert_eq!(field_status(&run, "skipped"), "skipped · not sent");
    assert_eq!(field_status(&run, "pending"), "needs verification");
    run.requests = 1;
    assert_eq!(field_status(&run, "applied"), "applied");
    assert_eq!(estimated_cost(&run), "Unavailable");
    run.missing_rates = true;
    assert_eq!(estimated_cost(&run), "Unavailable · rates missing");
    run.partial_cost = Some(0.25);
    assert_eq!(estimated_cost(&run), "Rates missing · $0.2500 partial");
    run.missing_rates = false;
    for (cost, partial, label) in [
        (Some(0.), None, "$0.0000"),
        (None, Some(0.25), "Unavailable · $0.2500 partial"),
        (None, None, "Unavailable"),
    ] {
        run.cost = cost;
        run.partial_cost = partial;
        assert_eq!(estimated_cost(&run), label);
        assert!(super::update::summary(&run).contains(label));
    }
    run.requests = 0;
    run.uncertain_request = true;
    assert!(super::update::summary(&run).contains("Unavailable"));
}
