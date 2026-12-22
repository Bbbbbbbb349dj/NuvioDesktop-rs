//! Playback errors of a libmpv load (`NativePlayerController.eventSinkFor` +
//! `mpvEndFileErrorMessage`) and `tryFallbackToNextSourceAfterError`: when the source that
//! auto source selection picked fails before playback starts, the next source it would pick
//! plays instead, up to the configured number of further sources.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use nuvio_core::stream_auto_play::DEFAULT_SOURCE_STARTUP_TIMEOUT_SECONDS;
use nuvio_core::stream_auto_play::cache;
use nuvio_core::stream_auto_play::next_episode::{
    fallback_active, next_source_fallback_candidate, player_source_identity_key,
};
use nuvio_core::streams::{StreamItem, has_likely_expiring_playback_credentials};
use nuvio_engines::debrid::direct_resolver::{DirectDebridPlayableResult, DirectDebridPlaybackResolver};
use nuvio_player::mpv_errors::{MpvErrorLog, mpv_end_file_error_message};
use nuvio_player::{NativePlayer, PlayerBackend};
use tauri::{AppHandle, Manager};

use super::{PlayerHost, PlayerOpenRequest, lock};

/// `SOURCE_FALLBACK_POLL_COUNT` and `SOURCE_FALLBACK_POLL_INTERVAL_MS`.
const SOURCE_FALLBACK_POLL_COUNT: i32 = 30;
const SOURCE_FALLBACK_POLL_INTERVAL: Duration = Duration::from_millis(500);

/// `player_error_source_startup_timeout`, resolved by the main UI (`stream_info_labels`).
pub(super) const STARTUP_TIMEOUT_LABEL_KEY: &str = "player_error_source_startup_timeout";
const STARTUP_TIMEOUT_DEFAULT_TEXT: &str = "The source did not start within %1$d seconds.";

#[derive(Default)]
pub(super) struct State {
    session: u64,
    /// The request the session opened with (`activeSourceUrl`, `activeStream` & co.).
    request: Option<PlayerOpenRequest>,
    error_log: MpvErrorLog,
    /// `initialLoadCompleted`.
    initial_load_completed: bool,
    /// `errorMessage != null`: a playback error is on screen for this session.
    error_shown: bool,
    /// `sourceFallbackJob?.isActive`.
    running: bool,
    /// `credentialRefreshAttemptedSourceUrl` for media-server fallback.
    server_fallback_attempted_url: Option<String>,
    /// `credentialRefreshAttemptedSourceUrl` for stale/expiring links.
    credential_refresh_attempted_source_url: Option<String>,
    /// `linkCacheSourceUrl`: the source opened from the Reuse Last Link cache.
    link_cache_source_url: Option<String>,
}

impl State {
    pub(super) fn memory_stats(&self) -> (usize, usize) {
        let entries = usize::from(self.request.is_some());
        let bytes = self
            .request
            .as_ref()
            .map_or(0, |request| format!("{request:?}").len());
        (
            entries,
            bytes + self.server_fallback_attempted_url.as_ref().map_or(0, String::len),
        )
    }

    fn can_start_credential_refresh(&self, failed_url: &str) -> bool {
        if self.running || failed_url.trim().is_empty() {
            return false;
        }
        let from_link_cache = self.link_cache_source_url.as_deref() == Some(failed_url);
        if !from_link_cache && !has_likely_expiring_playback_credentials(failed_url) {
            return false;
        }
        if self.credential_refresh_attempted_source_url.as_deref() == Some(failed_url) {
            return false;
        }
        true
    }

    fn mark_credential_refresh_started(&mut self, failed_url: String) {
        self.credential_refresh_attempted_source_url = Some(failed_url);
        self.link_cache_source_url = None;
        self.running = true;
    }
}

impl PlayerHost {
    pub(super) fn begin_source_fallback_session(&self, session: u64, request: &PlayerOpenRequest) {
        let link_cache_source_url = (request.source_from_link_cache && !request.source.trim().is_empty())
            .then(|| request.source.clone());
        *lock(&self.source_fallback) = State {
            session,
            request: Some(request.clone()),
            link_cache_source_url,
            ..State::default()
        };
    }

    /// The request the session `session` opened with.
    pub(super) fn current_open_request(&self, session: u64) -> Option<PlayerOpenRequest> {
        let state = lock(&self.source_fallback);
        (state.session == session)
            .then(|| state.request.clone())
            .flatten()
    }

    pub(super) fn on_mpv_log(&self, prefix: &str, level: i32, text: &str) {
        lock(&self.source_fallback).error_log.on_log(prefix, level, text);
        self.note_source_log(text);
    }

    pub(super) fn mark_initial_load_completed(&self, session: u64) {
        let mut state = lock(&self.source_fallback);
        if state.session == session {
            state.initial_load_completed = true;
        }
    }

    pub(super) fn initial_load_completed(&self, session: u64) -> bool {
        let state = lock(&self.source_fallback);
        state.session == session && state.initial_load_completed
    }

    /// `errorMessage = …` for the session on screen (cleared by the next source, like upstream).
    pub(super) fn mark_playback_error_shown(&self) {
        lock(&self.source_fallback).error_shown = true;
    }

    /// `errorMessage != null` for the session `session`.
    pub(super) fn playback_error_shown(&self, session: u64) -> bool {
        let state = lock(&self.source_fallback);
        state.session == session && state.error_shown
    }

    /// `!initialLoadCompleted && errorMessage == null` when the startup timer of `session` ends.
    fn source_startup_timed_out(&self, session: u64) -> bool {
        let state = lock(&self.source_fallback);
        state.session == session && !state.initial_load_completed && !state.error_shown
    }

    /// `getString(Res.string.player_error_source_startup_timeout, startupTimeoutSeconds)`.
    fn source_startup_timeout_message(&self, seconds: i32) -> String {
        self.stream_info_label(STARTUP_TIMEOUT_LABEL_KEY, STARTUP_TIMEOUT_DEFAULT_TEXT)
            .replace("%1$d", &seconds.to_string())
    }

    /// The startup timer of the `activePlaybackKey`/`activeSourceUrl` effect
    /// (`PlayerScreenRuntimeEffects.kt:171-179`): a source that has not finished loading without
    /// an error after `streamAutoPlayFallbackStartupTimeoutSeconds` counts as failed for source
    /// fallback. It has an effect only where that fallback applies.
    pub(super) fn arm_source_startup_timeout(
        &self,
        app: &AppHandle,
        session: u64,
        closed: tokio_util::sync::CancellationToken,
    ) {
        let seconds = app
            .state::<crate::auth::Shell>()
            .active()
            .and_then(|api| crate::api::load_stream_auto_play_settings(&api).ok())
            .map_or(DEFAULT_SOURCE_STARTUP_TIMEOUT_SECONDS, |settings| {
                settings.fallback_startup_timeout_seconds
            });
        let message = self.source_startup_timeout_message(seconds);
        let delay = Duration::from_secs(u64::try_from(seconds).unwrap_or(0));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::select! {
                () = closed.cancelled() => return,
                () = tokio::time::sleep(delay) => {}
            }
            let host = app.state::<PlayerHost>();
            if host.session.load(Ordering::SeqCst) != session || !host.source_startup_timed_out(session) {
                return;
            }
            if host.try_fallback_to_next_source(&app, session, &message) {
                log::info!("source did not start within {seconds}s, trying the next source");
            }
        });
    }

    /// `mpvEndFileError`: the error text, unless the next matching source is tried instead
    /// (`showErrorUnlessSourceFallback`).
    pub(super) fn on_end_file_error(&self, app: &AppHandle, session: u64, code: i32) {
        let error_texts = self.hud_texts().error_texts();
        let (message, http_status) = {
            let state = lock(&self.source_fallback);
            if state.session != session {
                return;
            }
            (
                mpv_end_file_error_message(code, state.error_log.log_line(), &error_texts),
                nuvio_player::mpv_errors::mpv_http_status_code(state.error_log.log_line()),
            )
        };
        // `retryWithOtherUserAgent` runs before the error reaches `onError`
        // (`NativePlayerController.kt:150-155`).
        if self.try_user_agent_retry(app, session, http_status) {
            return;
        }
        // The message quotes libmpv's last error, with the source as it was given.
        log::warn!(
            "mpv_error code={code}{} message={}",
            self.source_trouble(session).unwrap_or_default(),
            nuvio_net::log_privacy::redact_source_line(&message).replace('\n', " ")
        );
        if let Some(request) = self.current_open_request(session)
            && crate::servers_playback::is_server_source(Some(&request.source))
        {
            if self.try_server_fallback(app, session, &request, &message) {
                return;
            }
            self.show_playback_error(message);
            return;
        }
        // `tryNextUsenetReleaseAfterError` comes first for an engine URL. libmpv shows no response
        // headers, so the engine is asked for its verdict (`X-Usenet-Failure`) before deciding.
        if let Some(request) = self.current_open_request(session)
            && nuvio_engines::usenet::engine_urls::is_session(&request.source)
        {
            let app = app.clone();
            tauri::async_runtime::spawn(
                async move { usenet_after_error(app, session, request, message).await },
            );
            return;
        }
        if self.try_refresh_expired_link_after_error(app, session, &message) {
            return;
        }
        if self.try_fallback_to_next_source(app, session, &message) {
            return;
        }
        self.show_source_error(app, session, message);
    }

    /// The end of `onError` (`PlayerScreenRuntimeUi.kt:717-726`): the error is shown and the failed
    /// link is not kept for Reuse Last Link, which would open it again the next time.
    fn show_source_error(&self, app: &AppHandle, session: u64, message: String) {
        if let Some(api) = app.state::<crate::auth::Shell>().active()
            && let Some(request) = self.current_open_request(session)
        {
            remove_failed_link(&api, &request);
        }
        self.show_playback_error(message);
    }

    /// TST-37, a deliberate deviation (`PARITY_LEDGER.md`): the link kept for Reuse Last Link is
    /// forgotten when its source is left before it showed a video frame. Upstream keeps it from the
    /// moment the source is picked and drops it on an error only, so a source that stalls without
    /// one opens by itself again the next time.
    pub(super) fn forget_unstarted_link(&self, app: &AppHandle, session: u64, player: &NativePlayer) {
        if self.showed_a_frame(session, player) {
            return;
        }
        if let Some(api) = app.state::<crate::auth::Shell>().active()
            && let Some(request) = self.current_open_request(session)
            && forget_kept_link(&api, &request)
        {
            log::info!(
                "player session {session}: Reuse Last Link forgets its source, which showed no video frame"
            );
        }
    }

    /// [`PlayerHost::forget_unstarted_link`] for a source that gives way to `next` in the player;
    /// one that is opened again (the other User-Agent) is still the kept one.
    pub(super) fn forget_replaced_link(
        &self,
        app: &AppHandle,
        session: u64,
        player: &NativePlayer,
        next: &PlayerOpenRequest,
    ) {
        if self
            .current_open_request(session)
            .is_some_and(|request| !opens_same_source(&request, next))
        {
            self.forget_unstarted_link(app, session, player);
        }
    }

    // tryRefreshExpiredLinkAfterError (PlayerScreenRuntimeEffects.kt:1033-1119):
    // a Reuse Last Link URL or one with likely-expiring query credentials is re-fetched from
    // its add-on and re-resolved (debrid force-refresh). Source fallback waits while this runs.
    fn try_refresh_expired_link_after_error(&self, app: &AppHandle, session: u64, message: &str) -> bool {
        let Some(request) = self.current_open_request(session) else {
            return false;
        };
        let failed_url = request.source.clone();
        if failed_url.trim().is_empty() {
            return false;
        }
        if request
            .progress
            .as_ref()
            .is_none_or(|progress| progress.video_id.trim().is_empty())
        {
            return false;
        }
        {
            let mut state = lock(&self.source_fallback);
            if state.session != session {
                return false;
            }
            if state.running {
                return true;
            }
            if !state.can_start_credential_refresh(&failed_url) {
                return false;
            }
            state.mark_credential_refresh_started(failed_url.clone());
        }
        if let Some(api) = app.state::<crate::auth::Shell>().active() {
            remove_failed_link(&api, &request);
        }
        log::info!("player session {session}: the link failed, asking its addon for a new one");
        let app = app.clone();
        let message = message.to_owned();
        tauri::async_runtime::spawn(async move {
            refresh_expired_link(app, session, request, failed_url, message).await;
        });
        true
    }

    /// `retryServerSourceAfterError`: a media-server direct play that fails is prepared again
    /// transitively (`ServerPlayback.fallback`) and reopened at the same position.
    fn try_server_fallback(
        &self,
        app: &AppHandle,
        session: u64,
        request: &PlayerOpenRequest,
        message: &str,
    ) -> bool {
        let failed_url = request.source.clone();
        let saved_position_ms = self
            .current()
            .map(|player| player.snapshot().position_ms.max(0))
            .unwrap_or(0);
        {
            let mut state = lock(&self.source_fallback);
            if state.session != session {
                return false;
            }
            if state.running {
                return true;
            }
            if state.server_fallback_attempted_url.as_deref() == Some(failed_url.as_str()) {
                return false;
            }
            state.server_fallback_attempted_url = Some(failed_url.clone());
            state.running = true;
        }
        let app = app.clone();
        let message = message.to_owned();
        tauri::async_runtime::spawn(async move {
            let host = app.state::<PlayerHost>();
            let Some(api) = app.state::<crate::auth::Shell>().active() else {
                lock(&host.source_fallback).running = false;
                return;
            };
            let playback = crate::servers_playback::fallback(&api, &failed_url).await;
            if host
                .current_open_request(session)
                .is_none_or(|request| request.source != failed_url)
            {
                lock(&host.source_fallback).running = false;
                return;
            }
            if host.session.load(Ordering::SeqCst) != session {
                if let Some(playback) = playback {
                    crate::servers_playback::stop(Some(&playback.url));
                }
                return;
            }
            let Some(playback) = playback else {
                lock(&host.source_fallback).running = false;
                host.show_playback_error(message);
                return;
            };
            let Some(mut replacement) = host.current_open_request(session) else {
                crate::servers_playback::stop(Some(&playback.url));
                lock(&host.source_fallback).running = false;
                return;
            };
            replacement.source = playback.url.clone();
            replacement.headers = playback
                .headers
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            replacement.external_subtitles = playback.subtitles.clone();
            replacement.start_position_ms = saved_position_ms;
            replacement.start_progress_fraction = None;
            replacement.is_server_restart = true;
            replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
            if let Some(progress) = replacement.progress.as_mut() {
                progress.last_source_url = Some(playback.url.clone());
            }
            log::info!(
                "server source failed, falling back to {:?} at {saved_position_ms}ms",
                playback.play_method
            );
            let open_app = app.clone();
            std::thread::spawn(move || {
                if let Err(error) = open_app.state::<PlayerHost>().open(&open_app, replacement) {
                    log::warn!("server fallback failed to open: {error}");
                }
            });
        });
        true
    }

    /// `tryFallbackToNextSourceAfterError`.
    fn try_fallback_to_next_source(&self, app: &AppHandle, session: u64, message: &str) -> bool {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return false;
        };
        let request = {
            let mut state = lock(&self.source_fallback);
            if state.session != session {
                return false;
            }
            if state.running {
                return true;
            }
            if state.initial_load_completed {
                return false;
            }
            let Some(request) = state.request.clone() else {
                return false;
            };
            if !request.source_auto_selected || request.stream.is_none() || request.progress.is_none() {
                return false;
            }
            let Ok(settings) = crate::api::load_stream_auto_play_settings(&api) else {
                return false;
            };
            // `streamAutoPlayFallbackActive` reads the external player choice of the player settings.
            let external =
                crate::api::load_player_settings(&api).is_ok_and(|player| player.external_player_enabled);
            if !fallback_active(&settings, external)
                || request.source_fallback_attempts >= settings.fallback_max_sources
            {
                return false;
            }
            state.running = true;
            request
        };
        let app = app.clone();
        let message = message.to_owned();
        tauri::async_runtime::spawn(async move {
            run(app, session, request, message).await;
        });
        true
    }
}

/// The error of an engine URL (`UsenetPlayback.onPlaybackFailure`, then
/// `showErrorUnlessSourceFallback`): the engine's verdict is remembered, the release that failed
/// for good gives way to the next one of its automatic Usenet fallback from the current position,
/// and otherwise the usual source fallback or error follows.
async fn usenet_after_error(app: AppHandle, session: u64, request: PlayerOpenRequest, message: String) {
    let failed_url = request.source.clone();
    let kind = crate::usenet_platform::probe_failure_kind(&failed_url).await;
    if let Some(platform) = crate::usenet_platform::shared() {
        platform.on_playback_failure(&failed_url, kind.as_deref());
    }
    let host = app.state::<PlayerHost>();
    let current = || {
        host.session.load(Ordering::SeqCst) == session
            && host
                .current_open_request(session)
                .is_some_and(|open| open.source == failed_url)
    };
    if !current() {
        return;
    }
    if kind.is_some()
        && let Some(api) = app.state::<crate::auth::Shell>().active()
    {
        let season = request
            .progress
            .as_ref()
            .and_then(|progress| progress.season_number);
        let episode = request
            .progress
            .as_ref()
            .and_then(|progress| progress.episode_number);
        match crate::usenet_platform::next_release_after_playback_failure(
            &app,
            &api,
            &failed_url,
            season,
            episode,
        )
        .await
        {
            crate::usenet_platform::PlayerFallback::NotApplicable => {}
            crate::usenet_platform::PlayerFallback::Next(next) => {
                // The user switched source or left meanwhile; that choice wins.
                if current() {
                    log::info!(
                        "Usenet release failed, falling back to {}",
                        nuvio_net::log_releases::release_label(&next)
                    );
                    play_usenet_replacement(&app, session, request, *next);
                }
                return;
            }
            crate::usenet_platform::PlayerFallback::Exhausted(failure) => {
                if current() {
                    let text = host.hud_texts().usenet_exhausted_message(&failure, &message);
                    host.show_playback_error(text);
                }
                return;
            }
        }
    }
    if host.try_fallback_to_next_source(&app, session, &message) {
        return;
    }
    host.show_source_error(&app, session, message);
}

/// `playReplacementSource` for the next Usenet release: before playback has started the pending
/// resume position is kept, otherwise playback continues from the current position. An engine
/// link is never kept for reuse.
fn play_usenet_replacement(app: &AppHandle, session: u64, request: PlayerOpenRequest, stream: StreamItem) {
    let host = app.state::<PlayerHost>();
    let Some(url) = stream.playable_direct_url().map(str::to_owned) else {
        return;
    };
    let mut replacement = request;
    if host.initial_load_completed(session) {
        replacement.start_position_ms = host
            .current()
            .map(|player| player.snapshot().position_ms.max(0))
            .unwrap_or(replacement.start_position_ms);
        replacement.start_progress_fraction = None;
    }
    replacement.source = url;
    replacement.torrent = None;
    replacement.headers = Vec::new();
    replacement.behavior_hints = stream.behavior_hints.clone();
    replacement.external_subtitles = stream.external_subtitles.clone();
    if let Some(progress) = replacement.progress.as_mut() {
        progress.provider_name = Some(stream.addon_name.clone());
        progress.provider_addon_id = Some(stream.addon_id.clone());
        progress.last_stream_title = Some(stream.label().to_owned());
        progress.last_stream_subtitle = stream.description.clone();
        progress.last_source_url = Some(replacement.source.clone());
    }
    replacement.stream = Some(stream);
    replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
    let open_app = app.clone();
    std::thread::spawn(move || {
        if let Err(error) = open_app.state::<PlayerHost>().open(&open_app, replacement) {
            log::warn!("Usenet fallback failed to open: {error}");
        }
    });
}

struct ExpectedRefresh {
    addon_id: Option<String>,
    addon_name: String,
    stream_title: String,
    binge_group: Option<String>,
    info_hash: Option<String>,
    filename: Option<String>,
}

fn expected_refresh(request: &PlayerOpenRequest) -> ExpectedRefresh {
    let stream = request.stream.as_ref();
    let progress = request.progress.as_ref();
    ExpectedRefresh {
        addon_id: stream
            .map(|stream| stream.addon_id.clone())
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                progress
                    .and_then(|progress| progress.provider_addon_id.clone())
                    .filter(|value| !value.trim().is_empty())
            }),
        addon_name: stream
            .map(|stream| stream.addon_name.clone())
            .filter(|value| !value.trim().is_empty())
            .or_else(|| progress.and_then(|progress| progress.provider_name.clone()))
            .unwrap_or_default(),
        stream_title: stream
            .map(|stream| stream.label().to_string())
            .filter(|value| !value.trim().is_empty())
            .or_else(|| progress.and_then(|progress| progress.last_stream_title.clone()))
            .unwrap_or_default(),
        binge_group: stream.and_then(|stream| stream.behavior_hints.binge_group.clone()),
        info_hash: stream
            .and_then(|stream| stream.info_hash.clone())
            .or_else(|| request.torrent.as_ref().map(|torrent| torrent.info_hash.clone())),
        filename: stream
            .and_then(|stream| stream.behavior_hints.filename.clone())
            .or_else(|| request.behavior_hints.filename.clone()),
    }
}

fn find_credential_refresh_candidate(
    streams: &[StreamItem],
    failed_url: &str,
    expected: &ExpectedRefresh,
    debrid_settings: &nuvio_engines::debrid::DebridSettings,
) -> Option<StreamItem> {
    let mut best: Option<(i32, StreamItem)> = None;
    for stream in streams {
        let fresh_url = stream
            .playable_direct_url()
            .is_some_and(|url| !url.trim().is_empty() && url != failed_url);
        let can_resolve =
            DirectDebridPlaybackResolver::should_resolve_to_playable_stream(debrid_settings, stream);
        if !fresh_url && !stream.debrid_resolved && !can_resolve {
            continue;
        }
        let provider_matches = match expected.addon_id.as_deref() {
            Some(addon_id) if !addon_id.trim().is_empty() => stream.addon_id == addon_id,
            _ => stream.addon_name == expected.addon_name,
        };
        if !provider_matches {
            continue;
        }
        let mut score = 100i32;
        if expected
            .info_hash
            .as_deref()
            .is_some_and(|hash| !hash.trim().is_empty())
            && stream.info_hash.as_deref().is_some_and(|value| {
                value.eq_ignore_ascii_case(expected.info_hash.as_deref().unwrap_or_default())
            })
        {
            score += 60;
        }
        if stream.label() == expected.stream_title {
            score += 40;
        }
        if expected
            .filename
            .as_deref()
            .is_some_and(|filename| !filename.trim().is_empty())
            && stream.behavior_hints.filename.as_deref() == expected.filename.as_deref()
        {
            score += 30;
        }
        if expected
            .binge_group
            .as_deref()
            .is_some_and(|group| !group.trim().is_empty())
            && stream.behavior_hints.binge_group.as_deref() == expected.binge_group.as_deref()
        {
            score += 20;
        }
        if stream
            .playable_direct_url()
            .is_some_and(has_likely_expiring_playback_credentials)
        {
            score += 5;
        }
        if best.as_ref().is_none_or(|(best_score, _)| score > *best_score) {
            best = Some((score, stream.clone()));
        }
    }
    best.map(|(_, stream)| stream)
}

async fn refresh_expired_link(
    app: AppHandle,
    session: u64,
    request: PlayerOpenRequest,
    failed_url: String,
    message: String,
) {
    let host = app.state::<PlayerHost>();
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        lock(&host.source_fallback).running = false;
        return;
    };
    let Some(progress) = request.progress.clone() else {
        lock(&host.source_fallback).running = false;
        return;
    };
    let expected = expected_refresh(&request);
    let debrid_settings = crate::debrid::load_settings(&api);
    host.load_sources(&app, true);
    let mut candidate: Option<StreamItem> = None;
    let mut polls = 0;
    while polls < 30 {
        if host.session.load(Ordering::SeqCst) != session
            || host
                .current_open_request(session)
                .is_none_or(|current| current.source != failed_url)
        {
            lock(&host.source_fallback).running = false;
            return;
        }
        let (streams, finished) = {
            let state = lock(&host.sources);
            (state.streams_snapshot(), state.search_finished())
        };
        let found = find_credential_refresh_candidate(&streams, &failed_url, &expected, &debrid_settings);
        if found.is_some() || finished {
            candidate = found;
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        polls += 1;
    }
    if host.session.load(Ordering::SeqCst) != session
        || host
            .current_open_request(session)
            .is_none_or(|current| current.source != failed_url)
    {
        lock(&host.source_fallback).running = false;
        return;
    }
    let stream = if let Some(candidate) = candidate {
        let unresolved = if candidate.debrid_resolved {
            let mut unresolved = candidate;
            unresolved.url = None;
            unresolved.debrid_resolved = false;
            unresolved
        } else {
            candidate
        };
        let resolver = app.state::<crate::debrid::DebridShell>().resolver();
        match resolver
            .resolve_to_playable_stream(
                &debrid_settings,
                &unresolved,
                progress.season_number,
                progress.episode_number,
                true,
            )
            .await
        {
            DirectDebridPlayableResult::Success { stream } => Some(*stream),
            _ => None,
        }
    } else {
        None
    };
    if host.session.load(Ordering::SeqCst) != session
        || host
            .current_open_request(session)
            .is_none_or(|current| current.source != failed_url)
    {
        lock(&host.source_fallback).running = false;
        return;
    }
    let refreshed_url = stream
        .as_ref()
        .and_then(|stream| stream.playable_direct_url())
        .map(str::to_owned);
    let valid = stream.is_some()
        && refreshed_url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty() && url != failed_url);
    if !valid {
        lock(&host.source_fallback).running = false;
        if host.try_fallback_to_next_source(&app, session, &message) {
            return;
        }
        host.show_playback_error(message);
        return;
    }
    let Some(stream) = stream else { return };
    let Some(url) = refreshed_url else { return };
    // `playReplacementSource` (`PlayerScreenRuntimeSourceFallback.kt:33-36`): once playback started
    // it continues from the current position; before that the pending position and percentage stay.
    let load_completed = host.initial_load_completed(session);
    let saved_position_ms = if load_completed {
        host.current()
            .map(|player| player.snapshot().position_ms.max(0))
            .unwrap_or(0)
    } else {
        request.start_position_ms.max(0)
    };
    if let Ok(settings) = crate::api::load_stream_auto_play_settings(&api)
        && settings.reuse_last_link_enabled
        && !stream.addon_id.starts_with("server:")
        && let Some(key) = link_cache_key(&request)
    {
        let entry = cache::CachedStreamLink {
            url: url.clone(),
            stream_name: stream.label().to_string(),
            addon_name: stream.addon_name.clone(),
            addon_id: stream.addon_id.clone(),
            cached_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as i64)
                .unwrap_or(0),
            request_headers: stream
                .behavior_hints
                .proxy_headers
                .as_ref()
                .and_then(|headers| headers.request.clone())
                .unwrap_or_default(),
            response_headers: stream
                .behavior_hints
                .proxy_headers
                .as_ref()
                .and_then(|headers| headers.response.clone())
                .unwrap_or_default(),
            filename: stream.behavior_hints.filename.clone(),
            video_hash: stream.behavior_hints.video_hash.clone(),
            video_size: stream.behavior_hints.video_size,
            info_hash: stream.p2p_info_hash(),
            file_idx: stream.p2p_file_idx(),
            binge_group: stream.behavior_hints.binge_group.clone(),
            addon_logo: stream.addon_logo.clone(),
            stream_description: stream.description.clone(),
            stream_type: stream.stream_type.clone(),
            content_language: request_content_language(&api, &request),
            clear_keys: stream.behavior_hints.clear_keys.clone(),
            ..Default::default()
        };
        if let Ok(payload) = entry.to_storage_json() {
            let _ = api.set_setting(&key, &payload);
        }
    }
    let mut replacement = request.clone();
    replacement.source = url.clone();
    replacement.torrent = None;
    replacement.headers = stream
        .behavior_hints
        .proxy_headers
        .as_ref()
        .and_then(|proxy| proxy.request.as_ref())
        .map(|map| {
            map.iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default();
    replacement.behavior_hints = stream.behavior_hints.clone();
    replacement.external_subtitles = stream.external_subtitles.clone();
    replacement.start_position_ms = saved_position_ms;
    if load_completed {
        replacement.start_progress_fraction = None;
    }
    replacement.source_from_link_cache = false;
    if let Some(progress) = replacement.progress.as_mut() {
        progress.provider_name = Some(stream.addon_name.clone());
        progress.provider_addon_id = Some(stream.addon_id.clone());
        progress.last_stream_title = Some(stream.label().to_string());
        progress.last_stream_subtitle = stream.description.clone();
        progress.last_source_url = Some(url.clone());
    }
    let label = nuvio_net::log_releases::release_label(&stream);
    replacement.stream = Some(stream);
    replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
    log::info!("expired link refreshed, reopening {label} at {saved_position_ms}ms");
    let open_app = app.clone();
    std::thread::spawn(move || {
        if let Err(error) = open_app.state::<PlayerHost>().open(&open_app, replacement) {
            log::warn!("expired link refresh failed to open: {error}");
            lock(&open_app.state::<PlayerHost>().source_fallback).running = false;
        }
    });
}

/// The player's `contentLanguage` for the Reuse Last Link entry.
fn request_content_language(api: &crate::api::ApiState, request: &PlayerOpenRequest) -> Option<String> {
    let progress = request.progress.as_ref()?;
    crate::stream_auto_play::launch_content_language(
        api,
        &progress.parent_meta_type,
        &progress.parent_meta_id,
    )
}

/// `removeFailedStreamFromCache`.
fn remove_failed_link(api: &crate::api::ApiState, request: &PlayerOpenRequest) {
    if let Some(key) = link_cache_key(request) {
        let _ = api.remove_setting(&key);
    }
}

fn torrent_hash(request: &PlayerOpenRequest) -> Option<String> {
    let torrent = request.torrent.as_ref()?;
    Some(torrent.info_hash.trim().to_ascii_lowercase())
}

fn opens_same_source(one: &PlayerOpenRequest, other: &PlayerOpenRequest) -> bool {
    one.source.trim() == other.source.trim() && torrent_hash(one) == torrent_hash(other)
}

/// Removes the link kept for the title or episode of `request` if it is the source `request`
/// opened. Another one stays: a source that is never kept (a media server's, a shared one) may have
/// played over it.
fn forget_kept_link(api: &crate::api::ApiState, request: &PlayerOpenRequest) -> bool {
    let Some(key) = link_cache_key(request) else {
        return false;
    };
    let Some(entry) = api
        .get_setting(&key)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<cache::CachedStreamLink>(&raw).ok())
    else {
        return false;
    };
    keeps_source(&entry, request, &crate::usenet::sources(api)) && api.remove_setting(&key).is_ok()
}

/// Whether `entry` is the source `request` opened: the same link, torrent or built-in release.
fn keeps_source(
    entry: &cache::CachedStreamLink,
    request: &PlayerOpenRequest,
    usenet: &nuvio_engines::usenet::model::UsenetSourceConfiguration,
) -> bool {
    let filled = |text: &str| !text.trim().is_empty();
    if let Some(kept) = entry.nzb_url.as_deref().filter(|kept| filled(kept)) {
        return request
            .stream
            .as_ref()
            .and_then(|stream| stream.nzb_url.as_deref())
            .is_some_and(|nzb| nuvio_engines::usenet::kept_links::without_api_keys(nzb, usenet) == kept);
    }
    if filled(&entry.url) {
        return request.torrent.is_none() && entry.url.trim() == request.source.trim();
    }
    let kept = entry
        .info_hash
        .as_deref()
        .map(str::trim)
        .filter(|kept| filled(kept));
    kept.is_some_and(|kept| torrent_hash(request).is_some_and(|hash| hash.eq_ignore_ascii_case(kept)))
}

fn link_cache_key(request: &PlayerOpenRequest) -> Option<String> {
    let progress = request.progress.as_ref()?;
    Some(cache::stream_link_key(&cache::content_key(
        &progress.content_type,
        &progress.video_id,
        Some(&progress.parent_meta_id),
        progress.season_number,
        progress.episode_number,
    )))
}

async fn run(app: AppHandle, session: u64, request: PlayerOpenRequest, message: String) {
    let host = app.state::<PlayerHost>();
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return;
    };
    let current = || host.session.load(Ordering::SeqCst) == session;
    let Ok(settings) = crate::api::load_stream_auto_play_settings(&api) else {
        return;
    };
    let (Some(progress), Some(failed)) = (request.progress.clone(), request.stream.clone()) else {
        return;
    };
    let failed_url = request.source.clone();
    let mut tried: HashSet<String> = request.source_fallback_tried.iter().cloned().collect();
    if let Some(key) = player_source_identity_key(&failed) {
        tried.insert(key);
    }
    let failed_info_hash = failed.p2p_info_hash();
    let failed_addon_id = failed.addon_id.clone();
    let mut attempts = request.source_fallback_attempts;

    let installed: Vec<String> = api
        .repository()
        .active_addons()
        .unwrap_or_default()
        .into_iter()
        .map(|addon| addon.display_title())
        .collect();
    let resolver = app.state::<crate::debrid::DebridShell>().resolver();
    let debrid_settings = crate::debrid::load_settings(&api);

    // `PlayerScreenRuntimeSourceFallback.kt:136-191`: joins the shared source search through the
    // Sources panel (`PlayerStreamsRepository.loadSources`), so results the Streams screen already
    // found are reused, and every 500 ms tries the best candidate of the groups found so far, in
    // their `orderAddonStreams` order, media servers included.
    host.load_sources(&app, false);
    let mut polls = 0;
    while attempts < settings.fallback_max_sources && current() {
        if host
            .current_open_request(session)
            .is_none_or(|open| open.source != failed_url)
        {
            host.stop_sources_loading(&app, session);
            return;
        }
        let (streams, search_done) = {
            let state = lock(&host.sources);
            (state.streams_snapshot(), state.search_finished())
        };
        let Some(next) = next_source_fallback_candidate(
            &streams,
            &settings,
            &tried,
            Some(&failed_addon_id),
            failed_info_hash.as_deref(),
            &installed,
            debrid_settings.can_resolve_playable_links(),
            debrid_settings.active_resolver_provider_id(),
        ) else {
            if search_done || polls >= SOURCE_FALLBACK_POLL_COUNT {
                break;
            }
            tokio::time::sleep(SOURCE_FALLBACK_POLL_INTERVAL).await;
            polls += 1;
            continue;
        };
        if let Some(key) = player_source_identity_key(&next) {
            tried.insert(key);
        }
        attempts += 1;
        let playable = if next.is_usenet() {
            // The engine remembers a release that cannot play; the next one is tried.
            crate::usenet_platform::prepare_quietly(
                &api,
                &next,
                progress.season_number,
                progress.episode_number,
            )
            .await
        } else {
            match resolver
                .resolve_to_playable_stream(
                    &debrid_settings,
                    &next,
                    progress.season_number,
                    progress.episode_number,
                    false,
                )
                .await
            {
                DirectDebridPlayableResult::Success { stream } => Some(*stream),
                _ => None,
            }
        };
        let Some(playable) = playable else {
            log::debug!(
                "fallback source from {} has no playable link, trying the next one",
                next.addon_name
            );
            continue;
        };
        let Some(url) = playable.playable_direct_url().map(str::to_owned) else {
            continue;
        };
        if url == failed_url {
            continue;
        }
        if !current() {
            return;
        }
        host.stop_sources_loading(&app, session);
        log::info!(
            "source failed to start, falling back to {}",
            nuvio_net::log_releases::release_label(&playable)
        );
        // `playReplacementSource`, before playback started: the pending resume position is kept.
        if settings.reuse_last_link_enabled
            && !playable.addon_id.starts_with("server:")
            && !nuvio_engines::usenet::engine_urls::is_session(&url)
            && let Some(key) = link_cache_key(&request)
        {
            let entry = cache::CachedStreamLink {
                url: url.clone(),
                stream_name: playable.label().to_owned(),
                addon_name: playable.addon_name.clone(),
                addon_id: playable.addon_id.clone(),
                cached_at_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as i64)
                    .unwrap_or(0),
                request_headers: playable
                    .behavior_hints
                    .proxy_headers
                    .as_ref()
                    .and_then(|headers| headers.request.clone())
                    .unwrap_or_default(),
                response_headers: playable
                    .behavior_hints
                    .proxy_headers
                    .as_ref()
                    .and_then(|headers| headers.response.clone())
                    .unwrap_or_default(),
                filename: playable.behavior_hints.filename.clone(),
                video_hash: playable.behavior_hints.video_hash.clone(),
                video_size: playable.behavior_hints.video_size,
                info_hash: playable.p2p_info_hash(),
                file_idx: playable.p2p_file_idx(),
                binge_group: playable.behavior_hints.binge_group.clone(),
                addon_logo: playable.addon_logo.clone(),
                stream_description: playable.description.clone(),
                stream_type: playable.stream_type.clone(),
                content_language: request_content_language(&api, &request),
                clear_keys: playable.behavior_hints.clear_keys.clone(),
                ..Default::default()
            };
            if let Ok(payload) = entry.to_storage_json() {
                let _ = api.set_setting(&key, &payload);
            }
        }
        let mut replacement = request.clone();
        replacement.source = url;
        replacement.torrent = None;
        replacement.headers = playable
            .behavior_hints
            .proxy_headers
            .as_ref()
            .and_then(|proxy| proxy.request.as_ref())
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        replacement.behavior_hints = playable.behavior_hints.clone();
        replacement.external_subtitles = playable.external_subtitles.clone();
        if let Some(progress) = replacement.progress.as_mut() {
            progress.provider_name = Some(playable.addon_name.clone());
            progress.provider_addon_id = Some(playable.addon_id.clone());
            progress.last_stream_title = Some(playable.label().to_owned());
            progress.last_stream_subtitle = playable.description.clone();
            progress.last_source_url = Some(replacement.source.clone());
        }
        replacement.stream = Some(playable);
        replacement.source_fallback_tried = tried.into_iter().collect();
        replacement.source_fallback_attempts = attempts;
        replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
        let open_app = app.clone();
        std::thread::spawn(move || {
            if let Err(error) = open_app.state::<PlayerHost>().open(&open_app, replacement) {
                log::warn!("source fallback failed to open: {error}");
            }
        });
        return;
    }
    if !current() {
        return;
    }
    host.stop_sources_loading(&app, session);
    lock(&host.source_fallback).running = false;
    // The last source that failed may have been saved for reuse.
    remove_failed_link(&api, &request);
    host.show_playback_error(message);
}

#[cfg(test)]
mod credential_refresh_tests {
    use super::*;

    fn stream(addon_id: &str, addon_name: &str, name: &str, url: Option<&str>) -> StreamItem {
        StreamItem {
            name: Some(name.into()),
            url: url.map(str::to_owned),
            addon_id: addon_id.into(),
            addon_name: addon_name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn expired_refresh_candidate_matches_upstream_filtering_and_scoring() {
        let settings = nuvio_engines::debrid::DebridSettings::default();
        let failed = "https://example.invalid/old.mp4?token=old";
        let expected = ExpectedRefresh {
            addon_id: Some("addon-a".into()),
            addon_name: "Addon A".into(),
            stream_title: "1080p".into(),
            binge_group: Some("show-s1".into()),
            info_hash: Some("abc".into()),
            filename: Some("episode.mkv".into()),
        };
        let mut wrong_provider = stream(
            "addon-b",
            "Addon B",
            "1080p",
            Some("https://example.invalid/a.mp4"),
        );
        wrong_provider.behavior_hints.filename = Some("episode.mkv".into());
        let stale_no_resolve = stream("addon-a", "Addon A", "1080p", Some(failed));
        let fresh = stream(
            "addon-a",
            "Addon A",
            "720p",
            Some("https://example.invalid/b.mp4?token=new"),
        );
        let mut best = stream(
            "addon-a",
            "Addon A",
            "1080p",
            Some("https://example.invalid/c.mp4"),
        );
        best.info_hash = Some("ABC".into());
        best.behavior_hints.filename = Some("episode.mkv".into());
        best.behavior_hints.binge_group = Some("show-s1".into());
        let streams = vec![wrong_provider, stale_no_resolve, fresh, best];
        let found = find_credential_refresh_candidate(&streams, failed, &expected, &settings).unwrap();
        assert_eq!(found.url.as_deref(), Some("https://example.invalid/c.mp4"));
        let mut resolved = stream("addon-a", "Addon A", "1080p", None);
        resolved.debrid_resolved = true;
        let found = find_credential_refresh_candidate(&[resolved], failed, &expected, &settings).unwrap();
        assert!(found.debrid_resolved);
    }

    #[test]
    fn expired_link_refresh_and_late_fallback_ordering_matches_upstream() {
        let mut state = State::default();
        let expiring = "https://example.invalid/video.mp4?token=old";
        assert!(state.can_start_credential_refresh(expiring));
        state.mark_credential_refresh_started(expiring.into());
        assert!(state.running);
        assert!(!state.can_start_credential_refresh(expiring));
        assert_eq!(
            state.credential_refresh_attempted_source_url.as_deref(),
            Some(expiring)
        );
        let mut cache_state = State {
            link_cache_source_url: Some("https://example.invalid/reused.mp4".into()),
            ..Default::default()
        };
        assert!(cache_state.can_start_credential_refresh("https://example.invalid/reused.mp4"));
        cache_state.mark_credential_refresh_started("https://example.invalid/reused.mp4".into());
        assert!(!cache_state.can_start_credential_refresh("https://example.invalid/reused.mp4"));
        let fallback = State {
            running: true,
            ..Default::default()
        };
        assert!(!fallback.can_start_credential_refresh(expiring));
        assert_eq!(fallback.credential_refresh_attempted_source_url, None);
        assert!(!State::default().can_start_credential_refresh("https://example.invalid/plain.mp4"));
    }

    fn host_with_session(session: u64) -> PlayerHost {
        let host = PlayerHost::new(crate::natives::NativeLocator::discover(None));
        let request: PlayerOpenRequest =
            serde_json::from_str(r#"{"source":"http://127.0.0.1:9/video.mkv","sourceAutoSelected":true}"#)
                .unwrap();
        host.begin_source_fallback_session(session, &request);
        host
    }

    // STR-06: `!initialLoadCompleted && errorMessage == null` when the startup timer ends.
    #[test]
    fn source_startup_timeout_applies_only_before_the_first_load_and_without_an_error() {
        let host = host_with_session(3);
        assert!(host.source_startup_timed_out(3));
        assert!(!host.source_startup_timed_out(2), "an older session's timer");

        host.mark_initial_load_completed(3);
        assert!(!host.source_startup_timed_out(3), "the source started");

        let host = host_with_session(4);
        host.show_playback_error("boom".into());
        assert!(!host.source_startup_timed_out(4), "an error is already shown");

        // The next source (a new session) clears both, like the keyed effect upstream.
        let next: PlayerOpenRequest =
            serde_json::from_str(r#"{"source":"http://127.0.0.1:9/next.mkv"}"#).unwrap();
        host.begin_source_fallback_session(5, &next);
        assert!(host.source_startup_timed_out(5));
    }

    fn api_state(root: &std::path::Path) -> crate::api::ApiState {
        let database = std::sync::Arc::new(nuvio_storage::Database::open(&root.join("nuvio.db")).unwrap());
        let http = nuvio_net::HttpClient::new(nuvio_net::NetConfig::default()).unwrap();
        let images = nuvio_net::ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        crate::api::ApiState::new(database, http, images)
    }

    fn episode_request(episode: i32, source: &str) -> PlayerOpenRequest {
        serde_json::from_value(serde_json::json!({
            "source": source,
            "progress": {
                "contentType": "series",
                "parentMetaId": "tmdb:1",
                "parentMetaType": "series",
                "videoId": format!("tmdb:1:1:{episode}"),
                "title": "Series",
                "seasonNumber": 1,
                "episodeNumber": episode,
            },
        }))
        .unwrap()
    }

    // TST-37 (deviation): a source left before its first frame opened by itself the next time.
    #[test]
    fn the_kept_link_is_forgotten_only_for_the_source_that_was_left() {
        const LINK: &str = "https://files.example/stalled.mkv?token=1";
        let dir = tempfile::tempdir().unwrap();
        let api = api_state(dir.path());
        let keep = |request: &PlayerOpenRequest, url: &str| {
            let entry = cache::CachedStreamLink {
                url: url.into(),
                ..Default::default()
            };
            api.set_setting(
                &link_cache_key(request).unwrap(),
                &entry.to_storage_json().unwrap(),
            )
            .unwrap();
        };
        let kept = |request: &PlayerOpenRequest| {
            api.get_setting(&link_cache_key(request).unwrap())
                .unwrap()
                .is_some()
        };
        let (left, next) = (episode_request(1, LINK), episode_request(2, LINK));
        keep(&left, LINK);
        keep(&next, LINK);
        assert!(forget_kept_link(&api, &left));
        assert!(!kept(&left));
        assert!(kept(&next), "another episode's link stays");
        assert!(!forget_kept_link(&api, &left), "nothing is kept any more");

        // The source picked in its place is already kept when the old one goes.
        keep(&left, "https://files.example/picked-instead.mkv");
        assert!(!forget_kept_link(&api, &left));
        assert!(kept(&left));
    }

    #[test]
    fn torrents_and_built_in_releases_are_recognised_too() {
        let usenet = nuvio_engines::usenet::model::UsenetSourceConfiguration::default();
        let torrent = |hash: &str| -> PlayerOpenRequest {
            serde_json::from_value(serde_json::json!({
                "source": format!("torrent://{hash}"),
                "torrent": { "infoHash": hash, "fileIdx": 1, "filename": null },
            }))
            .unwrap()
        };
        let kept_torrent = cache::CachedStreamLink {
            info_hash: Some("ABCDEF".into()),
            ..Default::default()
        };
        assert!(keeps_source(&kept_torrent, &torrent("abcdef"), &usenet));
        assert!(!keeps_source(&kept_torrent, &torrent("123456"), &usenet));
        assert!(!keeps_source(
            &kept_torrent,
            &episode_request(1, "torrent://abcdef"),
            &usenet
        ));

        // The engine's link ends with its session: the kept release is known by its NZB.
        let mut release = episode_request(1, "http://127.0.0.1:40123/stream/1/episode.mkv");
        release.stream = Some(StreamItem {
            nzb_url: Some("https://indexer.example/1.nzb".into()),
            ..Default::default()
        });
        let kept_release = |nzb: &str| cache::CachedStreamLink {
            nzb_url: Some(nzb.into()),
            ..Default::default()
        };
        assert!(keeps_source(
            &kept_release("https://indexer.example/1.nzb"),
            &release,
            &usenet
        ));
        assert!(!keeps_source(
            &kept_release("https://indexer.example/2.nzb"),
            &release,
            &usenet
        ));
        assert!(!keeps_source(
            &cache::CachedStreamLink::default(),
            &release,
            &usenet
        ));

        // The other User-Agent opens the same source again.
        assert!(opens_same_source(&torrent("abcdef"), &torrent("abcdef")));
        assert!(opens_same_source(&release, &release.clone()));
        assert!(!opens_same_source(&torrent("abcdef"), &torrent("123456")));
    }

    // TST-37: the link kept when the source was picked stayed after its error, so the title's next
    // launch opened the failed link again (`removeFailedStreamFromCache`, `PlayerScreenRuntimeUi.kt:721`).
    #[test]
    fn a_failed_link_is_no_longer_kept_for_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let api = api_state(dir.path());
        let request = |episode| episode_request(episode, "https://files.example/video.mkv");
        for episode in [1, 2] {
            let key = link_cache_key(&request(episode)).unwrap();
            api.set_setting(&key, "kept").unwrap();
        }
        remove_failed_link(&api, &request(1));
        let kept = |episode| {
            api.get_setting(&link_cache_key(&request(episode)).unwrap())
                .unwrap()
        };
        assert_eq!(kept(1), None);
        assert_eq!(kept(2).as_deref(), Some("kept"), "another episode's link stays");
    }

    #[test]
    fn source_startup_timeout_message_uses_the_ui_label() {
        let host = host_with_session(1);
        assert_eq!(
            host.source_startup_timeout_message(15),
            "The source did not start within 15 seconds."
        );
        *lock(&host.stream_info_labels) = std::collections::HashMap::from([(
            STARTUP_TIMEOUT_LABEL_KEY.to_string(),
            "A fonte não começou em %1$d segundos.".to_string(),
        )]);
        assert_eq!(
            host.source_startup_timeout_message(45),
            "A fonte não começou em 45 segundos."
        );
    }
}
