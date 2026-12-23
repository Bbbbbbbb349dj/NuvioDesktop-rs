use super::*;
use crate::services::stream_policy::AutoPlay;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(1);

/// An automatic start: the link kept from last time, then a match among the results.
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
    /// The one being opened is the kept link: it is forgotten when it fails.
    kept: bool,
    /// The results are still being looked at.
    choosing: bool,
    /// It takes the place of the streams list, so Back does not return to it.
    pub(super) replaces: bool,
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
        if self.commands.is_some() {
            return None;
        }
        let data = self.app().data.as_ref()?;
        let policy = data.auto_play(meta, video);
        // A download plays before anything is looked for, and before the link of last time.
        let kept = data.downloaded(meta, video).or_else(|| {
            data.last_link(meta, video)
                .filter(|row| data.can_play(row) || data.engines.needs_consent(row))
        });
        if policy.is_none() && kept.is_none() {
            return None;
        }
        let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.app().auto_stream = Some(Run {
            ticket,
            attempt: 0,
            started: false,
            kept: kept.is_some(),
            choosing: policy.is_some(),
            replaces: true,
            rows: kept.into_iter().collect(),
            meta: meta.clone(),
            video: video.to_owned(),
            startup_seconds: policy.as_ref().map_or(15, AutoPlay::startup_seconds),
            fallbacks: policy.as_ref().map_or(0, AutoPlay::fallbacks),
        });
        policy.map(|policy| (ticket, policy))
    }

    /// Opens sources chosen elsewhere, in this order until one plays.
    pub(super) fn open_chosen(
        &mut self,
        meta: &Arc<MetaDetails>,
        video: &str,
        rows: Vec<StreamItem>,
        (fallbacks, startup_seconds): (usize, u64),
        cx: &mut Context<Self>,
    ) {
        self.app().auto_stream = Some(Run {
            ticket: NEXT.fetch_add(1, Ordering::Relaxed),
            attempt: 0,
            started: false,
            kept: false,
            choosing: false,
            replaces: false,
            rows: rows.into(),
            meta: meta.clone(),
            video: video.to_owned(),
            startup_seconds,
            fallbacks,
        });
        self.attempt_auto_stream(None, cx);
    }

    /// Goes on to another episode with its download, if there is one.
    pub(super) fn play_downloaded(
        &mut self,
        meta: &Arc<MetaDetails>,
        video: &str,
        automatic: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let data = self.app().data.as_ref();
        let Some(row) = data.and_then(|data| data.downloaded(meta, video)) else {
            return false;
        };
        self.count_binge(meta, video, automatic);
        self.change_playing(meta, video, &Default::default(), cx);
        self.open_chosen(meta, video, vec![row], (0, 15), cx);
        true
    }

    /// Opens the link kept from last time while the sources are searched behind it.
    pub(super) fn open_kept_link(&mut self, cx: &mut Context<Self>) {
        if self
            .app()
            .auto_stream
            .as_ref()
            .is_some_and(|run| run.kept && !run.started)
        {
            self.attempt_auto_stream(None, cx);
        }
    }

    pub(super) fn opens_kept_link(&mut self) -> bool {
        self.app().auto_stream.as_ref().is_some_and(|run| run.kept)
    }
    /// The start that is under way opens this next. `false` when there is none.
    pub(super) fn put_first(&mut self, row: &StreamItem) -> bool {
        let Some(run) = self.app().auto_stream.as_mut() else {
            return false;
        };
        run.kept = false;
        run.rows.push_front(row.clone());
        true
    }

    /// P2P was allowed for the torrent this start was waiting on.
    pub(super) fn retry_auto_stream(&mut self, row: StreamItem, cx: &mut Context<Self>) {
        if let Some(run) = self.app().auto_stream.as_mut() {
            run.rows.push_front(row);
            run.started = false;
            self.attempt_auto_stream(None, cx);
        }
    }

    /// The choice is made: opens the first match, or leaves the list when there is none. Nothing
    /// happens if the user went on without it.
    pub(super) fn finish_auto_choice(&mut self, ticket: u64, rows: Vec<StreamItem>, cx: &mut Context<Self>) {
        let playing = self.commands.is_some();
        let a = self.app();
        let Some(run) = a.auto_stream.as_mut().filter(|run| run.ticket == ticket) else {
            return;
        };
        let data = a.data.as_ref();
        run.choosing = false;
        run.rows = rows
            .into_iter()
            .filter(|row| data.is_some_and(|data| data.can_play(row) || data.engines.needs_consent(row)))
            .collect();
        if run.kept && run.started {
            // They are for when the kept link does not open.
            return;
        }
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
        if run.kept && run.started {
            run.kept = false;
            if let Some(data) = &self.app().data
                && data.downloaded(&run.meta, &run.video).is_none()
            {
                data.forget_link(&run.meta, &run.video);
            }
        }
        self.app().cancel();
        if self.commands.is_some() || self.output.error.is_some() {
            // A failed automatic startup must not write progress.
            let active = self.app().active.take();
            self.end_playback(cx);
            drop(active);
        }
        if run.rows.is_empty() && run.choosing {
            run.started = false;
            self.app().auto_stream = Some(run);
            cx.notify();
            return;
        }
        let Some(row) = run.rows.pop_front() else {
            self.app().notice = failure.map(|why| crate::locale_format::message(cx, &why));
            cx.notify();
            return;
        };
        run.attempt += 1;
        run.started = true;
        let (ticket, attempt) = (run.ticket, run.attempt);
        let limit = (run.fallbacks > 0 || run.kept).then_some(run.startup_seconds);
        let (meta, video) = (run.meta.clone(), run.video.clone());
        self.app().auto_stream = Some(run);
        self.play_row_internal(meta, video, row, (None, true), true, cx);
        // The P2P question waits for the user.
        let Some(seconds) = limit.filter(|_| !self.app().stream_page.waiting_for_consent()) else {
            return;
        };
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
        if run.kept {
            self.attempt_auto_stream(None, cx);
            return;
        }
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
        } else if self.output.picture().is_some() {
            self.clear_auto_stream();
            self.app().home.continue_resume = None;
        }
    }
}
