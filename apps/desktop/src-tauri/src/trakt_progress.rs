//! `TraktProgressRepository` + `TraktTrackingProgressProvider`: the Trakt watch progress the
//! Home Continue Watching row reads while Trakt is the effective progress source
//! (`WatchProgressRepository.activeProgressProvider`). The rules live in
//! `nuvio_trackers::trakt_progress`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::StreamExt;
use nuvio_trackers::tracking::{TrackingProviderId, WatchProgressSource, effective_watch_progress_source};
use nuvio_trackers::trakt::TraktClient;
use nuvio_trackers::trakt_progress::{
    self as rules, HISTORY_MAX_PAGES, HISTORY_MAX_PAGES_ALL, HISTORY_PAGE_LIMIT, METADATA_FETCH_CONCURRENCY,
    METADATA_FETCH_TIMEOUT_MS, METADATA_HYDRATION_LIMIT, OPTIMISTIC_PROGRESS_TTL_MS,
    REFRESH_BASE_INTERVAL_MS, TRAKT_WATCHED_MAX_ATTEMPTS, TRAKT_WATCHED_MAX_RESPONSE_BODY_BYTES,
    TraktHiddenItem, TraktHistoryEpisodeItem, TraktHistoryMovieItem, TraktLastActivitiesResponse,
    TraktPlaybackItem, TraktRawResponse, TraktWatchedShowSnapshotItem, WATCHED_MAX_PAGES, WATCHED_PAGE_LIMIT,
    WATCHED_SHOW_SNAPSHOT_CACHE_TTL_MS, WATCHED_SHOWS_EXTENDED, WatchedShowCaches,
};
use nuvio_trackers::{WatchProgressEntry, trakt_ids};
use tauri::{AppHandle, Emitter, Manager};

use crate::api::ApiState;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    nuvio_core::release_date::now_epoch_ms()
}

/// `TraktProgressUiState` plus the repository's caches, for one profile.
#[derive(Default)]
struct Inner {
    profile: i32,
    /// Bumped on profile changes and invalidations, so older refreshes drop their results.
    generation: u64,
    remote: Vec<WatchProgressEntry>,
    optimistic: HashMap<String, (WatchProgressEntry, i64)>,
    hidden: HashSet<String>,
    caches: WatchedShowCaches,
    has_loaded_remote: bool,
    /// A refresh of this state has started; afterwards only the 60 s poll retries a failed one
    /// (`refreshIfActivityChanged`), not every read.
    refresh_started: bool,
    is_loading: bool,
    error: Option<String>,
    activity_fingerprint: Option<String>,
    episode_activity_fingerprint: Option<String>,
    episode_fetched_at: HashMap<String, i64>,
    episode_attempted_at: HashMap<String, i64>,
    episode_in_flight: HashSet<String>,
}

#[derive(Default)]
pub struct TraktProgress {
    inner: Mutex<Inner>,
    /// `inFlightRefresh`: one refresh at a time.
    refresh: tokio::sync::Mutex<()>,
}

/// What the Home Continue Watching row reads from the active provider (`WatchProgressUiState`
/// and the provider policies `HomeScreen` applies).
pub struct ProviderProgressView {
    pub entries: Vec<WatchProgressEntry>,
    pub hidden: HashSet<String>,
    pub cutoff_epoch_ms: Option<i64>,
    pub has_loaded_remote: bool,
}

/// `effectiveWatchProgressSource` with the stored settings and the Trakt session.
pub fn is_active(api: &ApiState) -> bool {
    let settings = crate::tracking::load_settings(api);
    effective_watch_progress_source(settings.watch_progress_source, |provider| {
        provider == TrackingProviderId::Trakt && crate::trakt::is_connected(api)
    }) == WatchProgressSource::Trakt
}

impl TraktProgress {
    pub(crate) fn memory_stats(&self, profile: i32) -> Vec<(&'static str, usize, usize)> {
        let inner = lock(&self.inner);
        if inner.profile != profile {
            return vec![("trakt.progress.remote", 0, 0), ("trakt.progress.caches", 0, 0)];
        }
        let remote_bytes = serde_json::to_vec(&inner.remote)
            .map(|value| value.len())
            .unwrap_or(0);
        let optimistic_bytes = serde_json::to_vec(&inner.optimistic)
            .map(|value| value.len())
            .unwrap_or(0);
        let hidden_bytes = inner.hidden.iter().map(|key| key.len() + 24).sum::<usize>();
        let caches_bytes = serde_json::to_vec(&inner.caches.episodes_by_id)
            .map(|value| value.len())
            .unwrap_or(0)
            + serde_json::to_vec(&inner.caches.trakt_path_id_by_id)
                .map(|value| value.len())
                .unwrap_or(0)
            + serde_json::to_vec(&inner.caches.siblings)
                .map(|value| value.len())
                .unwrap_or(0);
        let cache_entries = inner.caches.episodes_by_id.len()
            + inner.caches.trakt_path_id_by_id.len()
            + inner.caches.siblings.len();
        vec![
            (
                "trakt.progress.remote",
                inner.remote.len() + inner.optimistic.len() + inner.hidden.len(),
                remote_bytes + optimistic_bytes + hidden_bytes,
            ),
            (
                "trakt.progress.caches",
                cache_entries + inner.episode_fetched_at.len() + inner.episode_attempted_at.len(),
                caches_bytes,
            ),
        ]
    }

    fn state(&self, profile: i32) -> MutexGuard<'_, Inner> {
        let mut inner = lock(&self.inner);
        if inner.profile != profile {
            // `onProfileChanged`.
            let generation = inner.generation + 1;
            *inner = Inner {
                profile,
                generation,
                ..Inner::default()
            };
        }
        inner
    }

    /// `publishProgressState`: the remote rows merged with the live optimistic ones.
    fn published(inner: &mut Inner) -> Vec<WatchProgressEntry> {
        let now = now_ms();
        inner.optimistic.retain(|_, (_, expires)| *expires > now);
        if inner.optimistic.is_empty() {
            let mut entries = inner.remote.clone();
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.last_updated_epoch_ms));
            return entries;
        }
        rules::merge_newest_by_video_id(
            inner
                .remote
                .iter()
                .cloned()
                .chain(inner.optimistic.values().map(|(entry, _)| entry.clone())),
        )
    }

    /// `TraktProgressRepository.getShowIdSiblings`: each watched-show id's sibling ids (with
    /// `__ambiguous__` for ids two shows share) from the profile's last watched snapshot; empty
    /// before the first one.
    pub fn show_id_siblings(&self, profile: i32) -> HashMap<String, HashSet<String>> {
        let inner = lock(&self.inner);
        if inner.profile != profile {
            return HashMap::new();
        }
        inner
            .caches
            .siblings
            .iter()
            .map(|(id, siblings)| (id.clone(), siblings.iter().cloned().collect()))
            .collect()
    }

    /// The Continue Watching view while Trakt is the progress source; the first call for a
    /// profile starts its refresh.
    pub fn view(&self, app: &AppHandle, api: &Arc<ApiState>) -> ProviderProgressView {
        let profile = api.profile();
        let (entries, hidden, start, has_loaded_remote) = {
            let mut inner = self.state(profile);
            let start = !inner.has_loaded_remote
                && !inner.refresh_started
                && !inner.is_loading
                && inner.error.is_none();
            let entries = Self::published(&mut inner);
            let hidden = inner.hidden.clone();
            (entries, hidden, start, inner.has_loaded_remote)
        };
        if start {
            spawn_refresh(app, false);
        }
        let days = crate::tracking::load_settings(api).continue_watching_days_cap;
        ProviderProgressView {
            entries,
            hidden,
            cutoff_epoch_ms: rules::continue_watching_cutoff_epoch_ms(days, now_ms()),
            has_loaded_remote,
        }
    }

    /// The provider snapshot's entries without starting a refresh (used by provider remove).
    pub(crate) fn snapshot_entries(&self, api: &ApiState) -> Vec<WatchProgressEntry> {
        let profile = api.profile();
        let mut inner = self.state(profile);
        Self::published(&mut inner)
    }

    /// `clearLocalState` from the account wipe (`WatchProgressRepository.kt:364`, via
    /// `LocalAccountDataCleaner.kt:53`): whichever profile the state holds is emptied, and
    /// running refreshes drop their results.
    fn reset(&self) -> i32 {
        let mut inner = lock(&self.inner);
        let profile = inner.profile;
        let generation = inner.generation + 1;
        *inner = Inner {
            profile,
            generation,
            ..Inner::default()
        };
        profile
    }

    /// The account wipe's `clearLocalState`.
    pub fn clear_all(&self, app: &AppHandle) {
        let profile = self.reset();
        notify(app, profile);
    }

    /// `clearLocalState`.
    pub fn clear_local_state(&self, app: &AppHandle, profile: i32) {
        {
            let mut inner = self.state(profile);
            let generation = inner.generation + 1;
            *inner = Inner {
                profile,
                generation,
                ..Inner::default()
            };
        }
        notify(app, profile);
    }

    /// `isShowHiddenFromProgress`.
    pub fn is_hidden(&self, profile: i32, content_id: &str) -> bool {
        let inner = self.state(profile);
        inner.caches.is_hidden(&inner.hidden, content_id)
    }

    /// `applyOptimisticProgress`.
    pub fn apply_optimistic_progress(&self, app: &AppHandle, profile: i32, entry: &WatchProgressEntry) {
        let entry = entry.normalized_completion();
        {
            let mut inner = self.state(profile);
            let now = now_ms();
            inner.optimistic.retain(|_, (_, expires)| *expires > now);
            let replace = inner.optimistic.get(&entry.video_id).is_none_or(|(existing, _)| {
                nuvio_trackers::progress::should_replace_progress_snapshot_entry(existing, &entry)
            });
            if replace {
                inner.optimistic.insert(
                    entry.video_id.clone(),
                    (entry.clone(), now + OPTIMISTIC_PROGRESS_TTL_MS),
                );
            }
            if entry.is_completed
                && let (Some(season), Some(episode)) = (entry.season_number, entry.episode_number)
            {
                inner
                    .caches
                    .update_watched_episode(&entry.parent_meta_id, season, episode, true);
            }
        }
        notify(app, profile);
    }

    /// `TraktTrackingProgressProvider.applyOptimisticRemoval(entries)` (`:116-126`): every listed
    /// row, distinct by `(parentMetaId, seasonNumber, episodeNumber)`, leaves the snapshot before
    /// the background deletes run (`WatchProgressRepository.kt:1262-1268`), with the guards of
    /// `TraktProgressRepository.applyOptimisticRemoval` (`:553-561`).
    pub(crate) fn apply_optimistic_removal_of(&self, profile: i32, entries: &[WatchProgressEntry]) {
        let mut seen = HashSet::new();
        for entry in entries {
            let content_id = entry.parent_meta_id.trim();
            if content_id.is_empty()
                || !rules::has_complete_trakt_episode_context(entry.season_number, entry.episode_number)
                || !seen.insert((content_id.to_string(), entry.season_number, entry.episode_number))
            {
                continue;
            }
            self.apply_optimistic_removal(profile, content_id, entry.season_number, entry.episode_number);
        }
    }

    /// `applyOptimisticRemoval(contentId, season, episode)`.
    fn apply_optimistic_removal(
        &self,
        profile: i32,
        content_id: &str,
        season: Option<i32>,
        episode: Option<i32>,
    ) {
        let mut inner = self.state(profile);
        let matches = |entry: &WatchProgressEntry| {
            rules::matches_trakt_removal_context(entry, content_id, season, episode)
        };
        inner.optimistic.retain(|_, (entry, _)| !matches(entry));
        inner.remote.retain(|entry| !matches(entry));
        if let (Some(season), Some(episode)) = (season, episode) {
            inner
                .caches
                .update_watched_episode(content_id, season, episode, false);
        }
    }
}

fn notify(app: &AppHandle, profile: i32) {
    #[derive(Clone, serde::Serialize)]
    struct Changed {
        profile: i32,
    }
    let _ = app.emit(crate::watch_progress::EVENT_WATCH_PROGRESS, Changed { profile });
}

async fn authorized(api: &ApiState) -> Option<(TraktClient, String)> {
    crate::trakt::authorized_client(api).await
}

async fn get(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    path: &str,
) -> Result<TraktRawResponse, String> {
    client
        .send_raw(
            api.addon_client().http(),
            token,
            "GET",
            path,
            TRAKT_WATCHED_MAX_RESPONSE_BODY_BYTES,
        )
        .await
}

async fn get_ok(api: &ApiState, client: &TraktClient, token: &str, path: &str) -> Result<String, String> {
    let response = get(api, client, token, path).await?;
    if (200..=299).contains(&response.status) {
        Ok(response.body)
    } else {
        Err(format!("Trakt GET {path} failed (HTTP {})", response.status))
    }
}

fn decode<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, String> {
    serde_json::from_str(body).map_err(|error| error.to_string())
}

/// `refreshAsync`.
pub fn spawn_refresh(app: &AppHandle, invalidate: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        if invalidate {
            invalidate_and_refresh(&app, &api).await;
        } else {
            refresh_now(&app, &api).await;
        }
    });
}

/// `invalidateAndRefresh`.
pub async fn invalidate_and_refresh(app: &AppHandle, api: &Arc<ApiState>) {
    {
        let progress = app.state::<TraktProgress>();
        let mut inner = progress.state(api.profile());
        inner.generation += 1;
        inner.activity_fingerprint = None;
        inner.episode_activity_fingerprint = None;
        inner.episode_fetched_at.clear();
        inner.episode_attempted_at.clear();
        inner.episode_in_flight.clear();
    }
    refresh_now(app, api).await;
}

/// `refreshNow` / `refreshNowInternal`.
pub async fn refresh_now(app: &AppHandle, api: &Arc<ApiState>) {
    let progress = app.state::<TraktProgress>();
    let _guard = progress.refresh.lock().await;
    let profile = api.profile();
    let Some((client, token)) = authorized(api).await else {
        {
            let mut inner = progress.state(profile);
            let generation = inner.generation + 1;
            *inner = Inner {
                profile,
                generation,
                ..Inner::default()
            };
        }
        notify(app, profile);
        return;
    };
    let generation = {
        let mut inner = progress.state(profile);
        inner.is_loading = true;
        inner.error = None;
        inner.refresh_started = true;
        inner.generation
    };
    let current = |progress: &TraktProgress| progress.state(profile).generation == generation;

    let Ok(playback) = fetch_playback_entries(api, &client, &token).await else {
        if current(&progress) {
            let mut inner = progress.state(profile);
            // The activity fingerprint already counts this change; forget it so the next poll
            // tries again.
            inner.activity_fingerprint = None;
            inner.is_loading = false;
            inner.error = Some("trakt_progress_load_failed".into());
        }
        notify(app, profile);
        return;
    };
    if !current(&progress) {
        return;
    }
    {
        let mut inner = progress.state(profile);
        inner.remote = if inner.remote.is_empty() {
            playback.clone()
        } else {
            rules::merge_newest_by_video_id(inner.remote.iter().cloned().chain(playback.iter().cloned()))
        };
        // `hasLoadedRemoteProgress = false` until the history part lands
        // (`TraktProgressRepository.kt:372-377`).
        inner.has_loaded_remote = false;
    }
    notify(app, profile);

    let (history, seeds, hidden) = tokio::join!(
        fetch_history_entries(api, &client, &token),
        fetch_watched_show_seed_entries(app, api, &client, &token),
        fetch_hidden_show_ids(api, &client, &token),
    );
    let completed = match (history, seeds) {
        (Ok(history), Ok(seeds)) => Some(history.into_iter().chain(seeds).collect::<Vec<_>>()),
        _ => None,
    };
    if !current(&progress) {
        return;
    }
    let Some(completed) = completed else {
        // `hasLoadedRemoteProgress = false` (`TraktProgressRepository.kt:394-401`): the next 60 s
        // poll refreshes again (`refreshIfActivityChanged`, `:262-267`).
        let mut inner = progress.state(profile);
        inner.is_loading = false;
        inner.has_loaded_remote = false;
        drop(inner);
        notify(app, profile);
        return;
    };
    let visible = {
        let mut inner = progress.state(profile);
        if let Some(hidden) = hidden {
            inner.hidden = hidden;
        }
        inner.remote = rules::merge_newest_by_video_id(playback.into_iter().chain(completed));
        // `reconcileOptimisticProgress`.
        let remote_by_id: HashMap<String, WatchProgressEntry> = inner
            .remote
            .iter()
            .map(|entry| (entry.video_id.clone(), entry.clone()))
            .collect();
        let now = now_ms();
        inner.optimistic.retain(|video_id, (optimistic, expires)| {
            *expires > now
                && remote_by_id
                    .get(video_id)
                    .is_none_or(|remote| !rules::remote_confirms_optimistic_entry(remote, optimistic))
        });
        inner.is_loading = false;
        inner.has_loaded_remote = true;
        TraktProgress::published(&mut inner)
    };
    notify(app, profile);
    if !visible.is_empty() {
        hydrate(app, api, profile, generation, visible).await;
    }
}

/// `fetchPlaybackEntries`.
async fn fetch_playback_entries(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
) -> Result<Vec<WatchProgressEntry>, String> {
    let (movies, episodes) = tokio::join!(
        get_ok(api, client, token, "/sync/playback/movies"),
        get_ok(api, client, token, "/sync/playback/episodes"),
    );
    let now = now_ms();
    let movies: Vec<TraktPlaybackItem> = decode(&movies?)?;
    let episodes: Vec<TraktPlaybackItem> = decode(&episodes?)?;
    let entries = movies
        .iter()
        .enumerate()
        .filter_map(|(index, item)| rules::map_playback_movie(item, index, now))
        .chain(
            episodes
                .iter()
                .enumerate()
                .filter_map(|(index, item)| rules::map_playback_episode(item, index, now)),
        );
    Ok(rules::merge_newest_by_video_id(entries))
}

fn recent_watch_cutoff_ms(api: &ApiState) -> Option<i64> {
    rules::continue_watching_cutoff_epoch_ms(
        crate::tracking::load_settings(api).continue_watching_days_cap,
        now_ms(),
    )
}

/// `fetchHistoryEntries`: the recent episode history (failing as a whole) and movie history.
async fn fetch_history_entries(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
) -> Result<Vec<WatchProgressEntry>, String> {
    let cutoff = recent_watch_cutoff_ms(api);
    let start_at = cutoff
        .map(|cutoff| format!("&start_at={}", rules::epoch_ms_to_trakt_iso(cutoff)))
        .unwrap_or_default();
    let max_pages = if cutoff.is_none() {
        HISTORY_MAX_PAGES_ALL
    } else {
        HISTORY_MAX_PAGES
    };
    let now = now_ms();
    let episode_history = rules::collect_recent_trakt_episode_history(
        max_pages,
        cutoff,
        |page| {
            let path = format!("/sync/history/episodes?page={page}&limit={HISTORY_PAGE_LIMIT}{start_at}");
            async move {
                get(api, client, token, &path).await.unwrap_or(TraktRawResponse {
                    status: 0,
                    ..TraktRawResponse::default()
                })
            }
        },
        decode::<Vec<TraktHistoryEpisodeItem>>,
        |item, index| rules::map_history_episode(item, index, now),
    );
    let movie_history = async {
        let body = get_ok(
            api,
            client,
            token,
            &format!("/sync/history/movies?limit={HISTORY_PAGE_LIMIT}{start_at}"),
        )
        .await?;
        let mut seen = HashSet::new();
        Ok::<_, String>(
            decode::<Vec<TraktHistoryMovieItem>>(&body)?
                .iter()
                .enumerate()
                .filter_map(|(index, item)| rules::map_history_movie(item, index, now))
                .filter(|entry| cutoff.is_none_or(|cutoff| entry.last_updated_epoch_ms >= cutoff))
                .filter(|entry| seen.insert(entry.video_id.clone()))
                .collect::<Vec<_>>(),
        )
    };
    let (episodes, movies) = tokio::join!(episode_history, movie_history);
    let episodes = episodes.ok_or("Trakt episode history request failed")?;
    Ok(rules::merge_newest_by_video_id(
        episodes.into_iter().chain(movies?),
    ))
}

/// `TraktWatchedPageClient.get`: a GET retried once on 429/5xx (`Retry-After`, else backoff).
pub(crate) async fn get_watched_page(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    path: &str,
) -> Result<TraktRawResponse, String> {
    for attempt in 0..TRAKT_WATCHED_MAX_ATTEMPTS {
        let answer = get(api, client, token, path).await?;
        if (200..=299).contains(&answer.status) {
            return Ok(answer);
        }
        if !rules::is_transient_trakt_watched_status(answer.status)
            || attempt == TRAKT_WATCHED_MAX_ATTEMPTS - 1
        {
            return Err(format!("Trakt watched request failed: {}", answer.status));
        }
        let retry_after = answer
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .map(|(_, value)| value.clone());
        let delay = rules::trakt_watched_retry_delay_ms(attempt, retry_after.as_deref());
        tokio::time::sleep(Duration::from_millis(delay.max(0) as u64)).await;
    }
    Err("Trakt watched request exhausted without a response".into())
}

/// `fetchPages` / `fetchWatchedMoviePages`: every page of a `/sync/watched/...` list.
pub(crate) async fn fetch_watched_pages<T: serde::de::DeserializeOwned>(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    path: impl Fn(u32) -> String,
    exceeded: &str,
) -> Result<Vec<T>, String> {
    let mut items = Vec::new();
    let mut page = 1;
    while page <= WATCHED_MAX_PAGES {
        let response = get_watched_page(api, client, token, &path(page)).await?;
        let page_items: Vec<T> = decode(&response.body)?;
        let page_count = response.header_int("x-pagination-page-count");
        if page_items.is_empty() {
            break;
        }
        items.extend(page_items);
        if page_count.is_some_and(|count| page as i32 >= count) {
            break;
        }
        page += 1;
    }
    if page > WATCHED_MAX_PAGES {
        return Err(exceeded.into());
    }
    Ok(items)
}

/// `CachedWatchedShowSnapshot`: credential, fetch time and items.
type CachedWatchedShows = (String, i64, Arc<Vec<TraktWatchedShowSnapshotItem>>);

/// `TraktWatchedShowSnapshotStore`: the `/sync/watched/shows` snapshot shared by the progress
/// and watched providers, cached 15 s per credential; one fetch at a time, so concurrent
/// callers share it.
#[derive(Default)]
struct WatchedShowSnapshotStore {
    /// (credential, fetched at, items).
    cached: Mutex<Option<CachedWatchedShows>>,
    generation: Mutex<u64>,
    fetch: tokio::sync::Mutex<()>,
}

static WATCHED_SHOW_SNAPSHOTS: std::sync::LazyLock<WatchedShowSnapshotStore> =
    std::sync::LazyLock::new(WatchedShowSnapshotStore::default);

fn cached_watched_shows(credential: &str) -> Option<Arc<Vec<TraktWatchedShowSnapshotItem>>> {
    let now = now_ms();
    lock(&WATCHED_SHOW_SNAPSHOTS.cached)
        .as_ref()
        .filter(|(key, fetched_at, _)| {
            key == credential && (0..=WATCHED_SHOW_SNAPSHOT_CACHE_TTL_MS).contains(&(now - fetched_at))
        })
        .map(|(_, _, items)| Arc::clone(items))
}

/// `TraktWatchedShowSnapshotRepository.get`.
pub(crate) async fn watched_shows_snapshot(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
) -> Result<Arc<Vec<TraktWatchedShowSnapshotItem>>, String> {
    if let Some(items) = cached_watched_shows(token) {
        return Ok(items);
    }
    let _fetch = WATCHED_SHOW_SNAPSHOTS.fetch.lock().await;
    if let Some(items) = cached_watched_shows(token) {
        return Ok(items);
    }
    let generation = *lock(&WATCHED_SHOW_SNAPSHOTS.generation);
    let items: Vec<TraktWatchedShowSnapshotItem> = fetch_watched_pages(
        api,
        client,
        token,
        |page| {
            format!(
                "/sync/watched/shows?page={page}&limit={WATCHED_PAGE_LIMIT}&extended={WATCHED_SHOWS_EXTENDED}"
            )
        },
        "Trakt watched shows exceeded max pages",
    )
    .await?;
    let items = Arc::new(items);
    if *lock(&WATCHED_SHOW_SNAPSHOTS.generation) == generation {
        *lock(&WATCHED_SHOW_SNAPSHOTS.cached) = Some((token.to_owned(), now_ms(), Arc::clone(&items)));
    }
    Ok(items)
}

/// `TraktWatchedShowSnapshotRepository.clear`.
pub(crate) fn clear_watched_shows_snapshot() {
    *lock(&WATCHED_SHOW_SNAPSHOTS.generation) += 1;
    *lock(&WATCHED_SHOW_SNAPSHOTS.cached) = None;
}

/// `fetchWatchedShowSeedEntries`: one completed seed per watched show; also refreshes the
/// watched-shows caches.
async fn fetch_watched_show_seed_entries(
    app: &AppHandle,
    api: &ApiState,
    client: &TraktClient,
    token: &str,
) -> Result<Vec<WatchProgressEntry>, String> {
    let use_furthest =
        crate::watch_progress::load_preferences(api, api.profile()).up_next_from_furthest_episode;
    let shows = watched_shows_snapshot(api, client, token).await?;
    let caches = WatchedShowCaches::from_items(&shows);
    let now = now_ms();
    let mut seeds = caches.fix_ambiguous_seeds(
        shows
            .iter()
            .filter_map(|item| rules::map_watched_show_seed(item, use_furthest, now))
            .collect(),
    );
    seeds.sort_by_key(|entry| std::cmp::Reverse(entry.last_updated_epoch_ms));
    app.state::<TraktProgress>().state(api.profile()).caches = caches;
    Ok(seeds)
}

/// `fetchHiddenShowIds`: `None` when a page fails, so the last hidden set stays.
async fn fetch_hidden_show_ids(api: &ApiState, client: &TraktClient, token: &str) -> Option<HashSet<String>> {
    let items = rules::read_all_trakt_pages(
        1000,
        |page, limit| async move {
            get_ok(
                api,
                client,
                token,
                &format!("/users/hidden/dropped?type=show&page={page}&limit={limit}"),
            )
            .await
        },
        decode::<Vec<TraktHiddenItem>>,
    )
    .await?;
    Some(rules::hidden_show_ids(&items))
}

/// `hydrateEntriesFromAddonMeta`: artwork and episode details from the addons' meta, for up
/// to 110 titles, five at a time, 3.5 s each.
async fn hydrate(
    app: &AppHandle,
    api: &Arc<ApiState>,
    profile: i32,
    generation: u64,
    entries: Vec<WatchProgressEntry>,
) {
    // `groupBy` keeps the first-seen order.
    let mut groups: Vec<((String, String), Vec<WatchProgressEntry>)> = Vec::new();
    for entry in entries {
        let key = (entry.parent_meta_type.clone(), entry.parent_meta_id.clone());
        match groups.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, group)) => group.push(entry),
            None => groups.push((key, vec![entry])),
        }
    }
    let mut results = futures::stream::iter(groups.into_iter().take(METADATA_HYDRATION_LIMIT))
        .map(|((kind, id), entries)| {
            let api = Arc::clone(api);
            async move {
                let meta = tokio::time::timeout(
                    Duration::from_millis(METADATA_FETCH_TIMEOUT_MS),
                    crate::api::fetch_meta(&api, rules::hydration_meta_type(&kind), &id),
                )
                .await
                .ok()
                .and_then(Result::ok);
                (meta, entries)
            }
        })
        .buffer_unordered(METADATA_FETCH_CONCURRENCY);
    let progress = app.state::<TraktProgress>();
    while let Some((meta, entries)) = results.next().await {
        let Some(meta) = meta else { continue };
        // An episode the meta lists under other numbers is found through
        // `TraktEpisodeMappingService.resolveAddonEpisodeMapping`.
        let mut hydrated = Vec::with_capacity(entries.len());
        for entry in &entries {
            let direct = match (entry.season_number, entry.episode_number) {
                (Some(season), Some(episode)) => meta
                    .videos
                    .iter()
                    .any(|video| video.season == Some(season) && video.episode == Some(episode)),
                _ => true,
            };
            let remapped = if direct {
                None
            } else {
                app.state::<crate::trakt_episode_mapping::TraktEpisodeMapping>()
                    .resolve_addon_episode_mapping(
                        api,
                        &entry.parent_meta_id,
                        "series",
                        entry.season_number,
                        entry.episode_number,
                        entry.episode_title.as_deref(),
                    )
                    .await
                    .map(|mapped| (mapped.season, mapped.episode))
            };
            hydrated.push(rules::hydrate_entry_with_meta(entry, &meta, remapped));
        }
        let changed = {
            let mut inner = progress.state(profile);
            if inner.generation != generation {
                return;
            }
            let remote_ids: HashSet<String> =
                inner.remote.iter().map(|entry| entry.video_id.clone()).collect();
            let remote_hydrated: Vec<WatchProgressEntry> = hydrated
                .iter()
                .filter(|entry| remote_ids.contains(&entry.video_id))
                .cloned()
                .collect();
            let mut changed = false;
            if !remote_hydrated.is_empty() {
                let merged = rules::merge_entries_prefer_rich_metadata(&inner.remote, &remote_hydrated);
                if merged != inner.remote {
                    inner.remote = merged;
                    changed = true;
                }
            }
            for entry in &hydrated {
                if let Some((optimistic, _)) = inner.optimistic.get_mut(&entry.video_id) {
                    let candidate = entry.normalized_completion();
                    let replace = if candidate.last_updated_epoch_ms != optimistic.last_updated_epoch_ms {
                        candidate.last_updated_epoch_ms > optimistic.last_updated_epoch_ms
                    } else {
                        rules::metadata_score(&candidate) > rules::metadata_score(optimistic)
                    };
                    if replace {
                        *optimistic = candidate;
                        changed = true;
                    }
                }
            }
            changed
        };
        if changed {
            notify(app, profile);
        }
    }
}

/// `removeProgress`: the optimistic removal, then the matching Trakt playback rows deleted.
pub async fn remove_progress(
    app: &AppHandle,
    api: &Arc<ApiState>,
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) {
    let content_id = content_id.trim();
    if content_id.is_empty()
        || !rules::has_complete_trakt_episode_context(season, episode)
        || !trakt_ids::is_trakt_compatible_id(Some(content_id))
    {
        return;
    }
    let Some((client, token)) = authorized(api).await else {
        return;
    };
    let profile = api.profile();
    app.state::<TraktProgress>()
        .apply_optimistic_removal(profile, content_id, season, episode);
    notify(app, profile);
    let movies: Vec<TraktPlaybackItem> = get_ok(api, &client, &token, "/sync/playback/movies")
        .await
        .ok()
        .and_then(|body| decode(&body).ok())
        .unwrap_or_default();
    let episodes: Vec<TraktPlaybackItem> = get_ok(api, &client, &token, "/sync/playback/episodes")
        .await
        .ok()
        .and_then(|body| decode(&body).ok())
        .unwrap_or_default();
    let movie_ids = movies.iter().filter(|item| {
        item.movie.as_ref().is_some_and(|movie| {
            trakt_ids::normalize_trakt_content_id(movie.ids.as_ref(), movie.title.as_deref()) == content_id
        })
    });
    let episode_ids = episodes.iter().filter(|item| {
        let same_content = item.show.as_ref().is_some_and(|show| {
            trakt_ids::normalize_trakt_content_id(show.ids.as_ref(), show.title.as_deref()) == content_id
        });
        let same_episode = match (season, episode) {
            (Some(season), Some(number)) => item
                .episode
                .as_ref()
                .is_some_and(|ep| ep.season == Some(season) && ep.number == Some(number)),
            _ => true,
        };
        same_content && same_episode
    });
    for id in movie_ids.chain(episode_ids).filter_map(|item| item.id) {
        if let Err(error) = client
            .send_raw(
                api.addon_client().http(),
                &token,
                "DELETE",
                &format!("/sync/playback/{id}"),
                TRAKT_WATCHED_MAX_RESPONSE_BODY_BYTES,
            )
            .await
        {
            log::warn!("Failed to delete Trakt playback {id}: {error}");
        }
    }
    refresh_now(app, api).await;
}

/// `hasActivityChanged`: `/sync/last_activities` fingerprints.
async fn has_activity_changed(app: &AppHandle, api: &ApiState) -> bool {
    let progress = app.state::<TraktProgress>();
    let profile = api.profile();
    let Some((client, token)) = authorized(api).await else {
        return false;
    };
    let activities = get_ok(api, &client, &token, "/sync/last_activities")
        .await
        .ok()
        .and_then(|body| decode::<TraktLastActivitiesResponse>(&body).ok());
    let mut inner = progress.state(profile);
    let Some(activities) = activities else {
        return !inner.has_loaded_remote;
    };
    let join = |values: [Option<&String>; 4]| {
        values
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>()
            .join("|")
    };
    let episodes = activities.episodes.as_ref();
    let movies = activities.movies.as_ref();
    let episode_fingerprint = join([
        episodes.and_then(|media| media.paused_at.as_ref()),
        episodes.and_then(|media| media.watched_at.as_ref()),
        None,
        None,
    ]);
    if inner.episode_activity_fingerprint.as_deref() != Some(&episode_fingerprint) {
        inner.episode_activity_fingerprint = Some(episode_fingerprint);
        inner.episode_fetched_at.clear();
    }
    let fingerprint = join([
        movies.and_then(|media| media.paused_at.as_ref()),
        movies.and_then(|media| media.watched_at.as_ref()),
        episodes.and_then(|media| media.paused_at.as_ref()),
        episodes.and_then(|media| media.watched_at.as_ref()),
    ]);
    let changed = inner.activity_fingerprint.as_deref() != Some(&fingerprint);
    inner.activity_fingerprint = Some(fingerprint);
    changed
}

/// The repository's poll: every minute, while Trakt is the progress source, a refresh when
/// `/sync/last_activities` changed or nothing loaded yet.
pub fn start_poller(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(REFRESH_BASE_INTERVAL_MS as u64)).await;
            let Some(api) = app.state::<crate::auth::Shell>().active() else {
                continue;
            };
            if !is_active(&api) {
                continue;
            }
            let loaded = app
                .state::<TraktProgress>()
                .state(api.profile())
                .has_loaded_remote;
            if has_activity_changed(&app, &api).await || !loaded {
                refresh_now(&app, &api).await;
                // `refreshActiveReadModels`: the watched history of the same source.
                crate::watched::spawn_provider_refresh(&app);
            }
        }
    });
}

/// `refreshEpisodeProgress` in the background.
pub fn spawn_episode_progress_refresh(app: &AppHandle, content_id: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        refresh_episode_progress(&app, &api, &content_id, false).await;
    });
}

/// `refreshEpisodeProgress`: the show's completed episodes (`/shows/{id}/progress/watched`)
/// and in-progress playback rows, fresh for 30 minutes and asked at most once a minute.
pub async fn refresh_episode_progress(app: &AppHandle, api: &Arc<ApiState>, content_id: &str, force: bool) {
    let content_id = content_id.trim();
    if content_id.is_empty() {
        return;
    }
    let Some((client, token)) = authorized(api).await else {
        return;
    };
    let profile = api.profile();
    let progress = app.state::<TraktProgress>();
    let key = rules::canonical_lookup_key(content_id);
    let now = now_ms();
    {
        let mut inner = progress.state(profile);
        let fetched = inner.episode_fetched_at.get(&key).copied().unwrap_or(0);
        if !force && fetched > 0 && now - fetched <= rules::EPISODE_PROGRESS_CACHE_TTL_MS {
            return;
        }
        let attempted = inner.episode_attempted_at.get(&key).copied().unwrap_or(0);
        if !force && now - attempted < rules::EPISODE_PROGRESS_FETCH_THROTTLE_MS {
            return;
        }
        if !inner.episode_in_flight.insert(key.clone()) {
            return;
        }
        inner.episode_attempted_at.insert(key.clone(), now);
    }
    let entries = fetch_episode_progress_entries(app, api, &client, &token, content_id).await;
    {
        let mut inner = progress.state(profile);
        inner.episode_in_flight.remove(&key);
        inner.remote =
            rules::merge_newest_by_video_id(inner.remote.iter().cloned().chain(entries.iter().cloned()));
        inner.episode_fetched_at.insert(key, now_ms());
    }
    notify(app, profile);
    if !entries.is_empty() {
        let (generation, visible) = {
            let mut inner = progress.state(profile);
            (inner.generation, TraktProgress::published(&mut inner))
        };
        hydrate(app, api, profile, generation, visible).await;
    }
}

/// `fetchEpisodeProgressEntries`.
async fn fetch_episode_progress_entries(
    app: &AppHandle,
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    content_id: &str,
) -> Vec<WatchProgressEntry> {
    let path_id = resolve_to_trakt_accepted_id(app, api, client, token, content_id).await;
    let Ok(response) = get(
        api,
        client,
        token,
        &format!("/shows/{path_id}/progress/watched?hidden=false&specials=false&count_specials=false"),
    )
    .await
    else {
        return Vec::new();
    };
    if !(200..=299).contains(&response.status) {
        return Vec::new();
    }
    let Ok(show_progress) = decode::<rules::TraktShowProgressResponse>(&response.body) else {
        return Vec::new();
    };
    let completed = rules::show_progress_entries(content_id, &show_progress, now_ms());
    let in_progress = fetch_playback_entries(api, client, token)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| {
            entry.parent_meta_id == content_id
                && entry.season_number.is_some()
                && entry.episode_number.is_some()
        });
    rules::merge_newest_by_video_id(completed.into_iter().chain(in_progress))
}

/// `resolveToTraktAcceptedId`: imdb or Trakt id as is; a TMDB id through the watched-shows
/// path ids, then `/search/tmdb`.
async fn resolve_to_trakt_accepted_id(
    app: &AppHandle,
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    content_id: &str,
) -> String {
    let parsed = trakt_ids::parse_trakt_content_ids(content_id);
    if let Some(imdb) = parsed.imdb.filter(|imdb| !imdb.trim().is_empty()) {
        return imdb;
    }
    if let Some(trakt) = parsed.trakt {
        return trakt.to_string();
    }
    let Some(tmdb) = parsed.tmdb else {
        return content_id.to_owned();
    };
    if let Some(path) = app
        .state::<TraktProgress>()
        .state(api.profile())
        .caches
        .trakt_path_id_by_id
        .get(&format!("tmdb:{tmdb}"))
    {
        return path.clone();
    }
    if let Ok(response) = get(api, client, token, &format!("/search/tmdb/{tmdb}?type=show")).await
        && (200..=299).contains(&response.status)
        && let Some(ids) = decode::<Vec<rules::TraktSearchResult>>(&response.body)
            .ok()
            .and_then(|results| results.into_iter().next())
            .and_then(|result| result.show)
            .and_then(|show| show.ids)
    {
        if let Some(imdb) = ids.imdb.filter(|imdb| !imdb.trim().is_empty()) {
            return imdb;
        }
        if let Some(slug) = ids.slug.filter(|slug| !slug.trim().is_empty()) {
            return slug;
        }
        if let Some(trakt) = ids.trakt {
            return trakt.to_string();
        }
    }
    format!("tmdb:{tmdb}")
}

/// Regression tests of the 2026-12-18 tracking reads audit (`docs/audits/2026-12-18-tracking-reads.md`).
#[cfg(test)]
mod tracking_reads_tests {
    use super::*;

    fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let from = source.find(start).unwrap_or_else(|| panic!("{start} not found"));
        let rest = &source[from + start.len()..];
        let to = rest.find(end).unwrap_or(rest.len());
        &source[from..from + start.len() + to]
    }

    /// RTW-04 (2026-12-18 review): every listed row leaves the snapshot at once, distinct by
    /// `(parentMetaId, season, episode)`, with `applyOptimisticRemoval`'s guards; other titles
    /// and episodes stay (`TraktTrackingProgressProvider.kt:116-126`,
    /// `TraktProgressRepository.kt:553-579`).
    #[test]
    fn optimistic_removal_of_listed_rows() {
        let row = |parent: &str, season: Option<i32>, episode: Option<i32>| {
            let video = match (season, episode) {
                (Some(season), Some(episode)) => format!("{parent}:{season}:{episode}"),
                _ => parent.to_string(),
            };
            let mut entry = WatchProgressEntry::new("series", parent, "series", &video, "Show");
            entry.season_number = season;
            entry.episode_number = episode;
            entry
        };
        let progress = TraktProgress::default();
        progress.state(1).remote = vec![
            row("tt1234567", Some(1), Some(1)),
            row("tt1234567", Some(1), Some(2)),
            row("tt1234567", Some(1), Some(3)),
            row("tt7654321", Some(1), Some(1)),
        ];
        let listed = vec![
            row("tt1234567", Some(1), Some(1)),
            row("tt1234567", Some(1), Some(1)),
            row("tt1234567", Some(1), Some(2)),
            // Incomplete episode context: skipped, as `hasCompleteTraktEpisodeContext`.
            row("tt1234567", Some(1), None),
        ];
        progress.apply_optimistic_removal_of(1, &listed);
        let left: Vec<(String, Option<i32>, Option<i32>)> = progress
            .state(1)
            .remote
            .iter()
            .map(|entry| {
                (
                    entry.parent_meta_id.clone(),
                    entry.season_number,
                    entry.episode_number,
                )
            })
            .collect();
        assert_eq!(
            left,
            vec![
                ("tt1234567".to_string(), Some(1), Some(3)),
                ("tt7654321".to_string(), Some(1), Some(1)),
            ]
        );
    }

    // CNT-02 (2026-12-18 audit): the calendar reads the Trakt show id siblings of the profile.
    #[test]
    fn show_id_siblings_follow_the_profile_cache() {
        let progress = TraktProgress::default();
        {
            let mut inner = progress.state(1);
            inner.caches.siblings.insert(
                "tt1".into(),
                std::collections::BTreeSet::from(["tmdb:1".to_string(), "trakt:1".to_string()]),
            );
        }
        let siblings = progress.show_id_siblings(1);
        assert_eq!(
            siblings.get("tt1"),
            Some(&HashSet::from(["tmdb:1".to_string(), "trakt:1".to_string()]))
        );
        assert!(progress.show_id_siblings(2).is_empty());
        let calendar = include_str!("calendar.rs");
        let branch = section(calendar, "if crate::trakt_progress::is_active(api)", "} else if");
        assert!(branch.contains("show_id_siblings(profile)"), "{branch}");
    }

    fn movie(id: &str) -> WatchProgressEntry {
        let mut entry = WatchProgressEntry::new("movie", id, "movie", id, id);
        entry.last_updated_epoch_ms = 1_000;
        entry.progress_percent = Some(40.0);
        entry.source = rules::SOURCE_TRAKT_PLAYBACK.into();
        entry
    }

    /// TRR-02: the account wipe empties the Trakt progress of whichever profile it holds and
    /// makes running refreshes drop their results (`WatchProgressRepository.kt:364`).
    #[test]
    fn account_wipe_reset_empties_the_trakt_progress() {
        let progress = TraktProgress::default();
        let generation = {
            let mut inner = progress.state(3);
            inner.remote = vec![movie("tt0000001")];
            inner.hidden.insert("tt0000009".into());
            inner.has_loaded_remote = true;
            inner.generation
        };
        assert_eq!(progress.reset(), 3);
        let mut inner = progress.state(3);
        assert!(TraktProgress::published(&mut inner).is_empty());
        assert!(inner.hidden.is_empty());
        assert!(!inner.has_loaded_remote);
        assert_ne!(inner.generation, generation);
    }

    /// TRR-03: a refresh marks the remote progress not loaded after the playback page and after a
    /// failed history fetch, so the poll's `!loaded` retries it (`TraktProgressRepository.kt:372-377,
    /// 394-401, 262-267`); a read does not restart a refresh that already ran.
    #[test]
    fn failed_history_is_retried_by_the_poll_only() {
        let refresh = section(
            include_str!("trakt_progress.rs"),
            "pub async fn refresh_now",
            "\n}\n",
        );
        let playback = section(refresh, "let Ok(playback) =", "let (history, seeds, hidden)");
        assert!(playback.contains("inner.has_loaded_remote = false;"));
        let failure = section(refresh, "let Some(completed) = completed else {", "\n    };");
        assert!(failure.contains("inner.has_loaded_remote = false;"));
        assert!(refresh.contains("inner.refresh_started = true;"));
        let poller = section(include_str!("trakt_progress.rs"), "pub fn start_poller", "\n}\n");
        assert!(poller.contains("|| !loaded"));
        let view = section(include_str!("trakt_progress.rs"), "pub fn view(", "\n    }\n");
        assert!(view.contains("!inner.refresh_started"));
        let progress = TraktProgress::default();
        assert!(!progress.state(1).refresh_started);
    }

    /// TRR-02: Trakt is activated before it is read, the activation clears it (`onActivated()`,
    /// `TraktTrackingProgressProvider.kt:79`), and a new Trakt connection and the account wipe
    /// clear it too.
    #[test]
    fn trakt_activation_connection_and_wipe_clear_the_trakt_progress() {
        let progress = include_str!("watch_progress.rs");
        let activate = section(progress, "fn activate_source", "\n}\n");
        assert!(activate.contains("if source == WatchProgressSource::Trakt"));
        assert!(activate.contains(".clear_local_state(app, profile)"));
        let current = section(progress, "pub fn current_entries", "\n}\n");
        let trakt_arm = section(current, "WatchProgressSource::Trakt => {", ".view(app, api)");
        assert!(trakt_arm.contains("activate_source(app, profile, source);"));
        let home = section(progress, "fn home_items(", "\n}\n");
        let trakt_branch = section(
            home,
            "if scope.source == WatchProgressSource::Trakt {",
            ".view(app, api)",
        );
        assert!(trakt_branch.contains("activate_source(app, profile, scope.source);"));
        assert!(include_str!("account_wipe.rs").contains(".clear_all(app)"));
        let poll = section(include_str!("trakt.rs"), "async fn poll_device_token", "\n}\n");
        assert!(poll.contains(".clear_local_state(app, owner.profile)"));
    }
}
