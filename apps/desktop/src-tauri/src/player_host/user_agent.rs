//! The playback User-Agent of `NativePlayerController` (`attach`, `retryWithOtherUserAgent`,
//! `snapshot`; NuvioDesktop `9419c682c`, `NativePlayerController.kt:169-242, 824-833`) on top of
//! `nuvio_core::playback_user_agent` (`DesktopPlaybackUserAgent`).

use nuvio_core::playback_user_agent::{self as ua, Headers};
use nuvio_player::{NativePlayer, PlayerBackend};
use tauri::AppHandle;

use super::{PlayerHost, lock};

/// `PendingSource` User-Agent fields of the active session.
#[derive(Debug, Default)]
pub(super) struct State {
    session: u64,
    source_url: String,
    /// `requestedHeaders`: the stream headers with the default UA.
    requested: Headers,
    /// `headerLines`: what libmpv sends.
    sent: Headers,
    fallback_from_host_cache: bool,
    user_agent_retried: bool,
    /// `fallbackUserAgentHostToRemember`.
    host_to_remember: Option<String>,
}

/// The headers of a retry, handed to the next `open` (`attachSource(source.copy(…))`).
#[derive(Debug, Clone)]
pub(super) struct Retry {
    requested: Headers,
    sent: Headers,
    host_to_remember: Option<String>,
}

impl PlayerHost {
    /// `attach`: `withDefaultUserAgent`, then the fallback UA for a remembered host. A retry
    /// keeps the requested headers and sends the retry headers. Returns the headers to send.
    pub(super) fn begin_user_agent_session(
        &self,
        session: u64,
        source_url: &str,
        headers: &[(String, String)],
        retry: Option<Retry>,
    ) -> Headers {
        let state = match retry {
            Some(retry) => State {
                session,
                source_url: source_url.to_owned(),
                requested: retry.requested,
                sent: retry.sent,
                fallback_from_host_cache: false,
                user_agent_retried: true,
                host_to_remember: retry.host_to_remember,
            },
            None => {
                let requested = ua::with_default_user_agent(headers);
                let fallback_from_host_cache = ua::uses_fallback_for_host(source_url, &requested);
                let sent = if fallback_from_host_cache {
                    ua::with_fallback_user_agent(&requested)
                } else {
                    requested.clone()
                };
                State {
                    session,
                    source_url: source_url.to_owned(),
                    requested,
                    sent,
                    fallback_from_host_cache,
                    user_agent_retried: false,
                    host_to_remember: None,
                }
            }
        };
        let sent = state.sent.clone();
        *lock(&self.user_agent) = state;
        sent
    }

    /// `retryWithOtherUserAgent`: after HTTP 403/428 the same source is opened once more with the
    /// other User-Agent at the current position. Returns whether a retry was started.
    pub(super) fn try_user_agent_retry(
        &self,
        app: &AppHandle,
        session: u64,
        http_status: Option<i32>,
    ) -> bool {
        let (retry, source_url, from_cache) = {
            let state = lock(&self.user_agent);
            if state.session != session {
                return false;
            }
            let Some(retry) = ua::retry_headers(
                http_status,
                &state.sent,
                &state.requested,
                state.fallback_from_host_cache,
                state.user_agent_retried,
            ) else {
                return false;
            };
            let retry = Retry {
                requested: state.requested.clone(),
                sent: retry,
                // `fallbackUserAgentHostToRemember = source.sourceUrl.takeIf { !fallbackFromHostCache }`.
                host_to_remember: (!state.fallback_from_host_cache).then(|| state.source_url.clone()),
            };
            (retry, state.source_url.clone(), state.fallback_from_host_cache)
        };
        let Some(mut replacement) = self.current_open_request(session) else {
            return false;
        };
        if from_cache {
            ua::forget_fallback_user_agent_host(&source_url);
        }
        let position_ms = self
            .current()
            .map(|player| player.snapshot().position_ms)
            .filter(|position| *position > 0)
            .unwrap_or(replacement.start_position_ms);
        replacement.start_position_ms = position_ms.max(0);
        replacement.is_server_restart = true;
        log::warn!(
            "retrying the source with the {} User-Agent after HTTP {}",
            if from_cache { "browser" } else { "fallback" },
            http_status.unwrap_or_default()
        );
        replacement.reopen = Some(super::lifecycle::Reopen {
            session,
            user_agent: Some(retry),
        });
        let open_app = app.clone();
        std::thread::spawn(move || {
            use tauri::Manager;
            let host = open_app.state::<PlayerHost>();
            if let Err(error) = host.open(&open_app, replacement) {
                log::warn!("User-Agent retry failed to open: {error}");
            }
        });
        true
    }

    /// `snapshot`: once the retried source shows video, its host keeps the fallback UA.
    pub(super) fn maybe_remember_user_agent_host(&self, player: &NativePlayer) {
        if lock(&self.user_agent).host_to_remember.is_none() {
            return;
        }
        let loading = player.snapshot().loading;
        let (width, _) = player.video_size();
        if loading || width <= 0 {
            return;
        }
        if let Some(url) = lock(&self.user_agent).host_to_remember.take() {
            ua::remember_fallback_user_agent_host(&url);
        }
    }
}
