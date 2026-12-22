//! Tells the connected trackers what is being played, as the release's player does: a start, a
//! pause, a stop, and a stop followed by a start after a seek (`monitor_progress`,
//! `schedule_progress_sync_after_seek`).
use crate::services::{Data, now};
use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_trackers::{
    WatchProgressPlaybackSession,
    player_scrobbles::{PlayerScrobble, PlayerScrobbles, should_update_tracking_scrobble_after_seek},
    progress::is_short_placeholder_duration,
    tracking_media::{TrackingScrobbleAction, TrackingScrobbleEvent},
};
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tokio::{
    sync::{Notify, mpsc},
    task::JoinHandle,
    time::Instant,
};

/// `PROGRESS_POLL_INTERVAL`.
const POLL: Duration = Duration::from_secs(1);
/// A position further off than this from where playing on would have led is a seek.
const JUMP_MS: i64 = 3_000;

#[derive(Debug, PartialEq)]
enum Tell {
    /// For every tracker.
    All(TrackingScrobbleAction, PlayerScrobble),
    /// For the trackers that want to know about a seek.
    Seek(TrackingScrobbleAction, PlayerScrobble),
}

/// A look at the player.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub(crate) playback: PlayerPlaybackSnapshot,
    /// Where the content ends, in percent, when its credits are known (`currentContentEndPercent`).
    pub(crate) content_end: Option<f64>,
    /// The window is minimised (`Lifecycle.Event.ON_STOP`).
    pub(crate) hidden: bool,
}

fn percent(p: &PlayerPlaybackSnapshot) -> f32 {
    ((p.position_ms.max(0) as f64 / p.duration_ms.max(1) as f64) * 100.).clamp(0., 100.) as f32
}

/// What the last look at the player found.
struct Monitor {
    scrobbles: PlayerScrobbles,
    playing: bool,
    ended: bool,
    /// The position and time of the last look, and whether a seek still has to be told.
    last: Option<(i64, Instant)>,
    seeked: bool,
}
impl Monitor {
    fn new() -> Self {
        Self {
            scrobbles: PlayerScrobbles::new(now()),
            playing: false,
            ended: false,
            last: None,
            seeked: false,
        }
    }

    fn seek(&mut self, p: &PlayerPlaybackSnapshot, at: Instant) -> bool {
        let jumped = self.last.is_some_and(|(position, seen)| {
            let played = if self.playing {
                (at.duration_since(seen).as_millis() as f64 * f64::from(p.speed)) as i64
            } else {
                0
            };
            (p.position_ms - position - played).abs() > JUMP_MS
        });
        self.last = Some((p.position_ms, at));
        self.seeked |= jumped;
        // A seek is told once the position has settled.
        !jumped && std::mem::take(&mut self.seeked)
    }

    /// Returns what to tell, and whether the position should be saved now.
    fn look(&mut self, look: &Look, identified: bool, at: Instant) -> (Vec<Tell>, bool) {
        let (p, content_end) = (&look.playback, look.content_end);
        let all = |scrobble: PlayerScrobble| Tell::All(scrobble.action, scrobble);
        if p.duration_ms <= 0 || is_short_placeholder_duration(p.duration_ms) {
            return (Vec::new(), false);
        }
        if p.ended {
            self.playing = false;
            self.scrobbles.pending_seek_restart = false;
            let told = !std::mem::replace(&mut self.ended, true);
            let stop = told
                .then(|| self.scrobbles.completion_stop(100., content_end))
                .flatten();
            return (stop.into_iter().map(all).collect(), false);
        }
        self.ended = false;
        let playing = p.is_playing();
        let mut tell = Vec::new();
        let seeked = !p.loading && self.seek(p, at);
        if seeked && should_update_tracking_scrobble_after_seek(self.scrobbles.is_active(), percent(p)) {
            let here = |s: &Self| {
                s.scrobbles
                    .session_scrobble(TrackingScrobbleAction::Start, percent(p))
            };
            tell.push(Tell::Seek(TrackingScrobbleAction::Stop, here(self)));
            self.scrobbles.pending_seek_restart = !playing;
            if playing {
                tell.push(Tell::Seek(TrackingScrobbleAction::Start, here(self)));
            }
        }
        if self.playing && !playing && !p.loading {
            self.scrobbles.pending_seek_restart = false;
            tell.extend(self.scrobbles.pause(percent(p), content_end).map(all));
        }
        // Minimising the window over a finished title ends the viewing, which a pause does not.
        let finished = look.hidden && self.scrobbles.can_stop_in_background(percent(p));
        if finished && !playing && !p.loading {
            tell.extend(self.scrobbles.stop(percent(p), content_end).map(all));
        }
        let restart = playing && std::mem::take(&mut self.scrobbles.pending_seek_restart);
        if restart && self.scrobbles.is_active() {
            let here = self
                .scrobbles
                .session_scrobble(TrackingScrobbleAction::Start, percent(p));
            tell.push(Tell::Seek(TrackingScrobbleAction::Start, here));
        } else if restart || !self.playing && playing {
            tell.extend(self.scrobbles.start(percent(p), identified, now()).map(all));
        }
        if !p.loading {
            self.playing = playing;
        }
        (tell, seeked)
    }

    fn close(&mut self, look: &Look) -> Option<Tell> {
        let p = &look.playback;
        if p.duration_ms <= 0 || is_short_placeholder_duration(p.duration_ms) || self.ended {
            return None;
        }
        let stop = self.scrobbles.stop(percent(p), look.content_end)?;
        Some(Tell::All(stop.action, stop))
    }
}

#[derive(Default)]
struct Seen {
    look: Look,
    shown: bool,
    closed: bool,
}

/// The playback of one title, for the trackers.
pub(crate) struct Watching {
    seen: Arc<(Mutex<Seen>, Notify)>,
    work: JoinHandle<()>,
}
impl Watching {
    pub(crate) fn observe(&self, look: &Look, shown: bool, closing: bool) {
        let mut seen = self.seen.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.look.clone_from(look);
        seen.shown |= shown;
        if closing && !std::mem::replace(&mut seen.closed, true) {
            self.seen.1.notify_one();
        }
    }
    /// Ends once the trackers know that it stopped.
    pub(crate) fn finish(self) -> JoinHandle<()> {
        self.seen.0.lock().unwrap_or_else(PoisonError::into_inner).closed = true;
        self.seen.1.notify_one();
        self.work
    }
}

impl Data {
    /// Call it on the app's runtime.
    pub(crate) fn watch_playback(&self, session: &WatchProgressPlaybackSession) -> Watching {
        let seen = Arc::new((Mutex::new(Seen::default()), Notify::new()));
        let work = tokio::spawn(follow(self.clone(), session.clone(), seen.clone()));
        Watching { seen, work }
    }
}

async fn follow(data: Data, session: WatchProgressPlaybackSession, seen: Arc<(Mutex<Seen>, Notify)>) {
    let media = data.tracking().playing(&session);
    let identified = media.has_resolvable_identity();
    let (tell, mut told) = mpsc::unbounded_channel::<Tell>();
    let teller = data.clone();
    // In order: a pause reaches a tracker before the stop that follows it.
    let telling = tokio::spawn(async move {
        while let Some(next) = told.recv().await {
            let event = |scrobble: PlayerScrobble| -> TrackingScrobbleEvent { scrobble.event(media.clone()) };
            match next {
                Tell::All(action, scrobble) => teller.tracking().scrobble(action, &event(scrobble)).await,
                Tell::Seek(action, scrobble) => {
                    teller.tracking().scrobble_seek(action, &event(scrobble)).await;
                }
            }
        }
    });
    let mut monitor = Monitor::new();
    loop {
        let _ = tokio::time::timeout(POLL, seen.1.notified()).await;
        let (look, shown, closed) = {
            let seen = seen.0.lock().unwrap_or_else(PoisonError::into_inner);
            (seen.look.clone(), seen.shown, seen.closed)
        };
        if shown && !closed {
            let (news, save) = monitor.look(&look, identified, Instant::now());
            if save {
                let _ = data.record(&session, &look);
            }
            for news in news.into_iter().filter(|_| identified) {
                let _ = tell.send(news);
            }
        }
        if closed {
            if let Some(stop) = monitor.close(&look).filter(|_| shown && identified) {
                let _ = tell.send(stop);
            }
            break;
        }
    }
    drop(tell);
    let _ = telling.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use TrackingScrobbleAction::{Pause, Start, Stop};

    struct Play {
        monitor: Monitor,
        at: Instant,
    }
    impl Play {
        fn new() -> Self {
            Self {
                monitor: Monitor::new(),
                at: Instant::now(),
            }
        }
        /// One second later.
        fn look(&mut self, position_s: i64, paused: bool) -> Vec<(bool, TrackingScrobbleAction)> {
            self.see(PlayerPlaybackSnapshot {
                position_ms: position_s * 1_000,
                duration_ms: 1_000_000,
                paused,
                loading: false,
                speed: 1.,
                ..Default::default()
            })
        }
        fn see(&mut self, p: PlayerPlaybackSnapshot) -> Vec<(bool, TrackingScrobbleAction)> {
            self.watch(&shown(&p))
        }
        fn watch(&mut self, look: &Look) -> Vec<(bool, TrackingScrobbleAction)> {
            self.at += POLL;
            let told = self.monitor.look(look, true, self.at).0;
            told.into_iter()
                .map(|tell| match tell {
                    Tell::All(action, _) => (true, action),
                    Tell::Seek(action, _) => (false, action),
                })
                .collect()
        }
    }

    fn shown(p: &PlayerPlaybackSnapshot) -> Look {
        Look {
            playback: p.clone(),
            ..Default::default()
        }
    }

    #[test]
    fn minimising_over_a_finished_title_ends_the_viewing_once() {
        let mut play = Play::new();
        play.look(950, false);
        assert_eq!(play.look(951, true), [(true, Pause)]);
        let mut minimised = shown(&PlayerPlaybackSnapshot {
            position_ms: 951_000,
            duration_ms: 1_000_000,
            paused: true,
            loading: false,
            ..Default::default()
        });
        minimised.hidden = true;
        assert_eq!(play.watch(&minimised), [(true, Stop)]);
        assert_eq!(play.watch(&minimised), []);
        assert!(play.monitor.close(&minimised).is_none());
    }

    #[test]
    fn a_viewing_starts_pauses_and_stops_once() {
        let mut play = Play::new();
        assert_eq!(play.look(10, false), [(true, Start)]);
        assert_eq!(play.look(11, false), []);
        assert_eq!(play.look(12, true), [(true, Pause)]);
        assert_eq!(play.look(12, true), []);
        assert_eq!(play.look(12, false), [(true, Start)]);
        let end = PlayerPlaybackSnapshot {
            position_ms: 13_000,
            duration_ms: 1_000_000,
            ended: true,
            loading: false,
            ..Default::default()
        };
        assert_eq!(play.see(end.clone()), [(true, Stop)]);
        assert_eq!(play.see(end.clone()), []);
        assert!(play.monitor.close(&shown(&end)).is_none());
    }

    #[test]
    fn a_seek_restarts_the_trackers_that_ask_for_it() {
        let mut play = Play::new();
        play.look(10, false);
        // The position settles first, however often the user seeks.
        assert_eq!(play.look(300, false), []);
        assert_eq!(play.look(500, false), []);
        assert_eq!(play.look(501, false), [(false, Stop), (false, Start)]);
        assert_eq!(play.look(502, false), []);
        // Seeking while paused starts again when it plays.
        assert_eq!(play.look(503, true), [(true, Pause)]);
        play.look(100, true);
        play.look(100, true);
        let started: Vec<_> = play.look(101, false);
        assert!(started.iter().any(|(_, action)| *action == Start), "{started:?}");
        // Playing faster is not a seek.
        let fast = |position_ms| PlayerPlaybackSnapshot {
            position_ms,
            duration_ms: 1_000_000,
            loading: false,
            speed: 4.,
            ..Default::default()
        };
        play.see(fast(105_000));
        assert_eq!(play.see(fast(109_000)), []);
        assert_eq!(play.see(fast(113_000)), []);
    }

    #[test]
    fn a_placeholder_clip_says_nothing() {
        let mut play = Play::new();
        let clip = PlayerPlaybackSnapshot {
            position_ms: 1_000,
            duration_ms: 60_000,
            loading: false,
            ..Default::default()
        };
        assert_eq!(play.see(clip.clone()), []);
        assert!(play.monitor.close(&shown(&clip)).is_none());
    }
}
