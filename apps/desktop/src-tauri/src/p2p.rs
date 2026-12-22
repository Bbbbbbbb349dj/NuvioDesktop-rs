//! P2P streaming: settings (`P2pSettingsRepository` + `P2pSettingsStorage.desktop.kt`) and the
//! engine lifecycle of `P2pStreamingEngine.desktop.kt` (`startStream`, `stopStream`,
//! `clearCache`, stats polling and engine events).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nuvio_engines::p2p::{
    DEFAULT_P2P_TRACKERS, EngineApi, EngineEvent, EngineEventType, EngineSetup, P2pCacheClearResult,
    P2pCacheSize, P2pCacheState, P2pEngineHandle, P2pError, P2pSettings, P2pStreamMode, P2pStreamRequest,
    P2pStreamingState, P2pTorrentProfile, build_p2p_magnet_uri, canonical_p2p_info_hash,
    desktop_p2p_memory_storage_capacity_bytes,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::api::ApiState;
use crate::auth::ActiveApi;
use crate::natives::NativeLocator;

pub const EVENT_P2P_STATE: &str = "p2p-state-changed";

/// `P2pSettingsStorage.desktop.kt` keys (`torrent_settings` store, profile scoped).
const KEY_P2P_ENABLED: &str = "p2p_enabled";
const KEY_ENABLE_UPLOAD: &str = "enable_upload";
const KEY_HIDE_STATS: &str = "hide_torrent_stats";
const KEY_TORRENT_PROFILE: &str = "torrent_profile";
const KEY_CACHE_SIZE: &str = "cache_size";
/// `SAMPLE_INTERVAL_MS` / `STATS_INTERVAL_MS`.
const P2P_METADATA_TIMEOUT: Duration = Duration::from_secs(60);
const SAMPLE_INTERVAL: Duration = Duration::from_millis(1_000);
const STATS_INTERVAL: Duration = Duration::from_millis(250);
/// `localizedP2pUnknownTorrentError` (`LocalizedUiText.kt:177-178`), a `ui_text` marker resolved by
/// the player HUD from `p2p_error_unknown` (`stream_info_labels`).
pub fn unknown_torrent_error() -> String {
    nuvio_core::ui_text::marker("p2p_error_unknown")
}
/// The optional engine library is missing or incompatible. Linux packages do not ship it: debug
/// builds read `NUVIO_ENGINE_PATH`, release builds only look in the app's own folders (RSEC-03).
const ENGINE_UNAVAILABLE: &str = if !cfg!(target_os = "linux") {
    "The torrent engine library could not be loaded"
} else if nuvio_player::mpv_ffi::READS_PATH_OVERRIDES {
    "Set NUVIO_ENGINE_PATH to the absolute path of libnuvio_engine.so (API v3) and restart."
} else {
    "Install libnuvio_engine.so (API v3) in the app's binaries folder and restart."
};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `EngineConfigurationKey`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EngineConfigKey {
    upload_enabled: bool,
    torrent_profile: P2pTorrentProfile,
    cache_size: P2pCacheSize,
}

impl From<&P2pSettings> for EngineConfigKey {
    fn from(s: &P2pSettings) -> Self {
        Self {
            upload_enabled: s.enable_upload,
            torrent_profile: s.torrent_profile,
            cache_size: s.cache_size,
        }
    }
}

struct P2pInner {
    api: Option<Arc<EngineApi>>,
    engine: Option<Arc<P2pEngineHandle>>,
    config_key: Option<EngineConfigKey>,
    current_torrent_id: Option<String>,
    current_stream_id: Option<String>,
    known_torrent_ids: HashSet<String>,
    download_stream_ids: HashSet<String>,
    state: P2pStreamingState,
    cache_state: P2pCacheState,
}

impl Default for P2pInner {
    fn default() -> Self {
        Self {
            api: None,
            engine: None,
            config_key: None,
            current_torrent_id: None,
            current_stream_id: None,
            known_torrent_ids: HashSet::new(),
            download_stream_ids: HashSet::new(),
            state: P2pStreamingState::Idle,
            cache_state: P2pCacheState::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct P2pDownloadStream {
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct P2pDownloadStreamStats {
    pub connected_peers: u32,
    pub connected_seeds: u32,
    pub download_rate_bytes_per_second: u64,
}

pub struct P2pShell {
    locator: NativeLocator,
    /// `DesktopStorage.rootDir`.
    root_dir: PathBuf,
    /// `DesktopStorage.cacheDir`.
    cache_root: PathBuf,
    inner: Mutex<P2pInner>,
    /// `streamGeneration`.
    generation: AtomicU64,
    /// `startMutex`.
    start_mutex: tokio::sync::Mutex<()>,
}

impl P2pShell {
    pub fn new(locator: NativeLocator, root_dir: PathBuf, cache_root: PathBuf) -> Self {
        Self {
            locator,
            root_dir,
            cache_root,
            inner: Mutex::new(P2pInner::default()),
            generation: AtomicU64::new(0),
            start_mutex: tokio::sync::Mutex::new(()),
        }
    }

    /// Whether the torrent engine can be offered. `enabled` is the profile's P2P setting.
    pub(crate) fn engine_available(&self, enabled: bool) -> bool {
        // Never load a third-party library just to advertise a feature that is off.
        // Once opted in, verify the optional Linux ELF/ABI before offering a stream.
        if cfg!(target_os = "linux") && enabled {
            self.ensure_api().is_ok()
        } else {
            self.locator.locate_engine().is_some()
        }
    }

    pub fn state(&self) -> P2pStreamingState {
        lock(&self.inner).state.clone()
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    /// `shutdown`: stop the stream and close the engine.
    pub fn shutdown(&self) {
        let (engine, stream_id) = self.detach_active_stream();
        if let (Some(engine), Some(stream_id)) = (engine.as_ref(), stream_id) {
            let _ = engine.stop_stream(&stream_id);
        }
        let engine = {
            let mut guard = lock(&self.inner);
            guard.config_key = None;
            guard.known_torrent_ids.clear();
            guard.engine.take()
        };
        if let Some(engine) = engine {
            engine.shutdown();
        }
    }

    /// `detachActiveStream`: a new generation, back to Idle; returns what must be stopped.
    fn detach_active_stream(&self) -> (Option<Arc<P2pEngineHandle>>, Option<String>) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let mut guard = lock(&self.inner);
        guard.current_torrent_id = None;
        guard.state = P2pStreamingState::Idle;
        (guard.engine.clone(), guard.current_stream_id.take())
    }

    /// `detachGenerationIfCurrent`.
    fn detach_generation_if_current(
        &self,
        generation: u64,
        terminal: P2pStreamingState,
    ) -> Option<(Option<Arc<P2pEngineHandle>>, Option<String>)> {
        let mut guard = lock(&self.inner);
        if self
            .generation
            .compare_exchange(generation, generation + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return None;
        }
        guard.current_torrent_id = None;
        guard.state = terminal;
        Some((guard.engine.clone(), guard.current_stream_id.take()))
    }

    fn ensure_api(&self) -> Result<Arc<EngineApi>, String> {
        let mut guard = lock(&self.inner);
        if let Some(api) = guard.api.as_ref() {
            return Ok(api.clone());
        }
        let located = self
            .locator
            .locate_engine()
            .ok_or_else(|| ENGINE_UNAVAILABLE.to_string())?;
        let api = EngineApi::load(Path::new(&located.path)).map_err(|error| {
            log::warn!("Nuvio Engine unavailable: {error}");
            ENGINE_UNAVAILABLE.to_string()
        })?;
        guard.api = Some(api.clone());
        Ok(api)
    }

    /// `ensureEngine`: reuse the engine while its configuration matches; otherwise close it and
    /// create one in `nuvio-engine/state` (data root) and `nuvio-engine` (cache root).
    fn ensure_engine(&self, app: &AppHandle, settings: &P2pSettings) -> Result<Arc<P2pEngineHandle>, String> {
        // Clearing the cache also creates a native session. Never start one on
        // Linux unless the active profile has explicitly opted in to P2P.
        if cfg!(target_os = "linux") && !settings.p2p_enabled {
            return Err("P2P is disabled".into());
        }
        let desired = EngineConfigKey::from(settings);
        let previous = {
            let mut guard = lock(&self.inner);
            if let Some(engine) = guard.engine.as_ref()
                && guard.config_key.as_ref() == Some(&desired)
            {
                return Ok(engine.clone());
            }
            guard.config_key = None;
            guard.known_torrent_ids.clear();
            guard.engine.take()
        };
        if let Some(previous) = previous {
            previous.shutdown();
        }
        // Missing or incompatible optional runtimes must not trigger cache migration.
        let api = self.ensure_api()?;
        self.remove_legacy_torrserver_data();
        let state_directory = self.root_dir.join("nuvio-engine").join("state");
        let cache_directory = self.cache_root.join("nuvio-engine");
        std::fs::create_dir_all(&state_directory)
            .map_err(|_| "Could not create the Nuvio Engine state directory".to_string())?;
        std::fs::create_dir_all(&cache_directory)
            .map_err(|_| "Could not create the Nuvio Engine cache directory".to_string())?;
        migrate_nested_payload_directory(&cache_directory);
        let created = Arc::new(
            P2pEngineHandle::create(
                api.clone(),
                EngineSetup {
                    state_directory: &state_directory,
                    cache_directory: &cache_directory,
                    settings,
                    memory_storage_capacity_bytes: desktop_p2p_memory_storage_capacity_bytes(
                        nuvio_platform::total_physical_memory_bytes(),
                    ),
                },
            )
            .map_err(|e| e.to_string())?,
        );
        log::info!("Using Nuvio Engine {}", api.version());
        {
            let mut guard = lock(&self.inner);
            guard.engine = Some(created.clone());
            guard.config_key = Some(desired);
        }
        self.observe_engine_events(app, &created);
        Ok(created)
    }

    /// `removeLegacyTorrServerData`.
    fn remove_legacy_torrserver_data(&self) {
        let legacy = self.root_dir.join("torrserver");
        if legacy.exists() {
            let _ = std::fs::remove_dir_all(legacy);
        }
    }

    /// `observeEngineEvents`: torrent errors and unexpected stream stops end the current stream
    /// with an error; stats keep the cache state current.
    fn observe_engine_events(&self, app: &AppHandle, engine: &Arc<P2pEngineHandle>) {
        let (sender, receiver) = std::sync::mpsc::channel::<EngineEvent>();
        engine.set_event_listener(Some(sender));
        let app = app.clone();
        let engine_ref = Arc::downgrade(engine);
        let _ = std::thread::Builder::new()
            .name("nuvio-p2p-events".into())
            .spawn(move || {
                while let Ok(event) = receiver.recv() {
                    let Some(engine) = engine_ref.upgrade() else {
                        return;
                    };
                    let shell = app.state::<P2pShell>();
                    let changed = {
                        let mut guard = lock(&shell.inner);
                        if !guard.engine.as_ref().is_some_and(|e| Arc::ptr_eq(e, &engine)) {
                            return;
                        }
                        let error = match event.event_type {
                            EngineEventType::TorrentError => unexpected_torrent_error(
                                event.request_id,
                                event.torrent_id.as_deref(),
                                guard.current_torrent_id.as_deref(),
                                event.message.as_deref(),
                            ),
                            EngineEventType::StreamStopped => unexpected_stream_stop_error(
                                event.request_id,
                                event.stream_id.as_deref(),
                                guard.current_stream_id.as_deref(),
                                event.message.as_deref(),
                            ),
                            _ => None,
                        };
                        match error {
                            Some(error) => {
                                shell.generation.fetch_add(1, Ordering::SeqCst);
                                if event.event_type == EngineEventType::StreamStopped {
                                    guard.current_torrent_id = None;
                                    guard.current_stream_id = None;
                                }
                                guard.state = error;
                                true
                            }
                            None => false,
                        }
                    };
                    if changed {
                        shell.publish(&app);
                    }
                }
            });
    }

    fn set_cache_measurement(&self, used: u64, protected: u64) {
        let mut guard = lock(&self.inner);
        guard.cache_state.used_bytes = used;
        guard.cache_state.protected_bytes = protected;
        guard.cache_state.has_measurement = true;
    }

    /// Emits the state to the settings page and hands it to the player.
    fn publish(&self, app: &AppHandle) {
        let (streaming_state, cache_state) = {
            let guard = lock(&self.inner);
            (guard.state.clone(), guard.cache_state.clone())
        };
        #[derive(Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Payload {
            streaming_state: P2pStreamingState,
            cache_state: P2pCacheState,
        }
        let _ = app.emit(
            EVENT_P2P_STATE,
            Payload {
                streaming_state: streaming_state.clone(),
                cache_state,
            },
        );
        app.state::<crate::player_host::PlayerHost>()
            .on_p2p_state(app, &streaming_state);
    }

    /// `DownloadStreams.prepareDownloadStream`: magnet (with 60 s metadata timeout) + DOWNLOAD stream.
    pub async fn open_download_stream(
        &self,
        app: &AppHandle,
        settings: &P2pSettings,
        request: P2pStreamRequest,
    ) -> Result<P2pDownloadStream, String> {
        let _start = self.start_mutex.lock().await;
        let hash = canonical_p2p_info_hash(&request.info_hash).map_err(|e| e.to_string())?;
        loop {
            let same = lock(&self.inner).current_torrent_id.as_deref() == Some(hash.as_str());
            if !same {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let engine = self.ensure_engine(app, settings)?;
        let reused = lock(&self.inner).known_torrent_ids.contains(&hash);
        let torrent_id = if reused {
            hash.clone()
        } else {
            let mut trackers: Vec<String> = DEFAULT_P2P_TRACKERS.iter().map(|t| t.to_string()).collect();
            trackers.extend(request.trackers.iter().cloned());
            let magnet = build_p2p_magnet_uri(&request.info_hash, &trackers).map_err(|e| e.to_string())?;
            let blocking_engine = engine.clone();
            let cancelled = Arc::new(AtomicBool::new(false));
            let cancelled_flag = cancelled.clone();
            let task = tokio::task::spawn_blocking(move || {
                blocking_engine.add_magnet(&magnet, &|| cancelled_flag.load(Ordering::Relaxed))
            });
            let id = await_torrent_metadata(task, cancelled, P2P_METADATA_TIMEOUT)
                .await
                .map_err(|failure| match failure {
                    StartFailure::Cancelled => "Cancelled".to_string(),
                    StartFailure::Failed(message) => message,
                })?;
            lock(&self.inner).known_torrent_ids.insert(id.clone());
            id
        };
        let blocking_engine = engine.clone();
        let tid = torrent_id.clone();
        let file_idx = request.file_idx;
        let filename = request.filename.clone();
        let prepared = tokio::task::spawn_blocking(move || {
            blocking_engine.prepare_stream_mode(
                &tid,
                file_idx,
                filename.as_deref(),
                P2pStreamMode::Download,
                &|| false,
            )
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        lock(&self.inner)
            .download_stream_ids
            .insert(prepared.stream_id.clone());
        Ok(P2pDownloadStream {
            id: prepared.stream_id,
            url: prepared.local_url,
        })
    }

    pub async fn download_stream_stats(&self, stream_id: &str) -> Option<P2pDownloadStreamStats> {
        let engine = {
            let guard = lock(&self.inner);
            if !guard.download_stream_ids.contains(stream_id) {
                return None;
            }
            guard.engine.clone()?
        };
        let sid = stream_id.to_string();
        let stats = tokio::task::spawn_blocking(move || engine.stream_stats(&sid))
            .await
            .ok()?
            .ok()?;
        Some(P2pDownloadStreamStats {
            connected_peers: stats.connected_peers,
            connected_seeds: stats.connected_seeds,
            download_rate_bytes_per_second: stats.download_rate_bytes_per_second,
        })
    }

    pub fn close_download_stream_blocking(&self, stream_id: &str) {
        let engine = {
            let mut guard = lock(&self.inner);
            if !guard.download_stream_ids.remove(stream_id) {
                return;
            }
            guard.engine.clone()
        };
        if let Some(engine) = engine {
            let _ = engine.stop_stream(stream_id);
        }
        let shutdown = {
            let mut guard = lock(&self.inner);
            if guard.download_stream_ids.is_empty() && guard.current_stream_id.is_none() {
                guard.config_key = None;
                guard.known_torrent_ids.clear();
                guard.engine.take()
            } else {
                None
            }
        };
        if let Some(engine) = shutdown {
            engine.shutdown();
        }
    }

    pub async fn close_download_stream(&self, stream_id: &str) {
        let _start = self.start_mutex.lock().await;
        self.close_download_stream_blocking(stream_id);
    }

    /// `startStream`: one start at a time; the previous stream is stopped first.
    /// `Err(None)` when the start was cancelled by a newer start or a stop.
    pub async fn start_stream(
        &self,
        app: &AppHandle,
        settings: &P2pSettings,
        request: P2pStreamRequest,
    ) -> Result<String, Option<String>> {
        let _start = self.start_mutex.lock().await;
        let (engine, stream_id) = self.detach_active_stream();
        if let (Some(engine), Some(stream_id)) = (engine, stream_id) {
            let _ = tokio::task::spawn_blocking(move || engine.stop_stream(&stream_id)).await;
        }
        // `beginStreamGeneration`.
        let generation = {
            let mut guard = lock(&self.inner);
            let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            guard.state = P2pStreamingState::Connecting {
                phase: "starting_engine".into(),
                download_speed: 0,
                upload_speed: 0,
                peers: 0,
                seeds: 0,
            };
            generation
        };
        self.publish(app);
        let phase = Arc::new(Mutex::new("ensure_engine".to_string()));
        let result = self
            .start_stream_locked(app, settings, request, generation, phase.clone())
            .await;
        match result {
            Ok(url) => Ok(url),
            Err(StartFailure::Cancelled) => Err(None),
            Err(StartFailure::Failed(message)) => {
                let message = if message.trim().is_empty() {
                    unknown_torrent_error()
                } else {
                    message
                };
                if self
                    .detach_generation_if_current(
                        generation,
                        P2pStreamingState::Error {
                            message: message.clone(),
                        },
                    )
                    .is_some()
                {
                    self.publish(app);
                }
                Err(Some(message))
            }
        }
    }

    async fn start_stream_locked(
        &self,
        app: &AppHandle,
        settings: &P2pSettings,
        request: P2pStreamRequest,
        generation: u64,
        phase: Arc<Mutex<String>>,
    ) -> Result<String, StartFailure> {
        let mut trackers: Vec<String> = nuvio_engines::p2p::DEFAULT_P2P_TRACKERS
            .iter()
            .map(|t| t.to_string())
            .collect();
        trackers.extend(request.trackers.iter().cloned());
        let magnet_uri = build_p2p_magnet_uri(&request.info_hash, &trackers).map_err(failed)?;
        let engine = self.ensure_engine(app, settings).map_err(StartFailure::Failed)?;
        let baseline = engine.stats().payload_downloaded;
        if !self.is_current(generation) {
            return Err(StartFailure::Cancelled);
        }
        self.start_startup_stats_polling(app, &engine, generation, phase.clone());

        *lock(&phase) = "add_magnet".into();
        let canonical_hash = canonical_p2p_info_hash(&request.info_hash).map_err(failed)?;
        let reused = lock(&self.inner).known_torrent_ids.contains(&canonical_hash);
        let torrent_id = if reused {
            canonical_hash
        } else {
            let blocking_engine = engine.clone();
            let shell_app = app.clone();
            let magnet = magnet_uri.clone();
            let torrent_id = tokio::task::spawn_blocking(move || {
                let shell = shell_app.state::<P2pShell>();
                blocking_engine.add_magnet(&magnet, &|| !shell.is_current(generation))
            })
            .await
            .map_err(|e| StartFailure::Failed(e.to_string()))?
            .map_err(failed)?;
            lock(&self.inner).known_torrent_ids.insert(torrent_id.clone());
            torrent_id
        };
        if !self.is_current(generation) {
            return Err(StartFailure::Cancelled);
        }

        *lock(&phase) = "prepare_stream".into();
        let blocking_engine = engine.clone();
        let shell_app = app.clone();
        let tid = torrent_id.clone();
        let file_index = request.file_idx;
        let filename = request.filename.clone();
        let stream = tokio::task::spawn_blocking(move || {
            let shell = shell_app.state::<P2pShell>();
            blocking_engine.prepare_stream(&tid, file_index, filename.as_deref(), &|| {
                !shell.is_current(generation)
            })
        })
        .await
        .map_err(|e| StartFailure::Failed(e.to_string()))?
        .map_err(failed)?;

        *lock(&phase) = "attach_route".into();
        // `attachStreamIfCurrent`.
        let attached = {
            let mut guard = lock(&self.inner);
            if self.is_current(generation) {
                guard.current_torrent_id = Some(torrent_id);
                guard.current_stream_id = Some(stream.stream_id.clone());
                true
            } else {
                false
            }
        };
        if !attached {
            let stopping = engine.clone();
            let stream_id = stream.stream_id.clone();
            let _ = tokio::task::spawn_blocking(move || stopping.stop_stream(&stream_id)).await;
            return Err(StartFailure::Cancelled);
        }

        let initial = engine.stats();
        let published = {
            let mut guard = lock(&self.inner);
            if self.is_current(generation) && guard.current_stream_id.is_some() {
                guard.state = P2pStreamingState::Streaming {
                    local_url: stream.local_url.clone(),
                    download_speed: initial.download_speed,
                    upload_speed: initial.upload_speed,
                    peers: initial.peers,
                    seeds: initial.seeds,
                    buffer_progress: 0.0,
                    total_progress: 0.0,
                    downloaded_bytes: initial.payload_downloaded.saturating_sub(baseline),
                    verified_bytes: 0,
                    delivered_bytes: 0,
                };
                true
            } else {
                false
            }
        };
        if !published {
            return Err(StartFailure::Cancelled);
        }
        self.publish(app);
        self.start_stats_polling(app, &engine, stream.stream_id.clone(), generation, baseline);
        log::info!(
            "P2P start phase=route_ready file={} bytes={}",
            stream.file_index,
            stream.file_size
        );
        Ok(stream.local_url)
    }

    /// `startStartupStatsPolling`: Connecting with live peers and speed, once a second.
    fn start_startup_stats_polling(
        &self,
        app: &AppHandle,
        engine: &Arc<P2pEngineHandle>,
        generation: u64,
        phase: Arc<Mutex<String>>,
    ) {
        let app = app.clone();
        let engine = engine.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let shell = app.state::<P2pShell>();
                if !shell.is_current(generation) {
                    return;
                }
                let aggregate = engine.stats();
                let updated = {
                    let mut guard = lock(&shell.inner);
                    if shell.is_current(generation)
                        && matches!(guard.state, P2pStreamingState::Connecting { .. })
                    {
                        guard.state = P2pStreamingState::Connecting {
                            phase: lock(&phase).clone(),
                            download_speed: aggregate.download_speed,
                            upload_speed: aggregate.upload_speed,
                            peers: aggregate.peers,
                            seeds: aggregate.seeds,
                        };
                        true
                    } else {
                        false
                    }
                };
                if !updated {
                    return;
                }
                shell.publish(&app);
                tokio::time::sleep(SAMPLE_INTERVAL).await;
            }
        });
    }

    /// `startStatsPolling`: every 250 ms while streaming.
    fn start_stats_polling(
        &self,
        app: &AppHandle,
        engine: &Arc<P2pEngineHandle>,
        stream_id: String,
        generation: u64,
        baseline: u64,
    ) {
        let app = app.clone();
        let engine = engine.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let shell = app.state::<P2pShell>();
                if !shell.is_current(generation) {
                    return;
                }
                let route = engine.stream_stats(&stream_id).ok();
                let aggregate = engine.stats();
                shell.set_cache_measurement(aggregate.disk_used, aggregate.disk_protected);
                let updated = {
                    let mut guard = lock(&shell.inner);
                    match (&guard.state, shell.is_current(generation)) {
                        (P2pStreamingState::Streaming { .. }, true) => {
                            if let P2pStreamingState::Streaming {
                                buffer_progress,
                                total_progress,
                                verified_bytes,
                                delivered_bytes,
                                local_url,
                                ..
                            } = guard.state.clone()
                            {
                                guard.state = P2pStreamingState::Streaming {
                                    local_url,
                                    download_speed: aggregate.download_speed,
                                    upload_speed: aggregate.upload_speed,
                                    peers: aggregate.peers,
                                    seeds: aggregate.seeds,
                                    buffer_progress: route
                                        .as_ref()
                                        .map_or(buffer_progress, |r| r.buffer_progress()),
                                    total_progress: route
                                        .as_ref()
                                        .map_or(total_progress, |r| r.file_progress()),
                                    downloaded_bytes: aggregate.payload_downloaded.saturating_sub(baseline),
                                    verified_bytes: route.as_ref().map_or(verified_bytes, |r| r.verified),
                                    delivered_bytes: route.as_ref().map_or(delivered_bytes, |r| r.delivered),
                                };
                            }
                            true
                        }
                        _ => false,
                    }
                };
                if updated {
                    shell.publish(&app);
                }
                tokio::time::sleep(STATS_INTERVAL).await;
            }
        });
    }
}

enum StartFailure {
    Cancelled,
    Failed(String),
}

fn failed(error: P2pError) -> StartFailure {
    match error {
        P2pError::Cancelled => StartFailure::Cancelled,
        P2pError::Engine { message, .. } => StartFailure::Failed(message),
        P2pError::InvalidArgument(message) => StartFailure::Failed(message),
        other => StartFailure::Failed(other.to_string()),
    }
}

async fn await_torrent_metadata(
    task: tokio::task::JoinHandle<Result<String, P2pError>>,
    cancelled: Arc<AtomicBool>,
    timeout: Duration,
) -> Result<String, StartFailure> {
    match tokio::time::timeout(timeout, task).await {
        Ok(joined) => joined
            .map_err(|error| StartFailure::Failed(error.to_string()))?
            .map_err(failed),
        Err(_) => {
            cancelled.store(true, Ordering::Relaxed);
            Err(StartFailure::Failed(
                "Torrent metadata did not arrive in time".into(),
            ))
        }
    }
}

/// `unexpectedStreamStopError`.
fn unexpected_stream_stop_error(
    request_id: u64,
    event_stream_id: Option<&str>,
    current_stream_id: Option<&str>,
    message: Option<&str>,
) -> Option<P2pStreamingState> {
    if request_id != 0 || current_stream_id.is_none() || event_stream_id != current_stream_id {
        return None;
    }
    Some(P2pStreamingState::Error {
        message: message
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map_or_else(unknown_torrent_error, str::to_owned),
    })
}

/// `unexpectedTorrentError`.
fn unexpected_torrent_error(
    request_id: u64,
    event_torrent_id: Option<&str>,
    current_torrent_id: Option<&str>,
    message: Option<&str>,
) -> Option<P2pStreamingState> {
    if request_id != 0
        || event_torrent_id.is_none()
        || current_torrent_id.is_none()
        || event_torrent_id != current_torrent_id
    {
        return None;
    }
    Some(P2pStreamingState::Error {
        message: message
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map_or_else(unknown_torrent_error, str::to_owned),
    })
}

/// `migrateNestedPayloadDirectory` (`DesktopEngineConfig.kt:44-54`, run by `ensureEngine`,
/// `P2pStreamingEngine.desktop.kt:376`): moves `payload/payload/*` up to `payload`, dropping an
/// entry whose target exists or that cannot be moved, then the nested folder. Only
/// `<cache>/nuvio-engine/payload/payload` is touched; a link is removed, never followed.
fn migrate_nested_payload_directory(cache_directory: &Path) {
    let payload = cache_directory.join("payload");
    let nested = payload.join("payload");
    let Ok(entries) = std::fs::read_dir(&nested) else {
        return;
    };
    for entry in entries.flatten() {
        let target = payload.join(entry.file_name());
        if target.exists() || std::fs::rename(entry.path(), &target).is_err() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path));
            }
        }
    }
    let _ = std::fs::remove_dir_all(nested);
}

/// `stopStream` from the player: detach now, stop the route in the background.
pub fn stop_active_stream(app: &AppHandle) {
    let shell = app.state::<P2pShell>();
    let (engine, stream_id) = shell.detach_active_stream();
    shell.publish(app);
    if let (Some(engine), Some(stream_id)) = (engine, stream_id) {
        std::thread::spawn(move || {
            if let Err(error) = engine.stop_stream(&stream_id) {
                log::warn!("Error stopping Nuvio Engine stream route: {error}");
            }
        });
    }
}

pub fn load_settings(api: &ApiState) -> P2pSettings {
    P2pSettings::from_storage(|key| api.get_setting(key).ok().flatten())
}

/// `P2pSettingsRepository.setP2pEnabled`.
pub fn set_p2p_enabled(api: &ApiState, enabled: bool) -> Result<(), String> {
    let mut settings = load_settings(api);
    settings.p2p_enabled = enabled;
    save_settings(api, &settings)
}

fn save_settings(api: &ApiState, s: &P2pSettings) -> Result<(), String> {
    let set = |k: &str, v: &str| api.set_setting(k, v).map_err(|e| e.to_string());
    let flag = |b: bool| if b { "true" } else { "false" };
    set(KEY_P2P_ENABLED, flag(s.p2p_enabled))?;
    set(KEY_ENABLE_UPLOAD, flag(s.enable_upload))?;
    set(KEY_HIDE_STATS, flag(s.hide_torrent_stats))?;
    set(
        KEY_TORRENT_PROFILE,
        match s.torrent_profile {
            P2pTorrentProfile::Soft => "SOFT",
            P2pTorrentProfile::Balanced => "BALANCED",
            P2pTorrentProfile::Fast => "FAST",
        },
    )?;
    set(
        KEY_CACHE_SIZE,
        match s.cache_size {
            P2pCacheSize::MemoryOnly => "MEMORY_ONLY",
            P2pCacheSize::None => "NONE",
            P2pCacheSize::Gb2 => "GB_2",
            P2pCacheSize::Gb5 => "GB_5",
            P2pCacheSize::Gb10 => "GB_10",
        },
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct P2pUiSnapshot {
    pub settings: P2pSettings,
    pub cache_state: P2pCacheState,
    pub streaming_state: P2pStreamingState,
    pub engine_available: bool,
    pub engine_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_error: Option<&'static str>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct P2pSettingsPatch {
    pub p2p_enabled: Option<bool>,
    pub enable_upload: Option<bool>,
    pub hide_torrent_stats: Option<bool>,
    pub torrent_profile: Option<P2pTorrentProfile>,
    pub cache_size: Option<P2pCacheSize>,
}

fn snapshot(p2p: &P2pShell, settings: P2pSettings) -> P2pUiSnapshot {
    let engine_available = p2p.engine_available(settings.p2p_enabled);
    let guard = lock(&p2p.inner);
    P2pUiSnapshot {
        settings,
        cache_state: guard.cache_state.clone(),
        streaming_state: guard.state.clone(),
        engine_available,
        engine_version: guard.api.as_ref().map(|a| a.version()),
        engine_error: (cfg!(target_os = "linux") && !engine_available).then_some(ENGINE_UNAVAILABLE),
    }
}

#[tauri::command]
pub async fn p2p_settings_get(
    api: ActiveApi,
    p2p: tauri::State<'_, P2pShell>,
) -> Result<P2pUiSnapshot, String> {
    Ok(snapshot(&p2p, load_settings(&api)))
}

#[tauri::command]
pub async fn p2p_settings_update(
    api: ActiveApi,
    p2p: tauri::State<'_, P2pShell>,
    patch: P2pSettingsPatch,
) -> Result<P2pUiSnapshot, String> {
    let mut settings = load_settings(&api);
    if let Some(v) = patch.p2p_enabled {
        if cfg!(target_os = "linux") && v {
            // Consent has just been given. Validate the Linux ABI before saving
            // the preference or trying to open a stream.
            p2p.ensure_api()?;
        }
        settings.p2p_enabled = v;
    }
    if let Some(v) = patch.enable_upload {
        settings.enable_upload = v;
    }
    if let Some(v) = patch.hide_torrent_stats {
        settings.hide_torrent_stats = v;
    }
    if let Some(v) = patch.torrent_profile {
        settings.torrent_profile = v;
    }
    if let Some(v) = patch.cache_size {
        settings.cache_size = v;
    }
    save_settings(&api, &settings)?;
    Ok(snapshot(&p2p, settings))
}

/// `clearCache`: reclaim everything not protected, then read the next stats sample.
#[tauri::command]
pub async fn p2p_clear_cache(
    app: AppHandle,
    api: ActiveApi,
    p2p: tauri::State<'_, P2pShell>,
) -> Result<P2pCacheClearResult, String> {
    let _start = p2p.start_mutex.lock().await;
    if matches!(
        p2p.state(),
        P2pStreamingState::Connecting { .. } | P2pStreamingState::Streaming { .. }
    ) {
        return Err("Torrent cache cannot be cleared during active playback".to_string());
    }
    if !lock(&p2p.inner).download_stream_ids.is_empty() {
        return Err("Torrent cache cannot be cleared while torrents are downloading".to_string());
    }
    let settings = load_settings(&api);
    lock(&p2p.inner).cache_state.is_clearing = true;
    p2p.publish(&app);
    let result = async {
        let engine = p2p.ensure_engine(&app, &settings)?;
        let before = engine.stats();
        let reclaiming = engine.clone();
        tokio::task::spawn_blocking(move || reclaiming.reclaim_disk_cache(0))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        tokio::time::sleep(SAMPLE_INTERVAL + Duration::from_millis(100)).await;
        let after = engine.stats();
        p2p.set_cache_measurement(after.disk_used, after.disk_protected);
        Ok::<_, String>(P2pCacheClearResult {
            reclaimed_bytes: after.disk_reclaimed.saturating_sub(before.disk_reclaimed),
            remaining_bytes: after.disk_used,
            protected_bytes: after.disk_protected,
        })
    }
    .await;
    lock(&p2p.inner).cache_state.is_clearing = false;
    p2p.publish(&app);
    result
}

#[cfg(test)]
mod metadata_timeout_tests {
    use super::*;

    #[tokio::test]
    async fn torrent_metadata_wait_times_out_and_cancels() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let task = tokio::task::spawn_blocking(move || {
            std::thread::sleep(Duration::from_millis(200));
            let _ = flag;
            Ok("torrent-id".into())
        });
        let error = await_torrent_metadata(task, cancelled.clone(), Duration::from_millis(20))
            .await
            .expect_err("timeout");
        assert!(
            matches!(error, StartFailure::Failed(message) if message == "Torrent metadata did not arrive in time")
        );
        assert!(cancelled.load(Ordering::Relaxed));
    }
}

#[cfg(test)]
mod unknown_error_tests {
    use super::*;

    #[test]
    fn unknown_torrent_error_is_a_ui_text_marker() {
        let marker = nuvio_core::ui_text::marker("p2p_error_unknown");
        assert_eq!(unknown_torrent_error(), marker);
        assert!(matches!(
            unexpected_torrent_error(0, Some("torrent"), Some("torrent"), None),
            Some(P2pStreamingState::Error { message }) if message == marker
        ));
        assert!(matches!(
            unexpected_stream_stop_error(0, Some("stream"), Some("stream"), Some("  ")),
            Some(P2pStreamingState::Error { message }) if message == marker
        ));
    }
}

/// `DesktopEngineTest.kt:161-199` (`migrateNestedPayloadDirectory`).
#[cfg(test)]
mod nested_payload_tests {
    use super::migrate_nested_payload_directory;

    const TORRENT_ID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn nested_payload_moves_to_the_engine_payload_directory() {
        let cache = tempfile::tempdir().unwrap();
        let legacy = cache.path().join("payload").join("payload").join(TORRENT_ID);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("video.mkv"), "cached").unwrap();
        migrate_nested_payload_directory(cache.path());
        assert_eq!(
            std::fs::read_to_string(cache.path().join("payload").join(TORRENT_ID).join("video.mkv")).unwrap(),
            "cached"
        );
        assert!(!cache.path().join("payload").join("payload").exists());
    }

    #[test]
    fn nested_payload_never_replaces_current_payload() {
        let cache = tempfile::tempdir().unwrap();
        let current = cache.path().join("payload").join(TORRENT_ID);
        std::fs::create_dir_all(&current).unwrap();
        std::fs::write(current.join("video.mkv"), "current").unwrap();
        let legacy = cache.path().join("payload").join("payload").join(TORRENT_ID);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("video.mkv"), "stale").unwrap();
        migrate_nested_payload_directory(cache.path());
        assert_eq!(
            std::fs::read_to_string(current.join("video.mkv")).unwrap(),
            "current"
        );
        assert!(!cache.path().join("payload").join("payload").exists());
    }

    #[test]
    fn missing_nested_payload_leaves_cache_untouched() {
        let cache = tempfile::tempdir().unwrap();
        migrate_nested_payload_directory(cache.path());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}
