//! Shell-side player session controller for Milestone 0.
//!
//! Owns the single active [`NativePlayer`], the loopback player UI server and the harness
//! controls state, and implements the fallback actions NuvioDesktop's
//! `NativePlayerController.handlePlayerEvent` / `handleFallbackAction` perform when no
//! higher-level session consumes an event (play/pause, seek, volume, speed, tracks, resize,
//! fullscreen, back).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nuvio_core::player::events;
use nuvio_core::{DecoderPriority, PlayerEvent, PlayerInitConfig, ResizeMode};
use nuvio_player::controls::ControlsDeduper;
use nuvio_player::mpv_ffi::{self, MPV_LOG_LEVEL_WARN};
mod chapters;
mod episodes;
mod hud_labels;
mod lifecycle;
mod native_host;
mod next_episode;
mod next_episode_auto_play;
mod p2p_consent;
mod server_tracks;
mod source_fallback;
mod sources;
mod start_log;
mod stream_info;
pub(crate) mod styling;
mod submit_intro;
mod subtitles;
mod user_agent;
mod volume;
use nuvio_platform::discord::PresenceSnapshot;
use nuvio_player::{NativeHostHandle, NativePlayer, PlayerBackend, PlayerEventCallback, PlayerUiServer};
use nuvio_trackers::WatchProgressPlaybackSession;
use nuvio_trackers::player_scrobbles::{
    PlayerScrobble, PlayerScrobbles, should_update_tracking_scrobble_after_seek,
};
use nuvio_trackers::tracking_media::{TrackingScrobbleAction, TrackingScrobbleEvent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::harness_controls::{HarnessControls, title_for_source};
use crate::natives::NativeLocator;

pub const EVENT_PLAYER: &str = "player://event";
pub const EVENT_STATE: &str = "player://state";

const SPEED_STEPS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
const SEEK_STEP_MS: i64 = 10_000;
/// `handleFallbackAction`: keyboard volume ±10 points (`adjustFallbackVolume(±10f)`).
const KEYBOARD_VOLUME_STEP: f64 = 0.1;
/// `PlaybackProgressPersistIntervalMs`: the local progress tick while playing.
const PROGRESS_PERSIST_INTERVAL_MS: i64 = 60_000;
/// `PlayerSeekProgressSyncDebounceMs`.
const SEEK_PROGRESS_SYNC_DEBOUNCE: Duration = Duration::from_millis(700);
/// How often a seek that shows no frame yet is looked at again.
const SEEK_LANDING_POLL: Duration = Duration::from_millis(200);
/// How often the progress monitor reads the playback state (the upstream effect is keyed on
/// the position in whole seconds).
const PROGRESS_POLL_INTERVAL: Duration = Duration::from_secs(1);
/// `compose_player_pip_window_title`: the PiP window title (`DesktopPlayerPictureInPicture.setWindowTitle`).
const PIP_WINDOW_TITLE: &str = "Nuvio • Picture-in-Picture";
/// `close` reason of a source/episode switch that reopens the player in place.
const CLOSE_REASON_REPLACED: &str = "replaced";

/// Close reasons that leave the player through `PlayerDestination.onBack` (the HUD and controller
/// Back, the shell's Back while the player is open, "Are you still watching?" → exit).
fn is_back_close_reason(reason: &str) -> bool {
    matches!(reason, "back" | "closed-by-ui" | "still-watching-exit")
}

/// The user left the player: Back, its X, Escape or closing the app's window.
fn is_user_leaving(reason: &str) -> bool {
    matches!(reason, "back" | "closed-by-ui" | "window-close")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerOpenRequest {
    #[serde(default)]
    pub behavior_hints: nuvio_core::streams::StreamBehaviorHints,
    #[serde(default)]
    pub external_subtitles: Vec<nuvio_core::streams::StreamSubtitle>,
    pub source: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub decoder_priority: DecoderPriority,
    #[serde(default)]
    pub rtx_super_resolution: bool,
    #[serde(default)]
    pub rtx_hdr: bool,
    #[serde(default)]
    pub start_position_ms: i64,
    /// Resume by fraction (`activeInitialProgressFraction`); used only while `start_position_ms` is 0.
    #[serde(default)]
    pub start_progress_fraction: Option<f32>,
    /// The item being played (`playbackSession`); without it no progress is stored.
    #[serde(default)]
    pub progress: Option<WatchProgressPlaybackSession>,
    /// True when opened automatically by Next Episode auto-play (feeds "Are you still watching?").
    #[serde(default)]
    pub is_auto_play: bool,
    /// A torrent stream (`PlayerLaunch.torrentInfoHash` & co.): the player opens on the
    /// `torrent://` sentinel and starts P2P itself (`PlayerScreenRuntimeEffects`).
    #[serde(default)]
    pub torrent: Option<nuvio_engines::p2p::P2pStreamRequest>,
    /// `PlayerLaunch.stream`: the stream being played, for the source fallback.
    #[serde(default)]
    pub stream: Option<nuvio_core::streams::StreamItem>,
    /// `PlayerLaunch.sourceAutoSelected`: auto source selection picked this source.
    #[serde(default)]
    pub source_auto_selected: bool,
    /// `PlayerLaunch.sourceFromLinkCache`: reuse-last-link cache replay.
    #[serde(default)]
    pub source_from_link_cache: bool,
    /// `PlayerLaunch.sourceAudioUrl`: separate audio track URL; external players are hidden.
    #[serde(default)]
    pub source_audio_url: Option<String>,
    /// `PlayerSourceFallbackTried`: the sources tried before this one, and how many.
    #[serde(default)]
    pub source_fallback_tried: Vec<String>,
    #[serde(default)]
    pub source_fallback_attempts: i32,
    /// True when reopening the same player experience for a server track switch or fallback.
    #[serde(default)]
    pub is_server_restart: bool,
    /// Localized Stream info labels resolved by the main UI from i18n keys.
    #[serde(default)]
    pub stream_info_labels: Option<HashMap<String, String>>,
    /// Localized `compose_player_pip_window_title` resolved by the main UI.
    #[serde(default)]
    pub pip_window_title: Option<String>,
    /// Localized `compose_player_picture_in_picture` (`PlayerControlsState.pipLabel`).
    #[serde(default)]
    pub pip_label: Option<String>,
    /// Localized `compose_player_lock_controls` / `compose_player_unlock_controls`.
    #[serde(default)]
    pub lock_label: Option<String>,
    #[serde(default)]
    pub unlock_label: Option<String>,
    /// `PlayerControlsState.theme*` values (`PlayerScreenRuntimeUi.kt:443-465`).
    #[serde(default)]
    pub theme: Option<HashMap<String, Value>>,
    /// Set by the host for a reopen from inside the player.
    #[serde(skip)]
    pub reopen: Option<lifecycle::Reopen>,
}

/// The P2P stream of the active player session.
#[derive(Debug, Clone)]
struct TorrentPlayback {
    session: u64,
    hide_torrent_stats: bool,
}

/// `StreamDestination.p2pSentinelUrl`.
pub fn p2p_sentinel_url(info_hash: &str, file_idx: Option<u32>) -> String {
    match file_idx {
        Some(index) => format!("torrent://{info_hash}?index={index}"),
        None => format!("torrent://{info_hash}"),
    }
}

/// `p2pInitialLoadingProgress` (`PlayerScreenSupport.kt`).
fn p2p_initial_loading_progress(buffered_ahead_ms: i64, downloaded_bytes: u64, delivered_bytes: u64) -> f32 {
    const BYTE_PROGRESS_MIDPOINT: f64 = 5_242_880.0;
    const BUFFER_TARGET_MS: f32 = 10_000.0;
    const NETWORK_STAGE_WEIGHT: f32 = 0.45;
    const DELIVERY_STAGE_WEIGHT: f32 = 0.30;
    const PLAYER_STAGE_START: f32 = 0.75;
    const LOADING_MAXIMUM: f32 = 0.95;
    let saturating = |value: u64| {
        let value = value as f64;
        (value / (value + BYTE_PROGRESS_MIDPOINT)) as f32
    };
    let engine = saturating(downloaded_bytes) * NETWORK_STAGE_WEIGHT
        + saturating(delivered_bytes) * DELIVERY_STAGE_WEIGHT;
    let player = if buffered_ahead_ms > 0 {
        PLAYER_STAGE_START
            + (buffered_ahead_ms as f32 / BUFFER_TARGET_MS).clamp(0.0, 1.0)
                * (LOADING_MAXIMUM - PLAYER_STAGE_START)
    } else {
        0.0
    };
    engine.max(player).clamp(0.0, LOADING_MAXIMUM)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerOpenResponse {
    pub session: u64,
    pub create_ms: u64,
    pub controls_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStatePayload {
    pub session: u64,
    pub open: bool,
    pub fullscreen: bool,
    pub in_pip: bool,
    pub reason: String,
    pub close_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerEventPayload {
    pub session: u64,
    pub event: PlayerEvent,
}

pub struct PlayerHost {
    pub locator: NativeLocator,
    player: Mutex<Option<Arc<NativePlayer>>>,
    /// Held while a player is being created: one at a time (`createsInFlight`).
    opening: Mutex<()>,
    pub(super) external_subtitles: Mutex<Vec<nuvio_core::streams::StreamSubtitle>>,
    session: AtomicU64,
    session_close: Mutex<tokio_util::sync::CancellationToken>,
    main_hwnd: AtomicIsize,
    server: Mutex<Option<PlayerUiServer>>,
    controls: Mutex<HarnessControls>,
    deduper: Mutex<ControlsDeduper>,
    /// The progress session of the active player, with its player session number.
    progress: Mutex<Option<(u64, WatchProgressPlaybackSession)>>,
    scrobble: Mutex<PlayerScrobbles>,
    addon_events: Mutex<nuvio_addons::events::AddonPlayerEventState>,
    chapters: Mutex<chapters::State>,
    /// Bumped by every seek so only the last one within the debounce stores progress.
    seek_generation: AtomicU64,
    subtitles: Mutex<subtitles::State>,
    styling: Mutex<Option<std::sync::mpsc::Sender<styling::Event>>>,
    next_episode: Mutex<next_episode::State>,
    consecutive_auto_play_count: AtomicI32,
    pip_window: Mutex<Option<nuvio_platform::pip::PipWindow>>,
    /// RLX-02: whether entering PiP took the main window out of fullscreen (native Wayland only).
    pip_fullscreen: Mutex<nuvio_platform::pip::PipFullscreen>,
    /// TST-24: whether entering PiP minimised the main window (Linux only), so leaving PiP
    /// brings it back.
    pip_minimized: AtomicBool,
    last_pip_toggle: Mutex<Option<Instant>>,
    /// The media ratio the PiP window was last sized for (`DesktopPlayerPictureInPicture.update`).
    pip_ratio: Mutex<f32>,
    pip_title: Mutex<String>,
    /// `lastSyncedSettingsResizeMode`: the resize mode last read from or written to the settings.
    last_synced_resize_mode: Mutex<Option<ResizeMode>>,
    /// `activeInitialProgressFraction`: the pending resume fraction, applied once the duration is known.
    initial_progress_fraction: Mutex<Option<f32>>,
    /// `pendingSeekTarget`: the target of the last `seekBy` and its `PendingSeekWindow` mark.
    pending_seek_target: Mutex<Option<(i64, Instant)>>,
    torrent: Mutex<Option<TorrentPlayback>>,
    source_fallback: Mutex<source_fallback::State>,
    sources: Mutex<sources::State>,
    episodes: Mutex<episodes::State>,
    submit_intro: Mutex<submit_intro::State>,
    /// `activeSourceFilename` / `activeStreamTitle` for the player title badges.
    badge_meta: Mutex<Option<BadgeMeta>>,
    badge_generation: AtomicU64,
    badge_meta_key: Mutex<String>,
    badge_filters: Mutex<
        Option<(
            nuvio_core::badges::StreamBadgeRules,
            Vec<nuvio_core::badges::CompiledStreamBadgeFilter>,
        )>,
    >,
    /// `serverAudioPreferenceKey`: suppresses a second preferred-audio pass for the video.
    server_audio_preference_key: Mutex<Option<String>>,
    /// `initialSeekApplied`: whether the open request's start position/fraction has been applied.
    initial_seek_applied: AtomicBool,
    /// mpv loaded the file at the resume percentage (`start=NN%`), so no seek follows
    /// (`onInitialPositionHandled`, `PlayerEngine.desktop.kt:277-279`).
    initial_fraction_at_load: AtomicBool,
    /// `serverTrackSwitchJob?.isActive`: one media-server track restart at a time.
    server_track_switch: Mutex<Option<u64>>,
    /// Preferred server audio waits for a pending fraction seek to complete.
    server_audio_preferred_pending: AtomicBool,
    /// Localized Stream info labels (kept across source restarts/next episode).
    stream_info_labels: Mutex<HashMap<String, String>>,
    /// `pendingP2pSwitch`: a torrent switch waiting for the P2P consent.
    p2p_consent: Mutex<p2p_consent::State>,
    /// `PlayerDestination.initialFullscreen`: the app window's fullscreen state when the player
    /// was entered. Back restores it (`PlayerDestination.kt:46-58`); in-player reopens keep it.
    fullscreen_on_enter: Mutex<Option<bool>>,
    /// `rememberedVolumeLevel` (`DesktopPlayerVolumeStorage`).
    remembered_volume: volume::RememberedVolume,
    /// `PendingSource` User-Agent state (`DesktopPlaybackUserAgent`).
    user_agent: Mutex<user_agent::State>,
    /// What the log tells about the session's start.
    start_log: Mutex<start_log::State>,
    /// The players still closing (`disposeInFlight`).
    teardowns: lifecycle::Teardowns,
    /// `isPartySynced`: current player media matches the active Watch Party media.
    party_synced: AtomicBool,
}

#[derive(Debug, Clone, Default)]
struct BadgeMeta {
    source_filename: Option<String>,
    stream_title: String,
    addon_name: String,
    addon_logo: Option<String>,
    stream_description: Option<String>,
}

impl PlayerHost {
    pub fn new(locator: NativeLocator) -> Self {
        Self {
            locator,
            player: Mutex::new(None),
            opening: Mutex::new(()),
            external_subtitles: Mutex::new(Vec::new()),
            session: AtomicU64::new(0),
            session_close: Mutex::new(tokio_util::sync::CancellationToken::new()),
            main_hwnd: AtomicIsize::new(0),
            server: Mutex::new(None),
            controls: Mutex::new(HarnessControls::default()),
            deduper: Mutex::new(ControlsDeduper::default()),
            progress: Mutex::new(None),
            scrobble: Mutex::default(),
            addon_events: Mutex::default(),
            chapters: Mutex::default(),
            seek_generation: AtomicU64::new(0),
            subtitles: Mutex::default(),
            styling: Mutex::default(),
            next_episode: Mutex::default(),
            consecutive_auto_play_count: AtomicI32::new(0),
            pip_window: Mutex::new(None),
            pip_fullscreen: Mutex::default(),
            pip_minimized: AtomicBool::new(false),
            last_pip_toggle: Mutex::new(None),
            pip_ratio: Mutex::new(0.0),
            pip_title: Mutex::new(PIP_WINDOW_TITLE.to_string()),
            last_synced_resize_mode: Mutex::new(None),
            initial_progress_fraction: Mutex::new(None),
            pending_seek_target: Mutex::new(None),
            torrent: Mutex::new(None),
            source_fallback: Mutex::default(),
            sources: Mutex::default(),
            episodes: Mutex::default(),
            submit_intro: Mutex::default(),
            badge_meta: Mutex::default(),
            badge_generation: AtomicU64::new(0),
            badge_meta_key: Mutex::new(String::new()),
            badge_filters: Mutex::new(None),
            server_audio_preference_key: Mutex::new(None),
            initial_seek_applied: AtomicBool::new(true),
            fullscreen_on_enter: Mutex::new(None),
            remembered_volume: volume::RememberedVolume::default(),
            user_agent: Mutex::default(),
            start_log: Mutex::default(),
            teardowns: lifecycle::Teardowns::default(),
            party_synced: AtomicBool::new(false),
            initial_fraction_at_load: AtomicBool::new(false),
            server_track_switch: Mutex::new(None),
            server_audio_preferred_pending: AtomicBool::new(false),
            stream_info_labels: Mutex::new(HashMap::new()),
            p2p_consent: Mutex::default(),
        }
    }

    /// Isolation/diagnostics only: entry counts and approximate bytes retained by player state.
    pub(crate) fn memory_stats(&self) -> Vec<(&'static str, usize, usize)> {
        let mut stats = Vec::new();
        if let Ok(state) = self.subtitles.lock() {
            let (entries, bytes) = state.memory_stats();
            stats.push(("player.subtitles", entries, bytes));
        }
        if let Ok(state) = self.episodes.lock() {
            let (entries, bytes) = state.memory_stats();
            stats.push(("player.episodes", entries, bytes));
        }
        if let Ok(state) = self.sources.lock() {
            let (entries, bytes) = state.memory_stats();
            stats.push(("player.sources", entries, bytes));
        }
        if let Ok(state) = self.source_fallback.lock() {
            let (entries, bytes) = state.memory_stats();
            stats.push(("player.source_fallback", entries, bytes));
        }
        if let Ok(labels) = self.stream_info_labels.lock() {
            let bytes = labels
                .iter()
                .map(|(key, value)| key.len() + value.len() + 48)
                .sum();
            stats.push(("player.stream_info_labels", labels.len(), bytes));
        }
        if let Ok(subtitles) = self.external_subtitles.lock() {
            stats.push((
                "player.external_subtitles",
                subtitles.len(),
                subtitles.len() * 128,
            ));
        }
        stats
    }

    pub fn set_main_hwnd(&self, hwnd: isize) {
        self.main_hwnd.store(hwnd, Ordering::SeqCst);
    }

    /// The PiP window's `HWND`, for the Windows app icon (`app_icon_select`).
    #[cfg(windows)]
    pub(crate) fn pip_hwnd(&self) -> Option<isize> {
        lock(&self.pip_window).as_ref().map(|pip| pip.hwnd())
    }

    pub fn main_hwnd(&self) -> isize {
        self.main_hwnd.load(Ordering::SeqCst)
    }

    /// The active player (cloned out so the lock is never held across player calls).
    pub fn current(&self) -> Option<Arc<NativePlayer>> {
        lock(&self.player).clone()
    }

    pub fn is_active(&self) -> bool {
        lock(&self.player).is_some()
    }

    pub fn is_fullscreen(&self) -> bool {
        lock(&self.controls).is_fullscreen
    }

    pub fn is_in_pip(&self) -> bool {
        lock(&self.controls).is_in_pip
    }

    /// Starts the loopback server on first use and returns the `controls.html` URL.
    pub fn ensure_server(&self) -> Result<String, String> {
        let mut server = lock(&self.server);
        if let Some(server) = server.as_ref() {
            return Ok(server.controls_url());
        }
        let root = self
            .locator
            .player_ui_dir
            .clone()
            .ok_or("player-ui assets not found (run tools/sync-player-ui.py)")?;
        let started =
            PlayerUiServer::start(root, self.locator.fonts_dir.clone()).map_err(|error| error.to_string())?;
        let url = started.controls_url();
        *server = Some(started);
        Ok(url)
    }

    pub fn controls_url(&self) -> Option<String> {
        lock(&self.server).as_ref().map(PlayerUiServer::controls_url)
    }

    pub fn ensure_libmpv(&self) -> Result<&'static mpv_ffi::MpvApi, String> {
        if let Some(api) = mpv_ffi::global_api() {
            return Ok(api);
        }
        mpv_ffi::load_global(&self.locator.libmpv_candidates()).map_err(|error| error.to_string())
    }

    /// Opens a new playback session (blocking; call from a worker thread).
    pub fn open(
        &self,
        app: &AppHandle,
        mut request: PlayerOpenRequest,
    ) -> Result<PlayerOpenResponse, String> {
        // GTK has a single player seat. Reject a competing open before it
        // invalidates the first player's session number (and all HUD events).
        #[cfg(target_os = "linux")]
        let _opening = self
            .opening
            .try_lock()
            .map_err(|_| "a player is already opening")?;
        // Elsewhere the later request waits and then replaces the first (`pendingSource`).
        #[cfg(not(target_os = "linux"))]
        let _opening = lock(&self.opening);
        let reopen = request.reopen.take();
        self.admit_open(reopen.as_ref())?;
        // `PlatformPlayerSurface` plays with `sanitizePlaybackHeaders(sourceHeaders)`.
        request.headers = nuvio_core::streams::sanitize_playback_headers(
            request.headers.iter().map(|(key, value)| (key, value)),
        );
        if let Some(api) = app.state::<crate::auth::Shell>().active() {
            // A built-in Usenet release from the webview has no credentials (RUS-04); the source
            // fallback matches it against the player's complete lists.
            if let Some(stream) = request
                .stream
                .take_if(|stream| stream.addon_id == nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_ID)
            {
                request.stream = Some(crate::usenet::release_from_webview(
                    stream,
                    &crate::usenet::sources(&api),
                ));
            }
            remember_binge_group(&api, &request);
        }
        // LOG-09: libmpv, the P2P engine and error texts may name the file from here on.
        let torrent_file = request
            .torrent
            .as_ref()
            .and_then(|torrent| torrent.filename.as_deref());
        nuvio_net::log_releases::remember_release(
            request.stream.as_ref(),
            request.behavior_hints.filename.as_deref().or(torrent_file),
            Some(&request.source),
        );
        crate::api::set_stream_badge_matching_paused(true);
        if !self.is_active() {
            // `PlayerDestination`: `initialFullscreen = remember { isFullscreenActionActive() }`.
            *lock(&self.fullscreen_on_enter) = Some(Self::current_fullscreen(app, self.main_hwnd()));
        }
        // RPLH-02: everything that can refuse the request runs before the current session is
        // replaced, so a refused in-player switch leaves the playing session (and its PiP window
        // and fullscreen) as it is.
        let controls_url = self.ensure_server()?;
        self.ensure_libmpv()?;
        #[cfg(target_os = "linux")]
        let host = NativeHostHandle::from_raw(self.main_hwnd());
        #[cfg(not(target_os = "linux"))]
        let host = {
            let window = app
                .get_webview_window("main")
                .ok_or("main window is not available")?;
            native_host(&window)?
        };

        let torrent = request.torrent.clone();
        let source = match &torrent {
            Some(torrent) => p2p_sentinel_url(&torrent.info_hash, torrent.file_idx),
            None => normalize_source(&request.source)?,
        };
        // A replacement keeps the window fullscreen and the PiP window: upstream swaps the
        // source inside the same `PlayerScreen` (`DesktopPlayerPictureInPicture.onSurfaceCreated`).
        if let Some(player) = self.current() {
            self.forget_replaced_link(app, self.session.load(Ordering::SeqCst), &player, &request);
        }
        self.close(app, CLOSE_REASON_REPLACED);
        if let Some(title) = request
            .pip_window_title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
        {
            *lock(&self.pip_title) = title.to_string();
            if let Some(pip) = lock(&self.pip_window).as_ref() {
                pip.set_title(title);
            }
        }
        // Set once the session number is known (`DesktopPlaybackUserAgent` in `attach`).
        let header_lines = Vec::new();
        let lavf_options = request_lavf_options(&request);
        // `resumeStartFraction`: a resume by percentage is handed to mpv at load (`start=NN%`,
        // `NativePlayerController.kt:409`, `windows/player_bridge.cpp:1929-1938`).
        let load_fraction = nuvio_core::player::resume_start_fraction(
            request
                .start_progress_fraction
                .map(|fraction| fraction.clamp(0.0, 1.0)),
            request.start_position_ms.max(0),
        );
        let mut cfg = PlayerInitConfig {
            // A torrent opens without a source until its P2P route is ready.
            source_url: if torrent.is_some() {
                String::new()
            } else {
                source.clone()
            },
            deferred_source: torrent.is_some(),
            audio_url: None,
            header_lines,
            lavf_options,
            play_when_ready: true,
            initial_position_ms: request.start_position_ms.max(0),
            initial_progress_fraction: load_fraction,
            controls_page_url: controls_url.clone(),
            decoder_priority: request.decoder_priority,
            nvidia_rtx_super_resolution: request.rtx_super_resolution,
            nvidia_rtx_hdr: request.rtx_hdr,
            trusted_unc_roots: crate::media_roots::trusted(),
        };

        if let Some(labels) = request.stream_info_labels.as_ref()
            && !labels.is_empty()
        {
            *lock(&self.stream_info_labels) = labels.clone();
        }
        lock(&self.session_close).cancel();
        let session_close = tokio_util::sync::CancellationToken::new();
        *lock(&self.session_close) = session_close.clone();
        let session = self.session.fetch_add(1, Ordering::SeqCst) + 1;
        // `attach`: `withDefaultUserAgent` + the fallback UA of a remembered host, or the retry
        // headers of `retryWithOtherUserAgent`.
        self.begin_start_log(session, &request, reopen.as_ref());
        let sent_headers = self.begin_user_agent_session(
            session,
            &source,
            &request.headers,
            reopen.and_then(|reopen| reopen.user_agent),
        );
        cfg.header_lines = PlayerInitConfig::header_lines_from_pairs(
            sent_headers
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        );
        let mut status_rx = nuvio_player::autosync::AutoSyncSyncedSubtitle::subscribe();
        let status_app = app.clone();
        let close_rx = session_close.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    _ = close_rx.cancelled() => break,
                    changed = status_rx.changed() => {
                        if changed.is_err() {
                            break;
                        }
                        let host = status_app.state::<PlayerHost>();
                        if host.session.load(Ordering::SeqCst) != session {
                            break;
                        }
                        host.rebuild_controls_only(session);
                    }
                }
            }
        });
        let can_open_external =
            crate::external_player::can_open_external(app, &request, self.is_party_synced());
        if !request.is_server_restart {
            *lock(&self.server_audio_preference_key) = None;
            *lock(&self.server_track_switch) = None;
        }
        {
            let start_position = request.start_position_ms.max(0);
            let start_fraction = (start_position <= 0)
                .then_some(request.start_progress_fraction)
                .flatten()
                .map(|fraction| fraction.clamp(0.0, 1.0))
                .filter(|fraction| *fraction > 0.0);
            self.initial_seek_applied
                .store(start_position <= 0 && start_fraction.is_none(), Ordering::SeqCst);
            self.initial_fraction_at_load
                .store(load_fraction.is_some(), Ordering::SeqCst);
        }
        self.begin_source_fallback_session(session, &request);
        let event_app = app.clone();
        // A short file or an invalid source can reach EOF before the shell
        // publishes its controls. Do not lose that event on a fast local open.
        #[cfg(target_os = "linux")]
        let startup_events = Arc::new(Mutex::new(Some(Vec::new())));
        #[cfg(target_os = "linux")]
        let incoming = Arc::clone(&startup_events);
        let callback: PlayerEventCallback = Arc::new(move |event| {
            #[cfg(target_os = "linux")]
            if !matches!(event, PlayerEvent::Log { .. })
                && let Some(events) = lock(&incoming).as_mut()
            {
                events.push(event);
                return;
            }
            on_player_event(&event_app, session, event)
        });
        let started = Instant::now();
        // A failed create also stops this session's listeners (AutoSync status).
        let created = NativePlayer::create(host, cfg, callback).inspect_err(|_| session_close.cancel());
        let player = match created {
            Ok(player) => Arc::new(player),
            Err(error) => {
                // RPLH-02: the previous session is gone; leave the player like Back would.
                self.abandon_failed_open(app, session);
                return Err(error.to_string());
            }
        };
        let create_ms = started.elapsed().as_millis() as u64;
        log::info!("player session {session} created in {create_ms} ms");

        let progress = request.progress.clone();
        let player_settings = app
            .state::<crate::auth::Shell>()
            .active()
            .and_then(|api| crate::api::load_player_settings(&api).ok())
            .unwrap_or_default();
        let hud_texts = self.hud_texts();
        // `openingMessage = playerLoadingStatusMessage(controllerReady, snapshot)`: the player
        // exists, and no snapshot has arrived yet (`PlayerPlaybackSnapshot()` is loading).
        // A torrent with no P2P state yet: `p2pInitialLoadingMessage`'s
        // `player_torrent_starting_engine` (`PlayerScreenRuntimeUi.kt:156-158`).
        let opening_message = if !player_settings.show_player_loading_status {
            String::new()
        } else if request.torrent.is_some() {
            hud_texts.text(hud_labels::P2P_STARTING_ENGINE)
        } else {
            hud_texts.loading_status(true, true)
        };
        // `supportedOnCurrentPlatform()` on desktop: a synced Fill opens as Zoom.
        let resize_mode = player_settings.resize_mode.supported_on_desktop();
        *lock(&self.badge_meta) = Some(BadgeMeta {
            source_filename: request
                .stream
                .as_ref()
                .and_then(|stream| stream.behavior_hints.filename.clone()),
            stream_title: request
                .stream
                .as_ref()
                .map(|stream| stream.label().to_owned())
                .unwrap_or_default(),
            addon_name: request
                .stream
                .as_ref()
                .map(|stream| stream.addon_name.clone())
                .unwrap_or_default(),
            addon_logo: request
                .stream
                .as_ref()
                .and_then(|stream| stream.addon_logo.clone())
                .filter(|logo| !logo.trim().is_empty()),
            stream_description: request
                .stream
                .as_ref()
                .and_then(|stream| stream.description.clone()),
        });
        {
            let mut controls = lock(&self.controls);
            let is_fullscreen = Self::current_fullscreen(app, self.main_hwnd());
            let is_in_pip = controls.is_in_pip && lock(&self.pip_window).is_some();
            // `applyRememberedVolume` when the native player is created.
            let volume_level = self.remembered_volume.level(crate::app_data_dir(app).as_deref());
            player.set_volume(volume_level as f32);
            let resolved_title = request
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .or_else(|| {
                    progress
                        .as_ref()
                        .map(|p| p.title.clone())
                        .filter(|t| !t.trim().is_empty())
                })
                .unwrap_or_else(|| title_for_source(&source));
            let season_episode = progress
                .as_ref()
                .and_then(|p| p.season_number.zip(p.episode_number));
            let provider_name = progress
                .as_ref()
                .and_then(|p| p.provider_name.clone())
                .unwrap_or_default();
            // `pauseOverlayEpisodeInfo`: the episode code, otherwise the provider name.
            let episode_info = season_episode
                .map(|(season, episode)| hud_texts.episode_code(season, episode))
                .unwrap_or_else(|| provider_name.clone());
            let episode_title = progress
                .as_ref()
                .and_then(|p| p.episode_title.clone())
                .unwrap_or_default();
            // `episodeText`: only with a season, an episode and a title.
            let episode_text = season_episode
                .filter(|_| !episode_title.trim().is_empty())
                .map(|(season, episode)| hud_texts.episode_title(season, episode, &episode_title))
                .unwrap_or_default();
            let opening_artwork = progress
                .as_ref()
                .and_then(|p| {
                    p.background
                        .as_deref()
                        .filter(|u| !u.trim().is_empty())
                        .or_else(|| p.poster.as_deref().filter(|u| !u.trim().is_empty()))
                        .map(str::to_string)
                })
                .unwrap_or_default();
            let opening_logo = progress
                .as_ref()
                .and_then(|p| {
                    p.logo
                        .as_deref()
                        .filter(|u| !u.trim().is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            // `begin_session` keeps the Watch Party overlay (`party::push_overlay`), so the first
            // state of the new HUD already shows `#partyButton`.
            controls.begin_session(HarnessControls {
                title: resolved_title.clone(),
                episode_text,
                stream_title: progress
                    .as_ref()
                    .and_then(|p| p.last_stream_title.clone())
                    .unwrap_or_default(),
                provider_name,
                is_fullscreen,
                is_in_pip,
                volume_level,
                resize_mode,
                // `openingOverlayWanted = showLoadingOverlay && !initialLoadCompleted && errorMessage == null`.
                show_opening_overlay: player_settings.show_loading_overlay,
                show_player_loading_status: player_settings.show_player_loading_status,
                pause_overlay_enabled: player_settings.pause_overlay_enabled,
                hold_to_speed_enabled: player_settings.hold_to_speed_enabled,
                hold_to_speed_value: player_settings.hold_to_speed_value,
                pip_label: request
                    .pip_label
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .unwrap_or("Picture in picture")
                    .to_string(),
                lock_label: request
                    .lock_label
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .unwrap_or("Lock player controls")
                    .to_string(),
                unlock_label: request
                    .unlock_label
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .unwrap_or("Unlock player controls")
                    .to_string(),
                opening_artwork,
                opening_logo: opening_logo.clone(),
                opening_title: resolved_title,
                opening_message,
                pause_overlay_logo: opening_logo,
                pause_overlay_episode_info: episode_info,
                pause_overlay_episode_title: episode_title,
                pause_overlay_description: pause_overlay_description(progress.as_ref()),
                label_fields: hud_texts.label_fields(),
                resize_mode_labels: hud_texts.resize_mode_labels(),
                ..HarnessControls::default()
            });
        }
        lock(&self.deduper).invalidate();
        *lock(&self.progress) = progress.clone().map(|progress| (session, progress));
        *lock(&self.scrobble) = PlayerScrobbles::new(nuvio_core::release_date::now_epoch_ms());
        *lock(&self.addon_events) = nuvio_addons::events::AddonPlayerEventState::default();
        self.reset_chapters(
            &source,
            player_settings.android_exo_chapters_enabled,
            player_settings.chapter_title_enabled,
        );
        // `PlayerControlsState` sources/episodes must be initialized after the controls
        // snapshot above, otherwise `controls.begin_session(HarnessControls { ..default })` clears
        // `showSources`/`showEpisodes` and the buttons stay hidden until Q/E reloads them.
        self.init_sources(session, &request);
        self.init_episodes(session, &request);
        *lock(&self.player) = Some(Arc::clone(&player));
        #[cfg(target_os = "linux")]
        {
            // MPRIS data is visible to other applications in the user's session.
            // Publish human-readable labels only, not signed URLs or local paths.
            let controls = lock(&self.controls);
            let name = if controls.title == title_for_source(&source) {
                "Nuvio-rs"
            } else {
                &controls.title
            };
            player.set_now_playing_metadata(name, &controls.episode_text, "");
        }
        self.sync_server_track_overrides(Some(&source), &player);
        if self.is_in_pip() {
            let pip_hwnd = lock(&self.pip_window).as_ref().map(|pip| pip.hwnd());
            if let Some(pip_hwnd) = pip_hwnd
                && let Err(error) = player.reparent_surface(NativeHostHandle::from_raw(pip_hwnd))
            {
                log::warn!("failed to attach the new player surface to PiP: {error}");
                let pip = lock(&self.pip_window).take();
                lock(&self.controls).is_in_pip = false;
                if let Some(pip) = pip {
                    pip.close();
                }
                // RLX-02: the player stays in the main window, fullscreen again as with PIP-09;
                // TST-24: back from its PiP minimise first.
                let restore_fullscreen = self.take_pip_fullscreen_restore();
                let main_thread_app = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let host = main_thread_app.state::<PlayerHost>();
                    host.restore_main_after_pip();
                    if restore_fullscreen {
                        host.set_window_fullscreen(&main_thread_app, true);
                    }
                });
            }
        }
        *lock(&self.last_synced_resize_mode) = Some(resize_mode);
        // `activeInitialProgressFraction = launch.initialProgressFraction.takeIf { positionMs == null }`.
        *lock(&self.initial_progress_fraction) = (request.start_position_ms <= 0)
            .then_some(request.start_progress_fraction)
            .flatten()
            .map(|fraction| fraction.clamp(0.0, 1.0))
            .filter(|fraction| *fraction > 0.0);
        *lock(&self.pending_seek_target) = None;
        if let Some(progress) = progress.as_ref() {
            if lock(&self.initial_progress_fraction).is_some() {
                self.server_audio_preferred_pending.store(true, Ordering::SeqCst);
            } else {
                self.apply_preferred_server_audio(app, progress, &source);
            }
        }
        // `desktopEffectiveResizeMode(resizeMode, pictureInPictureActive)` at player creation.
        player.set_resize_mode(nuvio_player::mpv_session::effective_resize_mode(
            resize_mode,
            self.is_in_pip(),
        ));
        {
            let mut controls = lock(&self.controls);
            controls
                .overrides
                .insert("showExternalPlayer".into(), can_open_external.into());
            if let Some(theme) = request.theme.as_ref() {
                for (key, value) in theme {
                    controls.overrides.insert(key.clone(), value.clone());
                }
            }
        }
        self.start_styling(app, session, &player);
        self.push_controls(true);
        player.request_focus();
        nuvio_platform::set_display_sleep_inhibited(true);
        self.emit_state(app, session, true, "opened", None);
        self.arm_source_startup_timeout(app, session, session_close.clone());
        #[cfg(target_os = "linux")]
        loop {
            let batch = {
                let mut queue = lock(&startup_events);
                if queue.as_ref().is_none_or(Vec::is_empty) {
                    *queue = None;
                    break;
                }
                std::mem::take(queue.as_mut().expect("non-empty startup queue"))
            };
            for event in batch {
                on_player_event(app, session, event);
            }
        }
        if let Some(torrent) = torrent {
            self.start_torrent(
                app,
                session,
                torrent,
                request.start_position_ms.max(0),
                load_fraction,
            );
        }
        if let Some(progress) = progress {
            // `PlayerDestination`: `markPlayerEntered(videoId)`.
            if let Some(api) = app.state::<crate::auth::Shell>().active() {
                crate::resume_prompt::mark_player_entered(&api, &progress.video_id);
                *lock(&self.external_subtitles) = request.external_subtitles.clone();
                self.load_subtitles(
                    app,
                    session,
                    &progress,
                    &request.behavior_hints,
                    request.external_subtitles,
                    (&source, request.headers),
                );
                self.init_next_episode(
                    app,
                    session,
                    &progress,
                    request.is_auto_play,
                    request.behavior_hints.binge_group.clone(),
                    next_episode::InitialPosition {
                        position_ms: request.start_position_ms.max(0),
                        progress_fraction: request
                            .start_progress_fraction
                            .filter(|_| request.start_position_ms <= 0),
                    },
                );
                // `if (!playerSettingsUiState.showParentalGuide) return@LaunchedEffect`.
                if player_settings.show_parental_guide {
                    self.load_parental_guide(app, session, &api, &progress);
                }
            }
            let monitor_app = app.clone();
            std::thread::Builder::new()
                .name("nuvio-progress".into())
                .spawn(move || monitor_progress(monitor_app, session, progress))
                .map_err(|error| error.to_string())?;
        } else {
            self.init_subtitle_preferences(app, session, &source, request.headers);
            // The chapters effect does not depend on a progress session.
            let chapters_app = app.clone();
            let chapters_player = Arc::clone(&player);
            std::thread::Builder::new()
                .name("nuvio-chapters".into())
                .spawn(move || monitor_chapters(chapters_app, session, chapters_player))
                .map_err(|error| error.to_string())?;
        }
        Ok(PlayerOpenResponse {
            session,
            create_ms,
            controls_url,
        })
    }

    /// The URL the player plays now, as watch progress keeps it.
    fn current_source_url(&self) -> Option<String> {
        lock(&self.progress)
            .as_ref()
            .and_then(|(_, progress)| progress.last_source_url.clone())
    }

    /// `currentContentEndPercent`: where the content of the item on screen ends, from its credits
    /// marker, for the trackers and the local progress row.
    fn content_end_percent(&self, duration_ms: i64) -> Option<f64> {
        nuvio_player::content_end::content_end_percent(self.credits_start_seconds(), duration_ms)
    }

    /// `contentEndMarkerIntervals().creditsStartSeconds()`.
    fn credits_start_seconds(&self) -> Option<f64> {
        lock(&self.next_episode).credits_start_seconds()
    }

    /// Whether the main window is minimised (`Lifecycle.Event.ON_STOP` of a Compose window), except
    /// while Linux minimises it for PiP (TST-24).
    fn is_in_background(&self, app: &AppHandle) -> bool {
        !self.pip_minimized.load(Ordering::SeqCst)
            && app
                .get_webview_window("main")
                .is_some_and(|window| window.is_minimized().unwrap_or(false))
    }

    /// Disposes the active player (blocking, bounded), leaves fullscreen and refocuses the
    /// main WebView. Returns whether a player was closed.
    pub fn close(&self, app: &AppHandle, reason: &str) -> bool {
        crate::api::set_stream_badge_matching_paused(false);
        crate::api::cancel_player_stream_badges();
        // Until this returns, an open waits: the state below still belongs to this session.
        let Some((player, _teardown)) = self.teardowns.begin(|| lock(&self.player).take()) else {
            return false;
        };
        lock(&self.session_close).cancel();
        crate::discord::clear_player(app);
        // `P2pStreamingEngine.stopStream()` once the torrent leaves the player.
        if lock(&self.torrent).take().is_some() {
            crate::p2p::stop_active_stream(app);
        }
        lock(&self.styling).take();
        let session = self.session.load(Ordering::SeqCst);
        if !self.playback_error_shown(session)
            && let Some(missing) = self.missing_first_frame(session, &player)
        {
            log::warn!("player session {session} closes without a video frame: {missing}");
        }
        if is_user_leaving(reason) {
            self.forget_unstarted_link(app, session, &player);
        }
        // `flushWatchProgress` when the player leaves (the DisposableEffect's onDispose).
        if let Some((_, progress)) = lock(&self.progress).take() {
            // `UsenetPlayback.release(effectSourceUrl)`: only the session that still plays this URL
            // is closed; a newer one keeps playing.
            if let Some(usenet) = crate::usenet_platform::shared() {
                usenet.release(progress.last_source_url.as_deref());
            }
            let snap = player.snapshot();
            crate::servers_playback::on_playback_snapshot(
                progress.last_source_url.as_deref(),
                snap.reached_ms(),
                snap.is_playing(),
                snap.loading,
                true,
            );
            let content_end = self.content_end_percent(snap.duration_ms);
            crate::watch_progress::record_playback(app, &progress, &snap, true, content_end);
            emit_stop_scrobble_for_current_progress(self, app, &progress, &snap);
            emit_addon_player_event(
                self,
                app,
                &progress,
                &snap,
                nuvio_addons::events::AddonPlayerAction::Stop,
            );
        }
        // Leaving the player route (`disposeRouteResources`) clears the resume mark; closing the
        // app or its window while playing keeps it for the next launch.
        if !matches!(reason, "exit" | "window-close")
            && let Some(api) = app.state::<crate::auth::Shell>().active()
        {
            crate::resume_prompt::mark_player_exited_normally(&api);
        }
        let started = Instant::now();
        let replaced = reason == CLOSE_REASON_REPLACED;
        // `DesktopPlayerPictureInPicture.release()` runs only when the player screen leaves;
        // a replacement keeps the PiP window for the next surface.
        let pip_to_close = if replaced {
            None
        } else {
            lock(&self.pip_window).take()
        };
        lock(&self.badge_meta).take();
        lock(&self.controls).badges.clear();
        if !replaced {
            lock(&self.controls).is_in_pip = false;
        }
        // RLX-02: a Wayland PiP closed with the player gives the library its fullscreen back,
        // as PIP-09 leaves it elsewhere (Back then applies the entry state instead).
        let pip_fullscreen_restore = !replaced && self.take_pip_fullscreen_restore();
        player.dispose();
        if let Some(pip) = pip_to_close {
            let main_thread_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                main_thread_app.state::<PlayerHost>().restore_main_after_pip();
                pip.close();
            });
        }
        self.release_audio_fallback();
        nuvio_player::autosync::AutoSyncSyncedSubtitle::clear();
        *lock(&self.subtitles) = subtitles::State::default();
        *lock(&self.sources) = sources::State::default();
        *lock(&self.episodes) = episodes::State::default();
        *lock(&self.source_fallback) = source_fallback::State::default();
        *lock(&self.submit_intro) = submit_intro::State::default();
        *lock(&self.scrobble) = PlayerScrobbles::default();
        *lock(&self.addon_events) = Default::default();
        self.stream_info_labels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.external_subtitles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *lock(&self.next_episode) = next_episode::State::default();
        *lock(&self.initial_progress_fraction) = None;
        self.initial_fraction_at_load.store(false, Ordering::SeqCst);
        *lock(&self.pending_seek_target) = None;
        self.clear_chapters();
        drop(player);
        crate::memory_diag::log_memory_stats(app);
        let close_ms = started.elapsed().as_millis() as u64;
        log::info!("player session {session} closed ({reason}) in {close_ms} ms");
        nuvio_platform::set_display_sleep_inhibited(false);

        // The fullscreen state belongs to the app window (`DesktopAppFullscreen`): only Back
        // restores the state the player was entered with (`PlayerDestination.kt:53-58`).
        let restore_fullscreen = if is_back_close_reason(reason) {
            lock(&self.fullscreen_on_enter).take()
        } else {
            if !replaced {
                lock(&self.fullscreen_on_enter).take();
            }
            None
        };
        if !replaced {
            let main_thread_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                let host = main_thread_app.state::<PlayerHost>();
                host.restore_main_after_pip();
                if let Some(initial) = restore_fullscreen {
                    host.set_window_fullscreen(&main_thread_app, initial);
                } else if pip_fullscreen_restore {
                    host.set_window_fullscreen(&main_thread_app, true);
                }
                if let Some(window) = main_thread_app.get_webview_window("main") {
                    let _ = window.set_focus();
                }
            });
        }
        self.emit_state(app, session, false, reason, Some(close_ms));
        true
    }

    /// RPLH-02: a reopen that fails after `close("replaced")` leaves no player. The kept PiP
    /// window would stay empty and the window fullscreen, so the player screen is left like Back:
    /// the PiP window closes and the fullscreen state the player was entered with comes back.
    fn abandon_failed_open(&self, app: &AppHandle, session: u64) {
        if self.is_active() {
            return;
        }
        let pip = lock(&self.pip_window).take();
        lock(&self.controls).is_in_pip = false;
        let restore_fullscreen = lock(&self.fullscreen_on_enter).take();
        let pip_fullscreen_restore = self.take_pip_fullscreen_restore();
        nuvio_platform::set_display_sleep_inhibited(false);
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let host = main_thread_app.state::<PlayerHost>();
            host.restore_main_after_pip();
            if let Some(pip) = pip {
                pip.close();
            }
            if let Some(initial) = restore_fullscreen {
                host.set_window_fullscreen(&main_thread_app, initial);
            } else if pip_fullscreen_restore {
                host.set_window_fullscreen(&main_thread_app, true);
            }
            if let Some(window) = main_thread_app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        });
        self.emit_state(app, session, false, "open-failed", None);
    }

    /// Pushes the harness controls state (structurally de-duplicated unless `force`).
    pub fn push_controls(&self, force: bool) {
        let Some(player) = self.current() else { return };
        let json = lock(&self.controls).to_json();
        let mut deduper = lock(&self.deduper);
        if force {
            deduper.invalidate();
        }
        if deduper.should_push(&json) {
            drop(deduper);
            player.update_controls_json(&json);
        }
    }

    pub(crate) fn party_snapshot(&self) -> Option<(nuvio_core::PlayerPlaybackSnapshot, bool)> {
        let player = self.current()?;
        let session = self.session.load(Ordering::SeqCst);
        Some((player.snapshot(), self.initial_load_completed(session)))
    }

    pub(crate) fn party_current_media(&self) -> Option<nuvio_party::PartyMedia> {
        self.current()?;
        let session = self.session.load(Ordering::SeqCst);
        let progress = {
            let guard = lock(&self.progress);
            guard
                .as_ref()
                .filter(|(active, _)| *active == session)
                .map(|(_, progress)| progress.clone())?
        };
        let request = self.current_open_request(session);
        let stream = request.as_ref().and_then(|request| request.stream.as_ref());
        let description = progress.pause_description.as_ref().map(|value| {
            value
                .chars()
                .take(nuvio_party::PARTY_DESCRIPTION_LIMIT)
                .collect::<String>()
        });
        let source = party_media_source(
            request.as_ref().map(|request| &request.behavior_hints),
            stream,
            request.as_ref().and_then(|request| request.torrent.as_ref()),
            progress.provider_addon_id.clone(),
            progress.last_stream_title.clone(),
        );
        let kind = if progress.content_type.trim().is_empty() {
            progress.parent_meta_type.clone()
        } else {
            progress.content_type.clone()
        };
        Some(nuvio_party::PartyMedia {
            kind,
            meta_id: progress.parent_meta_id,
            meta_type: progress.parent_meta_type,
            video_id: (!progress.video_id.trim().is_empty()).then_some(progress.video_id),
            season: progress.season_number,
            episode: progress.episode_number,
            title: progress.title,
            episode_title: progress.episode_title,
            description,
            poster: progress.poster,
            background: progress.background,
            logo: progress.logo,
            source: Some(source),
        })
    }

    pub(crate) fn party_current_stream(&self, media_key: &str) -> Option<nuvio_party::PartyStream> {
        self.current()?;
        let session = self.session.load(Ordering::SeqCst);
        let request = self.current_open_request(session)?;
        let stream = request.stream.as_ref()?;
        // SEC-02: stricter than upstream (which refuses only a media-server stream with
        // headers); `None` shows the upstream "share unavailable" note.
        if !nuvio_party::can_share_stream(&request.source, stream.server_target.is_some()) {
            return None;
        }
        Some(nuvio_party::PartyStream {
            media_key: media_key.to_owned(),
            url: request.source.clone(),
            headers: request.headers.iter().cloned().collect(),
            response_headers: Default::default(),
            name: stream.name.clone().or_else(|| stream.title.clone()),
            description: stream.description.clone(),
            addon_name: stream.addon_name.clone(),
            addon_id: stream.addon_id.clone(),
            addon_logo: stream.addon_logo.clone(),
            filename: request
                .behavior_hints
                .filename
                .clone()
                .or_else(|| stream.behavior_hints.filename.clone()),
            video_size: stream.behavior_hints.video_size,
            binge_group: stream.behavior_hints.binge_group.clone(),
            stream_type: stream.stream_type.clone(),
            badges: stream.badges.clone(),
            clear_keys: stream
                .behavior_hints
                .clear_keys
                .clone()
                .or_else(|| request.behavior_hints.clear_keys.clone()),
        })
    }

    pub(crate) fn party_apply_sync_action(&self, action: &nuvio_party::PlayerSyncAction) {
        let Some(player) = self.current() else {
            return;
        };
        match action {
            nuvio_party::PlayerSyncAction::SetPaused(paused) => player.set_paused(*paused),
            nuvio_party::PlayerSyncAction::SeekTo(position_ms) => {
                player.seek_to((*position_ms).max(0));
            }
            nuvio_party::PlayerSyncAction::SetSpeed(rate) => self.set_speed(&player, *rate),
            _ => {}
        }
    }

    /// Runs a script in the player overlay WebView (`PlayerControllerBridge` actions).
    pub fn execute_overlay_script(&self, script: &str) {
        if let Some(player) = self.current() {
            player.execute_overlay_script(script);
        }
    }

    /// `rememberPlayerBadges`: player badges are compiled once per rules and matched off the event
    /// handler; a new badge meta starts with no badges until matched (PlayerBadges.kt).
    pub(super) fn refresh_player_badges(&self, app: &AppHandle, player: &NativePlayer) {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let settings = crate::api::load_stream_badge_settings(&api);
        let meta = lock(&self.badge_meta).clone().unwrap_or_default();
        let meta_candidates: Vec<String> = [meta.source_filename.unwrap_or_default(), meta.stream_title]
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect();
        let meta_key = format!("{meta_candidates:?}");
        let meta_changed = {
            let mut current = lock(&self.badge_meta_key);
            if *current != meta_key {
                *current = meta_key;
                true
            } else {
                false
            }
        };
        if meta_changed && !lock(&self.controls).badges.is_empty() {
            lock(&self.controls).badges.clear();
            self.push_controls(false);
        }
        let info = if settings.show_in_player {
            nuvio_core::player_media_info::mpv_media_info(|name| player.string_property(name))
        } else {
            nuvio_core::player_media_info::PlayerMediaInfo::default()
        };
        let snapshot = player.snapshot();
        let languages: Vec<String> = snapshot
            .audio_tracks
            .iter()
            .find(|track| track.selected)
            .map(|track| {
                let mut labels = Vec::new();
                if !track.language.trim().is_empty() {
                    labels.push(track.language.trim().to_string());
                }
                if let Some(label) = nuvio_player::languages::language_label(&track.language) {
                    labels.push(label.to_string());
                }
                labels
            })
            .unwrap_or_default();
        let generation = self.badge_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let rules = settings.rules.for_player(&settings.player_badge_source);
        let show_in_player = settings.show_in_player;
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("nuvio-player-badges".into())
            .spawn(move || {
                let host = app.state::<PlayerHost>();
                let filters = {
                    let mut cache = lock(&host.badge_filters);
                    let compile_needed = cache.as_ref().is_none_or(|(cached, _)| cached != &rules);
                    if compile_needed {
                        *cache = Some((rules.clone(), nuvio_core::badges::compile(&rules)));
                    }
                    cache
                        .as_ref()
                        .map(|(_, filters)| filters.clone())
                        .unwrap_or_default()
                };
                let badges = nuvio_core::player_media_info::player_title_badges_with_filters(
                    show_in_player,
                    &filters,
                    &info,
                    &languages,
                    &meta_candidates,
                );
                let value: Vec<Value> = badges
                    .iter()
                    .map(|badge| {
                        serde_json::json!({
                            "name": badge.name,
                            "imageUrl": badge.image_url,
                            "imageURL": badge.image_url,
                            "tagColor": badge.tag_color,
                            "tagStyle": badge.tag_style,
                            "borderColor": badge.border_color,
                        })
                    })
                    .collect();
                if host.badge_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                let changed = {
                    let mut controls = lock(&host.controls);
                    if controls.badges == value {
                        false
                    } else {
                        controls.badges = value;
                        true
                    }
                };
                if changed {
                    host.push_controls(false);
                }
            });
    }

    /// Merges deferred stream badge matches into the player source/episode panels.
    pub(crate) fn merge_stream_badges(
        &self,
        app: &AppHandle,
        matched: &HashMap<String, Vec<nuvio_core::badges::StreamBadge>>,
    ) {
        if matched.is_empty() {
            return;
        }
        let changed = {
            let mut state = lock(&self.sources);
            state.merge_badges(matched)
        };
        if changed {
            self.push_source_fields(app);
        }
        let episode_changed = {
            let mut state = lock(&self.episodes);
            state.merge_badges(matched)
        };
        if episode_changed {
            self.push_episode_fields(app);
        }
    }

    /// Merges arbitrary `playerControls` fields from the harness UI.
    pub fn merge_controls(&self, fields: Value) -> Result<(), String> {
        let Value::Object(map) = fields else {
            return Err("controls must be a JSON object".into());
        };
        {
            let mut controls = lock(&self.controls);
            for (key, value) in map {
                controls.overrides.insert(key, value);
            }
        }
        self.push_controls(false);
        Ok(())
    }

    /// The compositor may change fullscreen independently of the overlay, or ignore a request
    /// (RLX-04). Off Windows upstream saves `wasFullscreen` on every placement change, the window
    /// manager's included (`Main.kt:158-161`), so a refused request does not persist `true`.
    #[cfg(target_os = "linux")]
    pub fn reconcile_fullscreen(&self, app: &AppHandle, fullscreen: bool) {
        // RLX-02: while a Wayland PiP holds the library out of fullscreen, PIP-09's state stays.
        let fullscreen = lock(&self.pip_fullscreen).logical_fullscreen(fullscreen);
        {
            let mut controls = lock(&self.controls);
            if controls.is_fullscreen == fullscreen {
                return;
            }
            controls.is_fullscreen = fullscreen;
        }
        if let Some(store) = app.try_state::<crate::window_state::WindowStateStore>() {
            store.save_was_fullscreen(app, fullscreen);
        }
        self.push_controls(true);
        self.emit_state(
            app,
            self.session.load(Ordering::SeqCst),
            self.is_active(),
            "fullscreen",
            None,
        );
    }

    /// Toggles Nuvio's borderless fullscreen on the main thread. With `exit_only`, only
    /// leaves fullscreen (Escape from the overlay).
    pub fn toggle_fullscreen(&self, app: &AppHandle, exit_only: bool) {
        #[cfg(target_os = "macos")]
        {
            let main_thread_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                let host = main_thread_app.state::<PlayerHost>();
                let Some(window) = main_thread_app.get_webview_window("main") else {
                    return;
                };
                let currently = window.is_fullscreen().unwrap_or(false);
                if exit_only && !currently {
                    return;
                }
                let target = !currently;
                if let Err(error) = window.set_fullscreen(target) {
                    log::warn!("macOS fullscreen toggle failed: {error}");
                    return;
                }
                lock(&host.controls).is_fullscreen = target;
                if let Some(store) = main_thread_app.try_state::<crate::window_state::WindowStateStore>() {
                    store.save_was_fullscreen(&main_thread_app, target);
                }
                host.push_controls(true);
                if let Some(player) = host.current() {
                    player.layout_subviews(0, 0);
                    player.request_focus();
                }
                let session = host.session.load(Ordering::SeqCst);
                host.emit_state(&main_thread_app, session, host.is_active(), "fullscreen", None);
            });
        }
        #[cfg(not(target_os = "macos"))]
        {
            let hwnd = self.main_hwnd();
            let main_thread_app = app.clone();
            let _ = app.run_on_main_thread(move || {
                let host = main_thread_app.state::<PlayerHost>();
                // Never fullscreen the library behind a floating video.
                #[cfg(target_os = "linux")]
                let currently =
                    match host.leave_pip_before_fullscreen_toggle(&main_thread_app, hwnd, exit_only) {
                        std::ops::ControlFlow::Continue(state) => {
                            state.unwrap_or_else(|| nuvio_platform::is_borderless_fullscreen(hwnd))
                        }
                        std::ops::ControlFlow::Break(()) => return,
                    };
                #[cfg(not(target_os = "linux"))]
                let currently = nuvio_platform::is_borderless_fullscreen(hwnd);
                if exit_only && !currently {
                    #[cfg(target_os = "linux")]
                    host.reconcile_fullscreen(&main_thread_app, false);
                    return;
                }
                let fullscreen = match nuvio_platform::set_borderless_fullscreen(hwnd, !currently) {
                    Ok(state) => state,
                    Err(error) => {
                        log::warn!("borderless fullscreen toggle failed: {error}");
                        currently
                    }
                };
                lock(&host.controls).is_fullscreen = fullscreen;
                // `DesktopWindowModeStorage.saveWasFullscreen` after the toggle (`Main.kt:153`).
                if let Some(store) = main_thread_app.try_state::<crate::window_state::WindowStateStore>() {
                    store.save_was_fullscreen(&main_thread_app, fullscreen);
                }
                host.push_controls(true);
                if let Some(player) = host.current() {
                    player.layout_subviews(0, 0);
                    player.request_focus();
                }
                let session = host.session.load(Ordering::SeqCst);
                host.emit_state(&main_thread_app, session, host.is_active(), "fullscreen", None);
            });
        }
    }

    /// Puts the app window in or out of fullscreen (`toggleFullscreenAction` when the state
    /// differs). Must run on the main thread.
    fn set_window_fullscreen(&self, app: &AppHandle, target: bool) {
        #[cfg(target_os = "macos")]
        {
            if let Some(window) = app.get_webview_window("main")
                && window.is_fullscreen().unwrap_or(false) != target
                && let Err(error) = window.set_fullscreen(target)
            {
                log::warn!("macOS fullscreen restore failed: {error}");
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let hwnd = self.main_hwnd();
            if nuvio_platform::is_borderless_fullscreen(hwnd) != target
                && let Err(error) = nuvio_platform::set_borderless_fullscreen(hwnd, target)
            {
                log::warn!("borderless fullscreen restore failed: {error}");
            }
        }
        let fullscreen = Self::current_fullscreen(app, self.main_hwnd());
        lock(&self.controls).is_fullscreen = fullscreen;
        if let Some(store) = app.try_state::<crate::window_state::WindowStateStore>() {
            store.save_was_fullscreen(app, fullscreen);
        }
    }

    /// `applyRestoredFullscreenState` (`DesktopAppFullscreen.kt:116-125`): once the main window
    /// exists, re-enter fullscreen when the app was closed in it.
    pub fn restore_fullscreen_at_launch(&self, app: &AppHandle) {
        if !app
            .try_state::<crate::window_state::WindowStateStore>()
            .is_some_and(|store| store.was_fullscreen())
        {
            return;
        }
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let host = main_thread_app.state::<PlayerHost>();
            host.set_window_fullscreen(&main_thread_app, true);
        });
    }

    /// Toggles desktop Picture-in-Picture (`DesktopPlayerPictureInPicture.toggle`).
    pub fn toggle_pip(&self, app: &AppHandle) {
        {
            let mut last = lock(&self.last_pip_toggle);
            let now = Instant::now();
            if last.is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(300)) {
                return;
            }
            *last = Some(now);
        }
        if self.is_in_pip() {
            self.exit_pip(app);
        } else {
            self.enter_pip(app);
        }
    }

    pub fn enter_pip(&self, app: &AppHandle) {
        let Some(player) = self.current() else { return };
        let main_hwnd = self.main_hwnd();
        if main_hwnd == 0 || self.is_in_pip() {
            return;
        }
        // `PlayerControlsState.pipWindowTitle` (`compose_player_pip_window_title`), localized by UI.
        let title = {
            let value = lock(&self.pip_title).clone();
            if value.trim().is_empty() {
                PIP_WINDOW_TITLE.to_string()
            } else {
                value
            }
        };
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let host = main_thread_app.state::<PlayerHost>();
            if host.is_in_pip() {
                return;
            }
            #[cfg(target_os = "linux")]
            if !host.current().is_some_and(|active| Arc::ptr_eq(&active, &player)) {
                return;
            }
            // `PiP.kt:102-158`: entering PiP leaves the main window's fullscreen state untouched;
            // the fullscreen placeholder stays behind the TOPMOST PiP and restore returns to it.
            let resize_app = main_thread_app.clone();
            let on_resize: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                if let Some(player) = resize_app.state::<PlayerHost>().current() {
                    player.layout_subviews(0, 0);
                }
            });
            let close_app = main_thread_app.clone();
            let on_close: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                close_app.state::<PlayerHost>().exit_pip(&close_app);
            });
            // `videoAspectRatio`: the media's display ratio, 16:9 while unknown.
            let (video_w, video_h) = player.video_size();
            let ratio = if video_w > 0 && video_h > 0 {
                video_w as f32 / video_h as f32
            } else {
                nuvio_platform::pip::PIP_DEFAULT_ASPECT_RATIO
            };
            *lock(&host.pip_ratio) = ratio;
            // The PiP window outlives an in-player reopen, so it focuses the current player.
            let focus_app = main_thread_app.clone();
            let on_focus: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                if let Some(player) = focus_app.state::<PlayerHost>().current() {
                    player.request_focus();
                }
            });
            let resize_started_app = main_thread_app.clone();
            let on_resize_started: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                if let Some(player) = resize_started_app.state::<PlayerHost>().current() {
                    player.notify_resize_started();
                }
            });
            let resize_ended_app = main_thread_app.clone();
            let on_resize_ended: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                let host = resize_ended_app.state::<PlayerHost>();
                let Some(player) = host.current() else {
                    return;
                };
                player.layout_subviews(0, 0);
                player.notify_resize_ended();
                player.request_focus();
            });
            let pip = match nuvio_platform::pip::PipWindow::create(
                main_hwnd,
                &title,
                ratio,
                on_resize,
                on_focus,
                on_resize_started,
                on_resize_ended,
                on_close,
            ) {
                Ok(window) => window,
                Err(error) => {
                    log::warn!("PiP window creation failed: {error}");
                    return;
                }
            };
            let pip_hwnd = pip.hwnd();
            crate::app_icon::apply_saved_icon_to_hwnd(&main_thread_app, pip_hwnd);
            if let Err(error) = player.reparent_surface(NativeHostHandle::from_raw(pip_hwnd)) {
                log::warn!("PiP reparent_surface failed: {error}");
                pip.close();
                return;
            }
            *lock(&host.pip_window) = Some(pip);
            lock(&host.controls).enter_pip();
            // RLX-02: on native Wayland nothing keeps the PiP above a fullscreen library, so the
            // library leaves fullscreen until PiP closes (PIP-09 everywhere else).
            #[cfg(target_os = "linux")]
            {
                let plan = nuvio_platform::pip::PipFullscreen::on_enter(
                    nuvio_platform::is_borderless_fullscreen(main_hwnd),
                    nuvio_platform::pip::stays_above_fullscreen_owner(main_hwnd),
                );
                *lock(&host.pip_fullscreen) = plan;
                if plan.leaves_fullscreen()
                    && let Err(error) = nuvio_platform::set_borderless_fullscreen(main_hwnd, false)
                {
                    log::warn!("leaving fullscreen for Wayland PiP failed: {error}");
                }
                // TST-24 (user request, Linux only): the main window minimises while PiP is open,
                // so only the video stays on screen; leaving PiP brings it back
                // (`restore_main_after_pip`). Upstream keeps it open behind an always-on-top PiP.
                match nuvio_platform::set_minimized(main_hwnd, true) {
                    Ok(()) => host.pip_minimized.store(true, Ordering::SeqCst),
                    Err(error) => log::warn!("minimising the main window for PiP failed: {error}"),
                }
            }
            // `desktopEffectiveResizeMode`: PiP fits the video.
            player.set_resize_mode(ResizeMode::Fit);
            host.push_controls(true);
            player.layout_subviews(0, 0);
            player.request_focus();
            let session = host.session.load(Ordering::SeqCst);
            host.emit_state(&main_thread_app, session, host.is_active(), "pip", None);
        });
    }

    /// `DesktopPlayerPictureInPicture.update`: the PiP window follows a new media ratio.
    fn update_pip_aspect(&self, app: &AppHandle, player: &NativePlayer) {
        if !self.is_in_pip() {
            return;
        }
        let (width, height) = player.video_size();
        if width <= 0 || height <= 0 {
            return;
        }
        let ratio = width as f32 / height as f32;
        {
            let mut current = lock(&self.pip_ratio);
            if *current == ratio {
                return;
            }
            *current = ratio;
        }
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let host = main_thread_app.state::<PlayerHost>();
            if let Some(pip) = lock(&host.pip_window).as_ref() {
                pip.set_aspect_ratio(ratio);
            }
        });
    }

    pub fn exit_pip(&self, app: &AppHandle) {
        self.exit_pip_with(app, true);
    }

    /// RLX-02: a fullscreen toggle from PiP on Linux. Leaves PiP first (never fullscreen the
    /// library behind a floating video); Escape (`exit_only`) then stops, back in the pre-PiP
    /// fullscreen as with PIP-09, and a toggle continues from that state (`Continue(Some(..))`),
    /// so it ends windowed whether or not a Wayland PiP had left fullscreen.
    #[cfg(target_os = "linux")]
    fn leave_pip_before_fullscreen_toggle(
        &self,
        app: &AppHandle,
        hwnd: isize,
        exit_only: bool,
    ) -> std::ops::ControlFlow<(), Option<bool>> {
        if !self.is_in_pip() {
            return std::ops::ControlFlow::Continue(None);
        }
        let plan = *lock(&self.pip_fullscreen);
        self.exit_pip_with(app, exit_only);
        if self.is_in_pip() || exit_only {
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(Some(
            plan.logical_fullscreen(nuvio_platform::is_borderless_fullscreen(hwnd)),
        ))
    }

    /// RLX-02: forgets what a Wayland PiP did with fullscreen; `true` when the main window left
    /// fullscreen for it and is not fullscreen now, so the caller puts it back. Always `false`
    /// off Linux, where entering PiP never leaves fullscreen (PIP-09).
    fn take_pip_fullscreen_restore(&self) -> bool {
        let plan = std::mem::take(&mut *lock(&self.pip_fullscreen));
        plan.restore_on_exit(nuvio_platform::is_borderless_fullscreen(self.main_hwnd()))
    }

    /// TST-24: brings back a main window that entering PiP minimised. Call on the main thread,
    /// before a fullscreen restore.
    fn restore_main_after_pip(&self) {
        if self.pip_minimized.swap(false, Ordering::SeqCst) {
            #[cfg(target_os = "linux")]
            if let Err(error) = nuvio_platform::set_minimized(self.main_hwnd(), false) {
                log::warn!("restoring the main window after PiP failed: {error}");
            }
        }
    }

    /// Leaves PiP; with `restore_fullscreen`, a main window a Wayland PiP took out of
    /// fullscreen goes back to it (RLX-02).
    fn exit_pip_with(&self, app: &AppHandle, restore_fullscreen: bool) {
        let main_hwnd = self.main_hwnd();
        let main_thread_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let host = main_thread_app.state::<PlayerHost>();
            let pip = lock(&host.pip_window).take();
            if pip.is_none() && !host.is_in_pip() {
                return;
            }
            if let Some(player) = host.current()
                && main_hwnd != 0
            {
                if let Err(error) = player.reparent_surface(NativeHostHandle::from_raw(main_hwnd)) {
                    log::warn!("PiP restore reparent_surface failed: {error}");
                    // Closing a GTK toplevel destroys any still-attached video
                    // surface. Keep PiP live until we can migrate it safely.
                    #[cfg(target_os = "linux")]
                    if pip.is_some() && !player.is_disposed() {
                        *lock(&host.pip_window) = pip;
                        player.request_focus();
                        return;
                    }
                }
                player.layout_subviews(0, 0);
                player.request_focus();
            }
            // TST-24: back from the minimise while the PiP still has the focus; native Wayland
            // grants the activation only to a focused app.
            host.restore_main_after_pip();
            if let Some(pip) = pip {
                pip.close();
            }
            lock(&host.controls).exit_pip();
            if host.take_pip_fullscreen_restore() && restore_fullscreen {
                host.set_window_fullscreen(&main_thread_app, true);
            }
            if let Some(player) = host.current() {
                let mode = lock(&host.controls).resize_mode;
                player.set_resize_mode(mode);
            }
            host.push_controls(true);
            let session = host.session.load(Ordering::SeqCst);
            host.emit_state(&main_thread_app, session, host.is_active(), "pip", None);
        });
    }

    fn load_parental_guide(
        &self,
        app: &AppHandle,
        session: u64,
        api: &std::sync::Arc<crate::api::ApiState>,
        progress: &WatchProgressPlaybackSession,
    ) {
        let api = api.clone();
        let kind = if progress.content_type.trim().is_empty() {
            progress.parent_meta_type.clone()
        } else {
            progress.content_type.clone()
        };
        let parent_meta_id = progress.parent_meta_id.trim().to_string();
        let video_id = progress.video_id.clone();
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let Some(imdb_id) =
                crate::api::parental_guide_imdb_id(&api, &kind, &parent_meta_id, &video_id).await
            else {
                return;
            };
            let http = api.addon_client().http().clone();
            let base = crate::build_env::runtime_override("PARENTAL_GUIDE_API_BASE")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| nuvio_metadata::parental_guide::PARENTAL_GUIDE_BASE_URL.to_string());
            let warnings = nuvio_metadata::parental_guide::fetch_parental_guide(&http, &base, &imdb_id)
                .await
                .unwrap_or_default();
            if warnings.is_empty() {
                return;
            }
            let host = app_handle.state::<PlayerHost>();
            if host.session.load(Ordering::SeqCst) != session {
                return;
            }
            let values: Vec<serde_json::Value> = warnings
                .into_iter()
                .map(|w| serde_json::json!({ "label": w.label, "severity": w.severity }))
                .collect();
            {
                lock(&host.controls).apply_parental_guide_loaded(values, true);
            }
            host.push_controls(false);
        });
    }

    /// `PlayerScreenRuntimeUi.kt:1370-1371`: the HUD finished the parental-guide animation.
    fn complete_parental_guide(&self) {
        if lock(&self.controls).complete_parental_guide() {
            self.push_controls(false);
        }
    }

    fn dismiss_opening_overlay(&self) {
        let changed = {
            let mut controls = lock(&self.controls);
            if controls.show_opening_overlay {
                controls.show_opening_overlay = false;
                true
            } else {
                false
            }
        };
        if changed {
            self.push_controls(false);
        }
    }

    /// The P2P start of `PlayerScreenRuntimeEffects`: P2P must be on; the route is loaded into
    /// the player once ready, and a failure shows "Failed to start torrent: …".
    fn start_torrent(
        &self,
        app: &AppHandle,
        session: u64,
        request: nuvio_engines::p2p::P2pStreamRequest,
        start_position_ms: i64,
        start_fraction: Option<f32>,
    ) {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let settings = crate::p2p::load_settings(&api);
        *lock(&self.torrent) = Some(TorrentPlayback {
            session,
            hide_torrent_stats: settings.hide_torrent_stats,
        });
        if !settings.p2p_enabled {
            crate::p2p::stop_active_stream(app);
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = app
                .state::<crate::p2p::P2pShell>()
                .start_stream(&app, &settings, request)
                .await;
            let host = app.state::<PlayerHost>();
            let current = lock(&host.torrent).as_ref().is_some_and(|t| t.session == session)
                && host.session.load(Ordering::SeqCst) == session;
            if !current {
                return;
            }
            match result {
                // SEC-05: the engine's route is a loopback http URL; anything else fails like
                // any other torrent start error.
                Ok(url) if !nuvio_engines::p2p::is_loopback_playback_route(&url) => {
                    let texts = host.hud_texts();
                    host.show_playback_error(texts.format(
                        hud_labels::ERROR_FAILED_START_TORRENT,
                        &[texts.text(hud_labels::P2P_ERROR_UNKNOWN)],
                    ));
                }
                Ok(url) => {
                    if let Some(player) = host.current() {
                        player.load_source(&url, start_position_ms, start_fraction);
                    }
                    host.on_p2p_source_resolved(&app, session, &url);
                }
                Err(Some(message)) => {
                    host.show_playback_error(
                        host.hud_texts()
                            .format(hud_labels::ERROR_FAILED_START_TORRENT, &[message]),
                    );
                }
                Err(None) => {}
            }
        });
    }

    fn set_overrides(&self, values: &[(&str, Value)]) {
        let changed = {
            let mut controls = lock(&self.controls);
            let mut changed = false;
            for (key, value) in values {
                if controls.overrides.get(*key) != Some(value) {
                    controls.overrides.insert((*key).to_string(), value.clone());
                    changed = true;
                }
            }
            changed
        };
        if changed {
            self.push_controls(false);
        }
    }

    /// The HUD texts of the open request (`stream_info_labels`).
    fn hud_texts(&self) -> hud_labels::HudTexts {
        hud_labels::HudTexts::new(lock(&self.stream_info_labels).clone())
    }

    fn show_playback_error(&self, message: String) {
        self.mark_playback_error_shown();
        // `keepScreenAwake` requires `errorMessage == null` (`PlayerScreenContent.kt:147-152`).
        nuvio_platform::set_display_sleep_inhibited(false);
        self.set_overrides(&[("playbackErrorMessage", Value::String(message))]);
        self.dismiss_opening_overlay();
    }

    /// `PlayerScreenRuntimeUi`: the opening message and progress while the torrent starts, the
    /// rebuffering status afterwards, and "Torrent error: …" when the stream fails.
    pub fn on_p2p_state(&self, _app: &AppHandle, state: &nuvio_engines::p2p::P2pStreamingState) {
        use nuvio_engines::p2p::{P2pStreamingState, format_p2p_megabytes, format_p2p_speed};
        let Some(torrent) = lock(&self.torrent).clone() else {
            return;
        };
        if torrent.session != self.session.load(Ordering::SeqCst) {
            return;
        }
        let Some(player) = self.current() else { return };
        let opening = lock(&self.controls).show_opening_overlay;
        let hide = torrent.hide_torrent_stats;
        let texts = self.hud_texts();
        // `player_torrent_peer_info` (`PlayerScreenRuntimeUi.kt:118-133`).
        let peer_info = |seeds: u32, peers: u32| texts.p2p_peer_info(seeds, peers);
        match state {
            P2pStreamingState::Error { message } => {
                self.show_playback_error(
                    self.hud_texts()
                        .format(hud_labels::ERROR_TORRENT, std::slice::from_ref(message)),
                );
            }
            P2pStreamingState::Connecting {
                phase,
                download_speed,
                peers,
                seeds,
                ..
            } if opening => {
                let label = texts.p2p_phase_label(phase);
                let message = if hide {
                    label
                } else {
                    texts.format(
                        hud_labels::P2P_CONNECTING_STATUS,
                        &[
                            label,
                            peer_info(*seeds, *peers),
                            format_p2p_speed(*download_speed),
                        ],
                    )
                };
                self.set_opening_message(message);
            }
            P2pStreamingState::Streaming {
                download_speed,
                peers,
                seeds,
                downloaded_bytes,
                delivered_bytes,
                ..
            } => {
                let snapshot = player.snapshot();
                let ahead_ms = (snapshot.buffered_position_ms - snapshot.position_ms).max(0);
                if opening {
                    // `p2pInitialLoadingMessage`: `player_torrent_loading_status`, or null with the
                    // stats hidden, which falls back to `playerLoadingStatusMessage`.
                    self.set_opening_message(if hide {
                        texts.loading_status(true, snapshot.loading)
                    } else {
                        texts.format(
                            hud_labels::P2P_LOADING_STATUS,
                            &[
                                format_p2p_megabytes((*downloaded_bytes).max(*delivered_bytes)),
                                peer_info(*seeds, *peers),
                                format_p2p_speed(*download_speed),
                            ],
                        )
                    });
                    let progress =
                        p2p_initial_loading_progress(ahead_ms, *downloaded_bytes, *delivered_bytes);
                    self.set_overrides(&[("openingProgress", serde_json::json!(progress))]);
                } else if snapshot.loading && !hide {
                    let seconds = ahead_ms / 1000;
                    self.set_overrides(&[
                        (
                            "p2pRebufferMessage",
                            // Literal frame upstream too (`PlayerScreenRuntimeUi.kt:183-190`).
                            Value::String(format!(
                                "{seconds}s buffered · {} · {}",
                                peer_info(*seeds, *peers),
                                format_p2p_speed(*download_speed)
                            )),
                        ),
                        (
                            "p2pRebufferProgress",
                            serde_json::json!((seconds as f32 / 10.0).clamp(0.0, 1.0)),
                        ),
                    ]);
                } else {
                    self.set_overrides(&[
                        ("p2pRebufferMessage", Value::Null),
                        ("p2pRebufferProgress", Value::Null),
                    ]);
                }
            }
            _ => {}
        }
    }

    /// `onSnapshot`: `if (snapshot.isEnded) controlsVisible = !playerControlsLocked`
    /// (`PlayerScreenRuntimeUi.kt:696-699`); the desktop HUD has no controls lock.
    fn reveal_controls_at_end(&self) {
        let changed = {
            let mut controls = lock(&self.controls);
            let changed = !controls.controls_visible;
            controls.controls_visible = true;
            changed
        };
        if changed {
            self.push_controls(false);
        }
    }

    pub fn set_opening_message(&self, message: String) {
        let changed = {
            let mut controls = lock(&self.controls);
            // `openingMessage = if (showPlayerLoadingStatus) p2pInitialLoadingMessage ?: ... else null`.
            if controls.show_player_loading_status
                && controls.show_opening_overlay
                && controls.opening_message != message
            {
                controls.opening_message = message;
                true
            } else {
                false
            }
        };
        if changed {
            self.push_controls(false);
        }
    }

    fn emit_state(&self, app: &AppHandle, session: u64, open: bool, reason: &str, close_ms: Option<u64>) {
        let payload = PlayerStatePayload {
            session,
            open,
            fullscreen: Self::current_fullscreen(app, self.main_hwnd()),
            in_pip: self.is_in_pip(),
            reason: reason.to_string(),
            close_ms,
        };
        let _ = app.emit(EVENT_STATE, payload);
    }

    /// The window's fullscreen state as `PlayerStatePayload.fullscreen` reports it.
    pub fn app_fullscreen(&self, app: &AppHandle) -> bool {
        Self::current_fullscreen(app, self.main_hwnd())
    }

    fn current_fullscreen(app: &AppHandle, hwnd: isize) -> bool {
        #[cfg(target_os = "macos")]
        {
            let _ = hwnd;
            app.get_webview_window("main")
                .and_then(|window| window.is_fullscreen().ok())
                .unwrap_or(false)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = app;
            nuvio_platform::is_borderless_fullscreen(hwnd)
        }
    }

    /// `setFallbackVolume` (`persist`) / `setTemporaryVolume` (`NativePlayerController.kt:772-796`).
    fn set_volume_level(&self, app: &AppHandle, player: &NativePlayer, level: f64, persist: bool) {
        let level = volume::coerce_volume_level(level);
        player.set_volume(level as f32);
        if persist {
            self.remembered_volume.remember(crate::app_data_dir(app), level);
        }
        lock(&self.controls).volume_level = level;
        self.push_controls(false);
    }

    /// `setFallbackVolume` for a shell `player_command` (level in 0..=2).
    pub(crate) fn set_volume_from_command(&self, app: &AppHandle, player: &NativePlayer, level: f64) {
        self.set_volume_level(app, player, level, true);
    }

    /// `adjustFallbackVolume`: steps from the current level and remembers the result
    /// (keyboard ±0.1, controller `PLAYER_VOLUME_STEP` 0.05 through `adjustVolumeBy`).
    pub(crate) fn adjust_volume_level(&self, app: &AppHandle, player: &NativePlayer, delta: f64) {
        let level = lock(&self.controls).volume_level + delta;
        self.set_volume_level(app, player, level, true);
    }

    fn cycle_speed(&self, player: &NativePlayer) {
        let current = lock(&self.controls).speed;
        let next = SPEED_STEPS
            .iter()
            .copied()
            .find(|speed| *speed > current + 0.01)
            .unwrap_or(SPEED_STEPS[0]);
        self.set_speed(player, next);
    }

    fn set_speed(&self, player: &NativePlayer, speed: f32) {
        player.set_speed(speed);
        lock(&self.controls).speed = speed.clamp(0.25, 4.0);
        self.push_controls(false);
    }

    fn cycle_resize_mode(&self, app: &AppHandle, player: &NativePlayer) {
        // `PlayerResizeMode.next()` on desktop: Fit → Zoom → Stretch → Fit.
        let next = lock(&self.controls).resize_mode.next_on_desktop();
        player.set_resize_mode(nuvio_player::mpv_session::effective_resize_mode(
            next,
            self.is_in_pip(),
        ));
        lock(&self.controls).resize_mode = next;
        // `cycleResizeMode` records the mode it just chose, so the settings watch does not fire.
        *lock(&self.last_synced_resize_mode) = Some(next);
        // `PlayerScreenRuntimeGestureActions.cycleResizeMode`: persists via
        // `PlayerSettingsRepository.setResizeMode` (synced through the settings blob).
        if let Some(api) = app.state::<crate::auth::Shell>().active()
            && let Err(error) = crate::api::save_resize_mode(&api, next)
        {
            log::warn!("resize mode save failed: {error}");
        }
        self.push_controls(false);
    }

    /// `PlayerScreenRuntimeEffects` initial seek: a resume by fraction waits for the duration
    /// and then seeks to `fraction × duration` once (`initialSeekApplied`).
    fn apply_initial_progress_fraction(
        &self,
        player: &NativePlayer,
        snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    ) {
        if !snapshot.loading {
            let session = self.session.load(Ordering::SeqCst);
            let has_position = self
                .current_open_request(session)
                .is_some_and(|request| request.start_position_ms > 0);
            if has_position {
                self.initial_seek_applied.store(true, Ordering::SeqCst);
            }
        }
        let fraction = {
            let mut pending = lock(&self.initial_progress_fraction);
            let Some(fraction) = *pending else {
                return;
            };
            if snapshot.loading {
                return;
            }
            if snapshot.duration_ms <= 0 {
                // `progressFraction != null -> return@LaunchedEffect`: wait for the duration.
                return;
            }
            *pending = None;
            fraction
        };
        let target = (snapshot.duration_ms as f64 * fraction as f64) as i64;
        // Loaded at the percentage already: nothing to seek (`initialSeekApplied = handled`).
        if target > 0 && !self.initial_fraction_at_load.load(Ordering::SeqCst) {
            player.seek_to(target);
        }
        self.initial_seek_applied.store(true, Ordering::SeqCst);
    }

    /// `restartServerStream`: while the initial seek is pending use the open request's start
    /// position (or its progress fraction once the duration is known), else the snapshot.
    fn switch_start_position_ms(&self, session: u64) -> i64 {
        let start_position = self
            .current_open_request(session)
            .map(|request| request.start_position_ms.max(0))
            .unwrap_or(0);
        if self.initial_seek_applied.load(Ordering::SeqCst) {
            return self
                .current()
                .map(|player| player.snapshot().position_ms.max(0))
                .unwrap_or(0);
        }
        if start_position > 0 {
            return start_position;
        }
        if let Some(fraction) = *lock(&self.initial_progress_fraction) {
            let duration = self
                .current()
                .map(|player| player.snapshot().duration_ms.max(0))
                .unwrap_or(0);
            if duration > 0 {
                return (duration as f64 * fraction.clamp(0.0, 1.0) as f64) as i64;
            }
        }
        0
    }

    /// `seekBy(offsetMs)`: rapid repeats chain from the pending target (`PendingSeekWindow` =
    /// 1500 ms), and the old/new positions feed the skip intervals a manual seek consumes.
    pub(crate) fn seek_by_with_pending(
        &self,
        snapshot: &nuvio_core::PlayerPlaybackSnapshot,
        offset_ms: i64,
    ) -> i64 {
        const PENDING_SEEK_WINDOW: Duration = Duration::from_millis(1_500);
        let from_ms = lock(&self.pending_seek_target)
            .and_then(|(position, at)| at.elapsed().lt(&PENDING_SEEK_WINDOW).then_some(position))
            .unwrap_or(snapshot.position_ms);
        let requested = (from_ms + offset_ms).max(0);
        let target = if snapshot.duration_ms > 0 {
            requested.min(snapshot.duration_ms)
        } else {
            requested
        };
        *lock(&self.pending_seek_target) = Some((target, Instant::now()));
        self.record_manual_skip_seek(from_ms, target);
        target
    }

    /// Applies the deferred preferred-server-audio pass once the initial fraction seek exists.
    fn maybe_apply_pending_server_audio(
        &self,
        app: &AppHandle,
        player: &NativePlayer,
        snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    ) {
        if !self.server_audio_preferred_pending.load(Ordering::SeqCst)
            || snapshot.loading
            || !self.initial_seek_applied.load(Ordering::SeqCst)
        {
            return;
        }
        let session = self.session.load(Ordering::SeqCst);
        let Some(progress) = progress_session(self, session) else {
            return;
        };
        let Some(source) = progress
            .last_source_url
            .clone()
            .or_else(|| self.current_open_request(session).map(|request| request.source))
        else {
            return;
        };
        self.server_audio_preferred_pending.store(false, Ordering::SeqCst);
        let _ = player;
        self.apply_preferred_server_audio(app, &progress, &source);
    }

    /// `PlayerScreenContent`: applies a `resizeMode` coming from the settings (such as a sync
    /// pull while the player is open) when it differs from the last synced one.
    fn sync_resize_mode_from_settings(&self, app: &AppHandle, player: &NativePlayer) {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let mode = crate::api::load_resize_mode(&api).supported_on_desktop();
        {
            let mut last = lock(&self.last_synced_resize_mode);
            if *last == Some(mode) {
                return;
            }
            *last = Some(mode);
        }
        lock(&self.controls).resize_mode = mode;
        player.set_resize_mode(nuvio_player::mpv_session::effective_resize_mode(
            mode,
            self.is_in_pip(),
        ));
        self.push_controls(false);
    }

    /// Shuts everything down at app exit.
    pub fn shutdown(&self, app: &AppHandle) {
        self.close(app, "exit");
        if let Some(mut server) = lock(&self.server).take() {
            server.stop();
        }
        nuvio_player::shutdown_overlay_warmup();
        nuvio_platform::set_display_sleep_inhibited(false);
    }
}

#[cfg(windows)]
fn native_host(window: &tauri::WebviewWindow) -> Result<NativeHostHandle, String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    Ok(NativeHostHandle::from_raw(hwnd.0 as isize))
}

#[cfg(target_os = "macos")]
fn native_host(window: &tauri::WebviewWindow) -> Result<NativeHostHandle, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    match handle.as_raw() {
        raw @ RawWindowHandle::AppKit(_) => Ok(NativeHostHandle::from_raw(
            native_host::macos_host_view_from_raw(raw)?,
        )),
        _ => Err("unexpected macOS window handle".into()),
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn native_host(_window: &tauri::WebviewWindow) -> Result<NativeHostHandle, String> {
    Err("the embedded player is available on Windows, macOS and Linux".into())
}

/// Accepts absolute local paths, `file://` URLs and network URLs.
pub fn normalize_source(source: &str) -> Result<String, String> {
    normalize_source_in(source, &crate::media_roots::trusted(), |path| path.is_file())
}

/// [`normalize_source`] with the trusted UNC roots and the file check passed in.
fn normalize_source_in(
    source: &str,
    trusted_unc_roots: &[String],
    is_file: impl Fn(&std::path::Path) -> bool,
) -> Result<String, String> {
    let trimmed = source.trim().trim_matches('"');
    // Fix review RSEC-01: a file inside the app's own data directory on a file server (Windows
    // folder redirection), as a UNC path or the `file://server/share/…` URI of a download.
    if let Some(unc) = nuvio_core::media_source::trusted_unc_path(trimmed, trusted_unc_roots) {
        return if is_file(std::path::Path::new(&unc)) {
            Ok(unc)
        } else {
            Err(format!("file not found: {trimmed}"))
        };
    }
    // SEC-05 (deliberate deviation, upstream hands any URL to libmpv): only http(s), local
    // paths and local `file://` URLs, checked before anything touches the file system, so an
    // addon cannot make the player open a network share (NTLM) or another mpv protocol.
    if !nuvio_core::media_source::is_allowed_player_source(trimmed) {
        return Err("enter a local file path or an http(s) URL".into());
    }
    if let Some(rest) = trimmed.strip_prefix("file:///") {
        let decoded = percent_decode(rest);
        return Ok(if cfg!(windows) {
            decoded.replace('/', "\\")
        } else {
            format!("/{decoded}")
        });
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_url = ["http://", "https://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    if is_url {
        return Ok(trimmed.to_string());
    }
    let path = std::path::Path::new(trimmed);
    if is_file(path) {
        return Ok(trimmed.to_string());
    }
    Err(format!("file not found: {trimmed}"))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(byte) = value
                .get(index + 1..index + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `controls.js` sends the mpv track id (`trackIdValue`) for audio selections; like
/// NuvioDesktop, match the id first and only fall back to treating the value as an index.
fn audio_track_id_for_value(tracks: &[nuvio_core::MpvTrack], value: i32) -> Option<i32> {
    let requested = value.to_string();
    tracks
        .iter()
        .find(|track| track.id == requested)
        .and_then(|track| track.id.parse().ok())
        .or_else(|| track_id_for_index(tracks, value))
}

fn track_id_for_index(tracks: &[nuvio_core::MpvTrack], index: i32) -> Option<i32> {
    tracks
        .iter()
        .find(|track| track.index == index)
        .or_else(|| usize::try_from(index).ok().and_then(|index| tracks.get(index)))
        .and_then(|track| track.id.parse().ok())
}

impl PlayerHost {
    pub(crate) fn is_party_synced(&self) -> bool {
        self.party_synced.load(Ordering::SeqCst)
    }

    /// Recomputes `PlayerControlsState.showExternalPlayer` when the Watch Party sync state
    /// changes (`PlayerScreenRuntimeUi.kt:481,1644-1651`), pushing the HUD state on a change.
    fn refresh_external_player_visibility(&self, app: &AppHandle) {
        let session = self.session.load(Ordering::SeqCst);
        let Some(request) = self.current_open_request(session) else {
            return;
        };
        let visible = crate::external_player::can_open_external(app, &request, self.is_party_synced());
        let changed = {
            let mut controls = lock(&self.controls);
            let previous = controls
                .overrides
                .get("showExternalPlayer")
                .and_then(Value::as_bool);
            if previous == Some(visible) {
                false
            } else {
                controls
                    .overrides
                    .insert("showExternalPlayer".into(), visible.into());
                true
            }
        };
        if changed {
            self.push_controls(false);
        }
    }

    /// `isPartySynced` (`PartyRepository.state.party.media.key == player party key`), fed from
    /// the Watch Party tick. Changes recompute the HUD external-player button.
    pub(crate) fn set_party_synced(&self, app: &AppHandle, synced: bool) {
        let previous = self.party_synced.swap(synced, Ordering::SeqCst);
        if previous != synced {
            self.refresh_external_player_visibility(app);
        }
    }

    // PlayerScreenRuntimeExternal.openInExternalPlayer: hand the current stream to the
    // configured external player, then close the embedded player when it launches.
    pub(crate) fn open_in_external_player(&self, app: &AppHandle) {
        if !nuvio_core::app_feature_policy::DESKTOP.external_player_supported {
            return;
        }
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let session = self.session.load(Ordering::SeqCst);
        let Some(progress_session) = progress_session(self, session) else {
            return;
        };
        let Some(request) = self.current_open_request(session) else {
            return;
        };
        if !crate::external_player::can_open_external(app, &request, self.is_party_synced()) {
            return;
        }
        let after_close = app.clone();
        let source_headers: std::collections::HashMap<String, String> =
            request.headers.iter().cloned().collect();
        let subtitles: Vec<crate::external_player::SubtitleInput> =
            if crate::external_player::forward_subtitles_setting(&api) {
                self.external_subtitle_inputs()
            } else {
                Vec::new()
            };
        let title = progress_session.title.clone();
        let request = crate::external_player::ExternalPlaybackRequest {
            source_url: request.source.clone(),
            title,
            stream_title: progress_session.last_stream_title.clone(),
            source_headers,
            resume_position_ms: self
                .current()
                .map(|player| player.snapshot().position_ms.max(0))
                .unwrap_or(0),
            subtitles: (!subtitles.is_empty()).then_some(subtitles),
            season: progress_session.season_number,
            episode: progress_session.episode_number,
            episode_title: progress_session.episode_title.clone(),
            skip_segments_json: None,
            content_end_seconds: self.credits_start_seconds(),
            behavior_hints: Some(request.behavior_hints.clone()),
            duration_ms: {
                let value = self
                    .current()
                    .map(|player| player.snapshot().duration_ms)
                    .unwrap_or(0);
                (value > 0).then_some(value)
            },
            playback_session: Some(progress_session),
            force_external: true,
        };
        tauri::async_runtime::spawn(async move {
            let Some(api) = after_close.state::<crate::auth::Shell>().active() else {
                return;
            };
            let result = crate::external_player::open_external_for_player(&after_close, &api, request).await;
            if result == crate::external_player::ExternalPlayerOpenResult::Opened {
                let host = after_close.state::<PlayerHost>();
                host.close(&after_close, "external_player");
            }
        });
    }
}

/// Runs on the player's UI or event thread: must not block and must never dispose inline.
fn on_player_event(app: &AppHandle, session: u64, event: PlayerEvent) {
    let host = app.state::<PlayerHost>();
    if host.session.load(Ordering::SeqCst) != session {
        return;
    }
    match &event {
        PlayerEvent::Log { prefix, level, text } => {
            use nuvio_net::log_privacy::redact_source_line;
            host.on_mpv_log(prefix, *level, text);
            // SEC-10: a failed load quotes the stream URL (server tokens, addon configuration).
            if *level > MPV_LOG_LEVEL_WARN {
                if log::log_enabled!(target: "mpv", log::Level::Debug) {
                    log::debug!(target: "mpv", "[{prefix}] {}", redact_source_line(text));
                }
                return;
            }
            log::warn!(target: "mpv", "[{prefix}] {}", redact_source_line(text));
        }
        PlayerEvent::PlaybackState {
            paused,
            loading,
            ended,
        } => {
            // `keepScreenAwake = errorMessage == null && …` (`PlayerScreenContent.kt:147-152`).
            nuvio_platform::set_display_sleep_inhibited(
                !paused && !ended && !host.playback_error_shown(session),
            );
            if *ended {
                host.reveal_controls_at_end();
            }
            if !*loading {
                if !*ended {
                    host.note_first_frame(session);
                }
                host.dismiss_opening_overlay();
                host.mark_initial_load_completed(session);
                // `PlayerScreenRuntimeUi.kt:695`: playing and not loading is the first frame.
                if !*paused
                    && let Some(usenet) = crate::usenet_platform::shared()
                    && let Some(url) = host.current_source_url()
                {
                    usenet.on_first_frame(&url);
                }
                if let Some(player) = host.current() {
                    host.refresh_player_badges(app, &player);
                }
            }
            host.on_playback_loading_changed(app, session, *loading);
            host.on_playback_state_for_still_watching(*paused);
        }
        PlayerEvent::Control { name, value }
            if name == events::MPV_END_FILE_ERROR
                || (cfg!(target_os = "linux") && name == events::MPV_END_FILE_AUDIO_ERROR) =>
        {
            host.on_end_file_error(app, session, *value as i32);
        }
        PlayerEvent::Control { name, value } => handle_control(app, &host, name, *value),
        PlayerEvent::TracksChanged {
            audio_tracks,
            subtitle_tracks,
        } => {
            host.style_tracks(subtitle_tracks);
            host.update_subtitles(app, session, audio_tracks, subtitle_tracks, None);
            if let Some(player) = host.current() {
                host.refresh_player_badges(app, &player);
            }
        }
    }
    let _ = app.emit(EVENT_PLAYER, PlayerEventPayload { session, event });
}

/// The progress session of player session `session`, while it is the active one.
fn progress_session(host: &PlayerHost, session: u64) -> Option<WatchProgressPlaybackSession> {
    lock(&host.progress)
        .as_ref()
        .filter(|(active, _)| *active == session)
        .map(|(_, progress)| progress.clone())
}

/// `pauseOverlayDescription = (activePauseDescription ?: activeStreamSubtitle).orEmpty()`
/// (`PlayerScreenRuntimeUi.kt:345`): the title's or episode's description, otherwise the stream's
/// subtitle line (`PlayerLaunch.streamSubtitle`, the session's `lastStreamSubtitle`). Like the
/// Kotlin elvis, only a missing description falls back, not an empty one (TST-13).
fn pause_overlay_description(progress: Option<&WatchProgressPlaybackSession>) -> String {
    progress
        .and_then(|progress| {
            progress
                .pause_description
                .clone()
                .or_else(|| progress.last_stream_subtitle.clone())
        })
        .unwrap_or_default()
}

fn scrobble_progress_percent(snapshot: &nuvio_core::PlayerPlaybackSnapshot) -> f32 {
    if snapshot.duration_ms <= 0 {
        return 0.0;
    }
    ((snapshot.reached_ms().max(0) as f64 / snapshot.duration_ms as f64) * 100.0).clamp(0.0, 100.0) as f32
}

/// Sends what the player reports about `progress`, in order, to the trackers that take it. A media
/// with no resolvable identity is never sent, nor is a playback without a duration.
fn send_scrobbles(
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    scrobbles: Vec<PlayerScrobble>,
) {
    if scrobbles.is_empty() || snapshot.duration_ms <= 0 {
        return;
    }
    let media = crate::mdblist_tracking::playback_reference(progress);
    if !media.has_resolvable_identity() {
        return;
    }
    let events = scrobbles
        .into_iter()
        .map(|scrobble| (scrobble.action, scrobble.event(media.clone())))
        .collect();
    crate::tracking_scrobble::scrobble(app, progress.profile_id, events);
}

/// `emitTrackingScrobbleStart`: placeholder clips are skipped.
fn emit_scrobble_start(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    if nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms) {
        return;
    }
    let has_identity = crate::mdblist_tracking::playback_reference(progress).has_resolvable_identity();
    let scrobble = lock(&host.scrobble).start(
        scrobble_progress_percent(snapshot),
        has_identity,
        nuvio_core::release_date::now_epoch_ms(),
    );
    send_scrobbles(app, progress, snapshot, scrobble.into_iter().collect());
}

/// `emitTrackingScrobblePause`, and `emitBackgroundStopScrobble` right behind it when the main
/// window is minimised (upstream's `Lifecycle.State.STARTED` check).
fn emit_scrobble_pause(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    if nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms) {
        return;
    }
    let percent = scrobble_progress_percent(snapshot);
    let content_end = host.content_end_percent(snapshot.duration_ms);
    let unreported_end = lock(&host.scrobble).can_stop_in_background(percent);
    let in_background = unreported_end && host.is_in_background(app);
    let mut scrobbles = lock(&host.scrobble);
    let mut sent: Vec<PlayerScrobble> = scrobbles.pause(percent, content_end).into_iter().collect();
    if in_background {
        sent.extend(scrobbles.stop(percent, content_end));
    }
    drop(scrobbles);
    send_scrobbles(app, progress, snapshot, sent);
}

/// `emitBackgroundStopScrobble` on `Lifecycle.Event.ON_STOP`: minimising the window over a playback
/// paused at or past the completion bar ends the viewing, which a pause alone never records.
fn emit_background_stop_scrobble(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    let percent = scrobble_progress_percent(snapshot);
    // The lock is released before the window is asked, which waits for the main thread.
    let unreported_end = lock(&host.scrobble).can_stop_in_background(percent);
    if unreported_end && host.is_in_background(app) {
        emit_stop_scrobble_for_current_progress(host, app, progress, snapshot);
    }
}

/// The stop of a playback, `at_end` when the engine reported the end of the file. A source that gave
/// nothing was no viewing, however far in it would have resumed (REV-05); placeholder clips are
/// skipped.
fn playback_stop(
    scrobbles: &mut PlayerScrobbles,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    at_end: bool,
    content_end: Option<f64>,
) -> Option<PlayerScrobble> {
    if !snapshot.has_played || nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms) {
        return None;
    }
    let percent = scrobble_progress_percent(snapshot);
    if at_end {
        let is_at_end = nuvio_trackers::completion::is_at_end(snapshot.position_ms, snapshot.duration_ms);
        scrobbles.ended(percent, is_at_end, content_end)
    } else {
        scrobbles.stop(percent, content_end)
    }
}

/// `emitStopScrobbleForCurrentProgress`: the stop when the player closed.
fn emit_stop_scrobble_for_current_progress(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    let content_end = host.content_end_percent(snapshot.duration_ms);
    let scrobble = playback_stop(&mut lock(&host.scrobble), snapshot, false, content_end);
    send_scrobbles(app, progress, snapshot, scrobble.into_iter().collect());
}

/// `emitCompletionScrobbleStop`: the engine reports the end of the file.
fn emit_completion_scrobble_stop(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    let content_end = host.content_end_percent(snapshot.duration_ms);
    let scrobble = playback_stop(&mut lock(&host.scrobble), snapshot, true, content_end);
    send_scrobbles(app, progress, snapshot, scrobble.into_iter().collect());
}

/// `emitAddonPlayerEvent`: gated by target and last action (`AddonPlayerEventState`);
/// placeholder clips send no addon event.
fn emit_addon_player_event(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    action: nuvio_addons::events::AddonPlayerAction,
) {
    if nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms) {
        return;
    }
    let events = lock(&host.addon_events).apply(action, &progress.content_type, &progress.video_id);
    for event in events {
        crate::addon_events::dispatch_player(
            app,
            &event.content_type,
            &event.video_id,
            event.action,
            snapshot.reached_ms(),
            snapshot.duration_ms,
        );
    }
}

/// `resendAddonPlayerStateAfterSeek`: sends the last addon player action again after a seek.
fn resend_addon_player_state_after_seek(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    let Some(action) = lock(&host.addon_events).last_action() else {
        return;
    };
    emit_addon_player_event(host, app, progress, snapshot, action);
}

/// `emitTrackingSeekScrobbleStart`: the start only the `STOP_AND_RESTART` providers get after a
/// seek (Trakt and MDBList; Simkl has no seek policy). Fired without waiting, as upstream
/// launches a coroutine.
fn emit_seek_scrobble_start(
    host: &PlayerHost,
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) {
    let Some((profile_id, event)) = seek_scrobble_event(host, progress, snapshot) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        crate::tracking_scrobble::scrobble_seek(&app, profile_id, TrackingScrobbleAction::Start, &event)
            .await;
    });
}

/// The profile and event of a seek scrobble at the position of `snapshot`.
fn seek_scrobble_event(
    host: &PlayerHost,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
) -> Option<(i32, TrackingScrobbleEvent)> {
    if snapshot.duration_ms <= 0
        || nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms)
    {
        return None;
    }
    let media = crate::mdblist_tracking::playback_reference(progress);
    if !media.has_resolvable_identity() {
        return None;
    }
    let scrobble = lock(&host.scrobble)
        .session_scrobble(TrackingScrobbleAction::Start, scrobble_progress_percent(snapshot));
    Some((progress.profile_id, scrobble.event(media)))
}

/// The chapters effect for a player opened without a progress session (the progress monitor
/// ticks it otherwise). Ends with the session.
fn monitor_chapters(app: AppHandle, session: u64, player: Arc<NativePlayer>) {
    loop {
        std::thread::sleep(PROGRESS_POLL_INTERVAL);
        let host = app.state::<PlayerHost>();
        if host.session.load(Ordering::SeqCst) != session || !host.is_active() {
            return;
        }
        host.sync_resize_mode_from_settings(&app, &player);
        host.sync_chapter_title_from_settings(&app);
        host.refresh_player_badges(&app, &player);
        host.maybe_remember_user_agent_host(&player);
        let snapshot = player.snapshot();
        let seek_applied_before = host.initial_seek_applied.load(Ordering::SeqCst);
        host.apply_initial_progress_fraction(&player, &snapshot);
        if seek_applied_before {
            host.maybe_apply_pending_server_audio(&app, &player, &snapshot);
        }
        host.chapters_tick(&app, session, &player, &snapshot);
    }
}

/// The playback effect of `PlayerScreenRuntimeEffects`: a flush (with push) when playback
/// ends or pauses, and the 60 s local tick while it plays. Ends with the session.
fn monitor_progress(app: AppHandle, session: u64, progress: WatchProgressPlaybackSession) {
    let mut previous_playing = false;
    let mut ended_flushed = false;
    let mut last_persist_ms = 0_i64;
    let mut discord_key: Option<String> = None;
    {
        let host = app.state::<PlayerHost>();
        if let Some(player) = host.current() {
            publish_discord_player(&app, &progress, &player.snapshot(), &mut discord_key);
        }
    }
    loop {
        std::thread::sleep(PROGRESS_POLL_INTERVAL);
        let host = app.state::<PlayerHost>();
        if progress_session(&host, session).is_none() {
            if host.session.load(Ordering::SeqCst) == session {
                crate::discord::clear_player(&app);
            }
            return;
        }
        let Some(player) = host.current() else {
            if host.session.load(Ordering::SeqCst) == session {
                crate::discord::clear_player(&app);
            }
            return;
        };
        let snapshot = player.snapshot();
        crate::servers_playback::on_playback_snapshot(
            progress.last_source_url.as_deref(),
            snapshot.reached_ms(),
            snapshot.is_playing(),
            snapshot.loading,
            snapshot.ended,
        );
        publish_discord_player(&app, &progress, &snapshot, &mut discord_key);
        host.tick_next_episode(&app, session, &snapshot);
        host.chapters_tick(&app, session, &player, &snapshot);
        host.sync_resize_mode_from_settings(&app, &player);
        host.sync_chapter_title_from_settings(&app);
        host.refresh_player_badges(&app, &player);
        let seek_applied_before = host.initial_seek_applied.load(Ordering::SeqCst);
        host.apply_initial_progress_fraction(&player, &snapshot);
        if seek_applied_before {
            host.maybe_apply_pending_server_audio(&app, &player, &snapshot);
        }
        host.update_pip_aspect(&app, &player);
        host.maybe_remember_user_agent_host(&player);
        if !snapshot.loading && !snapshot.ended {
            host.note_first_frame(session);
        }
        if snapshot.ended {
            if !ended_flushed {
                // TST-35: a source that stops before its first frame ends like a finished one.
                if let Some(missing) = host.missing_first_frame(session, &player) {
                    log::warn!(
                        "player session {session} reached the end before showing a video frame: {missing}"
                    );
                }
                let content_end = host.content_end_percent(snapshot.duration_ms);
                crate::watch_progress::record_playback(&app, &progress, &snapshot, true, content_end);
                emit_completion_scrobble_stop(&host, &app, &progress, &snapshot);
                emit_addon_player_event(
                    &host,
                    &app,
                    &progress,
                    &snapshot,
                    nuvio_addons::events::AddonPlayerAction::Stop,
                );
                lock(&host.scrobble).pending_seek_restart = false;
                ended_flushed = true;
            }
            previous_playing = false;
            continue;
        }
        ended_flushed = false;
        let playing = snapshot.is_playing();
        if previous_playing && !playing && !snapshot.loading {
            lock(&host.scrobble).pending_seek_restart = false;
            let content_end = host.content_end_percent(snapshot.duration_ms);
            crate::watch_progress::record_playback(&app, &progress, &snapshot, true, content_end);
            emit_scrobble_pause(&host, &app, &progress, &snapshot);
            emit_addon_player_event(
                &host,
                &app,
                &progress,
                &snapshot,
                nuvio_addons::events::AddonPlayerAction::Pause,
            );
        }
        if !playing && !snapshot.loading {
            emit_background_stop_scrobble(&host, &app, &progress, &snapshot);
        }
        if !previous_playing && playing {
            emit_addon_player_event(
                &host,
                &app,
                &progress,
                &snapshot,
                nuvio_addons::events::AddonPlayerAction::Start,
            );
        }
        let pending_seek_restart = playing && std::mem::take(&mut lock(&host.scrobble).pending_seek_restart);
        if pending_seek_restart {
            if lock(&host.scrobble).is_active() {
                emit_seek_scrobble_start(&host, &app, &progress, &snapshot);
            } else {
                emit_scrobble_start(&host, &app, &progress, &snapshot);
            }
        } else if !previous_playing && playing {
            emit_scrobble_start(&host, &app, &progress, &snapshot);
        }
        if !snapshot.loading {
            previous_playing = playing;
        }
        if playing {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as i64)
                .unwrap_or_default();
            if now - last_persist_ms >= PROGRESS_PERSIST_INTERVAL_MS {
                last_persist_ms = now;
                let content_end = host.content_end_percent(snapshot.duration_ms);
                crate::watch_progress::record_playback(&app, &progress, &snapshot, false, content_end);
            }
        }
    }
}

/// `PlayerScreenRuntime.RenderPlayerRuntimeUi`: publishes the player snapshot (one per metadata
/// or play/pause change; position/duration are sampled on that update).
fn publish_discord_player(
    app: &AppHandle,
    progress: &WatchProgressPlaybackSession,
    snapshot: &nuvio_core::PlayerPlaybackSnapshot,
    last_key: &mut Option<String>,
) {
    let playing = snapshot.is_playing();
    let key = format!(
        "{}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{}\u{1f}{}",
        progress.title,
        progress.season_number,
        progress.episode_number,
        progress.episode_title.as_deref().unwrap_or(""),
        progress.poster.as_deref().unwrap_or(""),
        playing
    );
    if last_key.as_deref() == Some(key.as_str()) {
        return;
    }
    *last_key = Some(key);
    let episode_label = match (progress.season_number, progress.episode_number) {
        (Some(season), Some(episode)) => {
            let base = format!("S{season}E{episode}");
            match progress.episode_title.as_deref() {
                Some(title) if !title.trim().is_empty() => Some(format!("{base} - {title}")),
                _ => Some(base),
            }
        }
        _ => None,
    };
    crate::discord::publish_player(
        app,
        PresenceSnapshot::Player {
            title: progress.title.clone(),
            episode_label,
            poster_url: progress.poster.clone(),
            is_playing: playing,
            position_ms: snapshot.position_ms,
            duration_ms: snapshot.duration_ms,
        },
    );
}

/// The snapshot once the last seek shows a frame; `None` when `read` gives nothing more or the
/// playback ended first. A dead link never shows one, and its target must not pass for watched (REV-05).
fn wait_for_seek(
    mut read: impl FnMut() -> Option<nuvio_core::PlayerPlaybackSnapshot>,
) -> Option<nuvio_core::PlayerPlaybackSnapshot> {
    loop {
        let snapshot = read()?;
        if snapshot.ended {
            // The end stores where the playback got to.
            return None;
        }
        if snapshot.unlanded_seek_from_ms.is_none() {
            return Some(snapshot);
        }
        std::thread::sleep(SEEK_LANDING_POLL);
    }
}

/// `scheduleProgressSyncAfterSeek`: stores and pushes the position 700 ms after the last seek, or once
/// it shows a frame when that takes longer, resends the addon player state and runs the seek scrobble
/// (stop awaited, then start or pending).
pub(crate) fn schedule_progress_sync_after_seek(app: &AppHandle, host: &PlayerHost) {
    let session = host.session.load(Ordering::SeqCst);
    if progress_session(host, session).is_none() {
        return;
    }
    // `shouldRestartScrobbleAfterSeek = shouldPlay || playbackSnapshot.isPlaying`; with libmpv
    // the play intent is the pause state (`!paused`) of the snapshot at scheduling time.
    let should_restart_after_seek = host
        .current()
        .map(|player| {
            let snapshot = player.snapshot();
            !snapshot.paused || snapshot.is_playing()
        })
        .unwrap_or(false);
    let generation = host.seek_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SEEK_PROGRESS_SYNC_DEBOUNCE);
        let host = app.state::<PlayerHost>();
        let latest = || {
            let is_last_seek = host.seek_generation.load(Ordering::SeqCst) == generation;
            progress_session(&host, session).filter(|_| is_last_seek)?;
            host.current().map(|player| player.snapshot())
        };
        let Some(snapshot) = wait_for_seek(latest) else {
            return;
        };
        let Some(progress) = progress_session(&host, session) else {
            return;
        };
        if nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms) {
            return;
        }
        let content_end = host.content_end_percent(snapshot.duration_ms);
        crate::watch_progress::record_playback(&app, &progress, &snapshot, true, content_end);
        resend_addon_player_state_after_seek(&host, &app, &progress, &snapshot);
        let percent = scrobble_progress_percent(&snapshot);
        let active = lock(&host.scrobble).is_active();
        if !should_update_tracking_scrobble_after_seek(active, percent) {
            return;
        }
        let Some((profile_id, stop)) = seek_scrobble_event(&host, &progress, &snapshot) else {
            return;
        };
        // `scrobbleSeek(STOP)` resolves before the restart is decided; the values are read after
        // the stop, as upstream reads its runtime state after the await.
        tauri::async_runtime::block_on(nuvio_trackers::progress::seek_scrobble(
            crate::tracking_scrobble::scrobble_seek(&app, profile_id, TrackingScrobbleAction::Stop, &stop),
            || {
                let player = host.current()?;
                let snapshot = player.snapshot();
                let should_play = !snapshot.paused && !snapshot.ended;
                if !should_restart_after_seek
                    || !should_play
                    || snapshot.ended
                    || nuvio_trackers::progress::is_short_placeholder_duration(snapshot.duration_ms)
                {
                    return None;
                }
                if snapshot.is_playing() {
                    lock(&host.scrobble).pending_seek_restart = false;
                    let app = app.clone();
                    // `stopEvent.copy(progressPercent = …)`.
                    let start = TrackingScrobbleEvent {
                        progress_percent: f64::from(scrobble_progress_percent(&snapshot)),
                        ..stop.clone()
                    };
                    Some(async move {
                        crate::tracking_scrobble::scrobble_seek(
                            &app,
                            profile_id,
                            TrackingScrobbleAction::Start,
                            &start,
                        )
                        .await;
                    })
                } else {
                    lock(&host.scrobble).pending_seek_restart = true;
                    None
                }
            },
        ));
    });
}

fn handle_control(app: &AppHandle, host: &PlayerHost, name: &str, value: f64) {
    // `handlePlayerControlsScrubChange` / `finishTimelineSeek`: a drag also ends when the party
    // refuses the seek below.
    match name {
        "scrubChange" => host.set_timeline_scrubbing(true),
        "scrubFinish" => host.set_timeline_scrubbing(false),
        _ => {}
    }
    if crate::party::handle_overlay_control(app, name, value) {
        return;
    }
    if crate::party::handle_player_control_block(app, name, value) {
        return;
    }
    if subtitles::control_cancels_alignment(name) {
        host.cancel_alignment();
    }
    if name.starts_with("subtitle")
        && !name.starts_with("subtitleAutoSync")
        && let Some(sender) = lock(&host.styling).as_ref()
    {
        let _ = sender.send(styling::Event::Control(name.into(), value as i32));
    }
    let chrome_changed = lock(&host.controls).apply_chrome_event(name);
    if chrome_changed {
        host.push_controls(false);
    }
    let close_app = app.clone();
    match name {
        "parentalGuideComplete" => {
            host.complete_parental_guide();
            return;
        }
        "backToEpisodes" => {
            host.back_to_episodes(app);
            return;
        }
        events::BACK => {
            std::thread::spawn(move || {
                close_app.state::<PlayerHost>().close(&close_app, "back");
            });
            return;
        }
        events::TOGGLE_FULLSCREEN => {
            // `NativePlayerController.kt:680-688`: F, F11, the fullscreen button and native
            // double click restore from PiP instead of fullscreening the main window.
            if host.is_in_pip() {
                host.toggle_pip(app);
                return;
            }
            host.toggle_fullscreen(app, value >= 1.0);
            return;
        }
        _ => {}
    }
    let Some(player) = host.current() else { return };
    match name {
        "volumeChange" => host.set_volume_level(app, &player, value, true),
        "volumeChangeTemporary" => host.set_volume_level(app, &player, value, false),
        "keyboardVolumeUp" | "keyboardVolumeDown" => {
            let delta = if name == "keyboardVolumeUp" {
                KEYBOARD_VOLUME_STEP
            } else {
                -KEYBOARD_VOLUME_STEP
            };
            host.adjust_volume_level(app, &player, delta);
        }
        "setPlaybackSpeed" => host.set_speed(&player, value as f32),
        "speed" => host.cycle_speed(&player),
        "resize" => host.cycle_resize_mode(app, &player),
        "scrubFinish" => {
            let from_ms = player.snapshot().position_ms;
            let target_ms = value.round() as i64;
            host.record_manual_skip_seek(from_ms, target_ms);
            player.seek_to(target_ms);
            schedule_progress_sync_after_seek(app, host);
        }
        "seekBack" | "keyboardSeekBack" => {
            let snapshot = player.snapshot();
            host.seek_by_with_pending(&snapshot, -SEEK_STEP_MS);
            player.seek_by(-SEEK_STEP_MS);
            schedule_progress_sync_after_seek(app, host);
        }
        "seekForward" | "keyboardSeekForward" => {
            let snapshot = player.snapshot();
            host.seek_by_with_pending(&snapshot, SEEK_STEP_MS);
            player.seek_by(SEEK_STEP_MS);
            schedule_progress_sync_after_seek(app, host);
        }
        "toggle" | "keyboardToggle" => {
            let snapshot = player.snapshot();
            if snapshot.ended {
                player.seek_to(0);
                player.set_paused(false);
            } else {
                player.set_paused(!snapshot.paused);
            }
        }
        "selectAudioTrack" => {
            let progress = progress_session(host, host.session.load(Ordering::SeqCst));
            let url = progress.as_ref().and_then(|p| p.last_source_url.clone());
            let server_tracks = url
                .as_deref()
                .map(|url| crate::servers_playback::audio_tracks(Some(url)))
                .unwrap_or_default();
            if !server_tracks.is_empty() {
                let index = value.round() as i32;
                if let Some(track) = server_tracks.iter().find(|track| track.index == index)
                    && !track.selected
                {
                    if let Some(progress) = progress.as_ref() {
                        host.mark_server_audio_explicit(progress);
                    }
                    host.persist_audio_selection(app, Some(&server_tracks::to_mpv_track(track)));
                    if let Some(url) = url.as_deref() {
                        host.restart_server_stream(app, url, server_tracks::ServerTrackKind::Audio(index));
                    }
                }
                return;
            }
            let tracks = player.snapshot().audio_tracks;
            match audio_track_id_for_value(&tracks, value.round() as i32) {
                Some(id) => {
                    player.select_audio_track(id);
                    let id_str = id.to_string();
                    let selected = tracks.iter().find(|track| track.id == id_str);
                    host.persist_audio_selection(app, selected);
                }
                None if value < 0.0 => {
                    player.select_audio_track(-1);
                    host.persist_audio_selection(app, None);
                }
                None => {}
            }
        }
        "subtitleAutoSyncCapture" => host.capture_lines(app, Some(player.snapshot().position_ms.max(0))),
        "subtitleAutoSyncReload" => host.capture_lines(app, None),
        "subtitleAutoSyncCue" if value >= 0.0 => host.apply_line(value as usize),
        "selectAddonSubtitle" if value >= 0.0 => {
            let progress = progress_session(host, host.session.load(Ordering::SeqCst));
            let url = progress.as_ref().and_then(|p| p.last_source_url.clone());
            let burn_in = url
                .as_deref()
                .is_some_and(|url| host.has_burned_in_server_subtitle(Some(url)));
            host.select_addon(app, value.round() as usize);
            if burn_in && let Some(url) = url.as_deref() {
                host.restart_server_stream(app, url, server_tracks::ServerTrackKind::Subtitle(None));
            }
        }
        "selectBuiltInSubtitleTrack" => {
            let progress = progress_session(host, host.session.load(Ordering::SeqCst));
            let url = progress.as_ref().and_then(|p| p.last_source_url.clone());
            let server_tracks = url
                .as_deref()
                .map(|url| crate::servers_playback::burn_in_subtitles(Some(url)))
                .unwrap_or_default();
            if !server_tracks.is_empty() {
                let index = value.round() as i32;
                let session = host.session.load(Ordering::SeqCst);
                if index >= 0 {
                    if let Some(track) = server_tracks.iter().find(|track| track.index == index)
                        && !track.selected
                    {
                        host.clear_subtitles_for_server_track(&player, session);
                        if let Some(url) = url.as_deref() {
                            host.restart_server_stream(
                                app,
                                url,
                                server_tracks::ServerTrackKind::Subtitle(Some(index)),
                            );
                        }
                    }
                } else {
                    host.clear_subtitles_for_server_track(&player, session);
                    if server_tracks.iter().any(|track| track.selected)
                        && let Some(url) = url.as_deref()
                    {
                        host.restart_server_stream(app, url, server_tracks::ServerTrackKind::Subtitle(None));
                    }
                }
                return;
            }
            host.select_builtin(app, &player, value.round() as i32);
        }
        "selectSubtitleTrack" => host.mark_native_subtitle_selected(app, &player, value.round() as i32),
        "streamInfo" => host.refresh_stream_info(&player),
        "skipInterval" => host.handle_skip_interval(app, &player),
        "selectChapter" if value >= 0.0 => host.select_chapter(app, &player, value.round() as usize),
        "submitIntroSegment" | "submitIntroStart" | "submitIntroEnd" | "submitIntroCommit" => {
            host.handle_submit_intro(app, name, value)
        }
        "external" => host.open_in_external_player(app),
        "sources" => host.load_sources(app, false),
        "episodes" => host.load_episodes(app, None),
        "selectEpisode" if value >= 0.0 => host.select_episode(app, value.round() as usize, false),
        "selectEpisodeStream" if value >= 0.0 => host.select_episode_stream(app, value.round() as usize),
        "reloadEpisodeStreams" => host.reload_episode_streams(app),
        "reloadSources" => host.load_sources(app, true),
        "selectSource" if value >= 0.0 => host.select_source(app, value.round() as usize),
        "playNextEpisode" => host.handle_play_next_episode(app),
        "dismissNextEpisode" => host.handle_dismiss_next_episode(app),
        "enableP2pForPlayerControls" => host.enable_p2p_for_player_controls(app),
        "cancelP2pForPlayerControls" => host.cancel_p2p_for_player_controls(),
        "exitStillWatching" => host.exit_still_watching(app),
        "subtitleVisibility" => player.set_subtitle_visible(value >= 0.5),
        "pictureInPicture" | "pip" => host.toggle_pip(app),
        _ => {}
    }
}

/// `BingeGroupCacheRepository.save` each time the playing stream changes
/// (`PlayerScreenRuntimeEffects.kt:117-122`): first open, next episode, source switch, fallback and
/// link refresh. The info hash is the stream's own `infoHash` (`currentStreamInfoHash`), also for
/// HTTP and Debrid-resolved streams.
pub(crate) fn remember_binge_group(api: &crate::api::ApiState, request: &PlayerOpenRequest) {
    let Some(progress) = request.progress.as_ref() else {
        return;
    };
    let Some(binge_group) = request.behavior_hints.binge_group.as_deref() else {
        return;
    };
    if progress.parent_meta_id.trim().is_empty() {
        return;
    }
    crate::stream_auto_play::save_binge_group(
        api,
        &progress.parent_meta_id,
        binge_group,
        request.behavior_hints.filename.as_deref(),
        request
            .stream
            .as_ref()
            .and_then(|stream| stream.info_hash.as_deref()),
    );
}

fn request_lavf_options(request: &PlayerOpenRequest) -> Option<String> {
    let clear_keys = request.behavior_hints.clear_keys.as_deref().or_else(|| {
        request
            .stream
            .as_ref()
            .and_then(|stream| stream.behavior_hints.clear_keys.as_deref())
    });
    clear_keys
        .filter(|value| !value.trim().is_empty())
        .map(nuvio_player::mpv_session::clear_key_lavf_options)
}

/// `currentPartyMedia().source` (`PlayerScreenRuntimeParty.kt:199-206`): the hash and file index
/// only of a P2P source (`activeTorrentInfoHash`/`activeTorrentFileIdx`), the opened stream's
/// filename before the torrent's (`activeSourceFilename ?: activeTorrentFilename`) and no
/// `videoSize` (media servers audit MSP-07).
fn party_media_source(
    opened_hints: Option<&nuvio_core::streams::StreamBehaviorHints>,
    stream: Option<&nuvio_core::streams::StreamItem>,
    torrent: Option<&nuvio_engines::p2p::P2pStreamRequest>,
    provider_addon_id: Option<String>,
    last_stream_title: Option<String>,
) -> nuvio_party::PartySource {
    nuvio_party::PartySource {
        info_hash: torrent.map(|torrent| torrent.info_hash.clone()),
        file_idx: torrent
            .and_then(|torrent| torrent.file_idx)
            .map(|index| index as i32),
        filename: opened_hints
            .and_then(|hints| hints.filename.clone())
            .or_else(|| stream.and_then(|stream| stream.behavior_hints.filename.clone()))
            .or_else(|| torrent.and_then(|torrent| torrent.filename.clone())),
        video_size: None,
        binge_group: opened_hints
            .and_then(|hints| hints.binge_group.clone())
            .or_else(|| stream.and_then(|stream| stream.behavior_hints.binge_group.clone())),
        addon_id: provider_addon_id.or_else(|| stream.map(|stream| stream.addon_id.clone())),
        name: last_stream_title.or_else(|| stream.and_then(|stream| stream.name.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::MpvTrack;

    /// REV-05: what follows a seek waits for its frame, however long the link takes, and never comes
    /// for one that shows none.
    #[test]
    fn a_seek_is_stored_once_it_shows_a_frame() {
        let sought = |unlanded_seek_from_ms, ended| nuvio_core::PlayerPlaybackSnapshot {
            position_ms: 142_000,
            duration_ms: 150_000,
            ended,
            has_played: true,
            unlanded_seek_from_ms,
            ..Default::default()
        };
        let (waiting, landed) = (sought(Some(10_400), false), sought(None, false));
        let after = |reads: &[&nuvio_core::PlayerPlaybackSnapshot]| {
            let mut reads = reads.iter();
            wait_for_seek(|| reads.next().map(|snapshot| (*snapshot).clone()))
        };
        assert_eq!(after(&[&landed]), Some(landed.clone()));
        assert_eq!(after(&[&waiting, &waiting, &landed]), Some(landed));
        // Closed, or sent elsewhere, while it waits; or the link gives up.
        assert_eq!(after(&[&waiting, &waiting]), None);
        assert_eq!(after(&[&waiting, &sought(None, true)]), None);
    }

    /// REV-05: only what played counts. A seek onto a dead link stops where it left; a resume whose
    /// source gave nothing sends no stop at all, at its end or when the player closes.
    #[test]
    fn a_stop_reports_what_was_played() {
        const DURATION: i64 = 600_000;
        let ended_at = |position_ms, has_played| nuvio_core::PlayerPlaybackSnapshot {
            position_ms,
            duration_ms: DURATION,
            ended: true,
            has_played,
            ..Default::default()
        };
        let started = || {
            let mut scrobbles = PlayerScrobbles::new(1);
            scrobbles.start(20.0, true, 1).unwrap();
            scrobbles
        };
        let percent = |scrobble: Option<PlayerScrobble>| scrobble.map(|scrobble| scrobble.progress_percent);

        // Played to 2:00, then skipped ahead: the snapshot stays there (`reached_position_ms`).
        let mut dead_link = started();
        assert_eq!(
            percent(playback_stop(
                &mut dead_link,
                &ended_at(120_000, true),
                true,
                None
            )),
            Some(20.0)
        );
        assert_eq!(
            percent(playback_stop(
                &mut dead_link,
                &ended_at(120_000, true),
                false,
                None
            )),
            None,
            "closing the player adds nothing"
        );
        // Closed while the seek still waits for the link: not where it wanted to go.
        let waiting = nuvio_core::PlayerPlaybackSnapshot {
            ended: false,
            unlanded_seek_from_ms: Some(120_000),
            ..ended_at(570_000, true)
        };
        assert_eq!(
            percent(playback_stop(&mut started(), &waiting, false, None)),
            Some(20.0)
        );
        let end = ended_at(DURATION, true);
        assert_eq!(
            percent(playback_stop(&mut started(), &end, true, None)),
            Some(100.0)
        );
        for at_end in [true, false] {
            for resumed_at in [300_000, 540_000, DURATION] {
                let nothing = ended_at(resumed_at, false);
                assert_eq!(
                    playback_stop(&mut PlayerScrobbles::new(1), &nothing, at_end, None),
                    None
                );
            }
        }
    }

    /// TST-13: `(activePauseDescription ?: activeStreamSubtitle).orEmpty()`.
    #[test]
    fn pause_overlay_description_falls_back_to_the_stream_subtitle_only_when_missing() {
        let session = |description: Option<&str>, subtitle: Option<&str>| WatchProgressPlaybackSession {
            pause_description: description.map(str::to_owned),
            last_stream_subtitle: subtitle.map(str::to_owned),
            ..Default::default()
        };
        assert_eq!(
            pause_overlay_description(Some(&session(Some("Plot"), Some("1080p WEB")))),
            "Plot"
        );
        assert_eq!(
            pause_overlay_description(Some(&session(None, Some("1080p WEB")))),
            "1080p WEB"
        );
        assert_eq!(
            pause_overlay_description(Some(&session(Some(""), Some("1080p WEB")))),
            ""
        );
        assert_eq!(pause_overlay_description(Some(&session(None, None))), "");
        assert_eq!(pause_overlay_description(None), "");
    }

    /// Media servers audit MSP-07: the party media source carries what upstream sends, nothing more.
    #[test]
    fn party_media_source_keeps_torrent_fields_for_p2p_only_and_no_video_size() {
        let mut stream = nuvio_core::streams::StreamItem {
            addon_id: "addon.fixture".into(),
            name: Some("1080p".into()),
            info_hash: Some("0123456789abcdef0123456789abcdef01234567".into()),
            file_idx: Some(2),
            ..Default::default()
        };
        stream.behavior_hints.filename = Some("movie.mkv".into());
        stream.behavior_hints.video_size = Some(1_000);
        stream.behavior_hints.binge_group = Some("group".into());
        let direct = party_media_source(Some(&stream.behavior_hints), Some(&stream), None, None, None);
        assert_eq!(direct.info_hash, None);
        assert_eq!(direct.file_idx, None);
        assert_eq!(direct.video_size, None);
        assert_eq!(direct.filename.as_deref(), Some("movie.mkv"));
        assert_eq!(direct.binge_group.as_deref(), Some("group"));
        assert_eq!(direct.addon_id.as_deref(), Some("addon.fixture"));
        assert_eq!(direct.name.as_deref(), Some("1080p"));

        let torrent = nuvio_engines::p2p::P2pStreamRequest {
            info_hash: "0123456789abcdef0123456789abcdef01234567".into(),
            file_idx: Some(2),
            filename: Some("torrent.mkv".into()),
            trackers: Vec::new(),
        };
        let p2p = party_media_source(
            None,
            None,
            Some(&torrent),
            Some("provider".into()),
            Some("Title".into()),
        );
        assert_eq!(p2p.info_hash.as_deref(), Some(torrent.info_hash.as_str()));
        assert_eq!(p2p.file_idx, Some(2));
        assert_eq!(p2p.filename.as_deref(), Some("torrent.mkv"));
        assert_eq!(p2p.video_size, None);
        assert_eq!(p2p.addon_id.as_deref(), Some("provider"));
        assert_eq!(p2p.name.as_deref(), Some("Title"));
    }

    #[test]
    fn sources_are_normalized() {
        assert_eq!(
            normalize_source(" https://example.invalid/a.mkv ").unwrap(),
            "https://example.invalid/a.mkv"
        );
        assert!(normalize_source("").is_err());
        assert!(normalize_source("Z:/definitely/missing.mkv").is_err());
        let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/Cargo.toml";
        assert_eq!(normalize_source(&format!("\"{manifest}\"")).unwrap(), manifest);
        if cfg!(windows) {
            assert_eq!(
                normalize_source("file:///C:/Videos/My%20Movie.mkv").unwrap(),
                r"C:\Videos\My Movie.mkv"
            );
        }
    }

    /// SEC-05: network shares and other mpv protocols fail with the existing open error before
    /// `is_file` (which would open an SMB connection for a UNC path).
    #[test]
    fn normalize_source_refuses_network_shares_and_other_schemes() {
        for source in [
            r"\\attacker.example\share\movie.mkv",
            "//attacker.example/share/movie.mkv",
            "file://attacker.example/share/movie.mkv",
            "file://///attacker.example/share/movie.mkv",
            "file:///%5C%5Cattacker.example/share/movie.mkv",
            "smb://attacker.example/share/movie.mkv",
            "edl://%20%https://a.example/x.mkv",
            "ytdl://https://www.youtube.com/watch?v=abc",
            "rtmp://live.example.com/app/stream",
            "rtsp://camera.local/stream",
            "ftp://files.example.com/movie.mkv",
            "movie.mkv",
        ] {
            assert_eq!(
                normalize_source(source).unwrap_err(),
                "enter a local file path or an http(s) URL",
                "{source}"
            );
        }
    }

    /// Fix review RSEC-01: with the app data directory on a file server (folder redirection), a
    /// download there opens as its UNC path; other shares, the root's siblings and `..` escapes
    /// still fail before any file check. The file check is a fake: no network path is touched.
    #[test]
    fn normalize_source_opens_downloads_in_a_redirected_app_data_directory() {
        let roots = vec![r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs".to_owned()];
        let checked = std::sync::Mutex::new(Vec::new());
        let is_file = |path: &std::path::Path| {
            checked.lock().unwrap().push(path.display().to_string());
            true
        };
        let download = r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs\downloads\Movie (2024).mkv";
        for source in [
            "file://fileserver/profiles$/someone/AppData/Roaming/Nuvio-rs/downloads/Movie%20(2024).mkv",
            download,
        ] {
            assert_eq!(
                normalize_source_in(source, &roots, is_file).unwrap(),
                download,
                "{source}"
            );
        }
        assert_eq!(
            normalize_source_in(download, &roots, |_| false).unwrap_err(),
            format!("file not found: {download}")
        );
        checked.lock().unwrap().clear();
        for source in [
            r"\\attacker.example\profiles$\someone\AppData\Roaming\Nuvio-rs\x.mkv",
            r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs-other\x.mkv",
            r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs\..\..\x.mkv",
            "file://fileserver/profiles$/someone/AppData/Roaming/x.mkv",
        ] {
            assert_eq!(
                normalize_source_in(source, &roots, is_file).unwrap_err(),
                "enter a local file path or an http(s) URL",
                "{source}"
            );
        }
        assert!(
            checked.lock().unwrap().is_empty(),
            "a refused source reached the file check"
        );
        // Without a trusted root (the usual local AppData) nothing on a share opens.
        assert!(normalize_source_in(download, &[], is_file).is_err());
    }

    #[test]
    fn track_indexes_resolve_to_mpv_ids() {
        let tracks = vec![
            MpvTrack {
                index: 0,
                id: "3".into(),
                ..MpvTrack::default()
            },
            MpvTrack {
                index: 1,
                id: "5".into(),
                ..MpvTrack::default()
            },
        ];
        assert_eq!(track_id_for_index(&tracks, 1), Some(5));
        assert_eq!(track_id_for_index(&tracks, 0), Some(3));
        assert_eq!(track_id_for_index(&tracks, 7), None);
        assert_eq!(track_id_for_index(&tracks, -1), None);
    }

    #[test]
    fn audio_selections_match_mpv_ids_before_indexes() {
        let tracks = vec![
            MpvTrack {
                index: 0,
                id: "1".into(),
                ..MpvTrack::default()
            },
            MpvTrack {
                index: 1,
                id: "2".into(),
                ..MpvTrack::default()
            },
        ];
        // `controls.js` sends ids: id 1 must stay on the first track, not index 1.
        assert_eq!(audio_track_id_for_value(&tracks, 1), Some(1));
        assert_eq!(audio_track_id_for_value(&tracks, 2), Some(2));
        // Unknown ids fall back to the logical index, as in NuvioDesktop.
        assert_eq!(audio_track_id_for_value(&tracks, 0), Some(1));
        assert_eq!(audio_track_id_for_value(&tracks, 9), None);
        assert_eq!(audio_track_id_for_value(&tracks, -1), None);
    }

    #[test]
    fn open_request_deserializes_from_ui_payload() {
        let request: PlayerOpenRequest = serde_json::from_str(
            r#"{"source":"C:/a.mkv","decoderPriority":"hardwareOnly","rtxSuperResolution":true,"headers":[["User-Agent","x"]]}"#,
        )
        .unwrap();
        assert_eq!(request.decoder_priority, DecoderPriority::HardwareOnly);
        assert!(request.rtx_super_resolution);
        assert!(!request.rtx_hdr);
        assert_eq!(request.headers, vec![("User-Agent".to_string(), "x".to_string())]);
    }

    #[test]
    fn clear_key_request_builds_lavf_options_from_hints_or_stream() {
        let kid = "00112233445566778899aabbccddeeff";
        let key = "ffeeddccbbaa99887766554433221100";
        let expected = nuvio_player::mpv_session::clear_key_lavf_options(&format!("{kid}:{key}"));
        let request: PlayerOpenRequest = serde_json::from_str(&format!(
            r#"{{"source":"C:/a.mkv","behaviorHints":{{"notWebReady":false,"clearKeys":"{kid}:{key}"}}}}"#
        ))
        .unwrap();
        assert_eq!(request_lavf_options(&request), Some(expected.clone()));
        let from_stream: PlayerOpenRequest = serde_json::from_str(&format!(
            r#"{{"source":"C:/a.mkv","stream":{{"behaviorHints":{{"notWebReady":false,"clearKeys":"{kid}:{key}"}}}}}}"#
        ))
        .unwrap();
        assert_eq!(request_lavf_options(&from_stream), Some(expected));
        let clear: PlayerOpenRequest = serde_json::from_str(r#"{"source":"C:/a.mkv"}"#).unwrap();
        assert_eq!(request_lavf_options(&clear), None);
    }

    /// TST-21: `handle_control` clears `show_parental_guide` on `"parentalGuideComplete"`
    /// (`PlayerScreenRuntimeUi.kt:1370-1371`), and PiP enter/exit route through the helper methods
    /// that keep `show_parental_guide` off across the round trip.
    #[test]
    fn parental_guide_complete_and_pip_wiring() {
        let source = include_str!("player_host.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(prod.contains(r#""parentalGuideComplete" => {"#));
        assert!(prod.contains("host.complete_parental_guide();"));
        assert!(prod.contains("lock(&host.controls).enter_pip();"));
        assert!(prod.contains("lock(&host.controls).exit_pip();"));
        assert!(prod.contains("lock(&host.controls).apply_parental_guide_loaded(values, true);"));
    }

    /// TST-24: entering PiP minimises the main window on Linux, and each way out brings it back
    /// before the PiP window closes (native Wayland grants the activation only while the app
    /// has the focus).
    #[test]
    fn pip_minimises_the_main_window_and_restores_it_before_closing_the_pip() {
        let source = include_str!("player_host.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(prod.contains("match nuvio_platform::set_minimized(main_hwnd, true) {"));
        assert!(prod.contains("nuvio_platform::set_minimized(self.main_hwnd(), false)"));
        let mut paths = 0;
        let mut rest = prod;
        while let Some(at) = rest.find("restore_main_after_pip();") {
            let after = &rest[at..];
            if let Some(close) = after.find("pip.close();") {
                let window = &after[..close];
                if window.len() < 400 {
                    paths += 1;
                }
            }
            rest = &rest[at + 1..];
        }
        assert!(paths >= 3, "restore before close on {paths} paths");
        let exit = &prod[prod.find("fn exit_pip_with").expect("exit_pip_with")..];
        let restore = exit
            .find("host.restore_main_after_pip();")
            .expect("restore in exit_pip_with");
        let close = exit.find("pip.close();").expect("close in exit_pip_with");
        assert!(
            restore < close,
            "exit_pip_with closes the PiP before restoring the main window"
        );
    }
}
