//! The pure half of `TraktProgressRepository.kt` and `TraktWatchedShowSnapshotRepository.kt`:
//! the API payloads, their mapping into [`WatchProgressEntry`], the paged readers and the
//! removal rules. The shell drives the requests and the cache.

use std::collections::HashMap;
use std::future::Future;

use indexmap::IndexMap;
use serde::Deserialize;

use std::collections::{BTreeSet, HashSet};

use crate::progress::{
    SOURCE_TRAKT_HISTORY, SOURCE_TRAKT_SHOW_PROGRESS, WatchProgressEntry, build_playback_video_id,
    should_replace_progress_snapshot_entry,
};
use crate::trakt_ids::{TraktExternalIds, normalize_trakt_content_id, parse_trakt_content_ids};

pub const BASE_URL: &str = "https://api.trakt.tv";
pub const TRAKT_COMPLETION_PERCENT_THRESHOLD: f32 = 90.0;
pub const HISTORY_PAGE_LIMIT: usize = 1000;
pub const HISTORY_MAX_PAGES: u32 = 5;
pub const HISTORY_MAX_PAGES_ALL: u32 = 20;
pub const MAX_RECENT_EPISODE_HISTORY_ENTRIES: usize = 300;
pub const METADATA_FETCH_TIMEOUT_MS: u64 = 3_500;
pub const METADATA_FETCH_CONCURRENCY: usize = 5;
pub const METADATA_HYDRATION_LIMIT: usize = 110;
pub const REFRESH_BASE_INTERVAL_MS: i64 = 60 * 1000;
pub const EPISODE_PROGRESS_CACHE_TTL_MS: i64 = 30 * 60 * 1000;
pub const EPISODE_PROGRESS_FETCH_THROTTLE_MS: i64 = 60 * 1000;
pub const OPTIMISTIC_PROGRESS_TTL_MS: i64 = 3 * 60 * 1000;
pub const MILLIS_PER_DAY: i64 = 24 * 60 * 60 * 1000;
/// `WatchProgressSourceTraktPlayback`.
pub const SOURCE_TRAKT_PLAYBACK: &str = "trakt_playback";

// `TraktWatchedShowSnapshotRepository`.
pub const WATCHED_PAGE_LIMIT: u32 = 250;
pub const WATCHED_MAX_PAGES: u32 = 1_000;
pub const WATCHED_SHOWS_EXTENDED: &str = "progress";
pub const WATCHED_SHOW_SNAPSHOT_CACHE_TTL_MS: i64 = 15_000;
pub const TRAKT_WATCHED_MAX_RESPONSE_BODY_BYTES: usize = 8 * 1024 * 1024;
pub const TRAKT_WATCHED_MAX_ATTEMPTS: u32 = 2;
pub const TRAKT_WATCHED_MAX_RETRY_DELAY_MS: i64 = 60_000;

/// `RawHttpResponse` (headers keyed in lower case).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktRawResponse {
    pub status: u16,
    pub body: String,
    pub headers: HashMap<String, String>,
}

impl TraktRawResponse {
    /// `headerInt`.
    pub fn header_int(&self, name: &str) -> Option<i32> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))?
            .1
            .split(',')
            .next()?
            .trim()
            .parse()
            .ok()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktMedia {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub ids: Option<TraktExternalIds>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktEpisode {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub season: Option<i32>,
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub ids: Option<TraktExternalIds>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktPlaybackItem {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub paused_at: Option<String>,
    #[serde(default)]
    pub movie: Option<TraktMedia>,
    #[serde(default)]
    pub show: Option<TraktMedia>,
    #[serde(default)]
    pub episode: Option<TraktEpisode>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktLastActivitiesMedia {
    #[serde(default)]
    pub watched_at: Option<String>,
    #[serde(default)]
    pub paused_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktLastActivitiesResponse {
    #[serde(default)]
    pub all: Option<String>,
    #[serde(default)]
    pub movies: Option<TraktLastActivitiesMedia>,
    #[serde(default)]
    pub episodes: Option<TraktLastActivitiesMedia>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktHistoryEpisodeItem {
    #[serde(default)]
    pub watched_at: Option<String>,
    #[serde(default)]
    pub show: Option<TraktMedia>,
    #[serde(default)]
    pub episode: Option<TraktEpisode>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktHistoryMovieItem {
    #[serde(default)]
    pub watched_at: Option<String>,
    #[serde(default)]
    pub movie: Option<TraktMedia>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktShowProgressEpisode {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub completed: Option<bool>,
    #[serde(default)]
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktShowProgressSeason {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub episodes: Option<Vec<TraktShowProgressEpisode>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktShowProgressResponse {
    #[serde(default)]
    pub aired: Option<i32>,
    #[serde(default)]
    pub completed: Option<i32>,
    #[serde(default)]
    pub seasons: Option<Vec<TraktShowProgressSeason>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktSearchResult {
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub score: Option<f32>,
    #[serde(default)]
    pub show: Option<TraktMedia>,
    #[serde(default)]
    pub movie: Option<TraktMedia>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktHiddenItem {
    #[serde(default)]
    pub hidden_at: Option<String>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub show: Option<TraktMedia>,
    #[serde(default)]
    pub movie: Option<TraktMedia>,
}

// ---- `TraktWatchedShowSnapshotRepository` payloads ----

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedSnapshotIds {
    #[serde(default)]
    pub trakt: Option<i64>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub imdb: Option<String>,
    #[serde(default)]
    pub tmdb: Option<i64>,
    #[serde(default)]
    pub tvdb: Option<i64>,
}

impl TraktWatchedSnapshotIds {
    /// `toExternalIds`.
    pub fn to_external_ids(&self) -> TraktExternalIds {
        TraktExternalIds {
            trakt: self.trakt,
            imdb: self.imdb.clone(),
            tmdb: self.tmdb,
            slug: self.slug.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedSnapshotMedia {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub ids: Option<TraktWatchedSnapshotIds>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedSnapshotEpisode {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub plays: Option<i32>,
    #[serde(default)]
    pub last_watched_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedSnapshotSeason {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub episodes: Option<Vec<TraktWatchedSnapshotEpisode>>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedShowSnapshotItem {
    #[serde(default)]
    pub plays: Option<i32>,
    #[serde(default)]
    pub last_watched_at: Option<String>,
    #[serde(default)]
    pub show: Option<TraktWatchedSnapshotMedia>,
    #[serde(default)]
    pub seasons: Option<Vec<TraktWatchedSnapshotSeason>>,
}

/// `isTransientTraktWatchedStatus`.
pub fn is_transient_trakt_watched_status(status: u16) -> bool {
    status == 429 || (500..=599).contains(&status)
}

/// `traktWatchedRetryDelayMs`.
pub fn trakt_watched_retry_delay_ms(attempt: u32, retry_after_seconds: Option<&str>) -> i64 {
    retry_after_seconds
        .and_then(|value| value.trim().parse::<i64>().ok())
        .map(|seconds| (seconds.max(0) * 1_000).min(TRAKT_WATCHED_MAX_RETRY_DELAY_MS))
        .unwrap_or_else(|| (1_000i64 << attempt.min(5)).min(TRAKT_WATCHED_MAX_RETRY_DELAY_MS))
}

// ---- Mapping ----

/// `normalizeTraktProgressPercent`: fractions become percentages, clamped to 0..=100.
pub fn normalize_trakt_progress_percent(raw: Option<f32>) -> Option<f32> {
    let value = raw?;
    if !value.is_finite() {
        return None;
    }
    let normalized = if value <= 1.0 { value * 100.0 } else { value };
    Some(normalized.clamp(0.0, 100.0))
}

/// `rankedTimestamp`: the ISO time, else `now` minus one second per position.
pub fn ranked_timestamp(iso_date: Option<&str>, fallback_index: usize, now_ms: i64) -> i64 {
    iso_date
        .filter(|date| !date.trim().is_empty())
        .and_then(nuvio_core::release_date::parse_zoned_iso_date_time_to_epoch_ms)
        .unwrap_or_else(|| now_ms - fallback_index as i64 * 1_000)
}

fn media_title(media: &TraktMedia, fallback: &str) -> String {
    media.title.clone().unwrap_or_else(|| fallback.to_owned())
}

fn episode_video_id(parent: &str, season: i32, number: i32, episode: &TraktEpisode) -> String {
    let fallback = episode
        .ids
        .as_ref()
        .and_then(|ids| ids.trakt)
        .map(|trakt| format!("trakt:{trakt}"));
    build_playback_video_id(parent, Some(season), Some(number), fallback.as_deref())
}

/// `mapPlaybackMovie`.
pub fn map_playback_movie(
    item: &TraktPlaybackItem,
    fallback_index: usize,
    now_ms: i64,
) -> Option<WatchProgressEntry> {
    let movie = item.movie.as_ref()?;
    let parent = normalize_trakt_content_id(movie.ids.as_ref(), movie.title.as_deref());
    if parent.trim().is_empty() {
        return None;
    }
    let percent = normalize_trakt_progress_percent(item.progress)?;
    if percent <= 0.0 {
        return None;
    }
    let mut entry = WatchProgressEntry::new("movie", &parent, "movie", &parent, &media_title(movie, &parent));
    entry.last_position_ms = 0;
    entry.duration_ms = 0;
    entry.last_updated_epoch_ms = ranked_timestamp(item.paused_at.as_deref(), fallback_index, now_ms);
    entry.is_completed = percent >= TRAKT_COMPLETION_PERCENT_THRESHOLD;
    entry.progress_percent = Some(percent);
    entry.source = SOURCE_TRAKT_PLAYBACK.into();
    Some(entry.normalized_completion())
}

/// `mapPlaybackEpisode`.
pub fn map_playback_episode(
    item: &TraktPlaybackItem,
    fallback_index: usize,
    now_ms: i64,
) -> Option<WatchProgressEntry> {
    let show = item.show.as_ref()?;
    let episode = item.episode.as_ref()?;
    let season = episode.season?;
    let number = episode.number?;
    let parent = normalize_trakt_content_id(show.ids.as_ref(), show.title.as_deref());
    if parent.trim().is_empty() {
        return None;
    }
    let percent = normalize_trakt_progress_percent(item.progress)?;
    if percent <= 0.0 {
        return None;
    }
    let mut entry = WatchProgressEntry::new(
        "series",
        &parent,
        "series",
        &episode_video_id(&parent, season, number, episode),
        &media_title(show, &parent),
    );
    entry.season_number = Some(season);
    entry.episode_number = Some(number);
    entry.episode_title = episode.title.clone();
    entry.last_position_ms = 0;
    entry.duration_ms = 0;
    entry.last_updated_epoch_ms = ranked_timestamp(item.paused_at.as_deref(), fallback_index, now_ms);
    entry.is_completed = percent >= TRAKT_COMPLETION_PERCENT_THRESHOLD;
    entry.progress_percent = Some(percent);
    entry.source = SOURCE_TRAKT_PLAYBACK.into();
    Some(entry.normalized_completion())
}

/// `mapHistoryEpisode`.
pub fn map_history_episode(
    item: &TraktHistoryEpisodeItem,
    fallback_index: usize,
    now_ms: i64,
) -> Option<WatchProgressEntry> {
    let show = item.show.as_ref()?;
    let episode = item.episode.as_ref()?;
    let season = episode.season?;
    let number = episode.number?;
    let parent = normalize_trakt_content_id(show.ids.as_ref(), show.title.as_deref());
    if parent.trim().is_empty() {
        return None;
    }
    let mut entry = WatchProgressEntry::new(
        "series",
        &parent,
        "series",
        &episode_video_id(&parent, season, number, episode),
        &media_title(show, &parent),
    );
    entry.season_number = Some(season);
    entry.episode_number = Some(number);
    entry.episode_title = episode.title.clone();
    entry.last_position_ms = 1;
    entry.duration_ms = 1;
    entry.last_updated_epoch_ms = ranked_timestamp(item.watched_at.as_deref(), fallback_index, now_ms);
    entry.is_completed = true;
    entry.progress_percent = Some(100.0);
    entry.source = SOURCE_TRAKT_HISTORY.into();
    Some(entry)
}

/// `mapHistoryMovie`.
pub fn map_history_movie(
    item: &TraktHistoryMovieItem,
    fallback_index: usize,
    now_ms: i64,
) -> Option<WatchProgressEntry> {
    let movie = item.movie.as_ref()?;
    let parent = normalize_trakt_content_id(movie.ids.as_ref(), movie.title.as_deref());
    if parent.trim().is_empty() {
        return None;
    }
    let mut entry = WatchProgressEntry::new("movie", &parent, "movie", &parent, &media_title(movie, &parent));
    entry.last_position_ms = 1;
    entry.duration_ms = 1;
    entry.last_updated_epoch_ms = ranked_timestamp(item.watched_at.as_deref(), fallback_index, now_ms);
    entry.is_completed = true;
    entry.progress_percent = Some(100.0);
    entry.source = SOURCE_TRAKT_HISTORY.into();
    Some(entry)
}

/// `mapWatchedShowSeed`: the furthest (or latest) watched episode of a show, as a completed
/// next-up seed.
pub fn map_watched_show_seed(
    item: &TraktWatchedShowSnapshotItem,
    use_furthest_episode: bool,
    now_ms: i64,
) -> Option<WatchProgressEntry> {
    let show = item.show.as_ref()?;
    let ids = show.ids.as_ref().map(TraktWatchedSnapshotIds::to_external_ids);
    let parent = normalize_trakt_content_id(ids.as_ref(), show.title.as_deref());
    if parent.trim().is_empty() {
        return None;
    }
    let mut seeds: Vec<(i32, i32, i64)> = Vec::new();
    for season in item.seasons.iter().flatten() {
        let Some(season_number) = season.number.filter(|number| *number > 0) else {
            continue;
        };
        for episode in season.episodes.iter().flatten() {
            let Some(number) = episode.number.filter(|number| *number > 0) else {
                continue;
            };
            if episode.plays.unwrap_or(1) <= 0 {
                continue;
            }
            let watched_at = ranked_timestamp(
                episode
                    .last_watched_at
                    .as_deref()
                    .or(item.last_watched_at.as_deref()),
                0,
                now_ms,
            );
            seeds.push((season_number, number, watched_at));
        }
    }
    // `maxWithOrNull`: the first of equal maxima wins.
    let best = seeds.into_iter().reduce(|best, candidate| {
        let ordering = if use_furthest_episode {
            (candidate.0, candidate.1, candidate.2).cmp(&(best.0, best.1, best.2))
        } else {
            (candidate.2, candidate.0, candidate.1).cmp(&(best.2, best.0, best.1))
        };
        if ordering == std::cmp::Ordering::Greater {
            candidate
        } else {
            best
        }
    })?;
    let title = show.title.clone().unwrap_or_else(|| parent.clone());
    let mut entry = WatchProgressEntry::new(
        "series",
        &parent,
        "series",
        &build_playback_video_id(&parent, Some(best.0), Some(best.1), None),
        &title,
    );
    entry.season_number = Some(best.0);
    entry.episode_number = Some(best.1);
    entry.last_position_ms = 1;
    entry.duration_ms = 1;
    entry.last_updated_epoch_ms = best.2;
    entry.is_completed = true;
    entry.progress_percent = Some(100.0);
    entry.source = SOURCE_TRAKT_SHOW_PROGRESS.into();
    Some(entry)
}

/// `epochMsToTraktIso`.
pub fn epoch_ms_to_trakt_iso(epoch_ms: i64) -> String {
    let total_seconds = epoch_ms.max(0) / 1000;
    let second = total_seconds % 60;
    let minute = (total_seconds / 60) % 60;
    let hour = (total_seconds / 3600) % 24;
    let mut days = total_seconds / 86400;
    let leap = |year: i64| (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let mut year = 1970;
    loop {
        let in_year = if leap(year) { 366 } else { 365 };
        if days < in_year {
            break;
        }
        days -= in_year;
        year += 1;
    }
    let month_days = [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while month < 12 && days >= month_days[month] {
        days -= month_days[month];
        month += 1;
    }
    format!(
        "{year:04}-{:02}-{:02}T{hour:02}:{minute:02}:{second:02}.000Z",
        month + 1,
        days + 1
    )
}

// ---- Paging ----

/// `readAllTraktPages`: every page until a short one; `None` as soon as a page fails or does
/// not decode, so a partial list is never taken for the full one.
pub async fn read_all_trakt_pages<T, F, Fut, D>(
    page_limit: usize,
    mut fetch_page: F,
    decode_page: D,
) -> Option<Vec<T>>
where
    F: FnMut(u32, usize) -> Fut,
    Fut: Future<Output = Result<String, String>>,
    D: Fn(&str) -> Result<Vec<T>, String>,
{
    let mut items = Vec::new();
    let mut page = 1;
    loop {
        let body = fetch_page(page, page_limit).await.ok()?;
        let page_items = decode_page(&body).ok()?;
        let short = page_items.len() < page_limit;
        items.extend(page_items);
        if short {
            return Some(items);
        }
        page += 1;
    }
}

/// `collectRecentTraktEpisodeHistory`: the newest entry per show from the recent history pages;
/// `None` when a page answers with an error or does not decode.
pub async fn collect_recent_trakt_episode_history<T, F, Fut, D, M>(
    max_pages: u32,
    cutoff_ms: Option<i64>,
    mut fetch_page: F,
    decode_page: D,
    mut map_item: M,
) -> Option<Vec<WatchProgressEntry>>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = TraktRawResponse>,
    D: Fn(&str) -> Result<Vec<T>, String>,
    M: FnMut(&T, usize) -> Option<WatchProgressEntry>,
{
    let mut by_show: IndexMap<String, WatchProgressEntry> = IndexMap::new();
    let mut fallback_index = 0;
    let mut page = 1;
    while page <= max_pages && by_show.len() < MAX_RECENT_EPISODE_HISTORY_ENTRIES {
        let response = fetch_page(page).await;
        if !(200..=299).contains(&response.status) {
            return None;
        }
        let items = decode_page(&response.body).ok()?;
        if items.is_empty() {
            break;
        }
        let mut should_stop = false;
        for item in &items {
            let Some(entry) = map_item(item, fallback_index) else {
                fallback_index += 1;
                continue;
            };
            fallback_index += 1;
            if cutoff_ms.is_some_and(|cutoff| entry.last_updated_epoch_ms < cutoff) {
                should_stop = true;
                continue;
            }
            by_show.entry(entry.parent_meta_id.clone()).or_insert(entry);
            if by_show.len() >= MAX_RECENT_EPISODE_HISTORY_ENTRIES {
                should_stop = true;
                break;
            }
        }
        let page_count = response.header_int("x-pagination-page-count");
        if items.len() < HISTORY_PAGE_LIMIT
            || should_stop
            || page_count.is_some_and(|count| page as i32 >= count)
        {
            break;
        }
        page += 1;
    }
    Some(by_show.into_values().collect())
}

// ---- Removal ----

/// `hasCompleteTraktEpisodeContext`: season and episode both set, or both unset.
pub fn has_complete_trakt_episode_context(season: Option<i32>, episode: Option<i32>) -> bool {
    season.is_none() == episode.is_none()
}

/// `matchesTraktRemovalContext`.
pub fn matches_trakt_removal_context(
    entry: &WatchProgressEntry,
    content_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> bool {
    let content_id = content_id.trim();
    if content_id.is_empty() || !has_complete_trakt_episode_context(season, episode) {
        return false;
    }
    if entry.parent_meta_id != content_id {
        return false;
    }
    season.is_none() || (entry.season_number == season && entry.episode_number == episode)
}

// ---- Snapshot merges and caches ----

/// `AMBIGUOUS_ID_MARKER`.
pub const AMBIGUOUS_ID_MARKER: &str = "__ambiguous__";

/// `mergeNewestByVideoId`: one row per video id (`shouldReplaceProgressSnapshotEntry`), newest first.
pub fn merge_newest_by_video_id(
    entries: impl IntoIterator<Item = WatchProgressEntry>,
) -> Vec<WatchProgressEntry> {
    let mut merged: IndexMap<String, WatchProgressEntry> = IndexMap::new();
    for raw in entries {
        let entry = raw.normalized_completion();
        match merged.get(&entry.video_id) {
            Some(existing) if !should_replace_progress_snapshot_entry(existing, &entry) => {}
            _ => {
                merged.insert(entry.video_id.clone(), entry);
            }
        }
    }
    let mut values: Vec<WatchProgressEntry> = merged.into_values().collect();
    values.sort_by_key(|entry| std::cmp::Reverse(entry.last_updated_epoch_ms));
    values
}

/// `metadataScore`.
pub fn metadata_score(entry: &WatchProgressEntry) -> i32 {
    [
        &entry.logo,
        &entry.poster,
        &entry.background,
        &entry.episode_title,
        &entry.episode_thumbnail,
        &entry.pause_description,
    ]
    .iter()
    .filter(|value| value.as_deref().is_some_and(|value| !value.trim().is_empty()))
    .count() as i32
}

/// `mergeEntriesPreferRichMetadata`: newer rows win, then the richer one.
pub fn merge_entries_prefer_rich_metadata(
    current: &[WatchProgressEntry],
    hydrated: &[WatchProgressEntry],
) -> Vec<WatchProgressEntry> {
    let mut merged: IndexMap<String, WatchProgressEntry> = current
        .iter()
        .map(|entry| (entry.video_id.clone(), entry.clone()))
        .collect();
    for candidate in hydrated {
        let replace = match merged.get(&candidate.video_id) {
            None => true,
            Some(existing) if candidate.last_updated_epoch_ms != existing.last_updated_epoch_ms => {
                candidate.last_updated_epoch_ms > existing.last_updated_epoch_ms
            }
            Some(existing) => metadata_score(candidate) > metadata_score(existing),
        };
        if replace {
            merged.insert(candidate.video_id.clone(), candidate.clone());
        }
    }
    merged.into_values().collect()
}

/// `remoteConfirmsOptimisticEntry`.
pub fn remote_confirms_optimistic_entry(
    remote: &WatchProgressEntry,
    optimistic: &WatchProgressEntry,
) -> bool {
    let remote = remote.normalized_completion();
    let optimistic = optimistic.normalized_completion();
    let new_enough = remote.last_updated_epoch_ms >= optimistic.last_updated_epoch_ms - 60_000;
    if optimistic.is_effectively_completed() {
        return remote.is_effectively_completed() && new_enough;
    }
    (remote.progress_fraction() - optimistic.progress_fraction()).abs() <= 0.03 && new_enough
}

/// `watchedShowLookupKeys`.
pub fn watched_show_lookup_keys(ids: Option<&TraktExternalIds>) -> Vec<String> {
    let Some(ids) = ids else { return Vec::new() };
    let mut keys = Vec::new();
    if let Some(imdb) = ids.imdb.as_deref().filter(|imdb| !imdb.trim().is_empty()) {
        keys.push(imdb.to_owned());
    }
    if let Some(tmdb) = ids.tmdb {
        keys.push(format!("tmdb:{tmdb}"));
    }
    if let Some(trakt) = ids.trakt {
        keys.push(format!("trakt:{trakt}"));
    }
    if let Some(slug) = ids.slug.as_deref().filter(|slug| !slug.trim().is_empty()) {
        keys.push(slug.to_owned());
    }
    keys
}

/// `canonicalLookupKey`.
pub fn canonical_lookup_key(content_id: &str) -> String {
    let canonical = normalize_trakt_content_id(
        Some(&parse_trakt_content_ids(content_id)),
        Some(content_id.trim()),
    );
    if canonical.trim().is_empty() {
        content_id.trim().to_owned()
    } else {
        canonical
    }
}

/// The hidden ("dropped") show ids of `fetchHiddenShowIds`.
pub fn hidden_show_ids(items: &[TraktHiddenItem]) -> HashSet<String> {
    let mut ids = HashSet::new();
    for item in items {
        let Some(show_ids) = item.show.as_ref().and_then(|show| show.ids.as_ref()) else {
            continue;
        };
        if let Some(imdb) = show_ids.imdb.as_deref().filter(|imdb| !imdb.trim().is_empty()) {
            ids.insert(imdb.to_owned());
        }
        if let Some(tmdb) = show_ids.tmdb {
            ids.insert(format!("tmdb:{tmdb}"));
        }
        if let Some(trakt) = show_ids.trakt {
            ids.insert(format!("trakt:{trakt}"));
        }
    }
    ids
}

/// The watched-shows caches of `updateWatchedShowCaches`: watched episodes per id, the Trakt
/// path id per id, and each id's sibling ids (`__ambiguous__` when two shows share one).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WatchedShowCaches {
    pub episodes_by_id: HashMap<String, BTreeSet<(i32, i32)>>,
    pub trakt_path_id_by_id: HashMap<String, String>,
    pub siblings: HashMap<String, BTreeSet<String>>,
}

impl WatchedShowCaches {
    /// `updateWatchedShowCaches`.
    pub fn from_items(items: &[TraktWatchedShowSnapshotItem]) -> Self {
        let mut siblings: HashMap<String, BTreeSet<String>> = HashMap::new();
        for item in items {
            let ids = item
                .show
                .as_ref()
                .and_then(|show| show.ids.as_ref())
                .map(TraktWatchedSnapshotIds::to_external_ids);
            let keys = watched_show_lookup_keys(ids.as_ref());
            if keys.len() <= 1 {
                continue;
            }
            for key in &keys {
                match siblings.get_mut(key) {
                    Some(existing) => {
                        existing.clear();
                        existing.insert(AMBIGUOUS_ID_MARKER.to_owned());
                    }
                    None => {
                        siblings.insert(
                            key.clone(),
                            keys.iter().filter(|other| *other != key).cloned().collect(),
                        );
                    }
                }
            }
        }
        let ambiguous: HashSet<String> = siblings
            .iter()
            .filter(|(_, set)| set.contains(AMBIGUOUS_ID_MARKER))
            .map(|(key, _)| key.clone())
            .collect();
        let mut episodes_by_id: HashMap<String, BTreeSet<(i32, i32)>> = HashMap::new();
        let mut trakt_path_id_by_id = HashMap::new();
        for item in items {
            let Some(ids) = item
                .show
                .as_ref()
                .and_then(|show| show.ids.as_ref())
                .map(TraktWatchedSnapshotIds::to_external_ids)
            else {
                continue;
            };
            let keys: Vec<String> = watched_show_lookup_keys(Some(&ids))
                .into_iter()
                .filter(|key| !ambiguous.contains(key))
                .collect();
            if keys.is_empty() {
                continue;
            }
            let path_id = ids
                .slug
                .clone()
                .filter(|slug| !slug.trim().is_empty())
                .or_else(|| ids.trakt.map(|trakt| trakt.to_string()));
            if let Some(path_id) = path_id {
                for key in &keys {
                    trakt_path_id_by_id.insert(key.clone(), path_id.clone());
                }
            }
            let mut episodes = BTreeSet::new();
            for season in item.seasons.iter().flatten() {
                let Some(season_number) = season.number.filter(|number| *number > 0) else {
                    continue;
                };
                for episode in season.episodes.iter().flatten() {
                    if let Some(number) = episode.number.filter(|number| *number > 0)
                        && episode.plays.unwrap_or(1) > 0
                    {
                        episodes.insert((season_number, number));
                    }
                }
            }
            if !episodes.is_empty() {
                for key in &keys {
                    episodes_by_id
                        .entry(key.clone())
                        .or_default()
                        .extend(episodes.iter().copied());
                }
            }
        }
        Self {
            episodes_by_id,
            trakt_path_id_by_id,
            siblings,
        }
    }

    fn ambiguous_ids(&self) -> HashSet<&String> {
        self.siblings
            .iter()
            .filter(|(_, set)| set.contains(AMBIGUOUS_ID_MARKER))
            .map(|(key, _)| key)
            .collect()
    }

    /// `fixAmbiguousWatchedShowSeeds`: an imdb id two shows share moves to its `tmdb:` sibling.
    pub fn fix_ambiguous_seeds(&self, seeds: Vec<WatchProgressEntry>) -> Vec<WatchProgressEntry> {
        let ambiguous = self.ambiguous_ids();
        if ambiguous.is_empty() {
            return seeds;
        }
        seeds
            .into_iter()
            .map(|mut seed| {
                if !seed.parent_meta_id.starts_with("tt") || !ambiguous.contains(&seed.parent_meta_id) {
                    return seed;
                }
                let Some(tmdb) = self
                    .siblings
                    .get(&seed.parent_meta_id)
                    .and_then(|set| set.iter().find(|id| id.starts_with("tmdb:")))
                    .cloned()
                else {
                    return seed;
                };
                seed.video_id = match (seed.season_number, seed.episode_number) {
                    (Some(season), Some(episode)) => {
                        build_playback_video_id(&tmdb, Some(season), Some(episode), None)
                    }
                    _ => tmdb.clone(),
                };
                seed.parent_meta_id = tmdb;
                seed
            })
            .collect()
    }

    /// `updateWatchedEpisodeCache`: an optimistic watched/unwatched episode for every sibling id.
    pub fn update_watched_episode(&mut self, content_id: &str, season: i32, episode: i32, add: bool) {
        let key = content_id.trim();
        if key.is_empty() {
            return;
        }
        let keys: Vec<String> = match self.siblings.get(key) {
            Some(siblings) => siblings
                .iter()
                .cloned()
                .chain(std::iter::once(key.to_owned()))
                .filter(|id| id != AMBIGUOUS_ID_MARKER && !id.starts_with("trakt:"))
                .collect(),
            None => vec![key.to_owned()],
        };
        for lookup in keys {
            let set = self.episodes_by_id.entry(lookup).or_default();
            if add {
                set.insert((season, episode));
            } else {
                set.remove(&(season, episode));
            }
        }
    }

    /// `isShowHiddenFromProgress`.
    pub fn is_hidden(&self, hidden: &HashSet<String>, content_id: &str) -> bool {
        if hidden.is_empty() {
            return false;
        }
        let parsed = parse_trakt_content_ids(content_id);
        let mut keys = vec![content_id.to_owned()];
        if let Some(imdb) = parsed.imdb.filter(|imdb| !imdb.trim().is_empty()) {
            keys.push(imdb);
        }
        if let Some(tmdb) = parsed.tmdb {
            keys.push(format!("tmdb:{tmdb}"));
        }
        if let Some(trakt) = parsed.trakt {
            keys.push(format!("trakt:{trakt}"));
        }
        if let Some(siblings) = self.siblings.get(content_id) {
            keys.extend(siblings.iter().cloned());
        }
        keys.iter().any(|key| hidden.contains(key))
    }
}

/// `mapShowProgressEpisode`: a completed episode from `/shows/{id}/progress/watched`.
pub fn map_show_progress_episode(
    content_id: &str,
    season: i32,
    episode: i32,
    last_watched_at: Option<&str>,
    now_ms: i64,
) -> WatchProgressEntry {
    let mut entry = WatchProgressEntry::new(
        "series",
        content_id,
        "series",
        &build_playback_video_id(content_id, Some(season), Some(episode), None),
        content_id,
    );
    entry.season_number = Some(season);
    entry.episode_number = Some(episode);
    entry.last_position_ms = 1;
    entry.duration_ms = 1;
    entry.last_updated_epoch_ms = ranked_timestamp(last_watched_at, 0, now_ms);
    entry.is_completed = true;
    entry.progress_percent = Some(100.0);
    entry.source = SOURCE_TRAKT_SHOW_PROGRESS.into();
    entry
}

/// The completed episodes of a `/progress/watched` answer (specials left out).
pub fn show_progress_entries(
    content_id: &str,
    progress: &TraktShowProgressResponse,
    now_ms: i64,
) -> Vec<WatchProgressEntry> {
    let mut completed = Vec::new();
    for season in progress.seasons.iter().flatten() {
        let Some(season_number) = season.number.filter(|number| *number > 0) else {
            continue;
        };
        for episode in season.episodes.iter().flatten() {
            if episode.completed == Some(true)
                && let Some(number) = episode.number.filter(|number| *number > 0)
            {
                completed.push(map_show_progress_episode(
                    content_id,
                    season_number,
                    number,
                    episode.last_watched_at.as_deref(),
                    now_ms,
                ));
            }
        }
    }
    completed
}

/// `hydrateEntriesWithAddonMeta` for one entry: artwork, titles and the episode's details
/// from the addon meta. `remapped` is the addon numbering `TraktEpisodeMappingService` found
/// when the meta has no episode with the Trakt numbering.
pub fn hydrate_entry_with_meta(
    entry: &WatchProgressEntry,
    meta: &nuvio_core::meta::MetaDetails,
    remapped: Option<(i32, i32)>,
) -> WatchProgressEntry {
    let filled = |value: &Option<String>| value.clone().filter(|value| !value.trim().is_empty());
    let mut season = entry.season_number;
    let mut number = entry.episode_number;
    let video = match (season, number) {
        (Some(s), Some(e)) => meta
            .videos
            .iter()
            .find(|video| video.season == Some(s) && video.episode == Some(e))
            .or_else(|| {
                let (s, e) = remapped?;
                season = Some(s);
                number = Some(e);
                meta.videos
                    .iter()
                    .find(|video| video.season == Some(s) && video.episode == Some(e))
            }),
        _ => None,
    };
    let mut hydrated = entry.clone();
    if hydrated.title.trim().is_empty() {
        hydrated.title = meta.name.clone();
    }
    hydrated.logo = filled(&entry.logo).or_else(|| meta.logo.clone());
    hydrated.poster = filled(&entry.poster).or_else(|| meta.poster.clone());
    hydrated.background = filled(&entry.background).or_else(|| meta.background.clone());
    if !entry.is_completed {
        hydrated.season_number = season.or(entry.season_number);
        hydrated.episode_number = number.or(entry.episode_number);
    }
    hydrated.episode_title = filled(&entry.episode_title).or_else(|| video.map(|video| video.title.clone()));
    hydrated.episode_thumbnail =
        filled(&entry.episode_thumbnail).or_else(|| video.and_then(|video| video.thumbnail.clone()));
    hydrated.pause_description = filled(&entry.pause_description)
        .or_else(|| {
            video
                .and_then(|video| video.overview.clone())
                .filter(|text| !text.trim().is_empty())
        })
        .or_else(|| meta.description.clone().filter(|text| !text.trim().is_empty()));
    hydrated
}

/// `fetchAddonMetaForHydration`: the meta type the addons are asked for.
pub fn hydration_meta_type(meta_type: &str) -> &'static str {
    match meta_type.to_lowercase().as_str() {
        "movie" | "film" => "movie",
        _ => "series",
    }
}

// ---- `TraktTrackingProgressProvider` policy ----

/// `OPTIMISTIC_NEXT_UP_SEED_WINDOW_MS`.
pub const OPTIMISTIC_NEXT_UP_SEED_WINDOW_MS: i64 = 3 * 60 * 1_000;
/// `TRAKT_PLAYBACK_NEXT_UP_SEED_PERCENT_THRESHOLD`.
pub const TRAKT_PLAYBACK_NEXT_UP_SEED_PERCENT_THRESHOLD: f32 = 95.0;
/// `TRAKT_CONTINUE_WATCHING_DAYS_CAP_ALL`.
pub const TRAKT_CONTINUE_WATCHING_DAYS_CAP_ALL: i32 = 0;

/// `normalizeTraktContinueWatchingDaysCap`.
pub fn normalize_trakt_continue_watching_days_cap(days: i32) -> i32 {
    if days == TRAKT_CONTINUE_WATCHING_DAYS_CAP_ALL {
        days
    } else {
        days.clamp(7, 365)
    }
}

/// `continueWatchingCutoffEpochMs`.
pub fn continue_watching_cutoff_epoch_ms(days_cap: i32, now_ms: i64) -> Option<i64> {
    let days = normalize_trakt_continue_watching_days_cap(days_cap);
    (days != TRAKT_CONTINUE_WATCHING_DAYS_CAP_ALL).then(|| now_ms - i64::from(days) * MILLIS_PER_DAY)
}

/// `shouldUseAsNextUpSeed`: a Trakt playback row only seeds next up when nearly finished and
/// just written (the optimistic row of an episode that ended).
pub fn should_use_as_next_up_seed(entry: &WatchProgressEntry, now_ms: i64) -> bool {
    if !entry.should_use_as_completed_seed_for_continue_watching() {
        return false;
    }
    if entry.source != SOURCE_TRAKT_PLAYBACK {
        return true;
    }
    let Some(percent) = entry.normalized_progress_percent() else {
        return false;
    };
    if percent < TRAKT_PLAYBACK_NEXT_UP_SEED_PERCENT_THRESHOLD {
        return false;
    }
    (0..=OPTIMISTIC_NEXT_UP_SEED_WINDOW_MS).contains(&(now_ms - entry.last_updated_epoch_ms))
}

#[cfg(test)]
mod tests;
