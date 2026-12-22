//! One player at a time, as `NativePlayerController` orders it (NuvioDesktop `9419c682c`,
//! `NativePlayerController.kt:80, 269-328`): a player still tearing down owns child windows of the
//! same host, so the next one is created only once it is gone. Upstream notes that creating it on
//! top "can leave the new player wedged". Here the end of a close also clears the host's state, so
//! an overlapping open lost its own: its errors, its resume seek and its `player://state`
//! (TST-37).

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{PlayerHost, user_agent};

/// `TEARDOWN_WAIT_MS`: a teardown that hangs cannot block playback for longer.
pub(super) const TEARDOWN_WAIT: Duration = Duration::from_millis(5_000);
/// `attachPending`'s error once [`TEARDOWN_WAIT`] is over.
pub(super) const TEARDOWN_TIMEOUT_ERROR: &str = "Previous player is still shutting down. Please try again.";
/// A reopen whose player is gone: the user left it, or another source took its place.
pub(super) const REPLACED_SESSION_GONE: &str = "the player it was for is no longer open";

/// What an in-player reopen carries from the session it replaces. A request from the UI has none.
#[derive(Debug, Clone)]
pub struct Reopen {
    /// The player session this one replaces.
    pub(super) session: u64,
    /// `retryWithOtherUserAgent`: the headers of the retry.
    pub(super) user_agent: Option<user_agent::Retry>,
}

impl Reopen {
    pub(super) fn replacing(session: u64) -> Self {
        Self {
            session,
            user_agent: None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Teardowns {
    running: Mutex<usize>,
    finished: Condvar,
}

/// A running teardown; it ends when this is dropped.
#[derive(Debug)]
pub(super) struct Teardown<'a>(&'a Teardowns);

impl Drop for Teardown<'_> {
    fn drop(&mut self) {
        *self.0.lock() -= 1;
        self.0.finished.notify_all();
    }
}

impl Teardowns {
    fn lock(&self) -> MutexGuard<'_, usize> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the player out and marks its teardown in one step, so that no open sees "no player"
    /// before it sees the teardown.
    pub(super) fn begin<T>(&self, take: impl FnOnce() -> Option<T>) -> Option<(T, Teardown<'_>)> {
        let mut running = self.lock();
        let player = take()?;
        *running += 1;
        Some((player, Teardown(self)))
    }

    /// Waits for the running teardowns, at most `timeout`. Returns whether none is left.
    pub(super) fn wait(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut running = self.lock();
        while *running > 0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            running = self
                .finished
                .wait_timeout(running, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

impl PlayerHost {
    /// Waits for the previous player and drops a reopen that comes too late: Back wins over a
    /// source fallback or a User-Agent retry that was still on its way (`releaseRequested`).
    pub(super) fn admit_open(&self, reopen: Option<&Reopen>) -> Result<(), String> {
        let started = Instant::now();
        if !self.teardowns.wait(TEARDOWN_WAIT) {
            log::warn!("open aborted because the previous player is still closing after {TEARDOWN_WAIT:?}");
            return Err(TEARDOWN_TIMEOUT_ERROR.into());
        }
        let waited = started.elapsed();
        if waited >= Duration::from_millis(20) {
            log::info!(
                "waited {} ms for the previous player to close",
                waited.as_millis()
            );
        }
        let gone = reopen.is_some_and(|reopen| {
            !self.is_active() || self.session.load(std::sync::atomic::Ordering::SeqCst) != reopen.session
        });
        if gone {
            return Err(REPLACED_SESSION_GONE.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    // TST-37: picking a source while the last player was still closing.
    #[test]
    fn an_open_waits_for_the_running_teardown() {
        let teardowns = Arc::new(Teardowns::default());
        let (player, teardown) = teardowns.begin(|| Some("player")).unwrap();
        assert_eq!(player, "player");
        assert!(!teardowns.wait(Duration::from_millis(30)), "still closing");

        let waiting = Arc::clone(&teardowns);
        let open = std::thread::spawn(move || waiting.wait(Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(30));
        assert!(!open.is_finished());
        drop(teardown);
        assert!(open.join().unwrap());
        assert!(teardowns.wait(Duration::ZERO));
    }

    #[test]
    fn closing_without_a_player_is_no_teardown() {
        let teardowns = Teardowns::default();
        assert!(teardowns.begin(|| None::<()>).is_none());
        assert!(teardowns.wait(Duration::ZERO));
    }

    #[test]
    fn a_reopen_is_dropped_once_its_player_is_gone() {
        let host = PlayerHost::new(crate::natives::NativeLocator::discover(None));
        assert_eq!(host.admit_open(None), Ok(()));
        assert_eq!(
            host.admit_open(Some(&Reopen::replacing(0))),
            Err(REPLACED_SESSION_GONE.into()),
            "nothing plays any more"
        );
    }
}
