//! Offline downloads shell (`DownloadsRepository` + desktop `DownloadsPlatformDownloader` +
//! `DownloadSubtitles`), local files only. No accounts/backend writes; stream URLs come from the
//! active addons and are never logged.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::future::join_all;
use nuvio_core::downloads::{
    DownloadEnqueueResult, DownloadItem, DownloadStatus, DownloadSubtitleManifest, DownloadTorrentSource,
    DownloadTorrentStats, DownloadedSubtitle, DownloadsUiState, StoredDownloadsPayload, SubtitleAddonRequest,
    build_file_name, build_logical_key, is_supported_download_url, next_download_id,
    sanitize_request_headers, sanitize_response_headers,
};
use nuvio_core::streams::{StreamItem, StreamSubtitle};
#[cfg(test)]
use nuvio_net::media_download::{
    ContentRange, MAX_TRANSIENT_RETRIES, parse_content_range, parse_content_range_total, resolve_total_bytes,
};
use nuvio_net::media_download::{
    ProgressCallback, REQUEST_TIMEOUT, TransferError, TransferOptions, TransferResult, is_safe_file_name,
    partial_length, transfer_item,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::task::AbortHandle;

use crate::auth::ActiveApi;

pub const EVENT_DOWNLOADS: &str = "downloads-state";

const MAX_DOWNLOAD_ATTEMPTS: u32 = 3;
const SUBTITLE_ADDON_TIMEOUT: Duration = Duration::from_secs(10);
const SUBTITLE_BODY_TIMEOUT: Duration = Duration::from_secs(15);
const SUBTITLE_BATCH_SIZE: usize = 4;

#[derive(Clone)]
pub struct DownloadsShell {
    inner: Arc<ShellInner>,
}

struct ShellInner {
    root: PathBuf,
    state: StdMutex<StateInner>,
}

#[derive(Default)]
struct StateInner {
    profile_id: i32,
    /// `ApiState::session_id` the items were loaded from: a new account session on the same
    /// profile index reloads like a profile change.
    session: u64,
    loaded: bool,
    items: Vec<DownloadItem>,
    next_ordinal: u64,
    tasks: HashMap<String, AbortHandle>,
    torrent_stats: HashMap<String, DownloadTorrentStats>,
    queued_torrent_ids: HashSet<String>,
}

impl DownloadsShell {
    pub fn new(data_dir: PathBuf) -> Self {
        let root = data_dir.join("downloads");
        let _ = std::fs::create_dir_all(&root);
        Self {
            inner: Arc::new(ShellInner {
                root,
                state: StdMutex::new(StateInner::default()),
            }),
        }
    }

    fn handle(&self) -> Self {
        self.clone()
    }

    /// The signed-out account's list (`LocalAccountDataCleaner.wipe`): its transfers stop and
    /// the next session reads its own list. Downloaded files stay on disk (see the ledger,
    /// "Destructive operations fixes").
    pub(crate) fn clear_local_state(&self) {
        let tasks: Vec<AbortHandle> = {
            let mut state = lock(&self.inner.state);
            let tasks = state.tasks.drain().map(|(_, task)| task).collect();
            *state = StateInner::default();
            tasks
        };
        for task in tasks {
            task.abort();
        }
    }
}

fn torrent_download_locks()
-> &'static StdMutex<std::collections::HashMap<String, Arc<tokio::sync::Mutex<()>>>> {
    static LOCKS: std::sync::OnceLock<
        StdMutex<std::collections::HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    LOCKS.get_or_init(|| StdMutex::new(std::collections::HashMap::new()))
}

fn torrent_download_lock(info_hash: &str) -> Arc<tokio::sync::Mutex<()>> {
    let key = nuvio_engines::p2p::canonical_p2p_info_hash(info_hash)
        .unwrap_or_else(|_| info_hash.trim().to_lowercase());
    let mut map = lock(torrent_download_locks());
    map.entry(key)
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn lock<T>(mutex: &StdMutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn ui_state(state: &StateInner) -> DownloadsUiState {
    let torrent_stats: BTreeMap<String, DownloadTorrentStats> = state
        .torrent_stats
        .iter()
        .map(|(id, stats)| (id.clone(), stats.clone()))
        .collect();
    let mut queued_torrent_ids: Vec<String> = state.queued_torrent_ids.iter().cloned().collect();
    queued_torrent_ids.sort();
    DownloadsUiState {
        items: state.items.clone(),
        torrent_stats,
        queued_torrent_ids,
    }
}

fn set_torrent_queued(state: &mut StateInner, download_id: &str, queued: bool) -> bool {
    if queued {
        state.queued_torrent_ids.insert(download_id.to_string())
    } else {
        state.queued_torrent_ids.remove(download_id)
    }
}

fn set_torrent_stats(state: &mut StateInner, download_id: &str, stats: DownloadTorrentStats) {
    state.torrent_stats.insert(download_id.to_string(), stats);
}

fn clear_torrent_runtime(state: &mut StateInner, download_id: &str) -> bool {
    let removed_stats = state.torrent_stats.remove(download_id).is_some();
    let removed_queued = state.queued_torrent_ids.remove(download_id);
    removed_stats || removed_queued
}

fn update_torrent_runtime(
    shell: &DownloadsShell,
    app: &AppHandle,
    profile_id: i32,
    download_id: &str,
    queued: Option<bool>,
    stats: Option<DownloadTorrentStats>,
) {
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        if state.profile_id != profile_id {
            return;
        }
        if let Some(queued) = queued {
            changed |= set_torrent_queued(&mut state, download_id, queued);
        }
        if let Some(stats) = stats {
            set_torrent_stats(&mut state, download_id, stats);
            changed = true;
        }
    }
    if changed {
        emit_state(app, shell);
    }
}

fn clear_torrent_runtime_and_emit(
    shell: &DownloadsShell,
    app: &AppHandle,
    profile_id: i32,
    download_id: &str,
) {
    let changed = {
        let mut state = lock(&shell.inner.state);
        state.profile_id == profile_id && clear_torrent_runtime(&mut state, download_id)
    };
    if changed {
        emit_state(app, shell);
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn downloads_dir(shell: &DownloadsShell) -> &Path {
    &shell.inner.root
}

fn persist_items(api: &Arc<crate::api::ApiState>, profile_id: i32, items: &[DownloadItem]) {
    let payload = StoredDownloadsPayload {
        items: items.to_vec(),
    };
    if let Ok(raw) = serde_json::to_string(&payload) {
        let key = nuvio_storage::profile_setting_key("downloads", profile_id);
        let _ = api.database().set_setting(&key, &raw);
    }
}

fn load_items(api: &Arc<crate::api::ApiState>, profile_id: i32) -> Vec<DownloadItem> {
    let key = nuvio_storage::profile_setting_key("downloads", profile_id);
    let Some(raw) = api.database().get_setting(&key).ok().flatten() else {
        return Vec::new();
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<StoredDownloadsPayload>(trimmed)
        .map(|payload| payload.items)
        .unwrap_or_default()
}

fn restore_item(item: DownloadItem) -> DownloadItem {
    if item.status == DownloadStatus::Downloading {
        DownloadItem {
            status: DownloadStatus::Paused,
            error_message: None,
            ..item
        }
    } else {
        item
    }
}

fn path_to_file_uri(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(String::from)
}

fn local_uri_to_path(uri: &str) -> Option<PathBuf> {
    if let Ok(url) = url::Url::parse(uri)
        && url.scheme() == "file"
    {
        return url.to_file_path().ok();
    }
    let path = PathBuf::from(uri);
    path.exists().then_some(path)
}

fn resolve_local_file_uri(
    root: &Path,
    local_file_uri: Option<&str>,
    destination_file_name: &str,
) -> Option<String> {
    if let Some(uri) = local_file_uri.filter(|value| !value.trim().is_empty())
        && let Some(path) = local_uri_to_path(uri)
        && path.exists()
    {
        return path_to_file_uri(&path);
    }
    let derived_name = local_file_uri
        .and_then(local_uri_to_path)
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().to_string()))
        .unwrap_or_default();
    let destination_name = destination_file_name.trim();
    let file_name = if !destination_name.is_empty() {
        destination_name
    } else {
        derived_name.as_str()
    };
    if file_name.trim().is_empty() || !is_safe_file_name(file_name) {
        return None;
    }
    let path = root.join(file_name);
    path.exists().then(|| path_to_file_uri(&path)).flatten()
}

fn emit_state(app: &AppHandle, shell: &DownloadsShell) {
    let view = ui_state(&lock(&shell.inner.state));
    let _ = app.emit(EVENT_DOWNLOADS, view);
}

fn ensure_loaded(api: &ActiveApi, shell: &DownloadsShell, app: Option<&AppHandle>) -> DownloadsUiState {
    let profile_id = api.profile();
    let shared = api.shared();
    let session = shared.session_id();
    let mut reload_tasks = Vec::new();
    let view = {
        let mut state = lock(&shell.inner.state);
        if state.loaded && state.profile_id == profile_id && state.session == session {
            return ui_state(&state);
        }
        for (_, task) in state.tasks.drain() {
            reload_tasks.push(task);
        }
        if state.session != session {
            state.torrent_stats.clear();
            state.queued_torrent_ids.clear();
        }
        state.profile_id = profile_id;
        state.session = session;
        state.loaded = true;
        let decoded = load_items(&shared, profile_id);
        let mut changed = false;
        let normalized: Vec<DownloadItem> = decoded
            .into_iter()
            .map(|item| {
                let restored = restore_item(item);
                let root = shell.inner.root.clone();
                if restored.status == DownloadStatus::Completed {
                    match resolve_local_file_uri(
                        &root,
                        restored.local_file_uri.as_deref(),
                        &restored.file_name,
                    ) {
                        Some(uri) if Some(uri.as_str()) != restored.local_file_uri.as_deref() => {
                            changed = true;
                            DownloadItem {
                                local_file_uri: Some(uri),
                                ..restored
                            }
                        }
                        _ => restored,
                    }
                } else {
                    restored
                }
            })
            .collect();
        if changed {
            persist_items(&shared, profile_id, &normalized);
        }
        state.items = normalized.clone();
        ui_state(&state)
    };
    for task in reload_tasks {
        task.abort();
    }
    if let Some(app) = app {
        let _ = app.emit(EVENT_DOWNLOADS, &view);
    }
    view
}

/// `DownloadSubtitles` fetches with `httpGetTextWithHeaders`, which names the app when the
/// request has no User-Agent of its own (PR #1517). The video itself keeps [`make_client`]:
/// upstream transfers it with Java's client, which the PR does not touch.
fn make_subtitle_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(nuvio_core::app_user_agent::app_user_agent())
        .referer(false)
        .connect_timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn make_client() -> reqwest::Client {
    reqwest::Client::builder()
        // The download's own `Referer`, not the redirecting URL (TST-38).
        .referer(false)
        .connect_timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn update_progress(
    shell: &DownloadsShell,
    app: &AppHandle,
    api: &Arc<crate::api::ApiState>,
    profile_id: i32,
    download_id: &str,
    downloaded_bytes: i64,
    total_bytes: Option<i64>,
) {
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        if state.profile_id != profile_id {
            return;
        }
        if let Some(item) = state.items.iter_mut().find(|item| item.id == download_id)
            && item.status == DownloadStatus::Downloading
        {
            item.downloaded_bytes = downloaded_bytes.max(0);
            item.total_bytes = total_bytes.filter(|total| *total > 0);
            item.updated_at_epoch_ms = now_ms();
            item.error_message = None;
            changed = true;
        }
    }
    if changed {
        persist_current(&shell.inner.state, api, profile_id);
        emit_state(app, shell);
    }
}

fn finish_success(
    shell: &DownloadsShell,
    app: &AppHandle,
    api: &Arc<crate::api::ApiState>,
    profile_id: i32,
    download_id: &str,
    result: TransferResult,
) -> bool {
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        if state.profile_id != profile_id {
            return false;
        }
        state.tasks.remove(download_id);
        clear_torrent_runtime(&mut state, download_id);
        if let Some(item) = state.items.iter_mut().find(|item| item.id == download_id)
            && item.status == DownloadStatus::Downloading
        {
            item.status = DownloadStatus::Completed;
            item.local_file_uri = Some(result.local_file_uri.clone());
            let total = result
                .total_bytes
                .map(|total| total as i64)
                .filter(|total| *total > 0);
            if let Some(total) = total {
                item.downloaded_bytes = total;
            }
            if let Some(total) = total {
                item.total_bytes = Some(total);
            }
            item.error_message = None;
            item.updated_at_epoch_ms = now_ms();
            changed = true;
        }
    }
    if changed {
        persist_current(&shell.inner.state, api, profile_id);
        emit_state(app, shell);
    }
    changed
}

fn finish_failure(
    shell: &DownloadsShell,
    app: &AppHandle,
    api: &Arc<crate::api::ApiState>,
    profile_id: i32,
    download_id: &str,
    message: &str,
) {
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        if state.profile_id != profile_id {
            return;
        }
        state.tasks.remove(download_id);
        clear_torrent_runtime(&mut state, download_id);
        if let Some(item) = state.items.iter_mut().find(|item| item.id == download_id)
            && item.status == DownloadStatus::Downloading
        {
            item.status = DownloadStatus::Failed;
            item.error_message = Some(if message.trim().is_empty() {
                "Download failed".into()
            } else {
                message.to_owned()
            });
            item.updated_at_epoch_ms = now_ms();
            changed = true;
        }
    }
    if changed {
        persist_current(&shell.inner.state, api, profile_id);
        emit_state(app, shell);
    }
}

fn persist_current(state: &StdMutex<StateInner>, api: &Arc<crate::api::ApiState>, profile_id: i32) {
    let items = lock(state).items.clone();
    persist_items(api, profile_id, &items);
}

fn torrent_queued_guard_update(
    shell: &DownloadsShell,
    app: &AppHandle,
    profile_id: i32,
    download_id: &str,
    queued: bool,
) {
    update_torrent_runtime(shell, app, profile_id, download_id, Some(queued), None);
}

struct DownloadStreamGuard {
    app: AppHandle,
    shell: DownloadsShell,
    profile_id: i32,
    download_id: String,
    stream_id: Option<String>,
}

impl DownloadStreamGuard {
    fn new(
        app: AppHandle,
        shell: DownloadsShell,
        profile_id: i32,
        download_id: String,
        stream_id: String,
    ) -> Self {
        Self {
            app,
            shell,
            profile_id,
            download_id,
            stream_id: Some(stream_id),
        }
    }

    async fn close(mut self) {
        if let Some(stream_id) = self.stream_id.take() {
            let app = self.app.clone();
            let p2p = app.state::<crate::p2p::P2pShell>();
            p2p.close_download_stream(&stream_id).await;
            clear_torrent_runtime_and_emit(&self.shell, &self.app, self.profile_id, &self.download_id);
        }
    }
}

impl Drop for DownloadStreamGuard {
    fn drop(&mut self) {
        if let Some(stream_id) = self.stream_id.take() {
            let app = self.app.clone();
            let shell = self.shell.handle();
            let profile_id = self.profile_id;
            let download_id = self.download_id.clone();
            std::thread::spawn(move || {
                clear_torrent_runtime_and_emit(&shell, &app, profile_id, &download_id);
                let p2p = app.state::<crate::p2p::P2pShell>();
                p2p.close_download_stream_blocking(&stream_id);
            });
        }
    }
}

async fn acquire_torrent_permit<F>(
    lock: Arc<tokio::sync::Mutex<()>>,
    mut on_queued_change: F,
) -> tokio::sync::OwnedMutexGuard<()>
where
    F: FnMut(bool),
{
    match lock.clone().try_lock_owned() {
        Ok(guard) => guard,
        Err(_) => {
            on_queued_change(true);
            let guard = lock.lock_owned().await;
            on_queued_change(false);
            guard
        }
    }
}

trait TorrentAttempt: Send {
    fn attempt<'a>(&'a mut self) -> futures::future::BoxFuture<'a, Result<TransferResult, TransferError>>;
}

async fn run_torrent_attempts(
    attempt: &mut (dyn TorrentAttempt + Send),
    partial: &(dyn Fn() -> u64 + Sync),
) -> Result<TransferResult, TransferError> {
    loop {
        let starting_bytes = partial();
        match attempt.attempt().await {
            Ok(result) => return Ok(result),
            Err(error) => {
                if partial() <= starting_bytes {
                    return Err(error);
                }
            }
        }
    }
}

struct TorrentTransfer<'a> {
    app: &'a AppHandle,
    shell: &'a DownloadsShell,
    client: &'a reqwest::Client,
    root: &'a Path,
    item: &'a DownloadItem,
    progress: Option<&'a ProgressCallback>,
    options: TransferOptions,
    request: nuvio_engines::p2p::P2pStreamRequest,
    settings: nuvio_engines::p2p::P2pSettings,
    profile_id: i32,
    #[allow(dead_code)]
    temp_file: PathBuf,
}

impl TorrentAttempt for TorrentTransfer<'_> {
    fn attempt<'a>(&'a mut self) -> futures::future::BoxFuture<'a, Result<TransferResult, TransferError>> {
        Box::pin(async move {
            let stream = {
                let p2p = self.app.state::<crate::p2p::P2pShell>();
                p2p.open_download_stream(self.app, &self.settings, self.request.clone())
                    .await
                    .map_err(TransferError::Fatal)?
            };
            let guard = DownloadStreamGuard::new(
                self.app.clone(),
                self.shell.handle(),
                self.profile_id,
                self.item.id.clone(),
                stream.id.clone(),
            );
            let local_item = DownloadItem {
                source_url: stream.url.clone(),
                source_headers: BTreeMap::new(),
                ..self.item.clone()
            };
            let sampler_app = self.app.clone();
            let sampler_shell = self.shell.handle();
            let sampler_id = self.item.id.clone();
            let sampler_stream_id = stream.id.clone();
            let profile_id = self.profile_id;
            let sampler = tokio::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(1));
                loop {
                    interval.tick().await;
                    let stats = {
                        let p2p = sampler_app.state::<crate::p2p::P2pShell>();
                        p2p.download_stream_stats(&sampler_stream_id).await
                    };
                    if let Some(stats) = stats {
                        update_torrent_runtime(
                            &sampler_shell,
                            &sampler_app,
                            profile_id,
                            &sampler_id,
                            None,
                            Some(DownloadTorrentStats {
                                connected_peers: stats.connected_peers,
                                connected_seeds: stats.connected_seeds,
                                download_rate_bytes_per_second: stats.download_rate_bytes_per_second,
                            }),
                        );
                    }
                }
            });
            let result =
                transfer_item(self.client, self.root, &local_item, self.progress, self.options).await;
            sampler.abort();
            guard.close().await;
            result
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn transfer_torrent_item(
    app: &AppHandle,
    shell: &DownloadsShell,
    client: &reqwest::Client,
    root: &Path,
    item: &DownloadItem,
    progress: Option<&ProgressCallback>,
    options: TransferOptions,
    shared: &Arc<crate::api::ApiState>,
    profile_id: i32,
) -> Result<TransferResult, TransferError> {
    let Some(source) = item.torrent_source.clone() else {
        return Err(TransferError::Fatal("Missing torrent source".into()));
    };
    let request = nuvio_engines::p2p::P2pStreamRequest {
        info_hash: source.info_hash.clone(),
        file_idx: source.file_idx.and_then(|index| u32::try_from(index).ok()),
        filename: source.filename.clone(),
        trackers: source.trackers.clone(),
    };
    let settings = crate::p2p::load_settings(shared);
    if !is_safe_file_name(&item.file_name) {
        return Err(TransferError::Fatal("Invalid download file name".into()));
    }
    let _ = tokio::fs::create_dir_all(root).await;
    let temp_file = root.join(format!("{}.part", item.file_name));
    let lock = torrent_download_lock(&source.info_hash);
    let shell_handle = shell.handle();
    let app_handle = app.clone();
    let item_id = item.id.clone();
    let _permit = acquire_torrent_permit(lock, move |queued| {
        torrent_queued_guard_update(&shell_handle, &app_handle, profile_id, &item_id, queued);
    })
    .await;
    let mut transfer = TorrentTransfer {
        app,
        shell,
        client,
        root,
        item,
        progress,
        options,
        request,
        settings,
        profile_id,
        temp_file: temp_file.clone(),
    };
    run_torrent_attempts(&mut transfer, &|| partial_length(&temp_file)).await
}

/// Called from sync commands, which Tauri runs on the main thread outside any Tokio runtime, so the
/// task goes to the app's runtime explicitly.
fn start_task(app: AppHandle, api: ActiveApi, shell: &DownloadsShell, item: DownloadItem) {
    let inner = Arc::clone(&shell.inner);
    let shell_handle = shell.handle();
    let item_id = item.id.clone();
    let profile_id = api.profile();
    let shared = api.shared();
    let task = tauri::async_runtime::spawn(async move {
        let client = make_client();
        let progress_shell = shell_handle.handle();
        let progress_app = app.clone();
        let progress_api = Arc::clone(&shared);
        let progress_id = item.id.clone();
        let progress: ProgressCallback = Arc::new(move |downloaded, total| {
            update_progress(
                &progress_shell,
                &progress_app,
                &progress_api,
                profile_id,
                &progress_id,
                downloaded,
                total,
            );
        });
        let mut attempt = 1u32;
        loop {
            let result = if item.torrent_source.is_some() {
                transfer_torrent_item(
                    &app,
                    &shell_handle,
                    &client,
                    &inner.root,
                    &item,
                    Some(&progress),
                    TransferOptions::default(),
                    &shared,
                    profile_id,
                )
                .await
            } else {
                transfer_item(
                    &client,
                    &inner.root,
                    &item,
                    Some(&progress),
                    TransferOptions::default(),
                )
                .await
            };
            match result {
                Ok(success) => {
                    finish_success(&shell_handle, &app, &shared, profile_id, &item.id, success);
                    return;
                }
                Err(TransferError::Paused) => {}
                Err(TransferError::Fatal(message)) | Err(TransferError::Transient(message)) => {
                    let current = {
                        let state = lock(&inner.state);
                        state.items.iter().find(|entry| entry.id == item.id).cloned()
                    };
                    let still_downloading = current
                        .as_ref()
                        .is_some_and(|entry| entry.status == DownloadStatus::Downloading);
                    if still_downloading && attempt < MAX_DOWNLOAD_ATTEMPTS {
                        attempt += 1;
                        continue;
                    }
                    finish_failure(&shell_handle, &app, &shared, profile_id, &item.id, &message);
                    return;
                }
            }
        }
    });
    let mut state = lock(&shell.inner.state);
    if let Some(previous) = state.tasks.insert(item_id, task.inner().abort_handle()) {
        previous.abort();
    }
}

fn cancel_task(state: &mut StateInner, download_id: &str) {
    if let Some(task) = state.tasks.remove(download_id) {
        task.abort();
    }
}

fn remove_completed_file(shell: &DownloadsShell, item: &DownloadItem) {
    if let Some(uri) = item.local_file_uri.as_deref()
        && let Some(path) = local_uri_to_path(uri)
    {
        let _ = std::fs::remove_file(path);
    }
    if is_safe_file_name(&item.file_name) {
        let partial = downloads_dir(shell).join(format!("{}.part", item.file_name));
        let _ = std::fs::remove_file(partial);
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEnqueueRequest {
    pub content_type: String,
    pub video_id: String,
    pub parent_meta_id: String,
    pub parent_meta_type: String,
    pub title: String,
    pub logo: Option<String>,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub episode_title: Option<String>,
    pub episode_thumbnail: Option<String>,
    pub stream: StreamItem,
}

fn addon_subtitle_requests(
    api: &ActiveApi,
    request: &DownloadEnqueueRequest,
    source_url: &str,
) -> Vec<SubtitleAddonRequest> {
    let addons = api.repository().load().unwrap_or_default();
    nuvio_addons::subtitles::requests(
        &addons,
        &request.content_type,
        &request.video_id,
        &request.stream.behavior_hints,
        source_url,
    )
    .into_iter()
    .map(|item| SubtitleAddonRequest {
        url: item.url,
        addon_id: item.id,
        addon_name: item.source,
    })
    .collect()
}

fn enqueue(
    app: &AppHandle,
    api: &ActiveApi,
    shell: &DownloadsShell,
    request: DownloadEnqueueRequest,
) -> DownloadEnqueueResult {
    let _ = ensure_loaded(api, shell, Some(app));
    let direct_url = request
        .stream
        .playable_direct_url()
        .map(str::trim)
        .filter(|url| !url.trim().is_empty())
        .map(str::to_owned);
    let torrent_source = if direct_url.is_none() {
        let Some(info_hash) = request.stream.p2p_info_hash() else {
            return DownloadEnqueueResult::MissingUrl;
        };
        if !crate::p2p::load_settings(&api.shared()).p2p_enabled {
            return DownloadEnqueueResult::P2pDisabled;
        }
        Some(DownloadTorrentSource {
            info_hash,
            file_idx: request.stream.p2p_file_idx(),
            filename: request.stream.behavior_hints.filename.clone(),
            trackers: request.stream.p2p_trackers(),
        })
    } else {
        None
    };
    let source_url = direct_url
        .or_else(|| {
            torrent_source.as_ref().and_then(|source| {
                nuvio_engines::p2p::build_p2p_magnet_uri(&source.info_hash, &source.trackers).ok()
            })
        })
        .unwrap_or_default();
    if source_url.trim().is_empty() {
        return DownloadEnqueueResult::MissingUrl;
    }
    if request.stream.behavior_hints.clear_keys.is_some()
        || (torrent_source.is_none() && !is_supported_download_url(&source_url))
    {
        return DownloadEnqueueResult::UnsupportedFormat;
    }
    let now = now_ms();
    let logical_key = build_logical_key(
        &request.parent_meta_id,
        request.season_number,
        request.episode_number,
    );
    let profile_id = api.profile();
    let shared = api.shared();
    let mut replaced = false;
    let download_id;
    {
        let mut state = lock(&shell.inner.state);
        if let Some(existing) = state
            .items
            .iter()
            .find(|item| item.logical_content_key() == logical_key)
            .cloned()
        {
            replaced = true;
            cancel_task(&mut state, &existing.id);
            clear_torrent_runtime(&mut state, &existing.id);
            remove_completed_file(shell, &existing);
            state.items.retain(|item| item.id != existing.id);
        }
        state.next_ordinal += 1;
        download_id = next_download_id(now, state.next_ordinal);
    }
    let stream_title = request.stream.label().to_string();
    let stream_subtitle = request.stream.description.clone().or_else(|| {
        request
            .stream
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
    });
    let file_name = build_file_name(
        &request.title,
        request.season_number,
        request.episode_number,
        request.episode_title.as_deref(),
        &stream_title,
        torrent_source
            .as_ref()
            .and_then(|source| source.filename.as_deref())
            .unwrap_or(&source_url),
        request.stream.behavior_hints.filename.as_deref(),
        &download_id,
    );
    let source_headers = sanitize_request_headers(
        request
            .stream
            .behavior_hints
            .proxy_headers
            .as_ref()
            .and_then(|proxy| proxy.request.as_ref()),
    );
    let source_response_headers = sanitize_response_headers(
        request
            .stream
            .behavior_hints
            .proxy_headers
            .as_ref()
            .and_then(|proxy| proxy.response.as_ref()),
    );
    let subtitle_requests = addon_subtitle_requests(api, &request, &source_url);
    let item = DownloadItem {
        id: download_id.clone(),
        content_type: request.content_type.clone(),
        parent_meta_id: request.parent_meta_id.clone(),
        parent_meta_type: request.parent_meta_type.clone(),
        video_id: request.video_id.clone(),
        title: request.title.clone(),
        logo: request.logo.clone(),
        poster: request.poster.clone(),
        background: request.background.clone(),
        season_number: request.season_number,
        episode_number: request.episode_number,
        episode_title: request.episode_title.clone(),
        episode_thumbnail: request.episode_thumbnail.clone(),
        stream_title,
        stream_subtitle,
        provider_name: request.stream.addon_name.clone(),
        provider_addon_id: Some(request.stream.addon_id.clone()),
        source_url: source_url.clone(),
        source_headers,
        source_response_headers,
        torrent_source,
        subtitle_requests,
        source_subtitles: request.stream.external_subtitles.clone(),
        local_file_uri: None,
        file_name,
        status: DownloadStatus::Downloading,
        downloaded_bytes: 0,
        total_bytes: None,
        error_message: None,
        created_at_epoch_ms: now,
        updated_at_epoch_ms: now,
    };
    let items_after_insert = {
        let mut state = lock(&shell.inner.state);
        state.items.insert(0, item.clone());
        state.items.clone()
    };
    persist_items(&shared, profile_id, &items_after_insert);
    start_task(app.clone(), api.clone(), shell, item);
    emit_state(app, shell);
    if replaced {
        DownloadEnqueueResult::Replaced
    } else {
        DownloadEnqueueResult::Started
    }
}

// ---------------------------------------------------------------- subtitles

fn subtitle_directory(local_video_uri: &str) -> Option<PathBuf> {
    let video_path = local_uri_to_path(local_video_uri)?;
    Some(PathBuf::from(format!(
        "{}.subtitles",
        video_path.to_string_lossy()
    )))
}

fn subtitle_file(directory: &Path, file_name: &str) -> Option<PathBuf> {
    is_safe_file_name(file_name).then(|| directory.join(file_name))
}

fn read_subtitle_manifest(directory: &Path) -> DownloadSubtitleManifest {
    let Some(path) = subtitle_file(directory, "manifest.json") else {
        return DownloadSubtitleManifest::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|payload| serde_json::from_str::<DownloadSubtitleManifest>(&payload).ok())
        .unwrap_or_default()
}

fn write_subtitle_manifest(directory: &Path, manifest: &DownloadSubtitleManifest) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let path = subtitle_file(directory, "manifest.json").ok_or("Invalid subtitle manifest")?;
    let payload = serde_json::to_string(manifest).map_err(|error| error.to_string())?;
    std::fs::write(path, payload).map_err(|error| error.to_string())
}

pub(crate) fn local_subtitles_for_uri(local_video_uri: &str) -> Vec<StreamSubtitle> {
    if !local_video_uri.starts_with("file:") {
        return Vec::new();
    }
    let Some(directory) = subtitle_directory(local_video_uri) else {
        return Vec::new();
    };
    let manifest = read_subtitle_manifest(&directory);
    manifest
        .tracks
        .into_iter()
        .filter_map(|track| {
            let path = subtitle_file(&directory, &track.file_name)?;
            if !path.is_file() {
                return None;
            }
            Some(StreamSubtitle {
                url: path_to_file_uri(&path)?,
                language: track.language,
                name: track.name,
                headers: None,
            })
        })
        .collect()
}

fn subtitle_extension(body: &str, url: &str) -> String {
    let lower = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    for ext in ["srt", "vtt", "ass", "ssa", "ttml", "sub", "smi"] {
        if lower.ends_with(&format!(".{ext}")) {
            return ext.to_owned();
        }
    }
    let trimmed = body.trim_start_matches('\u{feff}').trim_start();
    if trimmed.to_ascii_uppercase().starts_with("WEBVTT") {
        "vtt".into()
    } else if trimmed.contains("[Script Info]") || trimmed.contains("Dialogue:") {
        "ass".into()
    } else if trimmed.starts_with("<?xml") || trimmed.contains("<tt") {
        "ttml".into()
    } else {
        "srt".into()
    }
}

async fn fetch_subtitle_body(
    client: &reqwest::Client,
    url: &str,
    headers: &Option<BTreeMap<String, String>>,
) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let mut builder = client.get(url).timeout(SUBTITLE_BODY_TIMEOUT);
    for (key, value) in headers.iter().flatten() {
        if !key.trim().is_empty() && !value.trim().is_empty() {
            builder = builder.header(key, value);
        }
    }
    let response = builder.send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    let body = body.trim_start_matches('\u{feff}').to_owned();
    if body.trim().is_empty() {
        return None;
    }
    if nuvio_player::autosync::parse_subtitle_cues(&body, Some(url)).is_empty() {
        return None;
    }
    Some(body)
}

async fn load_addon_subtitles(
    client: &reqwest::Client,
    requests: &[SubtitleAddonRequest],
) -> Vec<StreamSubtitle> {
    let futures = requests.iter().map(|request| {
        let client = client.clone();
        let request = request.clone();
        async move {
            let response = client
                .get(&request.url)
                .timeout(SUBTITLE_ADDON_TIMEOUT)
                .send()
                .await
                .ok()?;
            if !response.status().is_success() {
                return None;
            }
            let body = response.text().await.ok()?;
            let value: serde_json::Value = serde_json::from_str(&body).ok()?;
            let entries = value.get("subtitles")?.as_array()?;
            let mut subtitles = Vec::new();
            for entry in entries {
                let Some(object) = entry.as_object() else {
                    continue;
                };
                let text = |key: &str| {
                    object
                        .get(key)
                        .and_then(|value| match value {
                            serde_json::Value::String(text) => Some(text.trim().to_owned()),
                            serde_json::Value::Number(number) => Some(number.to_string()),
                            serde_json::Value::Bool(value) => Some(value.to_string()),
                            _ => None,
                        })
                        .filter(|value| !value.is_empty())
                };
                let Some(url) = text("url") else {
                    continue;
                };
                let Some(parsed) = url::Url::parse(&url).ok() else {
                    continue;
                };
                if !matches!(parsed.scheme(), "http" | "https") {
                    continue;
                }
                let raw_language = ["lang", "language", "languageCode", "locale", "label"]
                    .iter()
                    .find_map(|key| text(key))
                    .unwrap_or_else(|| "unknown".into());
                let language = nuvio_core::languages::normalize_language_code(&raw_language)
                    .unwrap_or_else(|| raw_language.clone());
                let display = format!(
                    "{} ({})",
                    nuvio_core::languages::language_display_label(Some(&raw_language)),
                    request.addon_name
                );
                subtitles.push(StreamSubtitle {
                    url,
                    language,
                    name: Some(display),
                    headers: None,
                });
            }
            Some(subtitles)
        }
    });
    join_all(futures).await.into_iter().flatten().flatten().collect()
}

async fn prepare_download_subtitles(client: &reqwest::Client, item: &DownloadItem, local_video_uri: &str) {
    let Some(directory) = subtitle_directory(local_video_uri) else {
        return;
    };
    let manifest = read_subtitle_manifest(&directory);
    let mut saved: Vec<DownloadedSubtitle> = manifest
        .tracks
        .iter()
        .filter(|track| subtitle_file(&directory, &track.file_name).is_some_and(|path| path.is_file()))
        .cloned()
        .collect();
    if manifest.complete && saved.len() == manifest.tracks.len() {
        return;
    }
    let mut next_file_index = saved
        .iter()
        .filter_map(|track| {
            track
                .file_name
                .split('.')
                .next()
                .and_then(|value| value.parse::<u32>().ok())
        })
        .max()
        .map(|index| index + 1)
        .unwrap_or(0);
    let addon_subtitles = load_addon_subtitles(client, &item.subtitle_requests).await;
    let mut pending: Vec<StreamSubtitle> = Vec::new();
    for subtitle in item.source_subtitles.iter().cloned().chain(addon_subtitles) {
        if pending.iter().any(|existing| existing.url == subtitle.url)
            || saved.iter().any(|track| track.source_url == subtitle.url)
        {
            continue;
        }
        pending.push(subtitle);
    }
    for batch in pending.chunks(SUBTITLE_BATCH_SIZE) {
        let fetches = batch.iter().map(|subtitle| {
            let client = client.clone();
            let subtitle = subtitle.clone();
            async move {
                let body = fetch_subtitle_body(&client, &subtitle.url, &subtitle.headers).await;
                (subtitle, body)
            }
        });
        for (subtitle, body) in join_all(fetches).await {
            let Some(body) = body else {
                continue;
            };
            let extension = subtitle_extension(&body, &subtitle.url);
            let file_name = format!("{next_file_index}.{extension}");
            next_file_index += 1;
            let Some(path) = subtitle_file(&directory, &file_name) else {
                continue;
            };
            if std::fs::create_dir_all(&directory).is_err() || std::fs::write(&path, &body).is_err() {
                continue;
            }
            saved.push(DownloadedSubtitle {
                source_url: subtitle.url.clone(),
                file_name,
                language: subtitle.language.clone(),
                name: subtitle.name.clone(),
            });
            let partial_manifest = DownloadSubtitleManifest {
                complete: false,
                tracks: saved.clone(),
            };
            let _ = write_subtitle_manifest(&directory, &partial_manifest);
        }
    }
    let complete_manifest = DownloadSubtitleManifest {
        complete: true,
        tracks: saved,
    };
    let _ = write_subtitle_manifest(&directory, &complete_manifest);
}

// ---------------------------------------------------------------- commands

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadWatchStatus {
    pub is_watched: bool,
    pub progress: f32,
    pub remaining_ms: i64,
}

#[tauri::command]
pub fn downloads_watch_statuses(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
) -> BTreeMap<String, DownloadWatchStatus> {
    let view = ensure_loaded(&api, &shell, None);
    let profile = api.profile();
    let entries = crate::watch_progress::current_entries(&app, &api.shared());
    let mut statuses = BTreeMap::new();
    for item in &view.items {
        let entry = nuvio_trackers::progress::progress_for_video(
            &entries,
            &item.video_id,
            Some(&item.parent_meta_id),
            item.season_number,
            item.episode_number,
        );
        let status = match entry {
            Some(entry) if !entry.is_effectively_completed() && entry.progress_fraction() > 0.0 => {
                DownloadWatchStatus {
                    is_watched: false,
                    progress: entry.progress_fraction(),
                    remaining_ms: if entry.duration_ms > 0 {
                        (entry.duration_ms - entry.last_position_ms).max(0)
                    } else {
                        0
                    },
                }
            }
            Some(entry) if entry.is_effectively_completed() => DownloadWatchStatus {
                is_watched: true,
                ..DownloadWatchStatus::default()
            },
            _ => DownloadWatchStatus {
                is_watched: crate::watched::is_watched(
                    &api,
                    profile,
                    &item.parent_meta_id,
                    &item.parent_meta_type,
                    item.season_number,
                    item.episode_number,
                ),
                ..DownloadWatchStatus::default()
            },
        };
        statuses.insert(item.id.clone(), status);
    }
    statuses
}

/// Whether a sign-out or an account deletion would delete downloaded videos on this device
/// (`DesktopStorage.wipe` deletes the downloads folder): a downloaded or in-progress item in any
/// profile of the session, or any file left in the folder.
pub(crate) fn device_has_downloads(api: &Arc<crate::api::ApiState>, root: &Path) -> bool {
    let listed = (1..=nuvio_sync::MAX_PROFILES).any(|profile| {
        load_items(api, profile)
            .iter()
            .any(|item| item.status != DownloadStatus::Failed)
    });
    listed
        || std::fs::read_dir(root)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false)
}

/// The sign-out and account deletion confirmations add a line when this is true (port-only, see
/// the ledger "Destructive operations audit fixes").
#[tauri::command]
pub fn downloads_device_has_downloads(api: ActiveApi, shell: State<'_, DownloadsShell>) -> bool {
    device_has_downloads(&api.shared(), downloads_dir(&shell))
}

/// `DownloadsRepository.onProfileChanged` (`ProfileRepository.selectProfile`): the selected
/// profile's list, reloaded when the profile or the account session changed.
pub(crate) fn on_profile_changed(app: &AppHandle, api: &ActiveApi) {
    let shell = app.state::<DownloadsShell>();
    let _ = ensure_loaded(api, &shell, Some(app));
}

#[tauri::command]
pub fn downloads_state(api: ActiveApi, shell: State<'_, DownloadsShell>) -> DownloadsUiState {
    ensure_loaded(&api, &shell, None)
}

#[tauri::command]
pub fn downloads_enqueue(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    request: DownloadEnqueueRequest,
) -> DownloadEnqueueResult {
    enqueue(&app, &api, &shell, request)
}

fn pause_one(app: &AppHandle, api: &ActiveApi, shell: &DownloadsShell, download_id: &str) -> bool {
    let _ = ensure_loaded(api, shell, Some(app));
    let profile_id = api.profile();
    let shared = api.shared();
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        let Some(item) = state.items.iter().find(|item| item.id == download_id).cloned() else {
            return false;
        };
        if item.status != DownloadStatus::Downloading {
            return false;
        }
        cancel_task(&mut state, download_id);
        clear_torrent_runtime(&mut state, download_id);
        if let Some(current) = state.items.iter_mut().find(|item| item.id == download_id) {
            current.status = DownloadStatus::Paused;
            current.updated_at_epoch_ms = now_ms();
            current.error_message = None;
            changed = true;
        }
    }
    if changed {
        persist_current(&shell.inner.state, &shared, profile_id);
        emit_state(app, shell);
    }
    changed
}

#[tauri::command]
pub fn downloads_pause(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    download_id: String,
) -> DownloadsUiState {
    let _ = pause_one(&app, &api, &shell, &download_id);
    ui_state(&lock(&shell.inner.state))
}

fn resume_one(app: &AppHandle, api: &ActiveApi, shell: &DownloadsShell, download_id: &str) -> bool {
    let _ = ensure_loaded(api, shell, Some(app));
    let profile_id = api.profile();
    let shared = api.shared();
    let to_start = {
        let mut state = lock(&shell.inner.state);
        let Some(index) = state.items.iter().position(|item| item.id == download_id) else {
            return false;
        };
        let status = state.items[index].status;
        if status != DownloadStatus::Paused && status != DownloadStatus::Failed {
            return false;
        }
        let reset = DownloadItem {
            status: DownloadStatus::Downloading,
            error_message: None,
            local_file_uri: None,
            updated_at_epoch_ms: now_ms(),
            ..state.items[index].clone()
        };
        state.items[index] = reset.clone();
        reset
    };
    persist_current(&shell.inner.state, &shared, profile_id);
    start_task(app.clone(), api.clone(), shell, to_start);
    emit_state(app, shell);
    true
}

#[tauri::command]
pub fn downloads_resume(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    download_id: String,
) -> DownloadsUiState {
    let _ = resume_one(&app, &api, &shell, &download_id);
    ui_state(&lock(&shell.inner.state))
}

#[tauri::command]
pub fn downloads_retry(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    download_id: String,
) -> DownloadsUiState {
    downloads_resume(app, api, shell, download_id)
}

#[tauri::command]
pub fn downloads_pause_all(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
) -> DownloadsUiState {
    let view = ensure_loaded(&api, &shell, Some(&app));
    for item in view
        .items
        .iter()
        .filter(|item| item.status == DownloadStatus::Downloading)
    {
        let _ = pause_one(&app, &api, &shell, &item.id);
    }
    ui_state(&lock(&shell.inner.state))
}

#[tauri::command]
pub fn downloads_resume_all(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
) -> DownloadsUiState {
    let view = ensure_loaded(&api, &shell, Some(&app));
    for item in view
        .items
        .iter()
        .filter(|item| item.status == DownloadStatus::Paused)
    {
        let _ = resume_one(&app, &api, &shell, &item.id);
    }
    ui_state(&lock(&shell.inner.state))
}

#[tauri::command]
pub fn downloads_cancel(
    app: AppHandle,
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    download_id: String,
) -> DownloadsUiState {
    let _ = ensure_loaded(&api, &shell, Some(&app));
    let profile_id = api.profile();
    let shared = api.shared();
    {
        let mut state = lock(&shell.inner.state);
        let Some(item) = state.items.iter().find(|item| item.id == download_id).cloned() else {
            return ui_state(&state);
        };
        cancel_task(&mut state, &download_id);
        clear_torrent_runtime(&mut state, &download_id);
        remove_completed_file(&shell, &item);
        state.items.retain(|item| item.id != download_id);
    }
    persist_current(&shell.inner.state, &shared, profile_id);
    emit_state(&app, &shell);
    ui_state(&lock(&shell.inner.state))
}

#[tauri::command]
pub fn downloads_playable_uri(app: AppHandle, api: ActiveApi, download_id: String) -> Option<String> {
    playable_uri_for_id(&app, &api, &download_id)
}

pub(crate) fn playable_uri_for_id(app: &AppHandle, api: &ActiveApi, download_id: &str) -> Option<String> {
    let shell = app.try_state::<DownloadsShell>()?;
    let _ = ensure_loaded(api, &shell, None);
    let profile_id = api.profile();
    let shared = api.shared();
    let mut changed = false;
    {
        let mut state = lock(&shell.inner.state);
        let index = state
            .items
            .iter()
            .position(|item| item.id == download_id && item.status == DownloadStatus::Completed)?;
        let item = state.items[index].clone();
        let uri = resolve_local_file_uri(&shell.inner.root, item.local_file_uri.as_deref(), &item.file_name)?;
        if Some(uri.as_str()) != item.local_file_uri.as_deref() {
            state.items[index].local_file_uri = Some(uri.clone());
            state.items[index].updated_at_epoch_ms = now_ms();
            changed = true;
        }
        drop(state);
        if changed {
            persist_current(&shell.inner.state, &shared, profile_id);
        }
        Some(uri)
    }
}

#[tauri::command]
pub fn downloads_find_playable(
    app: AppHandle,
    api: ActiveApi,
    parent_meta_id: String,
    season_number: Option<i32>,
    episode_number: Option<i32>,
    video_id: Option<String>,
) -> Option<DownloadItem> {
    find_playable_download(
        &app,
        &api,
        &parent_meta_id,
        season_number,
        episode_number,
        video_id.as_deref(),
    )
}

pub(crate) fn find_playable_download(
    app: &AppHandle,
    api: &ActiveApi,
    parent_meta_id: &str,
    season_number: Option<i32>,
    episode_number: Option<i32>,
    video_id: Option<&str>,
) -> Option<DownloadItem> {
    let shell = app.try_state::<DownloadsShell>()?;
    let view = ensure_loaded(api, &shell, None);
    let root = shell.inner.root.clone();
    let playable = |item: &DownloadItem| {
        item.status == DownloadStatus::Completed
            && resolve_local_file_uri(&root, item.local_file_uri.as_deref(), &item.file_name).is_some()
    };
    let normalized_video_id = video_id.map(str::trim).unwrap_or("");
    if !normalized_video_id.is_empty()
        && let Some(item) = view
            .items
            .iter()
            .find(|item| item.video_id == normalized_video_id && playable(item))
    {
        return Some(item.clone());
    }
    let normalized_parent = parent_meta_id.trim();
    if let (Some(season), Some(episode)) = (season_number, episode_number) {
        view.items
            .iter()
            .find(|item| {
                item.parent_meta_id == normalized_parent
                    && item.season_number == Some(season)
                    && item.episode_number == Some(episode)
                    && playable(item)
            })
            .cloned()
    } else {
        view.items
            .iter()
            .find(|item| {
                item.parent_meta_id == normalized_parent
                    && item.season_number.is_none()
                    && item.episode_number.is_none()
                    && playable(item)
            })
            .cloned()
    }
}

#[tauri::command]
pub fn downloads_local_subtitles(local_video_uri: String) -> Vec<StreamSubtitle> {
    local_subtitles_for_uri(&local_video_uri)
}

/// Playable completed download for the next-episode auto-play transition.
pub(crate) fn find_playable_for_transition(
    app: &AppHandle,
    api: &ActiveApi,
    parent_meta_id: &str,
    season: i32,
    episode: i32,
    video_id: &str,
) -> Option<(DownloadItem, String, Vec<StreamSubtitle>)> {
    let shell = app.try_state::<DownloadsShell>()?;
    let view = ensure_loaded(api, &shell, None);
    let item = view
        .items
        .iter()
        .find(|item| {
            item.status == DownloadStatus::Completed
                && ((!video_id.trim().is_empty() && item.video_id == video_id.trim())
                    || (item.parent_meta_id == parent_meta_id.trim()
                        && item.season_number == Some(season)
                        && item.episode_number == Some(episode)))
        })?
        .clone();
    let local_uri =
        resolve_local_file_uri(&shell.inner.root, item.local_file_uri.as_deref(), &item.file_name)?;
    let subtitles = local_subtitles_for_uri(&local_uri);
    Some((item, local_uri, subtitles))
}

#[tauri::command]
pub async fn downloads_prepare_subtitles(
    api: ActiveApi,
    shell: State<'_, DownloadsShell>,
    download_id: String,
) -> Result<Vec<StreamSubtitle>, String> {
    let _ = ensure_loaded(&api, &shell, None);
    let item = {
        let state = lock(&shell.inner.state);
        state
            .items
            .iter()
            .find(|item| item.id == download_id && item.status == DownloadStatus::Completed)
            .cloned()
    }
    .ok_or("Download not found")?;
    let uri = resolve_local_file_uri(&shell.inner.root, item.local_file_uri.as_deref(), &item.file_name)
        .ok_or("Downloaded file is missing")?;
    let client = make_subtitle_client();
    prepare_download_subtitles(&client, &item, &uri).await;
    Ok(local_subtitles_for_uri(&uri))
}

#[tauri::command]
pub fn downloads_open_directory(shell: State<'_, DownloadsShell>) -> bool {
    let directory = shell.inner.root.clone();
    let _ = std::fs::create_dir_all(&directory);
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg(&directory).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&directory).spawn();
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&directory).spawn();
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn item(source_url: &str, file_name: &str) -> DownloadItem {
        DownloadItem {
            id: "test".into(),
            title: "Test".into(),
            stream_title: "Test".into(),
            provider_name: "test".into(),
            source_url: source_url.into(),
            file_name: file_name.into(),
            ..DownloadItem::default()
        }
    }

    fn temp_root(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "nuvio-downloads-{label}-{}-{}-{}",
            std::process::id(),
            now_ms(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    type HttpHandler = Arc<dyn Fn(&[u8]) -> (u16, Vec<(String, String)>, Vec<u8>) + Send + Sync + 'static>;

    async fn spawn_http(handler: HttpHandler) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut buffer = [0u8; 4096];
                    loop {
                        let Ok(read) = stream.read(&mut buffer).await else {
                            return;
                        };
                        if read == 0 {
                            break;
                        }
                        request.extend_from_slice(&buffer[..read]);
                        if request.windows(4).any(|window| window == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let (status, headers, body) = handler(&request);
                    let mut response = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n");
                    for (key, value) in headers {
                        response.push_str(&format!("{key}: {value}\r\n"));
                    }
                    response.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.write_all(&body).await;
                    let _ = stream.shutdown().await;
                });
            }
        });
        format!("http://{address}")
    }

    fn request_path(request: &[u8]) -> String {
        String::from_utf8_lossy(request)
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("")
            .to_owned()
    }

    fn request_header(request: &[u8], name: &str) -> Option<String> {
        String::from_utf8_lossy(request).lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    }

    fn request_range(request: &[u8]) -> Option<u64> {
        request_header(request, "range")?
            .strip_prefix("bytes=")?
            .strip_suffix('-')?
            .parse()
            .ok()
    }

    fn session_api(root: &Path) -> ActiveApi {
        let database = Arc::new(nuvio_storage::Database::open(&root.join("account.db")).unwrap());
        let http = nuvio_net::HttpClient::new(nuvio_net::NetConfig::default()).unwrap();
        let images = nuvio_net::ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        ActiveApi::from_shared(Arc::new(crate::api::ApiState::new(database, http, images)))
    }

    fn previous_session_item() -> DownloadItem {
        let mut stale = item("https://example.invalid/a.mkv", "a_1.mkv");
        stale.id = "previous-account".into();
        stale.status = DownloadStatus::Completed;
        stale
    }

    /// Destructive-ops audit DEL-03: the next account session on the same profile index reads
    /// its own list (`selectProfile` → `DownloadsRepository.onProfileChanged`), never the
    /// previous session's items.
    #[test]
    fn a_new_session_on_the_same_profile_reads_its_own_downloads() {
        let previous_root = temp_root("del03-previous");
        let next_root = temp_root("del03-next");
        let shell = DownloadsShell::new(previous_root.clone());
        let previous = session_api(&previous_root);
        persist_items(&previous.shared(), 1, &[previous_session_item()]);
        assert_eq!(ensure_loaded(&previous, &shell, None).items.len(), 1);
        let next = session_api(&next_root);
        let view = ensure_loaded(&next, &shell, None);
        let _ = std::fs::remove_dir_all(&previous_root);
        let _ = std::fs::remove_dir_all(&next_root);
        assert!(view.items.is_empty(), "{:?}", view.items);
    }

    /// DEL-03: the account wipe drops the list; the next read comes from the database.
    #[test]
    fn clearing_the_account_state_drops_the_downloads_list() {
        let root = temp_root("del03-clear");
        let shell = DownloadsShell::new(root.clone());
        let api = session_api(&root);
        persist_items(&api.shared(), 1, &[previous_session_item()]);
        assert_eq!(ensure_loaded(&api, &shell, None).items.len(), 1);
        shell.clear_local_state();
        {
            let state = lock(&shell.inner.state);
            assert!(!state.loaded && state.items.is_empty() && state.tasks.is_empty());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Destructive-ops DEL-05: the confirmation warns when a sign-out would delete videos: a
    /// downloaded or in-progress item of any profile, or a file left in the folder.
    #[test]
    fn device_downloads_count_every_profile_and_leftover_files() {
        let root = temp_root("del05-warning");
        let downloads = root.join("downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let api = session_api(&root).shared();
        assert!(!device_has_downloads(&api, &downloads));
        let mut failed = previous_session_item();
        failed.status = DownloadStatus::Failed;
        persist_items(&api, 1, &[failed]);
        assert!(!device_has_downloads(&api, &downloads));
        let mut paused = previous_session_item();
        paused.status = DownloadStatus::Paused;
        persist_items(&api, 3, &[paused]);
        assert!(device_has_downloads(&api, &downloads));
        persist_items(&api, 3, &[]);
        std::fs::write(downloads.join("orphan.mkv"), b"video").unwrap();
        assert!(device_has_downloads(&api, &downloads));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn content_range_and_retry_delay_match_upstream() {
        assert_eq!(
            parse_content_range(Some("bytes 4-19/100")),
            Some(ContentRange {
                start: 4,
                end: 19,
                total: Some(100)
            })
        );
        assert_eq!(parse_content_range(Some("bytes 5-4/100")), None);
        assert_eq!(parse_content_range(Some("bytes 0-100/100")), None);
        assert_eq!(
            parse_content_range(Some("bytes 0-1/*")),
            Some(ContentRange {
                start: 0,
                end: 1,
                total: None
            })
        );
        assert_eq!(parse_content_range_total(Some("bytes 0-1/*")), None);
        assert_eq!(parse_content_range_total(Some("bytes 0-1/20")), Some(20));
        assert_eq!(
            resolve_total_bytes(4, true, Some("bytes 4-19/100"), Some(16)),
            Some(100)
        );
        assert_eq!(resolve_total_bytes(4, true, None, Some(16)), Some(20));
        assert_eq!(resolve_total_bytes(0, false, None, Some(16)), Some(16));
        let options = TransferOptions::default();
        assert_eq!(options.retry_delay(1), Duration::from_millis(2_000));
        assert_eq!(options.retry_delay(2), Duration::from_millis(4_000));
        assert_eq!(options.retry_delay(5), Duration::from_millis(30_000));
        assert_eq!(options.retry_delay(8), Duration::from_millis(30_000));
        assert_eq!(MAX_TRANSIENT_RETRIES, 10);
        assert_eq!(MAX_DOWNLOAD_ATTEMPTS, 3);
    }

    #[tokio::test]
    async fn dropped_connections_resume_from_partial_file() {
        let payload: Vec<u8> = (0..(3 * 1024 * 1024))
            .map(|index| ((index * 31 + 7) % 251) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new(StdMutex::new((0u32, Vec::<Option<u64>>::new())));
        let payload_for_server = payload.clone();
        let state_for_server = Arc::clone(&state);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let payload = payload_for_server.clone();
                let state = Arc::clone(&state_for_server);
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut buffer = [0u8; 4096];
                    loop {
                        let Ok(read) = stream.read(&mut buffer).await else {
                            return;
                        };
                        if read == 0 {
                            break;
                        }
                        request.extend_from_slice(&buffer[..read]);
                        if request.windows(4).any(|window| window == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let (index, range) = {
                        let mut guard = state.lock().unwrap();
                        let index = guard.0;
                        guard.0 += 1;
                        let range = request_range(&request);
                        guard.1.push(range);
                        (index, range)
                    };
                    let start = range.unwrap_or(0) as usize;
                    let remaining = payload.len() - start;
                    let mut headers = String::new();
                    if start > 0 {
                        headers.push_str(&format!(
                            "Content-Range: bytes {start}-{}/{}\r\n",
                            payload.len() - 1,
                            payload.len()
                        ));
                    }
                    let status = if start > 0 { 206 } else { 200 };
                    let head = format!(
                        "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {remaining}\r\n{headers}\r\n"
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    if index < 2 {
                        let _ = stream
                            .write_all(&payload[start..start + (512 * 1024).min(remaining)])
                            .await;
                        let _ = stream.shutdown().await;
                    } else {
                        let _ = stream.write_all(&payload[start..]).await;
                        let _ = stream.shutdown().await;
                    }
                });
            }
        });
        let root = temp_root("resume");
        let client = make_client();
        let file_name = "resume-test.mkv";
        let target = item(&format!("http://{address}/video.mkv"), file_name);
        let result = transfer_item(
            &client,
            &root,
            &target,
            None,
            TransferOptions {
                retry_base_ms: Some(1),
                ..TransferOptions::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(root.join(file_name)).unwrap(), payload);
        assert_eq!(result.total_bytes, Some(payload.len() as u64));
        let guard = state.lock().unwrap();
        assert_eq!(guard.0, 3);
        assert_eq!(guard.1.first(), Some(&None));
        assert!(
            guard
                .1
                .iter()
                .skip(1)
                .all(|value| value.is_some_and(|start| start > 0))
        );
        drop(guard);
        drop(root);
    }

    #[tokio::test]
    async fn resumes_only_when_response_starts_at_requested_byte() {
        let payload = b"complete video".to_vec();
        let ranges = Arc::new(StdMutex::new(Vec::<Option<u64>>::new()));
        let ranges_handler = Arc::clone(&ranges);
        let body = payload.clone();
        let base = spawn_http(Arc::new(move |request| {
            let range = request_range(request);
            ranges_handler.lock().unwrap().push(range);
            let headers = if range.is_some() {
                vec![(
                    "Content-Range".into(),
                    format!("bytes 0-{}/{}", body.len() - 1, body.len()),
                )]
            } else {
                Vec::new()
            };
            (if range.is_some() { 206 } else { 200 }, headers, body.clone())
        }))
        .await;
        let root = temp_root("range");
        let file_name = "range-test.mkv";
        std::fs::write(root.join(format!("{file_name}.part")), &payload[..4]).unwrap();
        let client = make_client();
        let target = item(&format!("{base}/video.mkv"), file_name);
        transfer_item(
            &client,
            &root,
            &target,
            None,
            TransferOptions {
                retry_base_ms: Some(1),
                ..TransferOptions::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(root.join(file_name)).unwrap(), payload);
        assert_eq!(ranges.lock().unwrap().clone(), vec![Some(4), None]);
        drop(root);
    }

    async fn zero_based_partial_response(first_response_limit: usize) {
        let payload = b"complete video".to_vec();
        let first_response_end = first_response_limit.min(payload.len());
        let requested_ranges = Arc::new(StdMutex::new(Vec::<Option<u64>>::new()));
        let ranges_handler = Arc::clone(&requested_ranges);
        let body = payload.clone();
        let payload_len = payload.len();
        let base = spawn_http(Arc::new(move |request| {
            let range = request_range(request);
            ranges_handler.lock().unwrap().push(range);
            let start = range.unwrap_or(0) as usize;
            let end = if range.is_none() {
                first_response_end
            } else {
                payload_len
            };
            let part = body[start..end].to_vec();
            (
                206,
                vec![(
                    "Content-Range".into(),
                    format!("bytes {start}-{}/{}", end - 1, payload_len),
                )],
                part,
            )
        }))
        .await;
        let root = temp_root("zero-based");
        let file_name = "full-range-test.mkv";
        let client = make_client();
        let target = item(&format!("{base}/video.mkv"), file_name);
        transfer_item(
            &client,
            &root,
            &target,
            None,
            TransferOptions {
                retry_base_ms: Some(1),
                ..TransferOptions::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(root.join(file_name)).unwrap(), payload);
        let expected = if first_response_end == payload.len() {
            vec![None]
        } else {
            vec![None, Some(first_response_end as u64)]
        };
        assert_eq!(requested_ranges.lock().unwrap().clone(), expected);
        drop(root);
    }

    #[tokio::test]
    async fn complete_zero_based_partial_response_satisfies_full_request() {
        zero_based_partial_response(usize::MAX).await;
    }

    #[tokio::test]
    async fn short_zero_based_partial_response_resumes_at_next_byte() {
        zero_based_partial_response(4).await;
    }

    #[tokio::test]
    async fn slow_download_reports_progress_about_once_per_second() {
        let chunk = 64 * 1024;
        let chunks = 10usize;
        let payload: Vec<u8> = (0..(chunk * chunks))
            .map(|index| ((index * 17 + 3) % 251) as u8)
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let payload_for_server = payload.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let payload = payload_for_server.clone();
                tokio::spawn(async move {
                    let mut request = [0u8; 4096];
                    let _ = stream.read(&mut request).await;
                    let head = format!(
                        "HTTP/1.1 200 X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    for index in 0..chunks {
                        let _ = stream
                            .write_all(&payload[index * chunk..(index + 1) * chunk])
                            .await;
                        let _ = stream.flush().await;
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    let _ = stream.shutdown().await;
                });
            }
        });
        let root = temp_root("progress");
        let file_name = "nuvio-progress-test.mkv";
        let reported = Arc::new(StdMutex::new(Vec::<i64>::new()));
        let reported_callback = Arc::clone(&reported);
        let progress: ProgressCallback = Arc::new(move |bytes, _| {
            reported_callback.lock().unwrap().push(bytes);
        });
        let client = make_client();
        let target = item(&format!("http://{address}/video.mkv"), file_name);
        transfer_item(
            &client,
            &root,
            &target,
            Some(&progress),
            TransferOptions::default(),
        )
        .await
        .unwrap();
        let reports = reported.lock().unwrap().clone();
        assert!(
            (3..=5).contains(&reports.len()),
            "expected a handful of progress reports, got {}",
            reports.len()
        );
        let mut sorted = reports.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, reports);
        assert_eq!(reports.last(), Some(&(payload.len() as i64)));
        drop(root);
    }

    #[tokio::test]
    async fn slow_body_outlives_short_header_timeout_with_a_single_request() {
        let chunk = 4096usize;
        let chunks = 8usize;
        let payload: Vec<u8> = (0..(chunk * chunks))
            .map(|index| ((index * 13 + 5) % 251) as u8)
            .collect();
        let requests = Arc::new(AtomicU64::new(0));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let payload_for_server = payload.clone();
        let requests_for_server = Arc::clone(&requests);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let payload = payload_for_server.clone();
                requests_for_server.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let mut request = [0u8; 4096];
                    let _ = stream.read(&mut request).await;
                    let head = format!(
                        "HTTP/1.1 200 X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    for index in 0..chunks {
                        tokio::time::sleep(Duration::from_millis(80)).await;
                        let _ = stream
                            .write_all(&payload[index * chunk..(index + 1) * chunk])
                            .await;
                        let _ = stream.flush().await;
                    }
                    let _ = stream.shutdown().await;
                });
            }
        });
        let root = temp_root("header-timeout");
        let file_name = "slow-body.mkv";
        let client = make_client();
        let target = item(&format!("http://{address}/video.mkv"), file_name);
        let options = TransferOptions {
            header_timeout: Duration::from_millis(120),
            retry_attempts: 0,
            retry_base_ms: Some(1),
            ..TransferOptions::default()
        };
        transfer_item(&client, &root, &target, None, options)
            .await
            .unwrap();
        assert_eq!(std::fs::read(root.join(file_name)).unwrap(), payload);
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        drop(root);
    }

    #[tokio::test]
    async fn download_errors_never_include_url_host_or_query() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let url = format!("http://{address}/private/path/video.mkv?token=secret-query");
        let root = temp_root("error-url");
        let client = make_client();
        let target = item(&url, "error.mkv");
        let error = transfer_item(
            &client,
            &root,
            &target,
            None,
            TransferOptions {
                header_timeout: Duration::from_millis(200),
                retry_attempts: 0,
                retry_base_ms: Some(1),
                ..TransferOptions::default()
            },
        )
        .await
        .unwrap_err();
        let message = match error {
            TransferError::Fatal(message) | TransferError::Transient(message) => message,
            TransferError::Paused => panic!("unexpected pause"),
        };
        let address_text = address.to_string();
        for forbidden in [
            "http",
            "127.0.0.1",
            address_text.as_str(),
            "secret-query",
            "/private/path",
        ] {
            assert!(
                !message.contains(forbidden),
                "error message leaked {forbidden:?}: {message}"
            );
        }

        let slow_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow_address = slow_listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = slow_listener.accept().await {
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request).await;
                tokio::time::sleep(Duration::from_secs(2)).await;
                let _ = stream.shutdown().await;
            }
        });
        let timeout_url = format!("http://{slow_address}/secret-path/video.mkv?token=timeout-secret");
        let timed_out = item(&timeout_url, "timeout.mkv");
        let error = transfer_item(
            &client,
            &root,
            &timed_out,
            None,
            TransferOptions {
                header_timeout: Duration::from_millis(80),
                retry_attempts: 0,
                retry_base_ms: Some(1),
                ..TransferOptions::default()
            },
        )
        .await
        .unwrap_err();
        let message = match error {
            TransferError::Fatal(message) | TransferError::Transient(message) => message,
            TransferError::Paused => panic!("unexpected pause"),
        };
        assert_eq!(message, "Download request timed out");
        assert!(!message.contains("timeout-secret"));
        drop(root);
    }

    #[tokio::test]
    async fn subtitle_prepare_local_and_headers_match_upstream() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_owned();
        let srt_body = srt.clone();
        let subtitle_paths = Arc::new(StdMutex::new(Vec::<String>::new()));
        let subtitle_paths_handler = Arc::clone(&subtitle_paths);
        let subtitle_base = spawn_http(Arc::new(move |request| {
            let path = request_path(request);
            subtitle_paths_handler.lock().unwrap().push(path.clone());
            match path.as_str() {
                "/english" => (200, Vec::new(), srt_body.as_bytes().to_vec()),
                "/french" => {
                    if request_header(request, "authorization").as_deref() == Some("Bearer subtitle") {
                        (
                            200,
                            Vec::new(),
                            b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nBonjour\n".to_vec(),
                        )
                    } else {
                        (401, Vec::new(), Vec::new())
                    }
                }
                "/invalid" => (200, Vec::new(), b"<html>Access denied</html>".to_vec()),
                _ => (503, Vec::new(), Vec::new()),
            }
        }))
        .await;
        let addon_paths = Arc::new(StdMutex::new(Vec::<String>::new()));
        let addon_paths_handler = Arc::clone(&addon_paths);
        let subtitle_url = format!("{subtitle_base}/english");
        let addon_base = spawn_http(Arc::new(move |request| {
            let path = request_path(request);
            addon_paths_handler.lock().unwrap().push(path);
            let body = serde_json::json!({
                "subtitles": [
                    {"id": "english", "url": subtitle_url, "lang": "eng"}
                ]
            });
            (200, Vec::new(), body.to_string().into_bytes())
        }))
        .await;
        let root = temp_root("subtitles");
        let video_path = root.join("offline-episode.mkv");
        std::fs::write(&video_path, b"video").unwrap();
        let video_uri = path_to_file_uri(&video_path).unwrap();
        let client = make_subtitle_client();
        let download = DownloadItem {
            source_subtitles: vec![
                StreamSubtitle {
                    url: format!("{subtitle_base}/french"),
                    language: "fr".into(),
                    name: Some("French".into()),
                    headers: Some(BTreeMap::from([(
                        "Authorization".into(),
                        "Bearer subtitle".into(),
                    )])),
                },
                StreamSubtitle {
                    url: format!("{subtitle_base}/invalid"),
                    language: "en".into(),
                    name: Some("invalid".into()),
                    headers: None,
                },
                StreamSubtitle {
                    url: format!("{subtitle_base}/missing"),
                    language: "en".into(),
                    name: Some("missing".into()),
                    headers: None,
                },
            ],
            subtitle_requests: vec![SubtitleAddonRequest {
                url: format!("{addon_base}/subtitles/series/tt123%3A1%3A2.json"),
                addon_id: "synthetic".into(),
                addon_name: "Synthetic Subtitles".into(),
            }],
            ..item("https://cdn.invalid/video.mkv", "offline-episode.mkv")
        };
        prepare_download_subtitles(&client, &download, &video_uri).await;
        let tracks = local_subtitles_for_uri(&video_uri);
        assert_eq!(
            tracks
                .iter()
                .map(|track| track.language.as_str())
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["en", "fr"])
        );
        let english = tracks.iter().find(|track| track.language == "en").unwrap();
        assert!(
            english
                .name
                .as_deref()
                .unwrap_or("")
                .contains("Synthetic Subtitles")
        );
        assert!(english.url.starts_with("file:"));
        assert!(english.headers.is_none());
        let french = tracks.iter().find(|track| track.language == "fr").unwrap();
        assert!(french.url.ends_with(".vtt"));
        let local_path = local_uri_to_path(&french.url).unwrap();
        assert!(
            !nuvio_player::autosync::parse_subtitle_cues(&std::fs::read_to_string(local_path).unwrap(), None)
                .is_empty()
        );
        let first_snapshot = tracks.clone();
        prepare_download_subtitles(&client, &download, &video_uri).await;
        assert_eq!(local_subtitles_for_uri(&video_uri), first_snapshot);
        assert_eq!(
            addon_paths
                .lock()
                .unwrap()
                .iter()
                .filter(|path| path.as_str() == "/subtitles/series/tt123%3A1%3A2.json")
                .count(),
            1
        );
        assert_eq!(
            subtitle_paths
                .lock()
                .unwrap()
                .iter()
                .filter(|path| path.as_str() == "/french")
                .count(),
            1
        );
        // Removing the file makes localSubtitles ignore the track.
        let french_path = local_uri_to_path(&french.url).unwrap();
        std::fs::remove_file(french_path).unwrap();
        assert_eq!(local_subtitles_for_uri(&video_uri).len(), 1);
        drop(root);
    }

    #[test]
    fn torrent_lock_is_shared_per_canonical_info_hash() {
        let a = torrent_download_lock("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        let b = torrent_download_lock("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let c = torrent_download_lock("BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB");
        assert!(Arc::ptr_eq(&a, &b));
        assert!(!Arc::ptr_eq(&a, &c));
    }

    #[test]
    fn torrent_runtime_store_clears_stats_and_queued_on_finish_or_abort() {
        let mut state = StateInner::default();
        set_torrent_queued(&mut state, "d1", true);
        set_torrent_stats(
            &mut state,
            "d1",
            DownloadTorrentStats {
                connected_peers: 3,
                connected_seeds: 1,
                download_rate_bytes_per_second: 100,
            },
        );
        let view = ui_state(&state);
        assert_eq!(view.queued_torrent_ids, vec!["d1".to_string()]);
        assert_eq!(view.torrent_stats["d1"].connected_peers, 3);
        assert!(clear_torrent_runtime(&mut state, "d1"));
        let view = ui_state(&state);
        assert!(view.queued_torrent_ids.is_empty());
        assert!(view.torrent_stats.is_empty());
    }

    struct FakeAttempt {
        results: std::collections::VecDeque<(Result<TransferResult, TransferError>, u64)>,
        partial: Arc<std::sync::atomic::AtomicU64>,
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl TorrentAttempt for FakeAttempt {
        fn attempt<'a>(
            &'a mut self,
        ) -> futures::future::BoxFuture<'a, Result<TransferResult, TransferError>> {
            Box::pin(async move {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let (result, progress) = self.results.pop_front().expect("attempt");
                self.partial
                    .fetch_add(progress, std::sync::atomic::Ordering::SeqCst);
                result
            })
        }
    }

    #[tokio::test]
    async fn torrent_retry_reopens_on_progress_and_rethrows_without_progress() {
        let partial = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut retry = FakeAttempt {
            results: std::collections::VecDeque::from([
                (Err(TransferError::Fatal("closed".into())), 10),
                (
                    Ok(TransferResult {
                        local_file_uri: "file:///x".into(),
                        total_bytes: Some(10),
                    }),
                    0,
                ),
            ]),
            partial: partial.clone(),
            calls: calls.clone(),
        };
        let value = run_torrent_attempts(&mut retry, &|| partial.load(std::sync::atomic::Ordering::SeqCst))
            .await
            .unwrap();
        assert_eq!(value.local_file_uri, "file:///x");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);

        let partial = Arc::new(std::sync::atomic::AtomicU64::new(5));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut fail = FakeAttempt {
            results: std::collections::VecDeque::from([
                (Err(TransferError::Transient("stalled".into())), 0),
                (Err(TransferError::Transient("should not run".into())), 0),
            ]),
            partial: partial.clone(),
            calls: calls.clone(),
        };
        let error = run_torrent_attempts(&mut fail, &|| partial.load(std::sync::atomic::Ordering::SeqCst))
            .await
            .unwrap_err();
        assert!(matches!(error, TransferError::Transient(message) if message == "stalled"));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn torrent_queue_toggles_around_contended_lock() {
        let torrent_lock = torrent_download_lock("CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC");
        let held = torrent_lock.clone().lock_owned().await;
        let changes = Arc::new(StdMutex::new(Vec::new()));
        let changes_task = changes.clone();
        let lock_task = torrent_lock.clone();
        let task = tokio::spawn(async move {
            acquire_torrent_permit(lock_task, |queued| {
                lock(&changes_task).push(queued);
            })
            .await
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(*lock(&changes), vec![true]);
        drop(held);
        let permit = task.await.unwrap();
        assert_eq!(*lock(&changes), vec![true, false]);
        drop(permit);
    }
}
