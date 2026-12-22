//! The player's P2P consent (`pendingP2pSwitch` and `playerControlsPendingP2pSwitch`,
//! `PlayerScreenModalHosts.kt:106-125`, `PlayerScreenRuntimeUi.kt:1209-1212, 1455-1494`): a
//! torrent that the player is about to open while P2P is off waits for the HUD's consent modal.
//! Enable turns P2P on and the switch goes on; Cancel leaves the current source playing.

use std::sync::atomic::Ordering;

use serde_json::Value;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::{PlayerHost, lock};

#[derive(Default)]
pub(super) struct State {
    /// The session that asked and the switch waiting for the answer.
    pending: Option<(u64, oneshot::Sender<bool>)>,
}

/// What a switch to a torrent does before it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum P2pGate {
    /// P2P is on: the torrent opens.
    Open,
    /// P2P is off: the consent modal asks first.
    Ask,
    /// `!P2pSettingsRepository.isVisible`: the switch is dropped. The port has P2P only with the
    /// engine bundled, like the Streams panel.
    Skip,
}

pub(super) fn p2p_gate(engine_available: bool, p2p_enabled: bool) -> P2pGate {
    if !engine_available {
        P2pGate::Skip
    } else if p2p_enabled {
        P2pGate::Open
    } else {
        P2pGate::Ask
    }
}

/// The consent modal texts (`p2pConsentTitle` & co. of `PlayerControlsState`).
const LABELS: [(&str, &str, &str); 4] = [
    ("p2pConsentTitle", "p2p_consent_title", "P2P Streaming"),
    ("p2pConsentBody", "p2p_consent_body", ""),
    ("p2pConsentEnableLabel", "p2p_consent_enable", "Enable P2P"),
    ("p2pConsentCancelLabel", "p2p_consent_cancel", "Cancel"),
];

impl PlayerHost {
    /// `switchToP2pSourceStream` / `switchToP2pEpisodeStream` before the switch: whether the
    /// torrent may open now. With P2P off it waits for the consent modal (`false` when it is
    /// cancelled, replaced or the session ends). An automatic next episode first leaves its card
    /// and countdown, as `onEpisodeStreamSelected` is followed by
    /// `onNextEpisodeCardVisibleChanged(false)` upstream.
    pub(super) async fn p2p_switch_allowed(&self, app: &AppHandle, session: u64, is_auto_play: bool) -> bool {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return false;
        };
        let p2p_enabled = crate::p2p::load_settings(&api).p2p_enabled;
        let gate = p2p_gate(
            app.state::<crate::p2p::P2pShell>().engine_available(p2p_enabled),
            p2p_enabled,
        );
        if gate == P2pGate::Open {
            return true;
        }
        if is_auto_play {
            self.update_auto_play_status(false, None, None);
            self.hide_next_episode_card();
        }
        if gate == P2pGate::Skip || self.session.load(Ordering::SeqCst) != session {
            return false;
        }
        let closed = lock(&self.session_close).clone();
        let answer = self.request_p2p_consent(session);
        let granted = tokio::select! {
            answer = answer => answer.unwrap_or(false),
            () = closed.cancelled() => false,
        };
        granted && self.session.load(Ordering::SeqCst) == session
    }

    /// Shows the consent modal for `session`. A request still waiting is answered "no".
    fn request_p2p_consent(&self, session: u64) -> oneshot::Receiver<bool> {
        let (sender, receiver) = oneshot::channel();
        lock(&self.p2p_consent).pending = Some((session, sender));
        let mut values = vec![("showP2pConsent", Value::Bool(true))];
        for (field, key, fallback) in LABELS {
            values.push((field, Value::String(self.stream_info_label(key, fallback))));
        }
        self.set_overrides(&values);
        receiver
    }

    /// `"enableP2pForPlayerControls"`: P2P is turned on, then the waiting switch goes on.
    pub(super) fn enable_p2p_for_player_controls(&self, app: &AppHandle) {
        self.answer_p2p_consent(true, || {
            if let Some(api) = app.state::<crate::auth::Shell>().active()
                && let Err(error) = crate::p2p::set_p2p_enabled(&api, true)
            {
                log::warn!("failed to enable P2P from the player: {error}");
            }
        });
    }

    /// `"cancelP2pForPlayerControls"`: the waiting switch is dropped.
    pub(super) fn cancel_p2p_for_player_controls(&self) {
        self.answer_p2p_consent(false, || {});
    }

    fn answer_p2p_consent(&self, granted: bool, enable_p2p: impl FnOnce()) {
        let pending = lock(&self.p2p_consent).pending.take();
        self.set_overrides(&[("showP2pConsent", Value::Bool(false))]);
        let Some((session, sender)) = pending else {
            return;
        };
        if !granted || self.session.load(Ordering::SeqCst) != session {
            return;
        }
        enable_p2p();
        let _ = sender.send(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(session: u64) -> PlayerHost {
        let host = PlayerHost::new(crate::natives::NativeLocator::discover(None));
        host.session.store(session, Ordering::SeqCst);
        host
    }

    fn consent_shown(host: &PlayerHost) -> bool {
        lock(&host.controls).overrides.get("showP2pConsent") == Some(&Value::Bool(true))
    }

    // STR-08: a torrent with P2P off asks; P2P on opens; no engine drops the switch.
    #[test]
    fn p2p_switch_gate_matches_the_consent_policy() {
        assert_eq!(p2p_gate(true, true), P2pGate::Open);
        assert_eq!(p2p_gate(true, false), P2pGate::Ask);
        assert_eq!(p2p_gate(false, false), P2pGate::Skip);
        assert_eq!(p2p_gate(false, true), P2pGate::Skip);
    }

    #[test]
    fn enable_turns_p2p_on_before_the_switch_goes_on() {
        let host = host(4);
        let mut answer = host.request_p2p_consent(4);
        assert!(consent_shown(&host));
        assert_eq!(
            lock(&host.controls).overrides.get("p2pConsentEnableLabel"),
            Some(&Value::String("Enable P2P".into()))
        );
        let mut enabled = false;
        host.answer_p2p_consent(true, || enabled = true);
        assert!(enabled);
        assert_eq!(answer.try_recv(), Ok(true));
        assert!(!consent_shown(&host));
    }

    #[test]
    fn cancel_replacement_or_a_new_session_never_opens_the_torrent() {
        let host = host(4);
        let mut cancelled = host.request_p2p_consent(4);
        host.cancel_p2p_for_player_controls();
        assert!(cancelled.try_recv().is_err());
        assert!(!consent_shown(&host));

        let mut replaced = host.request_p2p_consent(4);
        let mut latest = host.request_p2p_consent(4);
        assert!(replaced.try_recv().is_err(), "a newer pick answers the older one");

        host.session.store(5, Ordering::SeqCst);
        let mut enabled = false;
        host.answer_p2p_consent(true, || enabled = true);
        assert!(!enabled, "the session that asked has ended");
        assert!(latest.try_recv().is_err());
    }
}
