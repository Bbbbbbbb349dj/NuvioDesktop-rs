//! Simkl as a tracking provider (`SimklApplicationAdapters.kt`: `SimklWatchedSyncAdapter`,
//! `SimklProgressRepository`, `SimklTrackingProgressProvider`; `SimklMutationRepository` and
//! `SimklAnimeWatchedFallback.kt` at `upstream/Dev` @ `3bc13a527`). The rules live in
//! `nuvio_trackers::simkl`.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nuvio_trackers::WatchProgressEntry;
use nuvio_trackers::simkl::models::{SimklAnimeIdPreference, SimklSyncState};
use nuvio_trackers::simkl::mutations::{
    SimklMutationReceipt, SimklMutationService, receipt_result, simkl_history_push_items,
};
use nuvio_trackers::simkl::projections::{is_watched_by_anime_fallback, resolve_anime_episode_for_simkl};
use nuvio_trackers::simkl::sync_repository::SimklRefreshOrigin;
use nuvio_trackers::simkl::{SimklApiRequest, SimklHttpMethod};
use nuvio_trackers::tracking::{TrackingProviderId, WatchProgressSource, effective_watch_progress_source};
use nuvio_trackers::tracking_media::{
    TrackingHistoryItem, TrackingMediaReference, TrackingMutationResult, TrackingRefreshIntent,
    TrackingScrobbleAction, TrackingScrobbleEvent,
};
use nuvio_trackers::watched::WatchedItem;
use tauri::{AppHandle, Manager};

use crate::api::ApiState;
use crate::auth::Shell;
use crate::simkl::{Bound, SimklShell};

/// `SIMKL_PLAYBACK_PROGRESS_KEY_PREFIX`.
const PLAYBACK_PROGRESS_KEY_PREFIX: &str = "simkl-playback:";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `SimklSnapshotProjectionCache` of the progress entries.
#[derive(Default)]
struct ProjectionCache {
    key: Option<(u64, i64)>,
    entries: Vec<WatchProgressEntry>,
}

/// The Simkl provider state of the process.
#[derive(Default)]
pub struct SimklTracking {
    progress: Mutex<ProjectionCache>,
    /// `SimklAnimeWatchedFallback.optimisticallyRemoved`.
    optimistically_removed: Mutex<HashSet<String>>,
}

impl SimklTracking {
    pub(crate) fn memory_stats(&self) -> Vec<(&'static str, usize, usize)> {
        let entries = lock(&self.progress).entries.clone();
        let progress_bytes = serde_json::to_vec(&entries).map(|value| value.len()).unwrap_or(0);
        let removed = lock(&self.optimistically_removed);
        let removed_bytes = removed.iter().map(|key| key.len() + 24).sum::<usize>();
        vec![
            ("simkl.progress.cache", entries.len(), progress_bytes),
            ("simkl.progress.removed", removed.len(), removed_bytes),
        ]
    }
}

/// `TrackingProgressSnapshot` (`SimklProgressUiState`).
pub(crate) struct ProgressSnapshot {
    pub entries: Vec<WatchProgressEntry>,
    pub hidden: HashSet<String>,
    pub has_loaded_remote_progress: bool,
}

fn bound(app: &AppHandle, api: &Arc<ApiState>) -> Bound {
    app.state::<SimklShell>().bound(app, api)
}

fn tracking(app: &AppHandle) -> tauri::State<'_, SimklTracking> {
    app.state::<SimklTracking>()
}

fn preference(api: &ApiState) -> SimklAnimeIdPreference {
    crate::tracking::load_settings(api).simkl_anime_id_preference
}

/// Simkl is the effective watch progress source (selected and connected).
pub(crate) fn is_active(api: &ApiState) -> bool {
    let settings = crate::tracking::load_settings(api);
    effective_watch_progress_source(settings.watch_progress_source, |provider| {
        provider == TrackingProviderId::Simkl && crate::simkl::is_connected(api)
    }) == WatchProgressSource::Simkl
}

/// The provider's `changes`: every sync state change updates the views that read it, and the
/// optimistic removals end with the snapshot that confirms them.
pub(crate) fn on_sync_changed(app: &AppHandle) {
    lock(&tracking(app).optimistically_removed).clear();
    let _ = tauri::Emitter::emit(app, crate::tracking_ratings::EVENT_TRACKING_RATINGS, ());
    let Some(api) = app.state::<Shell>().active() else {
        return;
    };
    if is_active(&api) {
        crate::watch_progress::on_provider_changed(app, &api);
        crate::watched::notify(app, api.profile());
        crate::watched::spawn_extra_keys_check(app);
    }
}

// ---- `SimklTrackingProgressProvider` / `SimklProgressRepository` ----

/// `snapshot`.
pub(crate) fn snapshot(app: &AppHandle, api: &Arc<ApiState>) -> ProgressSnapshot {
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    let state: SimklSyncState = bound.sync.state();
    let preference = preference(api);
    let entries = {
        let tracking = tracking(app);
        let mut cache = lock(&tracking.progress);
        let key = (state.revision, state.projection_version);
        if cache.key != Some(key) {
            cache.entries = state.snapshot.progress_entries(preference);
            cache.key = Some(key);
        }
        cache.entries.clone()
    };
    ProgressSnapshot {
        entries,
        hidden: state
            .snapshot
            .hidden_content_index(preference)
            .canonical_content_ids
            .into_iter()
            .collect(),
        has_loaded_remote_progress: state.has_loaded && state.error_message.is_none(),
    }
}

/// Calendar target inputs: show-id siblings and hidden content ids from the active projection.
pub(crate) fn calendar_tracking_inputs(
    app: &AppHandle,
    api: &Arc<ApiState>,
) -> (
    std::collections::HashMap<String, HashSet<String>>,
    HashSet<String>,
) {
    let bound = bound(app, api);
    let state: SimklSyncState = bound.sync.state();
    let preference = preference(api);
    let siblings = state
        .snapshot
        .show_id_siblings(preference)
        .into_iter()
        .map(|(id, values)| (id, values.into_iter().collect()))
        .collect();
    let hidden = state
        .snapshot
        .hidden_content_index(preference)
        .canonical_content_ids
        .into_iter()
        .collect();
    (siblings, hidden)
}

/// `refresh`: always `simklProgressRefreshIntent` (automatic), the cadence decides.
pub(crate) async fn refresh(app: &AppHandle, api: &Arc<ApiState>) {
    bound(app, api)
        .sync
        .refresh(TrackingRefreshIntent::Automatic, SimklRefreshOrigin::Progress)
        .await;
}

pub(crate) fn spawn_refresh(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(api) = app.state::<Shell>().active() else {
            return;
        };
        if is_active(&api) {
            refresh(&app, &api).await;
        }
    });
}

/// `removeProgress`: deletes the Simkl playback sessions of `entries`; the removed ones leave
/// the snapshot.
pub(crate) async fn remove_progress(app: &AppHandle, api: &Arc<ApiState>, entries: &[WatchProgressEntry]) {
    let mut session_ids: Vec<i64> = Vec::new();
    for entry in entries {
        if let Some(id) = entry
            .progress_key
            .as_deref()
            .and_then(|key| key.strip_prefix(PLAYBACK_PROGRESS_KEY_PREFIX))
            .and_then(|id| id.parse::<i64>().ok())
            .filter(|id| *id > 0)
            && !session_ids.contains(&id)
        {
            session_ids.push(id);
        }
    }
    if session_ids.is_empty() {
        return;
    }
    let bound = bound(app, api);
    let mut removed = Vec::new();
    for session_id in session_ids {
        let request = SimklApiRequest::new(SimklHttpMethod::Delete, format!("/sync/playback/{session_id}"));
        match bound.api.execute(&request).await {
            Ok(_) => removed.push(session_id),
            Err(error) if error.is_cancelled() => return,
            Err(error) => log::warn!(
                "Failed to remove Simkl playback: status={:?} code={}",
                error.status(),
                error.error_code().unwrap_or("transport_failure")
            ),
        }
    }
    bound.sync.commit_playback_removal(&removed).await;
}

/// `normalizeParentContentId`.
pub(crate) fn normalize_parent_content_id(
    app: &AppHandle,
    api: &Arc<ApiState>,
    parent_content_id: &str,
) -> String {
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    bound
        .sync
        .state()
        .snapshot
        .resolve_canonical_content_id(parent_content_id, preference(api))
        .unwrap_or_else(|| parent_content_id.to_string())
}

/// `isHiddenFromProgress`.
pub(crate) fn is_hidden_from_progress(app: &AppHandle, api: &Arc<ApiState>, content_id: &str) -> bool {
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    bound
        .sync
        .state()
        .snapshot
        .is_hidden_from_continue_watching(content_id, preference(api))
}

// ---- `SimklAnimeWatchedFallback` ----

/// `SimklAnimeWatchedFallback`: the source, the snapshot and the optimistic removals read once per
/// screen.
pub(crate) struct AnimeWatchedFallback {
    source: WatchProgressSource,
    snapshot: nuvio_trackers::simkl::models::SimklSyncSnapshot,
    removed: HashSet<String>,
}

impl AnimeWatchedFallback {
    /// `isWatched`: an episode of a franchise-parent anime page, checked through its video id.
    pub(crate) fn is_watched(&self, video_id: &str, episode: i32) -> bool {
        is_watched_by_anime_fallback(self.source, &self.snapshot, &self.removed, video_id, episode)
    }
}

/// The fallback while Simkl is the watched source (connected and selected). Another source's
/// history must not take Simkl's anime marks: a series they complete is marked watched on every
/// connected tracker.
pub(crate) fn anime_watched_fallback(app: &AppHandle, api: &Arc<ApiState>) -> Option<AnimeWatchedFallback> {
    if !is_active(api) {
        return None;
    }
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    Some(AnimeWatchedFallback {
        source: WatchProgressSource::Simkl,
        snapshot: bound.sync.state().snapshot,
        removed: lock(&tracking(app).optimistically_removed).clone(),
    })
}

// ---- `SimklWatchedSyncAdapter` ----

/// The watched items and extra keys of the Simkl snapshot.
pub(crate) struct WatchedProjection {
    pub items: Vec<WatchedItem>,
    pub extra_watched_keys: BTreeSet<String>,
}

/// `SimklWatchedSyncAdapter.observeExtraWatchedKeys`: the anime and movie alternate keys of the
/// current snapshot without a network refresh.
pub(crate) fn current_extra_watched_keys(app: &AppHandle, api: &Arc<ApiState>) -> BTreeSet<String> {
    let bound = bound(app, api);
    let snapshot = bound.sync.state().snapshot;
    let preference = preference(api);
    snapshot
        .anime_alternate_watched_keys(preference)
        .into_iter()
        .chain(snapshot.movie_alternate_watched_keys(preference))
        .collect()
}

/// `pull` + `pullExtraWatchedKeys`.
pub(crate) async fn pull_watched(app: &AppHandle, api: &Arc<ApiState>) -> WatchedProjection {
    let bound = bound(app, api);
    bound
        .sync
        .refresh(TrackingRefreshIntent::Automatic, SimklRefreshOrigin::WatchedItems)
        .await;
    let snapshot = bound.sync.state().snapshot;
    let preference = preference(api);
    let extra_watched_keys = snapshot
        .anime_alternate_watched_keys(preference)
        .into_iter()
        .chain(snapshot.movie_alternate_watched_keys(preference))
        .collect();
    WatchedProjection {
        items: snapshot.watched_projection(preference).items,
        extra_watched_keys,
    }
}

/// `push`: episode and film marks go to the Simkl history; whole-series marks never do.
pub(crate) async fn push_watched(app: &AppHandle, api: &Arc<ApiState>, items: &[WatchedItem]) {
    if items.is_empty() {
        return;
    }
    let pushable = simkl_history_push_items(items);
    if pushable.is_empty() {
        log::info!(
            "Skipped {} Simkl history items: nothing but whole-series marks",
            items.len()
        );
        return;
    }
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    let snapshot = bound.sync.state().snapshot;
    let preference = preference(api);
    let history: Vec<TrackingHistoryItem> = pushable
        .iter()
        .map(|item| TrackingHistoryItem {
            media: snapshot.media_reference(
                preference,
                &item.id,
                &item.kind,
                Some(&item.name),
                item.release_info.as_deref(),
                item.season,
                item.episode,
                None,
                item.video_id.as_deref(),
                item.poster.as_deref(),
            ),
            watched_at_epoch_ms: Some(item.marked_at_epoch_ms),
        })
        .collect();
    report("watched", add_to_history(app, &bound, history).await);
}

/// `delete`: only episode marks are removed from the Simkl history; their video ids stay
/// unwatched for the anime fallback until the next snapshot.
pub(crate) async fn delete_watched(app: &AppHandle, api: &Arc<ApiState>, items: &[WatchedItem]) {
    let episodes: Vec<&WatchedItem> = items
        .iter()
        .filter(|item| item.season.is_some() && item.episode.is_some())
        .collect();
    if episodes.is_empty() {
        return;
    }
    {
        let tracking = tracking(app);
        let mut removed = lock(&tracking.optimistically_removed);
        removed.extend(episodes.iter().filter_map(|item| item.video_id.clone()));
    }
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    let snapshot = bound.sync.state().snapshot;
    let preference = preference(api);
    let media: Vec<TrackingMediaReference> = episodes
        .iter()
        .map(|item| {
            let reference = snapshot.media_reference(
                preference,
                &item.id,
                &item.kind,
                Some(&item.name),
                item.release_info.as_deref(),
                item.season,
                item.episode,
                None,
                item.video_id.as_deref(),
                None,
            );
            resolve_anime_episode_for_simkl(&snapshot.enrich_media_reference(&reference))
        })
        .collect();
    report("watched", remove_from_history(app, &bound, &media).await);
}

fn report(what: &str, result: Result<TrackingMutationResult, String>) {
    match result {
        Ok(result) if !result.is_complete() => log::warn!(
            "Simkl could not match {} of {} {what} items",
            result.not_found_count,
            result.attempted_count
        ),
        Ok(_) => {}
        Err(error) => log::warn!("Simkl {what} history not updated: {error}"),
    }
}

// ---- `SimklMutationRepository` ----

/// `onMutationCommitted`: the receipt goes into the snapshot; a write Simkl may have expanded
/// starts a sync.
async fn commit(bound: &Bound, receipt: Option<SimklMutationReceipt>) -> TrackingMutationResult {
    let Some(receipt) = receipt else {
        return TrackingMutationResult::default();
    };
    bound.sync.commit_mutation(&receipt).await;
    if receipt.requires_reconciliation {
        let sync = Arc::clone(&bound.sync);
        tauri::async_runtime::spawn(async move {
            sync.refresh(TrackingRefreshIntent::Invalidated, SimklRefreshOrigin::Mutation)
                .await;
        });
    }
    receipt_result(Some(&receipt))
}

/// `addToHistory`: references enriched from the snapshot, anime episodes in Simkl's terms.
async fn add_to_history(
    app: &AppHandle,
    bound: &Bound,
    items: Vec<TrackingHistoryItem>,
) -> Result<TrackingMutationResult, String> {
    let _ = app;
    let snapshot = bound.sync.state().snapshot;
    let resolved: Vec<TrackingHistoryItem> = items
        .into_iter()
        .map(|item| TrackingHistoryItem {
            media: resolve_anime_episode_for_simkl(&snapshot.enrich_media_reference(&item.media)),
            ..item
        })
        .collect();
    let service = SimklMutationService::new(Arc::clone(&bound.api));
    let receipt = service
        .add_to_history(&resolved)
        .await
        .map_err(|error| error.to_string())?;
    Ok(commit(bound, receipt).await)
}

/// `removeFromHistory`.
async fn remove_from_history(
    app: &AppHandle,
    bound: &Bound,
    items: &[TrackingMediaReference],
) -> Result<TrackingMutationResult, String> {
    let _ = app;
    let service = SimklMutationService::new(Arc::clone(&bound.api));
    let receipt = service
        .remove_from_history(items)
        .await
        .map_err(|error| error.to_string())?;
    Ok(commit(bound, receipt).await)
}

/// `scrobble`: the reference enriched from the snapshot; a pause or stop answer goes into the
/// snapshot.
pub(crate) async fn scrobble(
    app: &AppHandle,
    api: &Arc<ApiState>,
    action: TrackingScrobbleAction,
    event: TrackingScrobbleEvent,
) -> Result<(), String> {
    let bound = bound(app, api);
    if !bound.auth.is_authenticated() {
        return Ok(());
    }
    bound.sync.ensure_loaded();
    let enriched = bound.sync.state().snapshot.enrich_media_reference(&event.media);
    let event = TrackingScrobbleEvent {
        media: resolve_anime_episode_for_simkl(&enriched),
        ..event
    };
    let service = SimklMutationService::new(Arc::clone(&bound.api));
    let result = service
        .scrobble(action, &event)
        .await
        .map_err(|error| error.to_string())?;
    if action != TrackingScrobbleAction::Start {
        bound.sync.commit_scrobble(&result).await;
    }
    Ok(())
}

// ---- `SimklRatings` (`TrackingRatingProvider`) ----

/// `rating`.
pub(crate) fn rating(app: &AppHandle, api: &Arc<ApiState>, media: &TrackingMediaReference) -> Option<f64> {
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    nuvio_trackers::simkl::ratings::rating(&bound.sync.state().snapshot, media, preference(api))
}

/// `rate`: `/sync/ratings` (or `/remove`); without `not_found` items the rating is committed to
/// the snapshot, or the snapshot refreshes when it has no entry for the title.
pub(crate) async fn rate(
    app: &AppHandle,
    api: &Arc<ApiState>,
    media: &TrackingMediaReference,
    rating: Option<i32>,
) -> Result<bool, String> {
    let bound = bound(app, api);
    bound.sync.ensure_loaded();
    let preference = preference(api);
    let snapshot = bound.sync.state().snapshot;
    let enriched = snapshot.enrich_media_reference(media);
    let entry = nuvio_trackers::simkl::ratings::rating_entry(&snapshot, media, preference);
    let mut request = SimklApiRequest::new(
        SimklHttpMethod::Post,
        if rating.is_none() {
            "/sync/ratings/remove"
        } else {
            "/sync/ratings"
        },
    );
    request.body = nuvio_trackers::simkl::ratings::build_rating_body(&enriched, entry, rating);
    request.retry_policy = nuvio_trackers::simkl::SimklRetryPolicy::SyncWrite;
    let response = bound
        .api
        .execute(&request)
        .await
        .map_err(|error| error.to_string())?;
    let not_found = nuvio_trackers::simkl::ratings::not_found_count(&response.body);
    if not_found == 0 {
        let media = media.clone();
        let mut missing = false;
        bound
            .sync
            .commit_with(|current, now| {
                let rated_at = nuvio_trackers::simkl::mutations::epoch_ms_to_utc_iso(now);
                let next = nuvio_trackers::simkl::ratings::with_rating(
                    current, &media, rating, rated_at, preference,
                );
                missing = next.is_none();
                next
            })
            .await;
        if missing {
            let sync = Arc::clone(&bound.sync);
            tauri::async_runtime::spawn(async move {
                sync.refresh(
                    nuvio_trackers::tracking_media::TrackingRefreshIntent::Invalidated,
                    SimklRefreshOrigin::Mutation,
                )
                .await;
            });
        }
    }
    Ok(not_found == 0)
}
