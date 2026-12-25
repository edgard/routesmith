//! Poll only the advisory job row and invalidation stamp while idle. Read the
//! full scoped snapshot after a change, never during an external write.
use super::{Control, Controller, Desktop, LibraryIndex, Publication, Workers};
use gpui_kit::Context;
use routesmith_application::schedule::Clock;
use std::{sync::Arc, time::Duration};

impl Workers {
    pub(super) async fn reconcile(
        &self,
        desktop: Arc<Desktop>,
        previous: Option<Arc<LibraryIndex>>,
        prepared: bool,
    ) -> Result<Publication, String> {
        if prepared {
            let index = previous.ok_or("The library is no longer open.")?;
            self.control(
                desktop.clone(),
                Control::Validate(index.snapshot.stamp.clone()),
            )
            .await?;
            return Ok((desktop, Some(index)));
        }
        // A withdrawal can race indexing. Retry only the read, never the action.
        for attempt in 0..2 {
            let app = desktop.clone();
            let previous = previous.clone();
            let index = self
                .commands
                .spawn(async move {
                    let Some(snapshot) = app.snapshot()? else {
                        return Ok(None);
                    };
                    let snapshot = Arc::new(snapshot);
                    #[cfg(feature = "window-check")]
                    crate::library::benchmark::phase("snapshot");
                    Ok::<_, String>(Some(Arc::new(LibraryIndex::with_previous(
                        snapshot,
                        previous.as_deref(),
                    ))))
                })
                .await?;
            let Some(index) = index else {
                return Ok((desktop, None));
            };
            let checked = self
                .control(
                    desktop.clone(),
                    Control::Validate(index.snapshot.stamp.clone()),
                )
                .await;
            if checked.is_ok() || attempt == 1 {
                checked?;
                return Ok((desktop, Some(index)));
            }
        }
        unreachable!()
    }
}

impl Controller {
    pub(super) fn monitor(&mut self, cx: &mut Context<Self>) {
        // Headless tests explicitly advance a single probe at a time.
        if cx.background_executor().is_test() {
            return;
        }
        self.monitor = Some(cx.spawn(async move |owner, cx| {
            let mut delay = Duration::from_secs(1);
            loop {
                cx.background_executor().timer(delay).await;
                let Ok(next) = owner.update(cx, |state, cx| {
                    state.probe(cx);
                    if state.external {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_secs(1)
                    }
                }) else {
                    break;
                };
                delay = next;
            }
        }));
    }

    pub(crate) fn inspect_daily(&mut self, cx: &mut Context<Self>) {
        self.daily_pending = true;
        self.probe(cx);
        cx.notify();
    }

    pub(super) fn probe(&mut self, cx: &mut Context<Self>) {
        self.probe_at(Clock::now().millis, cx);
    }

    pub(super) fn probe_at(&mut self, now: i64, cx: &mut Context<Self>) {
        if self.observation.is_some() || self.revoking || (self.busy && !self.external) {
            return;
        }
        let Some(desktop) = self.desktop.clone() else {
            return;
        };
        let generation = self.generation;
        let clock = Clock {
            millis: now,
            ..Clock::now()
        };
        let next = self.snapshot().and_then(|s| s.schedule.next.as_deref());
        if clock.recheck(self.last_clock, next) {
            self.daily_pending = true;
            cx.notify();
        }
        self.last_clock = Some(clock);
        let check = self.daily_pending && !self.external;
        let inspected = self.snapshot().filter(|_| check).cloned();
        let worker = if check {
            &self.workers.commands
        } else {
            &self.workers.controls
        };
        let probe = worker.spawn(async move {
            let live = desktop.progress()?.filter(|p| !p.finished);
            let stamp = desktop.stamp()?;
            let changed = if let Some(snapshot) = inspected.filter(|_| live.is_none()) {
                desktop.daily_changed(&snapshot)?
            } else {
                None
            };
            Ok::<_, String>((live, stamp, changed))
        });
        self.observation = Some(cx.spawn(async move |owner, cx| {
            let result = probe.await;
            let _ = owner.update(cx, |state, cx| {
                state.observation = None;
                if state.generation != generation || state.revoking {
                    return;
                }
                let Ok((progress, stamp, changed)) = result else {
                    if check { state.daily_pending = false; state.reload(cx); }
                    return;
                };
                if check && progress.is_none() {
                    if changed.is_none() || Clock::now().offset != clock.offset { return; }
                    state.daily_pending = false;
                    cx.notify();
                }
                let Some(snapshot) = state.snapshot() else {
                    return;
                };
                if let Some(event) = progress.filter(|p| p.account == snapshot.account) {
                    if !state.external
                        || state.progress.as_ref().is_some_and(|p| p.job != event.job)
                    {
                        state.invalidate();
                        state.generation += 1;
                        state.external = true;
                        state.busy = true;
                        state.last_run = None;
                        state.stop_requested = false;
                        state.progress = None;
                    }
                    if state.observe(state.generation, event) {
                        cx.notify();
                    }
                } else if snapshot.evidence_boundary.is_some_and(|at| now >= at) && !state.external {
                    let Some(app) = state.desktop.clone() else { return };
                    let account = snapshot.account.clone();
                    state.command(cx, move |_| {
                        if app.snapshot()?.is_none_or(|s| s.account != account) {
                            return Ok((app, super::Outcome::Snapshot));
                        }
                        Ok((app, super::Outcome::Notice("Review evidence expired. Check the remaining fields and confirm again.".into())))
                    });
                } else if state.external || stamp != snapshot.stamp || changed == Some(true) {
                    state.external = false;
                    state.busy = false;
                    state.reload(cx);
                }
            });
        }));
    }

    pub(crate) fn stop(&mut self, account: &str, job: &str, cx: &mut Context<Self>) {
        if self.stop_requested
            || !self.busy
            || !self
                .progress
                .as_ref()
                .is_some_and(|p| !p.finished && p.account == account && p.job == job)
        {
            return;
        }
        let Some(desktop) = self.desktop.clone() else {
            return;
        };
        self.stop_requested = true;
        let generation = self.generation;
        let request = Control::Stop {
            account: account.into(),
            job: job.into(),
        };
        let stop = self.workers.control(desktop, request);
        cx.spawn(async move |owner, cx| {
            if let Err(message) = stop.await {
                let _ = owner.update(cx, |state, cx| {
                    if state.generation == generation && state.stop_requested {
                        state.stop_requested = false;
                        state.error = Some(message);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    // A long-running writer can keep the previously published snapshot
    // visible after the store has acknowledged withdrawal.
    pub(crate) fn deletion_enabled(&self) -> bool {
        self.snapshot()
            .is_some_and(|s| s.policy.enabled && self.withdrawn_revision != Some(s.policy.revision))
    }

    pub(crate) fn revoke(&mut self, cx: &mut Context<Self>) {
        if self.revoking || !self.deletion_enabled() {
            return;
        }
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return;
        };
        let revision = snapshot.policy.revision;
        let account = snapshot.account.clone();
        self.invalidate();
        self.revoking = true;
        let revoke = self.workers.control(
            desktop,
            Control::Revoke {
                account: account.clone(),
            },
        );
        cx.spawn(async move |owner, cx| {
            let result = revoke.await;
            let _ = owner.update(cx, |state, cx| {
                state.revoking = false;
                if state.snapshot().is_some_and(|s| s.account == account) {
                    match result {
                        Err(message) => state.error = Some(message),
                        Ok(()) => {
                            state.withdrawn_revision = Some(revision);
                            if !state.busy {
                                state.reload(cx);
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
