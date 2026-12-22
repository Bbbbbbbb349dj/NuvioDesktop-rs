use super::*;
use crate::services::stream_policy::{Mode, Settings};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(1);

pub(super) struct Run {
    ticket: u64,
    attempt: u64,
    started: bool,
    rows: VecDeque<StreamItem>,
    meta: Arc<MetaDetails>,
    video: String,
    startup_seconds: u64,
}

impl Player {
    pub(super) fn schedule_auto_stream(
        &mut self,
        meta: Arc<MetaDetails>,
        video: String,
        policy: Settings,
        rows: Vec<StreamItem>,
        cx: &mut Context<Self>,
    ) {
        if self.commands.is_some() || self.party_room_active() || policy.mode == Mode::Manual {
            return;
        }
        if rows.is_empty() {
            if self.app().notice.is_none() {
                self.app().notice = Some("No eligible automatic match. Choose a stream manually.".into());
            }
            return;
        }
        let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.app().auto_stream = Some(Run {
            ticket,
            attempt: 0,
            started: false,
            rows: rows.into(),
            meta,
            video,
            startup_seconds: policy.fallback_startup_timeout_seconds as u64,
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update(cx, |v, cx| {
                if v.desktop
                    .as_ref()
                    .and_then(|a| a.auto_stream.as_ref())
                    .is_some_and(|run| run.ticket == ticket)
                    && v.commands.is_none()
                    && !v.party_room_active()
                {
                    v.attempt_auto_stream(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn cancel_pending_auto_stream(&mut self, cx: &mut Context<Self>) {
        if self.app().auto_stream.take().is_some() {
            self.app().cancel();
            cx.notify();
        }
    }

    pub(crate) fn clear_auto_stream(&mut self) {
        if let Some(app) = &mut self.desktop {
            app.auto_stream = None;
        }
    }

    pub(super) fn attempt_auto_stream(&mut self, cx: &mut Context<Self>) {
        let Some(mut run) = self.app().auto_stream.take() else {
            return;
        };
        self.app().cancel();
        if self.party_room_active() {
            return;
        }
        if self.commands.is_some() || self.output.error.is_some() {
            // A failed automatic startup must not write progress.
            let active = self.app().active.take();
            self.stop(cx);
            drop(active);
        }
        let Some(row) = run.rows.pop_front() else {
            self.app().notice = Some("Automatic playback could not start. Choose a stream manually.".into());
            cx.notify();
            return;
        };
        run.attempt += 1;
        run.started = true;
        let (ticket, attempt, seconds) = (run.ticket, run.attempt, run.startup_seconds);
        let (meta, video) = (run.meta.clone(), run.video.clone());
        self.app().auto_stream = Some(run);
        self.play_row_internal(meta, video, row, (None, true), true, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            let _ = this.update(cx, |v, cx| {
                if v.desktop
                    .as_ref()
                    .and_then(|a| a.auto_stream.as_ref())
                    .is_some_and(|run| run.ticket == ticket && run.attempt == attempt)
                {
                    v.attempt_auto_stream(cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn observe_auto_stream(&mut self, cx: &mut Context<Self>) {
        let starting = self
            .desktop
            .as_ref()
            .and_then(|a| a.auto_stream.as_ref())
            .is_some_and(|run| run.started);
        if !starting {
            return;
        }
        if self.output.error.is_some() {
            self.attempt_auto_stream(cx);
        } else if self.output.frame.is_some() {
            self.clear_auto_stream();
            self.app().home.continue_resume = None;
        }
    }
}
