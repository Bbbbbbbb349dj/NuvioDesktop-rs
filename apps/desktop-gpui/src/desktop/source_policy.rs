use super::*;
use crate::services::stream_policy::AutoPlay;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(1);

/// An automatic choice: first looking for a match, then opening it.
pub(super) struct Run {
    ticket: u64,
    attempt: u64,
    started: bool,
    rows: VecDeque<StreamItem>,
    meta: Arc<MetaDetails>,
    video: String,
    startup_seconds: u64,
    /// Other matches that may still be opened if playback itself fails.
    fallbacks: usize,
}
impl Run {
    pub(super) fn opening(&self) -> bool {
        self.started
    }
}

impl Player {
    /// The list opens behind the choice. Returns its ticket, or `None` when the user picks.
    pub(super) fn begin_auto_choice(
        &mut self,
        meta: &Arc<MetaDetails>,
        video: &str,
    ) -> Option<(u64, AutoPlay)> {
        if self.commands.is_some() || self.party_room_active() {
            return None;
        }
        let policy = self.app().data.as_ref()?.auto_play()?;
        let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.app().auto_stream = Some(Run {
            ticket,
            attempt: 0,
            started: false,
            rows: VecDeque::new(),
            meta: meta.clone(),
            video: video.to_owned(),
            startup_seconds: policy.startup_seconds(),
            fallbacks: policy.fallbacks(),
        });
        Some((ticket, policy))
    }

    /// The choice is made: opens the first match, or leaves the list when there is none. Nothing
    /// happens if the user went on without it.
    pub(super) fn finish_auto_choice(&mut self, ticket: u64, rows: Vec<StreamItem>, cx: &mut Context<Self>) {
        let playing = self.commands.is_some() || self.party_room_active();
        let a = self.app();
        let Some(run) = a.auto_stream.as_mut().filter(|run| run.ticket == ticket) else {
            return;
        };
        let data = a.data.as_ref();
        run.rows = rows
            .into_iter()
            .filter(|row| data.is_some_and(|data| data.can_play(row)))
            .collect();
        if run.rows.is_empty() || playing {
            a.auto_stream = None;
            cx.notify();
        } else {
            self.attempt_auto_stream(None, cx);
        }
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

    /// Opens the next match. `failure` is why the last one could not be opened; it is shown when
    /// no other is left (`skipAutoPlayStream`).
    pub(super) fn attempt_auto_stream(&mut self, failure: Option<String>, cx: &mut Context<Self>) {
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
            self.app().notice = failure;
            cx.notify();
            return;
        };
        run.attempt += 1;
        run.started = true;
        let (ticket, attempt) = (run.ticket, run.attempt);
        let limit = (run.fallbacks > 0).then_some(run.startup_seconds);
        let (meta, video) = (run.meta.clone(), run.video.clone());
        self.app().auto_stream = Some(run);
        self.play_row_internal(meta, video, row, (None, true), true, cx);
        let Some(seconds) = limit else { return };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            let _ = this.update(cx, |v, cx| {
                if v.desktop
                    .as_ref()
                    .and_then(|a| a.auto_stream.as_ref())
                    .is_some_and(|run| run.ticket == ticket && run.attempt == attempt)
                {
                    v.fall_back_to_next_stream(cx);
                }
            });
        })
        .detach();
    }

    /// Playback failed or never started: another match, while the profile allows it. Otherwise the
    /// player shows its own error.
    fn fall_back_to_next_stream(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.app().auto_stream.as_mut() else {
            return;
        };
        if run.fallbacks == 0 || run.rows.is_empty() {
            self.clear_auto_stream();
            cx.notify();
            return;
        }
        run.fallbacks -= 1;
        self.attempt_auto_stream(None, cx);
    }

    pub(crate) fn observe_auto_stream(&mut self, cx: &mut Context<Self>) {
        let starting = self
            .desktop
            .as_ref()
            .and_then(|a| a.auto_stream.as_ref())
            .is_some_and(Run::opening);
        if !starting {
            return;
        }
        if self.output.error.is_some() {
            self.fall_back_to_next_stream(cx);
        } else if self.output.frame.is_some() {
            self.clear_auto_stream();
            self.app().home.continue_resume = None;
        }
    }
}
