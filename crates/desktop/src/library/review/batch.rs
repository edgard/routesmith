//! The list and the detail inspector share one disposable approval generation.
use super::*;
use gpui_kit::component::checkbox::Checkbox;
use routesmith_application::{ReviewPlan, ReviewSummary};

#[derive(Default)]
pub(super) struct Batch {
    pub(super) at: usize,
    scroll: UniformListScrollHandle,
    expanded: Option<String>,
    differences: ScrollHandle,
}

// A dropped GPUI task cannot interrupt an already running synchronous read.
// Keep the permit in that read until it returns, and drop superseded waiters
// before they can start another inventory-sized preparation.
#[derive(Clone)]
pub(super) struct Gate(async_channel::Sender<()>, async_channel::Receiver<()>);
impl Default for Gate {
    fn default() -> Self {
        let (tx, rx) = async_channel::bounded(1);
        Self(tx, rx)
    }
}
struct Permit(async_channel::Receiver<()>);
impl Drop for Permit {
    fn drop(&mut self) {
        let _ = self.0.try_recv();
    }
}

pub(super) struct Preparation {
    generation: Rc<()>,
    _task: Option<gpui_kit::Task<()>>,
    result: Option<Result<ReviewPlan, String>>,
}
#[cfg(test)]
#[gpui_kit::test]
fn late_verified_save_preserves_the_run_being_read(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    use routesmith_application::{Progress, Scope};
    for detail in [false, true] {
        let p = crate::tests::Preview::open(1440., 940., cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        for id in ["select-all", "update", "submit-update"] {
            p.check(cx, |w, cx| w.click(id, cx));
        }
        if detail {
            p.check(cx, |w, cx| w.click("batch-inspect-0", cx));
        }
        let (controller, plan) = p.view.update(cx, |v, _| {
            let plan = v.review.prepared.take().unwrap().result.unwrap().unwrap();
            let intent = if detail {
                v.review.advance = Some(("1000".into(), "999".into()));
                Intent::Edit {
                    id: "1000".into(),
                    fields: vec!["description".into(), "stops".into()],
                    alternate: false,
                }
            } else {
                Intent::Batch(plan.summary().ready.keys().cloned().collect())
            };
            v.track_review_submission(intent);
            (v.controller.clone(), plan)
        });
        let app = controller.read_with(cx, |c, _| c.review_source().unwrap());
        let before = app.snapshot().unwrap().unwrap();
        let original = &before.history[0].id;
        let scope = Scope {
            account: before.account.clone(),
            version: before.version.clone(),
        };
        let token = app.publish_review(plan).unwrap().token;
        controller.update(cx, |c, cx| {
            c.busy = true;
            c.progress = Some(Progress {
                account: scope.account.clone(),
                job: "review-delay".into(),
                phase: "Saving".into(),
                finished: false,
                failed: false,
                sequence: 1,
                completed: 0,
                verified: 0,
                total: if detail { 1 } else { 5 },
                review: None,
            });
            cx.notify();
        });
        p.check(cx, |w, cx| w.click("History", cx));
        p.check(cx, |w, _| {
            assert_eq!(w.find("run-id").label(), Some(original.as_str()));
            assert!(w.find("stop").visible());
        });
        let id = app.confirm(&scope, &token, None).unwrap();
        let after = Arc::new(app.snapshot().unwrap().unwrap());
        controller.update(cx, |c, cx| {
            c.busy = false;
            c.progress = None;
            c.index = Some(Arc::new(crate::model::LibraryIndex::new(after)));
            c.record_run(id.clone());
            cx.notify();
        });
        p.check(cx, |w, cx| {
            let v = p.view.read(cx);
            assert!(v.ops.history_focus.is_focused(w));
            assert!(v.review.route.is_none());
            assert_eq!(v.selection.ids().len(), if detail { 8 } else { 4 });
            assert_eq!(w.find("run-id").label(), Some(original.as_str()));
            w.click("result-history", cx);
        });
        p.check(cx, |w, _| {
            assert_eq!(w.find("run-id").label(), Some(id.as_str()))
        });
    }
}

#[cfg(test)]
#[gpui_kit::test]
fn superseded_and_failed_preparations_never_submit(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    use std::time::Duration;
    let p = crate::tests::Preview::with_fixture(1440., 940., "review-1000", cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    for id in ["update-all", "submit-update"] {
        p.check(cx, |w, cx| w.click(id, cx));
    }
    let key = p.view.read_with(cx, |v, _| {
        v.review.prepared.as_ref().unwrap().generation.clone()
    });
    for _ in 0..3 {
        p.check(cx, |w, cx| w.click("batch-category-2", cx));
    }
    p.check(cx, |w, cx| {
        assert_eq!(w.find("batch-save").disabled(), Some(true));
        w.press(
            if cfg!(target_os = "macos") {
                "cmd-enter"
            } else {
                "ctrl-enter"
            },
            cx,
        );
    });
    cx.dispatcher.advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        p.view.update(cx, |v, cx| {
            v.save_batch(&key, w, cx);
            let current = v.review.prepared.as_mut().unwrap();
            assert_eq!(current.summary().unwrap().edits, 1000);
            current.result = Some(Err("Inventory unavailable".into()));
            cx.notify();
        });
    });
    p.check(cx, |w, cx| {
        assert_eq!(w.find("batch-save").disabled(), Some(true));
        w.click("batch-retry", cx);
    });
    cx.dispatcher.advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    p.check(cx, |w, cx| {
        assert_ne!(w.find("batch-save").disabled(), Some(true));
        assert_eq!(
            p.view
                .read(cx)
                .review
                .prepared
                .as_ref()
                .unwrap()
                .summary()
                .unwrap()
                .edits,
            1000
        );
        w.click("batch-back", cx);
    });
    p.check(cx, |_, cx| {
        let v = p.view.read(cx);
        assert!(v.review.prepared.is_none());
        assert_eq!(v.controller.read(cx).snapshot().unwrap().history.len(), 1);
    });
}

impl Preparation {
    fn summary(&self) -> Option<&ReviewSummary> {
        self.result.as_ref()?.as_ref().ok().map(ReviewPlan::summary)
    }
}

impl Library {
    pub(super) fn show_batch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.map.end_detail();
        self.map.open = false;
        self.review.advance = None;
        self.review.title_only = false;
        self.review.route = None;
        self.review.pair = None;
        self.review.prepared = None;
        let b = self.review.batch.as_ref().unwrap();
        b.scroll.scroll_to_item(b.at, ScrollStrategy::Nearest);
        w.focus(&self.review.origin.as_ref().unwrap().queue, cx);
        cx.notify();
    }

    pub(in crate::library) fn prepare_batch(&mut self, cx: &mut Context<Self>) {
        if !self.review.in_batch() && !self.review.editing() {
            self.review.prepared = None;
            return;
        }
        let Some(app) = self
            .controller
            .read(cx)
            .review_source()
            .filter(|_| self.ops.refresh_error.is_none())
        else {
            self.review.prepared = None;
            return;
        };
        if self.review.prepared.is_some() {
            return;
        }
        let s = self.results.as_ref().unwrap().index.snapshot.clone();
        let scope = self.review.scope.clone();
        let only = if self.review.editing() {
            let Some(pos) = self.review.position(&s) else {
                return;
            };
            Some(self.review.queue[pos])
        } else {
            None
        };
        let choices = self.review.request(&s, only, self.review.title_only);
        let generation = Rc::new(());
        let key = generation.clone();
        let gate = self.review.preparation_gate.clone();
        let task = cx.spawn(async move |owner, cx| {
            if s.inventory.routes.len() >= 1000 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
            }
            if gate.0.send(()).await.is_err() {
                return;
            }
            let permit = Permit(gate.1);
            let result = cx
                .background_executor()
                .spawn(async move {
                    let _permit = permit;
                    let request = routesmith_application::Scope {
                        account: s.account.clone(),
                        version: s.version.clone(),
                    };
                    app.prepare_review(request, scope.as_ref(), choices)
                })
                .await;
            let _ = owner.update(cx, |v, cx| {
                if let Some(p) = &mut v.review.prepared
                    && Rc::ptr_eq(&p.generation, &key)
                {
                    p.result = Some(result);
                    cx.notify();
                }
            });
        });
        self.review.prepared = Some(Preparation {
            generation,
            _task: Some(task),
            result: None,
        });
    }

    pub(super) fn detail_approval(&self) -> (Option<Rc<()>>, String, usize) {
        let Some(p) = &self.review.prepared else {
            return (None, "Save unavailable during other work".into(), 0);
        };
        match &p.result {
            None => (None, "Checking selected edits…".into(), 0),
            Some(Err(error)) => (None, error.clone(), 0),
            Some(Ok(plan)) => {
                let sum = plan.summary();
                let problem = sum
                    .blocked
                    .values()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · ");
                (
                    (sum.edits > 0).then(|| p.generation.clone()),
                    problem,
                    sum.edits,
                )
            }
        }
    }

    pub(super) fn save_detail(&mut self, key: &Rc<()>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.review.editing() || w.has_active_dialog(cx) || w.has_active_sheet(cx) {
            return;
        }
        let Some(p) = self.review.prepared.take_if(|p| {
            Rc::ptr_eq(&p.generation, key) && p.summary().is_some_and(|s| s.edits > 0)
        }) else {
            return;
        };
        let plan = p.result.unwrap().unwrap();
        let s = self.results.as_ref().unwrap().index.snapshot.clone();
        let Some(at) = self.review.position(&s) else {
            return;
        };
        let r = &s.inventory.routes[self.review.queue[at]];
        let Some(&fields) = plan.summary().ready.get(&r.id) else {
            return;
        };
        let alternate = fields[0] && self.review.choices(r, &s.suggestions[&r.id]).alternate;
        let id = r.id.clone();
        self.review.advance = if self.review.title_only {
            None
        } else {
            self.review
                .queue
                .get(at + 1)
                .map(|&i| (id.clone(), s.inventory.routes[i].id.clone()))
        };
        let fields = Choices {
            selected: fields,
            alternate,
        }
        .fields();
        self.review.title_only = false;
        self.submit_review(
            &s,
            plan,
            Intent::Edit {
                id,
                fields,
                alternate,
            },
            cx,
        );
        cx.notify();
    }

    fn save_batch(&mut self, key: &Rc<()>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.review.in_batch() || w.has_active_dialog(cx) || w.has_active_sheet(cx) {
            return;
        }
        let Some(p) = self.review.prepared.take_if(|p| {
            Rc::ptr_eq(&p.generation, key) && p.summary().is_some_and(|s| s.edits > 0)
        }) else {
            return;
        };
        let plan = p.result.unwrap().unwrap();
        let ids = plan.summary().ready.keys().cloned().collect();
        let s = self.results.as_ref().unwrap().index.snapshot.clone();
        self.submit_review(&s, plan, Intent::Batch(ids), cx);
        cx.notify();
    }

    fn batch_toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(&i) = self.review.queue.get(at) else {
            return;
        };
        let s = &self.results.as_ref().unwrap().index.snapshot;
        let r = &s.inventory.routes[i];
        if let Some(q) = s.suggestions.get(&r.id) {
            self.review.toggle_route(r, q);
            self.review.prepared = None;
            cx.notify();
        }
    }

    // A held or previously disabled gesture never becomes approval when another
    // surface (or a new generation of the same surface) becomes ready.
    pub(in crate::library) fn review_down(
        &mut self,
        e: &gpui_kit::KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.review.shortcut = None;
        let Some(origin) = &self.review.origin else {
            return;
        };
        if e.prefer_character_input
            || !origin.queue.is_focused(w)
            || w.has_active_dialog(cx)
            || w.has_active_sheet(cx)
            || self.review.comparing()
            || self.map.expanded
        {
            return;
        }
        let modifier = if cfg!(target_os = "macos") {
            gpui_kit::Modifiers::command()
        } else {
            gpui_kit::Modifiers::control()
        };
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers == modifier && key == "enter" {
            cx.stop_propagation();
            if !e.is_held
                && let Some(p) = self
                    .review
                    .prepared
                    .as_ref()
                    .filter(|p| p.summary().is_some_and(|s| s.edits > 0))
            {
                let blur = cx.on_blur(&origin.queue, w, |v, _, _| v.review.shortcut = None);
                self.review.shortcut = Some((p.generation.clone(), blur));
            }
        } else if e.keystroke.modifiers == Default::default() {
            if self.review.in_batch() && key == "enter" {
                cx.stop_propagation();
                if !e.is_held {
                    self.show_entry(self.review.batch.as_ref().unwrap().at, w, cx);
                }
            } else if self.review.editing() && matches!(key, "left" | "right") {
                let s = &self.results.as_ref().unwrap().index.snapshot;
                if let Some(at) = self.review.position(s) {
                    self.show_entry(
                        if key == "left" {
                            at.saturating_sub(1)
                        } else {
                            at + 1
                        },
                        w,
                        cx,
                    );
                }
                cx.stop_propagation();
            }
        }
    }

    pub(in crate::library) fn review_up(
        &mut self,
        e: &gpui_kit::KeyUpEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((key, _)) = self.review.shortcut.take() else {
            return;
        };
        let modifier = if cfg!(target_os = "macos") {
            gpui_kit::Modifiers::command()
        } else {
            gpui_kit::Modifiers::control()
        };
        if e.keystroke.key != "enter"
            || e.keystroke.modifiers != modifier
            || !self
                .review
                .origin
                .as_ref()
                .is_some_and(|o| o.queue.is_focused(w))
            || self.map.expanded
        {
            return;
        }
        cx.stop_propagation();
        if self.review.in_batch() {
            self.save_batch(&key, w, cx);
        } else {
            self.save_detail(&key, w, cx);
        }
    }

    pub(in crate::library) fn batch_keys(
        &mut self,
        e: &gpui_kit::KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.prefer_character_input
            || w.has_active_dialog(cx)
            || w.has_active_sheet(cx)
            || e.keystroke.modifiers != Default::default()
        {
            return;
        }
        if e.keystroke.key == "escape" {
            self.back_from_review(w, cx);
            cx.stop_propagation();
            return;
        }
        if !self.review.origin.as_ref().unwrap().queue.is_focused(w) {
            return;
        }
        if self.review.queue.is_empty() {
            return;
        }
        let b = self.review.batch.as_mut().unwrap();
        let at = b.at;
        match e.keystroke.key.as_str() {
            "up" | "down" => {
                b.at = if e.keystroke.key == "up" {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(self.review.queue.len() - 1)
                };
                b.scroll.scroll_to_item(b.at, ScrollStrategy::Nearest);
                cx.notify();
            }
            "space" if !e.is_held => self.batch_toggle(at, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    #[cfg(feature = "window-check")]
    pub(in crate::library) fn review_probe(&self) -> (UniformListScrollHandle, Option<usize>) {
        let count = self
            .review
            .prepared
            .as_ref()
            .and_then(Preparation::summary)
            .map(|s| s.edits);
        (self.review.batch.as_ref().unwrap().scroll.clone(), count)
    }

    pub(in crate::library) fn batch_body(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let s = &self.results.as_ref().unwrap().index.snapshot;
        let review = &self.review;
        let batch = review.batch.as_ref().unwrap();
        let p = review.prepared.as_ref();
        let summary = p.and_then(Preparation::summary);
        let edits = summary.map_or(0, |s| s.edits);
        let key = p.filter(|_| edits > 0).map(|p| p.generation.clone());
        let error = p
            .and_then(|p| p.result.as_ref())
            .and_then(|r| r.as_ref().err());
        let status = if let Some(sum) = summary {
            format!(
                "{} · {} · {} blocked",
                history::counted(sum.edits as u64, "edit"),
                history::counted(sum.ready.len() as u64, "route"),
                sum.blocked.len()
            )
        } else if let Some(err) = error {
            err.clone()
        } else if self.ops.refresh_error.is_some() {
            "Refresh from Komoot first".into()
        } else if p.is_none() {
            "Waiting for current work".into()
        } else {
            "Checking selected edits…".into()
        };
        let count = review.len();
        let personal = review
            .drafts
            .iter()
            .filter(|(id, draft)| {
                !review.masked[0]
                    && !review.excluded.contains(*id)
                    && draft.choices.selected[0]
                    && draft.suggestion.ownership
                        == Some(routesmith_domain::policy::Ownership::Rider)
                    && !draft.original.trim().is_empty()
                    && review
                        .scope
                        .as_ref()
                        .is_none_or(|u| u.fields[0] && u.ids.contains(*id))
            })
            .count();
        let ready = summary.map_or(0, |s| s.ready.len());
        let analysis = review
            .analysis_id
            .as_ref()
            .and_then(|id| s.history.iter().find(|r| &r.id == id));
        let issues = review
            .queue
            .iter()
            .enumerate()
            .filter_map(|(at, &i)| {
                let id = &s.inventory.routes[i].id;
                (summary.is_some_and(|sum| sum.blocked.contains_key(id))
                    || analysis.is_some_and(|run| run.gaps.contains_key(id))
                    || (review.titles_in_scope()
                        && s.suggestions
                            .get(id)
                            .is_some_and(|q| q.protection.is_some())))
                .then_some(at)
            })
            .collect::<Vec<_>>();
        let pairs = review
            .pairs
            .iter()
            .filter(|pair| {
                review
                    .scope
                    .as_ref()
                    .is_none_or(|u| u.ids.contains(&pair.copy) || u.ids.contains(&pair.keeper))
            })
            .collect::<Vec<_>>();
        let first_pair = pairs.first().map(|p| (*p).clone());
        let owner = cx.weak_entity();
        let index = self.results.as_ref().unwrap().index.clone();
        let source = s.clone();
        let height = 62. * text_scale(cx);
        let list = gpui_kit::uniform_list("batch-list", count, move |range, _, cx| {
            let Some(view) = owner.upgrade() else {
                return vec![];
            };
            let review = &view.read(cx).review;
            let Some(b) = review.batch.as_ref() else {
                return vec![];
            };
            range
                .filter_map(|at| {
                    let i = *review.queue.get(at)?;
                    let r = source.inventory.routes.get(i)?;
                    let q = source.suggestions.get(&r.id);
                    let (on, n) = q.map_or((0, 0), |q| review.row_counts(r, q));
                    let excluded = review.excluded.contains(&r.id);
                    let reason = review
                        .prepared
                        .as_ref()
                        .and_then(Preparation::summary)
                        .and_then(|s| s.blocked.get(&r.id))
                        .map(|v| v.join(" · "))
                        .or_else(|| {
                            review
                                .analysis_id
                                .as_ref()
                                .and_then(|id| source.history.iter().find(|run| &run.id == id))
                                .and_then(|run| run.gaps.get(&r.id))
                                .map(|g| g.join(" · "))
                        });
                    let pair = review
                        .pairs
                        .iter()
                        .find(|p| p.copy == r.id || p.keeper == r.id)
                        .cloned();
                    let label = reason
                        .or_else(|| {
                            q.filter(|_| review.titles_in_scope())
                                .and_then(|q| q.protection.clone())
                        })
                        .unwrap_or_else(|| {
                            if excluded {
                                "Excluded".into()
                            } else if let Some(q) = q.filter(|q| {
                                review.titles_in_scope()
                                    && Choices::personal(r, q)
                                    && q.title.is_some()
                            }) {
                                // The bulk count excludes personal opt-ins, even on a pair's keeper.
                                if review.choices(r, q).selected[0] {
                                    format!(
                                        "{} · Replaces your title",
                                        history::counted((on + 1) as u64, "edit")
                                    )
                                } else if n == 0 {
                                    "Personal title kept".into()
                                } else {
                                    format!("{on}/{n} · Personal title kept")
                                }
                            } else if n == 0 && pair.is_some() {
                                "Duplicate pair · No edits".into()
                            } else {
                                format!("{on}/{n} eligible edit{}", if n == 1 { "" } else { "s" })
                            }
                        });
                    #[cfg(feature = "window-check")]
                    let guard = view.read(cx).rows.enter();
                    let update = owner.clone();
                    let inspect = owner.clone();
                    let compare = owner.clone();
                    let expand = owner.clone();
                    let id = r.id.clone();
                    Some(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .h(px(height))
                            .px(px(8.))
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .when(at == b.at, |d| d.bg(rgb(TINT)))
                            .child(div().w(px(32.)).when(n != 0 || excluded, |d| {
                                d.child(
                                    Checkbox::new(format!("batch-route-{at}"))
                                        .accessibility_label(format!(
                                            "Include eligible edits on route {}",
                                            r.id
                                        ))
                                        .checked(on > 0 && on == n)
                                        .indeterminate(on > 0 && on < n)
                                        .on_change(move |_, _, cx| {
                                            let _ =
                                                update.update(cx, |v, cx| v.batch_toggle(at, cx));
                                        }),
                                )
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::BOLD)
                                            .child(index.decision_title(i)),
                                    )
                                    .child(
                                        div()
                                            .id(format!("batch-summary-{at}"))
                                            .test_support()
                                            .role(Role::Label)
                                            .aria_label(label.clone())
                                            .truncate()
                                            .text_color(rgb(SLATE))
                                            .child(label),
                                    ),
                            )
                            .when_some(pair, |d, pair| {
                                d.child(
                                    Button::new(format!("batch-pair-{at}"))
                                        .inline_action()
                                        .label("Compare copies")
                                        .on_click(move |_, w, cx| {
                                            let _ = compare.update(cx, |v, cx| {
                                                v.open_pair(pair.clone(), w, cx)
                                            });
                                        }),
                                )
                            })
                            .when(q.is_some(), |d| {
                                d.child(
                                    Button::new(format!("batch-expand-{at}"))
                                        .inline_action()
                                        .label(if b.expanded.as_ref() == Some(&id) {
                                            "Hide"
                                        } else {
                                            "Changes"
                                        })
                                        .on_click(move |_, _, cx| {
                                            let _ = expand.update(cx, |v, cx| {
                                                if let Some(b) = &mut v.review.batch {
                                                    b.at = at;
                                                    b.differences = ScrollHandle::new();
                                                    b.expanded = (b.expanded.as_ref() != Some(&id))
                                                        .then(|| id.clone());
                                                    cx.notify();
                                                }
                                            });
                                        }),
                                )
                            })
                            .child(
                                Button::new(format!("batch-inspect-{at}"))
                                    .secondary_action()
                                    .label("Inspect")
                                    .accessibility_label(format!("Inspect route {}", r.id))
                                    .on_click(move |_, w, cx| {
                                        #[cfg(feature = "window-check")]
                                        let _ = &guard;
                                        let _ = inspect.update(cx, |v, cx| v.show_entry(at, w, cx));
                                    }),
                            ),
                    )
                })
                .collect()
        })
        .track_scroll(&batch.scroll)
        .size_full();
        let expanded = batch
            .expanded
            .as_ref()
            .and_then(|id| {
                s.inventory
                    .routes
                    .iter()
                    .enumerate()
                    .find(|(_, r)| &r.id == id)
            })
            .and_then(|(i, r)| s.suggestions.get(&r.id).map(|q| (i, r, q)));
        let focus = &review.origin.as_ref().unwrap().queue;
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .p(px(24.))
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        Button::new("batch-back")
                            .inline_action()
                            .label("Back")
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.back_from_review(w, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::BOLD)
                            .text_size(text_units(20.))
                            .child(format!(
                                "Review · {count} route{} · Account {}",
                                if count == 1 { "" } else { "s" },
                                s.account
                            )),
                    )
                    .children([true, false].into_iter().map(|on| {
                        Button::new(if on { "batch-all" } else { "batch-clear" })
                            .inline_action()
                            .label(if on { "Select all" } else { "Clear all" })
                            .on_click(cx.listener(move |v, _, _, cx| {
                                let s = &v.results.as_ref().unwrap().index.snapshot;
                                v.review.set_all(s, on);
                                v.review.prepared = None;
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div().flex().gap(px(18.)).children(
                    review
                        .category_counts(s)
                        .into_iter()
                        .enumerate()
                        .map(|(k, (on, n))| {
                            Checkbox::new(format!("batch-category-{k}"))
                                .label(format!(
                                    "{} {on}/{n}{}",
                                    ["Titles", "Descriptions", "Stops"][k],
                                    if k == 0 && personal > 0 {
                                        format!(" + {personal} personal")
                                    } else {
                                        String::new()
                                    }
                                ))
                                .checked(n > 0 && on == n)
                                .indeterminate(on > 0 && on < n)
                                .disabled(n == 0)
                                .on_change(cx.listener(move |v, _, _, cx| {
                                    let s = &v.results.as_ref().unwrap().index.snapshot;
                                    v.review.toggle_category(s, k);
                                    v.review.prepared = None;
                                    cx.notify();
                                }))
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .items_center()
                    .child(if crate::PREVIEW {
                        "Offline sample"
                    } else {
                        "Komoot"
                    })
                    .when_some(
                        analysis.filter(|run| !self.shows_update_summary(&run.id, cx)),
                        |d, run| d.child(format!("{} checked", run.checked)),
                    )
                    .when(!issues.is_empty(), |d| {
                        d.child(
                            Button::new("batch-issues")
                                .inline_action()
                                .label(format!("Needs attention · {}", issues.len()))
                                .on_click(cx.listener(move |v, _, w, cx| {
                                    let b = v.review.batch.as_ref().unwrap();
                                    let at = issues
                                        .iter()
                                        .copied()
                                        .find(|&at| at > b.at)
                                        .unwrap_or(issues[0]);
                                    v.show_entry(at, w, cx);
                                })),
                        )
                    })
                    .when_some(first_pair, |d, pair| {
                        d.child(
                            Button::new("batch-pairs")
                                .inline_action()
                                .label(format!("Duplicate pairs · {}", pairs.len()))
                                .on_click(
                                    cx.listener(move |v, _, w, cx| {
                                        v.open_pair(pair.clone(), w, cx)
                                    }),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .id("batch-rows")
                    .test_support()
                    .track_focus(focus)
                    .role(Role::List)
                    .aria_label("Review routes")
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(list),
            )
            .when_some(expanded, |d, (i, r, q)| {
                let c = review.choices(r, q);
                let available = review.visible(Choices::available(r, q));
                let note = review.note(q, available.selected, false);
                let after = [
                    if c.alternate { &q.alternate } else { &q.title },
                    &q.description,
                    &q.stop,
                ];
                d.child(
                    prompt::keyboard_scroll(div().id("batch-differences"), &batch.differences)
                        .max_h(px(180.))
                        .overflow_y_scroll()
                        .child(self.results.as_ref().unwrap().index.decision_title(i))
                        .when_some(
                            summary.and_then(|sum| sum.blocked.get(&r.id)),
                            |d, reasons| d.child(div().child(reasons.join(" · "))),
                        )
                        .children((0..3).filter(|&k| available.selected[k]).map(|k| {
                            let id = r.id.clone();
                            let displayed = Arc::downgrade(s);
                            let value = after[k].as_deref().unwrap_or_default();
                            let label = match k {
                                0 if r.title.is_empty() => format!("Add title: {value}"),
                                0 => format!("Title: {} → {value}", r.title),
                                1 if r.description.is_empty() => {
                                    format!("Add description: {value}")
                                }
                                1 => format!("Description: {} → {value}", r.description),
                                _ => format!("Add stop: {value}"),
                            };
                            Checkbox::new(format!("batch-field-{k}"))
                                .label(label)
                                .checked(c.selected[k])
                                .disabled(review.masked[k] || review.excluded.contains(&id))
                                .on_change(cx.listener(move |v, on: &bool, _, cx| {
                                    let s = &v.results.as_ref().unwrap().index.snapshot;
                                    if !v.review.in_batch()
                                        || !displayed.ptr_eq(&Arc::downgrade(s))
                                        || v.review.masked[k]
                                        || v.review.excluded.contains(&id)
                                    {
                                        return;
                                    }
                                    if let Some(r) = s.inventory.routes.iter().find(|r| r.id == id)
                                        && let Some(q) = s.suggestions.get(&id)
                                    {
                                        v.review.change(r, q, |c| c.selected[k] = *on);
                                        v.review.prepared = None;
                                        cx.notify();
                                    }
                                }))
                        }))
                        .when(!note.is_empty(), |d| {
                            d.child(
                                div()
                                    .id("batch-note")
                                    .test_support()
                                    .role(Role::Label)
                                    .aria_label(note.clone())
                                    .text_size(text_units(13.))
                                    .text_color(rgb(SLATE))
                                    .child(note),
                            )
                        }),
                )
            })
            .child(
                div()
                    .text_color(rgb(SLATE))
                    .child(if cfg!(target_os = "macos") {
                        "↑ ↓ Move · Space Toggle · Enter Inspect · Esc Back · ⌘ Enter Save"
                    } else {
                        "↑ ↓ Move · Space Toggle · Enter Inspect · Esc Back · Ctrl Enter Save"
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("batch-status")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .flex_1()
                            .min_w_0()
                            .child(status),
                    )
                    .when(error.is_some(), |d| {
                        d.child(
                            Button::new("batch-retry")
                                .secondary_action()
                                .label("Retry")
                                .on_click(cx.listener(|v, _, _, cx| {
                                    v.review.prepared = None;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("batch-save")
                            .main_action()
                            .label(format!(
                                "Save {edits} edit{} to Komoot",
                                if edits == 1 { "" } else { "s" }
                            ))
                            .accessibility_label(format!(
                                "Save {edits} edit{} to Komoot · {ready} route{}{}",
                                if edits == 1 { "" } else { "s" },
                                if ready == 1 { "" } else { "s" },
                                if crate::PREVIEW {
                                    " · Offline sample"
                                } else {
                                    ""
                                }
                            ))
                            .unavailable(key.is_none())
                            .on_click(cx.listener(
                                move |v, event: &gpui_kit::ClickEvent, w, cx| {
                                    if event.click_count() == 1
                                        && let Some(k) = &key
                                    {
                                        v.save_batch(k, w, cx);
                                    }
                                },
                            )),
                    ),
            )
    }
}
