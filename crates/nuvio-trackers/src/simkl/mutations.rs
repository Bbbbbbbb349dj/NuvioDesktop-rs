//! `SimklMutationRepository.kt` (`SimklMutationService`, request bodies), `SimklMutationReceipt.kt`,
//! `SimklMutationReconciliation.kt`, `SimklScrobbleResult.kt`, `SimklScrobbleReconciliation.kt`
//! and `simklHistoryPushItems` (`SimklApplicationAdapters.kt`) at `upstream/Dev` @ `3bc13a527`:
//! the writes Nuvio sends to Simkl and how their answers change the stored snapshot without a
//! full sync.

use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use super::api::{
    SimklApiClient, SimklApiError, SimklApiRequest, SimklApiResponse, SimklHttpEngine, SimklHttpMethod,
    SimklRetryPolicy,
};
use super::models::{
    SimklAnimeIdPreference, SimklEpisode, SimklEpisodeMapping, SimklLibraryEntry, SimklListStatus,
    SimklMedia, SimklMediaType, SimklPlaybackEpisode, SimklPlaybackSession, SimklSeason, SimklSyncSnapshot,
};
use super::projections::parse_simkl_utc_epoch_ms;
use crate::tracking_media::{
    TrackingEpisode, TrackingExternalIds, TrackingHistoryItem, TrackingListStatus, TrackingMediaKind,
    TrackingMediaReference, TrackingMutationResolution, TrackingMutationResult, TrackingScrobbleAction,
    TrackingScrobbleEvent,
};
use crate::watched::WatchedItem;

// ---- Shared conversions ----

/// `Long.epochMsToUtcIso`: `yyyy-MM-ddTHH:mm:ssZ`, `None` before 1970-04-26 (seconds, not ms).
pub fn epoch_ms_to_utc_iso(epoch_ms: i64) -> Option<String> {
    if epoch_ms < 10_000_000_000 {
        return None;
    }
    let total_seconds = epoch_ms / 1_000;
    let second = total_seconds % 60;
    let minute = (total_seconds / 60) % 60;
    let hour = (total_seconds / 3_600) % 24;
    let mut days = total_seconds / 86_400;
    let mut year = 1970;
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if days < days_in_year {
            break;
        }
        days -= days_in_year;
        year += 1;
    }
    let month_days: [i64; 12] = if is_leap_year(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month_index = 0;
    while month_index < month_days.len() && days >= month_days[month_index] {
        days -= month_days[month_index];
        month_index += 1;
    }
    Some(format!(
        "{year:04}-{:02}-{:02}T{hour:02}:{minute:02}:{second:02}Z",
        month_index + 1,
        days + 1
    ))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// `TrackingExternalIds.toSimklJsonObjectOrNull`: the ids Simkl accepts (no Trakt id).
pub fn to_simkl_json_object(ids: &TrackingExternalIds) -> Option<Map<String, Value>> {
    let mut value = Map::new();
    if let Some(simkl) = ids.simkl {
        value.insert("simkl".into(), json!(simkl));
    }
    if let Some(imdb) = non_blank(ids.imdb.as_deref()) {
        value.insert("imdb".into(), json!(imdb));
    }
    if let Some(tmdb) = ids.tmdb {
        value.insert("tmdb".into(), json!(tmdb));
    }
    if let Some(tvdb) = non_blank(ids.tvdb.as_deref()) {
        match tvdb.parse::<i64>() {
            Ok(number) => value.insert("tvdb".into(), json!(number)),
            Err(_) => value.insert("tvdb".into(), json!(tvdb)),
        };
    }
    if let Some(mal) = ids.mal {
        value.insert("mal".into(), json!(mal));
    }
    if let Some(anidb) = ids.anidb {
        value.insert("anidb".into(), json!(anidb));
    }
    if let Some(anilist) = ids.anilist {
        value.insert("anilist".into(), json!(anilist));
    }
    if let Some(kitsu) = ids.kitsu {
        value.insert("kitsu".into(), json!(kitsu));
    }
    (!value.is_empty()).then_some(value)
}

/// `TrackingMediaReference.toSimklMedia`.
pub fn to_simkl_media(reference: &TrackingMediaReference) -> SimklMedia {
    SimklMedia {
        title: reference.title.clone().filter(|title| !title.trim().is_empty()),
        year: reference.year,
        ids: to_simkl_json_object(&reference.ids)
            .map(|ids| ids.into_iter().collect())
            .unwrap_or_default(),
        ..SimklMedia::default()
    }
}

/// `TrackingMediaKind.toSimklMediaType`.
pub fn to_simkl_media_type(kind: TrackingMediaKind) -> SimklMediaType {
    match kind {
        TrackingMediaKind::Movie => SimklMediaType::Movies,
        TrackingMediaKind::Show => SimklMediaType::Shows,
        TrackingMediaKind::Anime => SimklMediaType::Anime,
    }
}

impl SimklMedia {
    /// `mergeMissing`: own values first; ids are the fallback's overridden by our own.
    pub fn merge_missing(&self, fallback: Option<&SimklMedia>) -> SimklMedia {
        let Some(fallback) = fallback else {
            return self.clone();
        };
        let mut ids: IndexMap<String, Value> = fallback.ids.clone();
        for (key, value) in &self.ids {
            ids.insert(key.clone(), value.clone());
        }
        SimklMedia {
            title: self
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .or_else(|| fallback.title.clone()),
            poster: self
                .poster
                .clone()
                .filter(|poster| !poster.trim().is_empty())
                .or_else(|| fallback.poster.clone()),
            year: self.year.or(fallback.year),
            runtime: self.runtime.or(fallback.runtime),
            ids,
        }
    }

    /// `matchesTarget`: the first id both sides know decides; else the title (and year).
    pub fn matches_target(&self, target: &SimklMedia) -> bool {
        let candidate_ids = self.to_tracking_external_ids();
        let target_ids = target.to_tracking_external_ids();
        if let Some(result) = comparable_match(&candidate_ids, &target_ids) {
            return result;
        }
        let title = self.title.as_deref().map(str::trim);
        let target_title = target.title.as_deref().map(str::trim);
        let same_title = match (title, target_title) {
            (Some(left), Some(right)) => left.to_lowercase() == right.to_lowercase(),
            _ => false,
        };
        same_title && (self.year.is_none() || target.year.is_none() || self.year == target.year)
    }
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.trim().is_empty())
}

fn comparable_match(left: &TrackingExternalIds, right: &TrackingExternalIds) -> Option<bool> {
    if let (Some(a), Some(b)) = (left.simkl, right.simkl) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (left.mal, right.mal) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (left.anidb, right.anidb) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (left.anilist, right.anilist) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (left.kitsu, right.kitsu) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (present(&left.tvdb), present(&right.tvdb)) {
        return Some(a.eq_ignore_ascii_case(b));
    }
    if let (Some(a), Some(b)) = (present(&left.imdb), present(&right.imdb)) {
        return Some(a.eq_ignore_ascii_case(b));
    }
    if let (Some(a), Some(b)) = (left.tmdb, right.tmdb) {
        return Some(a == b);
    }
    None
}

// ---- Request bodies ----

fn media_object(reference: &TrackingMediaReference) -> Map<String, Value> {
    let mut item = Map::new();
    if let Some(title) = non_blank(reference.title.as_deref()) {
        item.insert("title".into(), json!(title));
    }
    if let Some(year) = reference.year {
        item.insert("year".into(), json!(year));
    }
    if let Some(ids) = to_simkl_json_object(&reference.ids) {
        item.insert("ids".into(), Value::Object(ids));
    }
    item
}

/// `{"movies": [...], "shows": [...]}` with empty buckets left out (`encodeDefaults = false`).
fn buckets(movies: Vec<Value>, shows: Vec<Value>) -> String {
    let mut body = Map::new();
    if !movies.is_empty() {
        body.insert("movies".into(), Value::Array(movies));
    }
    if !shows.is_empty() {
        body.insert("shows".into(), Value::Array(shows));
    }
    Value::Object(body).to_string()
}

/// `buildSimklListMutationBody`: every item carries the destination list.
pub fn build_list_mutation_body(items: &[TrackingMediaReference], destination: TrackingListStatus) -> String {
    let item = |reference: &TrackingMediaReference| {
        let mut value = Map::new();
        value.insert("to".into(), json!(destination.wire_value()));
        value.extend(media_object(reference));
        Value::Object(value)
    };
    buckets(
        items
            .iter()
            .filter(|reference| reference.kind == TrackingMediaKind::Movie)
            .map(item)
            .collect(),
        items
            .iter()
            .filter(|reference| reference.kind != TrackingMediaKind::Movie)
            .map(item)
            .collect(),
    )
}

/// `buildSimklHistoryMutationBody`.
pub fn build_history_mutation_body(items: &[TrackingHistoryItem]) -> String {
    build_history_request(items, true)
}

/// `buildSimklHistoryRemovalBody`.
pub fn build_history_removal_body(items: &[TrackingMediaReference]) -> String {
    let items: Vec<TrackingHistoryItem> = items
        .iter()
        .map(|media| TrackingHistoryItem {
            media: media.clone(),
            watched_at_epoch_ms: None,
        })
        .collect();
    build_history_request(&items, false)
}

/// `buildSimklScrobbleBody`: anime with a season goes as a show (TVDB-style coordinates).
pub fn build_scrobble_body(event: &TrackingScrobbleEvent) -> String {
    let media = Value::Object(media_object(&event.media));
    let uses_tv_style_anime_coordinates = event.media.kind == TrackingMediaKind::Anime
        && event
            .media
            .episode
            .as_ref()
            .is_some_and(|episode| episode.season.is_some());
    let mut body = Map::new();
    body.insert(
        "progress".into(),
        json!((event.progress_percent.clamp(0.0, 100.0) * 100.0).round() / 100.0),
    );
    match event.media.kind {
        TrackingMediaKind::Movie => {
            body.insert("movie".into(), media);
        }
        TrackingMediaKind::Show => {
            body.insert("show".into(), media);
        }
        TrackingMediaKind::Anime if uses_tv_style_anime_coordinates => {
            body.insert("show".into(), media);
        }
        TrackingMediaKind::Anime => {
            body.insert("anime".into(), media);
        }
    }
    if let Some(episode) = &event.media.episode {
        body.insert("episode".into(), episode_object(episode, true, None));
    }
    Value::Object(body).to_string()
}

fn episode_object(
    episode: &TrackingEpisode,
    include_season: bool,
    watched_at_epoch_ms: Option<i64>,
) -> Value {
    let mut value = Map::new();
    if include_season && let Some(season) = episode.season {
        value.insert("season".into(), json!(season));
    }
    value.insert("number".into(), json!(episode.number));
    if let Some(watched_at) = watched_at_epoch_ms.and_then(epoch_ms_to_utc_iso) {
        value.insert("watched_at".into(), json!(watched_at));
    }
    Value::Object(value)
}

fn episode_number(value: &Value) -> Option<i64> {
    value.get("number").and_then(Value::as_i64)
}

fn distinct_by_number(episodes: Vec<Value>) -> Vec<Value> {
    let mut seen = Vec::new();
    episodes
        .into_iter()
        .filter(|episode| {
            let number = episode_number(episode);
            if seen.contains(&number) {
                false
            } else {
                seen.push(number);
                true
            }
        })
        .collect()
}

struct HistoryItemFields {
    watched_at_epoch_ms: Option<i64>,
    status: Option<&'static str>,
    episodes: Vec<Value>,
    seasons: Vec<Value>,
    use_tvdb_anime_seasons: bool,
}

fn history_item_object(reference: &TrackingMediaReference, fields: HistoryItemFields) -> Value {
    let mut item = media_object(reference);
    if let Some(watched_at) = fields.watched_at_epoch_ms.and_then(epoch_ms_to_utc_iso) {
        item.insert("watched_at".into(), json!(watched_at));
    }
    if let Some(status) = fields.status {
        item.insert("status".into(), json!(status));
    }
    if !fields.episodes.is_empty() {
        item.insert("episodes".into(), Value::Array(fields.episodes));
    }
    if !fields.seasons.is_empty() {
        item.insert("seasons".into(), Value::Array(fields.seasons));
    }
    if fields.use_tvdb_anime_seasons {
        item.insert("use_tvdb_anime_seasons".into(), json!(true));
    }
    Value::Object(item)
}

fn build_history_request(items: &[TrackingHistoryItem], include_watched_at: bool) -> String {
    let movies = items
        .iter()
        .filter(|item| item.media.kind == TrackingMediaKind::Movie)
        .map(|item| {
            history_item_object(
                &item.media,
                HistoryItemFields {
                    watched_at_epoch_ms: item.watched_at_epoch_ms.filter(|_| include_watched_at),
                    status: None,
                    episodes: Vec::new(),
                    seasons: Vec::new(),
                    use_tvdb_anime_seasons: false,
                },
            )
        })
        .collect();
    let mut groups: IndexMap<String, Vec<&TrackingHistoryItem>> = IndexMap::new();
    for item in items
        .iter()
        .filter(|item| item.media.kind != TrackingMediaKind::Movie)
    {
        groups.entry(item.media.stable_key()).or_default().push(item);
    }
    let shows = groups
        .values()
        .map(|group| build_show_history_item(group, include_watched_at))
        .collect();
    buckets(movies, shows)
}

fn build_show_history_item(items: &[&TrackingHistoryItem], include_watched_at: bool) -> Value {
    let first = items[0];
    if let Some(parent) = items.iter().rev().find(|item| item.media.episode.is_none()) {
        return history_item_object(
            &parent.media,
            HistoryItemFields {
                watched_at_epoch_ms: parent.watched_at_epoch_ms.filter(|_| include_watched_at),
                status: include_watched_at.then_some(TrackingListStatus::Completed.wire_value()),
                episodes: Vec::new(),
                seasons: Vec::new(),
                use_tvdb_anime_seasons: false,
            },
        );
    }
    let watched_at = |item: &TrackingHistoryItem| item.watched_at_epoch_ms.filter(|_| include_watched_at);
    let episode_mutations: Vec<(&TrackingHistoryItem, &TrackingEpisode)> = items
        .iter()
        .filter_map(|item| item.media.episode.as_ref().map(|episode| (*item, episode)))
        .collect();
    let flat_episodes = distinct_by_number(
        episode_mutations
            .iter()
            .filter(|(_, episode)| episode.season.is_none())
            .map(|(item, episode)| episode_object(episode, false, watched_at(item)))
            .collect(),
    );
    let mut seasons: IndexMap<i32, Vec<Value>> = IndexMap::new();
    for (item, episode) in &episode_mutations {
        if let Some(season) = episode.season {
            seasons
                .entry(season)
                .or_default()
                .push(episode_object(episode, false, watched_at(item)));
        }
    }
    let mut seasons: Vec<(i32, Vec<Value>)> = seasons.into_iter().collect();
    seasons.sort_by_key(|(number, _)| *number);
    let has_seasons = !seasons.is_empty();
    let seasons = seasons
        .into_iter()
        .map(|(number, episodes)| {
            let episodes = distinct_by_number(episodes);
            let mut season = Map::new();
            season.insert("number".into(), json!(number));
            if !episodes.is_empty() {
                season.insert("episodes".into(), Value::Array(episodes));
            }
            Value::Object(season)
        })
        .collect();
    history_item_object(
        &first.media,
        HistoryItemFields {
            watched_at_epoch_ms: None,
            status: None,
            episodes: flat_episodes,
            seasons,
            use_tvdb_anime_seasons: first.media.kind == TrackingMediaKind::Anime && has_seasons,
        },
    )
}

// ---- Response helpers ----

fn payload(response: &SimklApiResponse) -> Map<String, Value> {
    if response.body.trim().is_empty() {
        return Map::new();
    }
    match serde_json::from_str::<Value>(&response.body) {
        Ok(Value::Object(object)) => object,
        _ => Map::new(),
    }
}

fn object_value<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    object.get(key).and_then(Value::as_object)
}

/// `stringValue`: a primitive's trimmed text, `None` for a JSON null or a blank text.
fn string_value(object: &Map<String, Value>, key: &str) -> Option<String> {
    let text = match object.get(key)? {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null | Value::Array(_) | Value::Object(_) => return None,
    };
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn int_value(object: &Map<String, Value>, key: &str) -> Option<i32> {
    string_value(object, key)?.parse().ok()
}

fn long_value(object: &Map<String, Value>, key: &str) -> Option<i64> {
    string_value(object, key)?.parse().ok()
}

fn double_value(object: &Map<String, Value>, key: &str) -> Option<f64> {
    string_value(object, key)?.parse().ok()
}

fn to_simkl_list_status(value: &str) -> Option<SimklListStatus> {
    let value = value.to_lowercase();
    [
        SimklListStatus::Watching,
        SimklListStatus::PlanToWatch,
        SimklListStatus::OnHold,
        SimklListStatus::Completed,
        SimklListStatus::Dropped,
    ]
    .into_iter()
    .find(|status| status.api_value() == value)
}

fn parse_simkl_media_type(value: &str) -> Option<SimklMediaType> {
    match value.to_lowercase().as_str() {
        "movie" | "movies" => Some(SimklMediaType::Movies),
        "anime" => Some(SimklMediaType::Anime),
        "tv" | "show" | "shows" => Some(SimklMediaType::Shows),
        _ => None,
    }
}

fn to_tracking_media_kind(value: &str) -> Option<TrackingMediaKind> {
    match value.to_lowercase().as_str() {
        "movie" | "movies" => Some(TrackingMediaKind::Movie),
        "anime" => Some(TrackingMediaKind::Anime),
        "tv" | "show" | "shows" => Some(TrackingMediaKind::Show),
        _ => None,
    }
}

fn to_response_media(object: &Map<String, Value>) -> SimklMedia {
    SimklMedia {
        title: string_value(object, "title"),
        year: int_value(object, "year"),
        ids: object_value(object, "ids")
            .map(|ids| {
                ids.iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        ..SimklMedia::default()
    }
}

fn array_objects(value: Option<&Value>) -> impl Iterator<Item = &Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

fn to_tracking_mutation_result(
    payload: &Map<String, Value>,
    attempted_count: usize,
) -> TrackingMutationResult {
    let not_found_count = object_value(payload, "not_found")
        .map(|not_found| {
            not_found
                .values()
                .map(|value| value.as_array().map_or(0, Vec::len))
                .sum()
        })
        .unwrap_or(0);
    TrackingMutationResult {
        attempted_count,
        not_found_count,
        resolutions: object_value(payload, "added")
            .map(to_mutation_resolutions)
            .unwrap_or_default(),
    }
}

fn to_mutation_resolutions(added: &Map<String, Value>) -> Vec<TrackingMutationResolution> {
    let history: Vec<TrackingMutationResolution> = array_objects(added.get("statuses"))
        .filter_map(|element| object_value(element, "response"))
        .filter_map(|response| to_mutation_resolution(response, "status", None))
        .collect();
    if !history.is_empty() {
        return history;
    }
    added
        .iter()
        .flat_map(|(bucket, value)| {
            let fallback = to_tracking_media_kind(bucket);
            array_objects(Some(value))
                .filter_map(move |element| to_mutation_resolution(element, "to", fallback))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn to_mutation_resolution(
    object: &Map<String, Value>,
    status_key: &str,
    fallback_kind: Option<TrackingMediaKind>,
) -> Option<TrackingMutationResolution> {
    let list_status = TrackingListStatus::from_wire_value(string_value(object, status_key).as_deref());
    let media_kind = string_value(object, "simkl_type")
        .and_then(|value| to_tracking_media_kind(&value))
        .or_else(|| string_value(object, "type").and_then(|value| to_tracking_media_kind(&value)))
        .or(fallback_kind);
    let provider_subtype = string_value(object, "anime_type");
    if list_status.is_none() && media_kind.is_none() && provider_subtype.is_none() {
        return None;
    }
    Some(TrackingMutationResolution {
        list_status,
        media_kind,
        provider_subtype,
    })
}

fn not_found_targets(payload: &Map<String, Value>) -> Vec<SimklMedia> {
    object_value(payload, "not_found")
        .map(|not_found| {
            not_found
                .values()
                .flat_map(|value| {
                    array_objects(Some(value))
                        .map(to_response_media)
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .unwrap_or_default()
}

struct HistoryStatus {
    target: SimklMedia,
    status: Option<SimklListStatus>,
    media_type: Option<SimklMediaType>,
    anime_type: Option<String>,
}

fn history_statuses(payload: &Map<String, Value>) -> Vec<HistoryStatus> {
    let Some(added) = object_value(payload, "added") else {
        return Vec::new();
    };
    array_objects(added.get("statuses"))
        .filter_map(|item| {
            let request = object_value(item, "request")?;
            let response = object_value(item, "response")?;
            Some(HistoryStatus {
                target: to_response_media(request),
                status: string_value(response, "status").and_then(|value| to_simkl_list_status(&value)),
                media_type: string_value(response, "simkl_type")
                    .and_then(|value| parse_simkl_media_type(&value)),
                anime_type: string_value(response, "anime_type"),
            })
        })
        .collect()
}

// ---- Receipts ----

/// `SimklResolvedListMutation`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimklResolvedListMutation {
    pub request: TrackingMediaReference,
    pub status: SimklListStatus,
    pub response_media: SimklMedia,
    pub resolved_media_type: Option<SimklMediaType>,
    pub anime_type: Option<String>,
}

/// `SimklResolvedHistoryMutation`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimklResolvedHistoryMutation {
    pub request: TrackingHistoryItem,
    pub status: Option<SimklListStatus>,
    pub media_type: Option<SimklMediaType>,
    pub anime_type: Option<String>,
}

/// `SimklDeletedCounts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SimklDeletedCounts {
    pub movies: i32,
    pub shows: i32,
    pub episodes: i32,
}

/// `SimklCommittedMutation`.
#[derive(Debug, Clone, PartialEq)]
pub enum SimklCommittedMutation {
    MoveToList(Vec<SimklResolvedListMutation>),
    AddToHistory(Vec<SimklResolvedHistoryMutation>),
    RemoveFromHistory {
        items: Vec<TrackingMediaReference>,
        deleted: SimklDeletedCounts,
    },
}

/// `SimklMutationReceipt`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimklMutationReceipt {
    pub result: TrackingMutationResult,
    pub mutation: SimklCommittedMutation,
    pub requires_reconciliation: bool,
}

/// `toListMutationReceipt`.
pub fn list_mutation_receipt(
    response: &SimklApiResponse,
    candidates: &[TrackingMediaReference],
) -> SimklMutationReceipt {
    let payload = payload(response);
    let result = to_tracking_mutation_result(&payload, candidates.len());
    let mut unmatched: Vec<TrackingMediaReference> = candidates.to_vec();
    let mut accepted = Vec::new();
    if let Some(added) = object_value(&payload, "added") {
        for (bucket, value) in added {
            let expected_movie = bucket == "movies";
            for response in array_objects(Some(value)) {
                let Some(status) =
                    string_value(response, "to").and_then(|value| to_simkl_list_status(&value))
                else {
                    continue;
                };
                let response_media = to_response_media(response);
                let anime_type = string_value(response, "anime_type");
                let resolved_media_type = if anime_type.is_some() {
                    Some(SimklMediaType::Anime)
                } else {
                    string_value(response, "type").and_then(|value| parse_simkl_media_type(&value))
                };
                let index = unmatched.iter().position(|candidate| {
                    (candidate.kind == TrackingMediaKind::Movie) == expected_movie
                        && response_media.matches_target(&to_simkl_media(candidate))
                });
                if let Some(index) = index {
                    accepted.push(SimklResolvedListMutation {
                        request: unmatched.remove(index),
                        status,
                        response_media,
                        resolved_media_type,
                        anime_type,
                    });
                }
            }
        }
    }
    let requires_reconciliation = accepted.len() + result.not_found_count < candidates.len();
    SimklMutationReceipt {
        result,
        mutation: SimklCommittedMutation::MoveToList(accepted),
        requires_reconciliation,
    }
}

/// `toHistoryMutationReceipt`.
pub fn history_mutation_receipt(
    response: &SimklApiResponse,
    candidates: &[TrackingHistoryItem],
) -> SimklMutationReceipt {
    let payload = payload(response);
    let result = to_tracking_mutation_result(&payload, candidates.len());
    let not_found = not_found_targets(&payload);
    let statuses = history_statuses(&payload);
    let accepted: Vec<SimklResolvedHistoryMutation> = candidates
        .iter()
        .filter(|candidate| {
            let media = to_simkl_media(&candidate.media);
            !not_found.iter().any(|target| target.matches_target(&media))
        })
        .map(|candidate| {
            let media = to_simkl_media(&candidate.media);
            let status = statuses
                .iter()
                .find(|record| record.target.matches_target(&media));
            SimklResolvedHistoryMutation {
                request: candidate.clone(),
                status: status.and_then(|record| record.status),
                media_type: status.and_then(|record| record.media_type),
                anime_type: status.and_then(|record| record.anime_type.clone()),
            }
        })
        .collect();
    let requires_reconciliation = accepted.iter().any(|resolved| {
        resolved.status.is_none()
            || (resolved.request.media.kind != TrackingMediaKind::Movie
                && resolved.request.media.episode.is_none())
    });
    SimklMutationReceipt {
        result,
        mutation: SimklCommittedMutation::AddToHistory(accepted),
        requires_reconciliation,
    }
}

/// `toHistoryRemovalReceipt`.
pub fn history_removal_receipt(
    response: &SimklApiResponse,
    candidates: &[TrackingMediaReference],
) -> SimklMutationReceipt {
    let payload = payload(response);
    let result = to_tracking_mutation_result(&payload, candidates.len());
    let not_found = not_found_targets(&payload);
    let accepted: Vec<TrackingMediaReference> = candidates
        .iter()
        .filter(|candidate| {
            let media = to_simkl_media(candidate);
            !not_found.iter().any(|target| target.matches_target(&media))
        })
        .cloned()
        .collect();
    let deleted = object_value(&payload, "deleted");
    let count = |key: &str| deleted.and_then(|deleted| int_value(deleted, key)).unwrap_or(0);
    let requires_reconciliation = accepted
        .iter()
        .any(|candidate| candidate.kind != TrackingMediaKind::Movie && candidate.episode.is_some());
    SimklMutationReceipt {
        result,
        mutation: SimklCommittedMutation::RemoveFromHistory {
            items: accepted,
            deleted: SimklDeletedCounts {
                movies: count("movies"),
                shows: count("shows"),
                episodes: count("episodes"),
            },
        },
        requires_reconciliation,
    }
}

// ---- Scrobble result ----

/// `SimklScrobbleOutcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimklScrobbleOutcome {
    Start,
    Pause,
    Scrobble,
}

/// `SimklScrobbleResult`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimklScrobbleResult {
    pub outcome: SimklScrobbleOutcome,
    pub playback_id: Option<i64>,
    pub progress: f64,
    pub media_type: SimklMediaType,
    pub media: SimklMedia,
    pub episode: Option<SimklPlaybackEpisode>,
    pub watched_at: Option<String>,
}

fn playback_episode_of(episode: &TrackingEpisode) -> SimklPlaybackEpisode {
    SimklPlaybackEpisode {
        season: episode.season,
        number: Some(episode.number),
        title: episode.title.clone(),
        ..SimklPlaybackEpisode::default()
    }
}

/// `toSimklScrobbleResult`.
pub fn scrobble_result(
    response: &SimklApiResponse,
    requested_action: TrackingScrobbleAction,
    event: &TrackingScrobbleEvent,
) -> SimklScrobbleResult {
    let payload = payload(response);
    let response_media_type = if payload.get("movie").is_some_and(Value::is_object) {
        Some(SimklMediaType::Movies)
    } else if payload.get("anime").is_some_and(Value::is_object) {
        Some(SimklMediaType::Anime)
    } else if payload.get("show").is_some_and(Value::is_object) {
        Some(SimklMediaType::Shows)
    } else {
        None
    };
    let media_type = response_media_type.unwrap_or_else(|| to_simkl_media_type(event.media.kind));
    let response_media = response_media_type.and_then(|kind| {
        let key = match kind {
            SimklMediaType::Movies => "movie",
            SimklMediaType::Shows => "show",
            SimklMediaType::Anime => "anime",
        };
        serde_json::from_value::<SimklMedia>(payload.get(key)?.clone()).ok()
    });
    let fallback_media = to_simkl_media(&event.media);
    let response_episode = payload
        .get("episode")
        .and_then(|value| serde_json::from_value::<SimklPlaybackEpisode>(value.clone()).ok());
    let episode = response_episode
        .or_else(|| event.media.episode.as_ref().map(playback_episode_of))
        .map(|base| SimklPlaybackEpisode {
            tvdb_season: base.tvdb_season.or_else(|| int_value(&payload, "tvdb_season")),
            tvdb_number: base.tvdb_number.or_else(|| int_value(&payload, "tvdb_number")),
            ..base
        });
    let progress = double_value(&payload, "progress")
        .map(|value| value.clamp(0.0, 100.0))
        .unwrap_or_else(|| event.progress_percent.clamp(0.0, 100.0));
    let outcome = if response.is_soft_success && response.status == 409 {
        SimklScrobbleOutcome::Scrobble
    } else {
        string_value(&payload, "action")
            .and_then(|action| match action.to_lowercase().as_str() {
                "start" => Some(SimklScrobbleOutcome::Start),
                "pause" => Some(SimklScrobbleOutcome::Pause),
                "scrobble" => Some(SimklScrobbleOutcome::Scrobble),
                _ => None,
            })
            .unwrap_or(match requested_action {
                TrackingScrobbleAction::Start => SimklScrobbleOutcome::Start,
                TrackingScrobbleAction::Pause => SimklScrobbleOutcome::Pause,
                TrackingScrobbleAction::Stop if progress >= 80.0 => SimklScrobbleOutcome::Scrobble,
                TrackingScrobbleAction::Stop => SimklScrobbleOutcome::Pause,
            })
    };
    SimklScrobbleResult {
        outcome,
        playback_id: long_value(&payload, "id").or_else(|| long_value(&payload, "sid")),
        progress,
        media_type,
        media: match response_media {
            Some(media) => media.merge_missing(Some(&fallback_media)),
            None => fallback_media,
        },
        episode,
        watched_at: string_value(&payload, "watched_at")
            .filter(|value| parse_simkl_utc_epoch_ms(Some(value)).is_some()),
    }
}

// ---- Reconciliation ----

impl SimklSyncSnapshot {
    /// `applyMutationReceipt`.
    pub fn apply_mutation_receipt(
        &self,
        receipt: &SimklMutationReceipt,
        committed_at_epoch_ms: i64,
        preference: SimklAnimeIdPreference,
    ) -> SimklSyncSnapshot {
        let Some(committed_at) = epoch_ms_to_utc_iso(committed_at_epoch_ms) else {
            return self.clone();
        };
        let updated = match &receipt.mutation {
            SimklCommittedMutation::MoveToList(items) => self.with_list_mutations(items, &committed_at),
            SimklCommittedMutation::AddToHistory(items) => {
                self.with_history_mutations(items, committed_at_epoch_ms, preference)
            }
            SimklCommittedMutation::RemoveFromHistory { items, .. } => self.without_history(items),
        };
        updated.reconcile_watched_playback(preference)
    }

    /// `applyScrobbleResult`.
    pub fn apply_scrobble_result(
        &self,
        result: &SimklScrobbleResult,
        committed_at_epoch_ms: i64,
        preference: SimklAnimeIdPreference,
    ) -> SimklSyncSnapshot {
        let Some(local_committed_at) = epoch_ms_to_utc_iso(committed_at_epoch_ms) else {
            return self.clone();
        };
        let updated = match result.outcome {
            SimklScrobbleOutcome::Start => self.clone(),
            SimklScrobbleOutcome::Pause => self.with_paused_scrobble(result, &local_committed_at),
            SimklScrobbleOutcome::Scrobble => {
                let committed_at = result
                    .watched_at
                    .clone()
                    .filter(|value| parse_simkl_utc_epoch_ms(Some(value)).is_some())
                    .unwrap_or(local_committed_at);
                self.with_completed_scrobble(result, &committed_at)
            }
        };
        updated.reconcile_watched_playback(preference)
    }

    fn with_list_mutations(
        &self,
        mutations: &[SimklResolvedListMutation],
        committed_at: &str,
    ) -> SimklSyncSnapshot {
        if mutations.is_empty() {
            return self.clone();
        }
        let mut updated = self.entries.clone();
        for mutation in mutations {
            let request_media = to_simkl_media(&mutation.request);
            let media = mutation.response_media.merge_missing(Some(&request_media));
            let index = index_of_matching_media(&updated, &media);
            let existing = index.map(|index| updated[index].clone());
            let media_type = existing
                .as_ref()
                .map(|entry| entry.media_type)
                .or(mutation.resolved_media_type)
                .unwrap_or_else(|| to_simkl_media_type(mutation.request.kind));
            let merged_media = media.merge_missing(existing.as_ref().and_then(SimklLibraryEntry::media));
            let base = existing.clone().unwrap_or_default();
            let entry = SimklLibraryEntry {
                media_type,
                anime_type: mutation.anime_type.clone().or(base.anime_type.clone()),
                local_poster_url: base.local_poster_url.clone().or_else(|| {
                    mutation
                        .request
                        .poster_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|url| !url.is_empty())
                        .map(str::to_string)
                }),
                added_to_watchlist_at: base
                    .added_to_watchlist_at
                    .clone()
                    .or_else(|| Some(committed_at.to_string())),
                status: Some(mutation.status),
                show: (media_type != SimklMediaType::Movies).then(|| merged_media.clone()),
                movie: (media_type == SimklMediaType::Movies).then_some(merged_media),
                ..base
            };
            match index {
                Some(index) => updated[index] = entry,
                None => updated.push(entry),
            }
        }
        SimklSyncSnapshot {
            entries: updated,
            ..self.clone()
        }
    }

    fn with_history_mutations(
        &self,
        mutations: &[SimklResolvedHistoryMutation],
        committed_at_epoch_ms: i64,
        preference: SimklAnimeIdPreference,
    ) -> SimklSyncSnapshot {
        let mut updated = self.clone();
        for mutation in mutations {
            let request = &mutation.request;
            let media_type = mutation
                .media_type
                .unwrap_or_else(|| to_simkl_media_type(request.media.kind));
            updated = updated.apply_scrobble_result(
                &SimklScrobbleResult {
                    outcome: SimklScrobbleOutcome::Scrobble,
                    playback_id: None,
                    progress: 100.0,
                    media_type,
                    media: to_simkl_media(&request.media),
                    episode: request.media.episode.as_ref().map(playback_episode_of),
                    watched_at: request.watched_at_epoch_ms.and_then(epoch_ms_to_utc_iso),
                },
                committed_at_epoch_ms,
                preference,
            );
            updated = updated.with_resolved_history_status(mutation);
        }
        updated
    }

    fn with_resolved_history_status(&self, mutation: &SimklResolvedHistoryMutation) -> SimklSyncSnapshot {
        let target = to_simkl_media(&mutation.request.media);
        let Some(index) = index_of_matching_media(&self.entries, &target) else {
            return self.clone();
        };
        let existing = &self.entries[index];
        let media_type = mutation.media_type.unwrap_or(existing.media_type);
        let media = existing.media().cloned().unwrap_or(target);
        let updated = SimklLibraryEntry {
            media_type,
            status: mutation.status.or(existing.status),
            anime_type: mutation.anime_type.clone().or(existing.anime_type.clone()),
            local_poster_url: existing.local_poster_url.clone().or_else(|| {
                mutation
                    .request
                    .media
                    .poster_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|url| !url.is_empty())
                    .map(str::to_string)
            }),
            show: (media_type != SimklMediaType::Movies).then(|| media.clone()),
            movie: (media_type == SimklMediaType::Movies).then_some(media),
            ..existing.clone()
        };
        let mut entries = self.entries.clone();
        entries[index] = updated;
        SimklSyncSnapshot {
            entries,
            ..self.clone()
        }
    }

    fn without_history(&self, mutations: &[TrackingMediaReference]) -> SimklSyncSnapshot {
        if mutations.is_empty() {
            return self.clone();
        }
        let mut updated = self.entries.clone();
        for mutation in mutations {
            let target = to_simkl_media(mutation);
            let matches =
                |entry: &SimklLibraryEntry| entry.media().is_some_and(|media| media.matches_target(&target));
            match &mutation.episode {
                Some(episode) if mutation.kind != TrackingMediaKind::Movie => {
                    updated = updated
                        .into_iter()
                        .map(|entry| {
                            if matches(&entry) {
                                without_watched_episode(&entry, episode.season, episode.number)
                            } else {
                                entry
                            }
                        })
                        .collect();
                }
                _ => updated.retain(|entry| !matches(entry)),
            }
        }
        SimklSyncSnapshot {
            entries: updated,
            ..self.clone()
        }
    }

    fn with_paused_scrobble(&self, result: &SimklScrobbleResult, committed_at: &str) -> SimklSyncSnapshot {
        let existing_entry = index_of_matching_entry(&self.entries, result).map(|index| &self.entries[index]);
        let existing_session = self.playback.iter().find(|session| {
            session
                .media()
                .is_some_and(|media| media.matches_target(&result.media))
        });
        let media = result
            .media
            .merge_missing(existing_entry.and_then(SimklLibraryEntry::media))
            .merge_missing(existing_session.and_then(SimklPlaybackSession::media));
        let media_type = existing_entry.map_or(result.media_type, |entry| entry.media_type);
        let is_anime_movie = media_type == SimklMediaType::Anime
            && (existing_entry.and_then(|entry| entry.anime_type.as_deref()) == Some("movie")
                || result.episode.is_none());
        let movie_like = media_type == SimklMediaType::Movies || is_anime_movie;
        let session = SimklPlaybackSession {
            id: result
                .playback_id
                .or(existing_session.and_then(|session| session.id)),
            progress: result.progress,
            paused_at: Some(committed_at.to_string()),
            kind: Some(if movie_like { "movie" } else { "episode" }.to_string()),
            episode: result.episode.as_ref().map(|episode| {
                merge_missing_episode(
                    episode,
                    existing_session.and_then(|session| session.episode.as_ref()),
                )
            }),
            show: (media_type == SimklMediaType::Shows).then(|| media.clone()),
            anime: (media_type == SimklMediaType::Anime && !is_anime_movie).then(|| media.clone()),
            movie: movie_like.then_some(media),
            ..SimklPlaybackSession::default()
        };
        let mut playback: Vec<SimklPlaybackSession> = self
            .playback
            .iter()
            .filter(|candidate| {
                !candidate
                    .media()
                    .is_some_and(|media| media.matches_target(&result.media))
            })
            .cloned()
            .collect();
        playback.push(session);
        SimklSyncSnapshot {
            playback,
            ..self.clone()
        }
    }

    fn with_completed_scrobble(&self, result: &SimklScrobbleResult, committed_at: &str) -> SimklSyncSnapshot {
        let mut entries = self.entries.clone();
        let index = index_of_matching_entry(&entries, result);
        let existing = index.map(|index| entries[index].clone());
        let movie_like = result.media_type == SimklMediaType::Movies
            || (result.media_type == SimklMediaType::Anime
                && (existing.as_ref().and_then(|entry| entry.anime_type.as_deref()) == Some("movie")
                    || result.episode.is_none()));
        let updated = if movie_like {
            match &existing {
                Some(entry) => with_watched_movie(entry, result, committed_at),
                None => to_watched_movie_entry(result, committed_at),
            }
        } else {
            match &existing {
                Some(entry) => with_watched_episode(entry, result, committed_at),
                None => to_watched_series_entry(result, committed_at),
            }
        };
        match index {
            Some(index) => entries[index] = updated,
            None => entries.push(updated),
        }
        SimklSyncSnapshot {
            entries,
            playback: self
                .playback
                .iter()
                .filter(|session| {
                    !session
                        .media()
                        .is_some_and(|media| media.matches_target(&result.media))
                })
                .cloned()
                .collect(),
            ..self.clone()
        }
    }
}

fn index_of_matching_media(entries: &[SimklLibraryEntry], target: &SimklMedia) -> Option<usize> {
    entries
        .iter()
        .position(|entry| entry.media().is_some_and(|media| media.matches_target(target)))
}

fn index_of_matching_entry(entries: &[SimklLibraryEntry], result: &SimklScrobbleResult) -> Option<usize> {
    entries
        .iter()
        .position(|entry| {
            entry.media_type == result.media_type
                && entry
                    .media()
                    .is_some_and(|media| media.matches_target(&result.media))
        })
        .or_else(|| index_of_matching_media(entries, &result.media))
}

fn without_watched_episode(entry: &SimklLibraryEntry, season: Option<i32>, number: i32) -> SimklLibraryEntry {
    let target_season = season.unwrap_or(1);
    let seasons: Vec<SimklSeason> = entry
        .seasons
        .iter()
        .map(|candidate_season| SimklSeason {
            episodes: candidate_season
                .episodes
                .iter()
                .map(|episode| {
                    let matches_canonical =
                        candidate_season.number == Some(target_season) && episode.number == Some(number);
                    let matches_tvdb = episode.tvdb.as_ref().is_some_and(|tvdb| {
                        tvdb.season == Some(target_season) && tvdb.episode == Some(number)
                    });
                    if matches_canonical || matches_tvdb {
                        SimklEpisode {
                            watched_at: None,
                            ..episode.clone()
                        }
                    } else {
                        episode.clone()
                    }
                })
                .collect(),
            ..candidate_season.clone()
        })
        .collect();
    let watched: Vec<&SimklEpisode> = seasons
        .iter()
        .flat_map(|season| &season.episodes)
        .filter(|episode| episode.watched_at.is_some())
        .collect();
    SimklLibraryEntry {
        last_watched_at: watched
            .iter()
            .filter_map(|episode| episode.watched_at.clone())
            .max(),
        watched_episodes_count: watched.len() as i32,
        seasons,
        ..entry.clone()
    }
}

fn with_watched_movie(
    entry: &SimklLibraryEntry,
    result: &SimklScrobbleResult,
    committed_at: &str,
) -> SimklLibraryEntry {
    SimklLibraryEntry {
        media_type: result.media_type,
        anime_type: if result.media_type == SimklMediaType::Anime {
            Some("movie".into())
        } else {
            entry.anime_type.clone()
        },
        last_watched_at: Some(committed_at.to_string()),
        status: Some(SimklListStatus::Completed),
        movie: Some(result.media.merge_missing(entry.media())),
        show: None,
        ..entry.clone()
    }
}

fn to_watched_movie_entry(result: &SimklScrobbleResult, committed_at: &str) -> SimklLibraryEntry {
    SimklLibraryEntry {
        media_type: result.media_type,
        anime_type: (result.media_type == SimklMediaType::Anime).then(|| "movie".into()),
        last_watched_at: Some(committed_at.to_string()),
        status: Some(SimklListStatus::Completed),
        movie: Some(result.media.clone()),
        ..SimklLibraryEntry::default()
    }
}

fn with_watched_episode(
    entry: &SimklLibraryEntry,
    result: &SimklScrobbleResult,
    committed_at: &str,
) -> SimklLibraryEntry {
    let Some(target) = &result.episode else {
        return entry.clone();
    };
    let (seasons, was_already_watched) = seasons_with_watched_episode(&entry.seasons, target, committed_at);
    SimklLibraryEntry {
        last_watched_at: Some(committed_at.to_string()),
        watched_episodes_count: entry.watched_episodes_count + if was_already_watched { 0 } else { 1 },
        show: Some(result.media.merge_missing(entry.media())),
        movie: None,
        seasons,
        ..entry.clone()
    }
}

fn to_watched_series_entry(result: &SimklScrobbleResult, committed_at: &str) -> SimklLibraryEntry {
    let seasons = match &result.episode {
        Some(target) => seasons_with_watched_episode(&[], target, committed_at).0,
        None => Vec::new(),
    };
    SimklLibraryEntry {
        media_type: result.media_type,
        last_watched_at: Some(committed_at.to_string()),
        status: Some(SimklListStatus::Watching),
        watched_episodes_count: if result.episode.is_none() { 0 } else { 1 },
        show: Some(result.media.clone()),
        seasons,
        ..SimklLibraryEntry::default()
    }
}

/// `List<SimklSeason>.withWatchedEpisode`: the seasons and whether the episode was watched.
fn seasons_with_watched_episode(
    seasons: &[SimklSeason],
    target: &SimklPlaybackEpisode,
    committed_at: &str,
) -> (Vec<SimklSeason>, bool) {
    let Some(target_number) = target.number else {
        return (seasons.to_vec(), false);
    };
    let target_season = target.season.unwrap_or(1);
    let target_mapping = match (target.tvdb_season, target.tvdb_number) {
        (Some(season), Some(episode)) => Some(SimklEpisodeMapping {
            season: Some(season),
            episode: Some(episode),
        }),
        _ => None,
    };
    let mut matched = false;
    let mut was_already_watched = false;
    let mut updated: Vec<SimklSeason> = seasons
        .iter()
        .map(|season| {
            let mut episodes: Vec<SimklEpisode> = season
                .episodes
                .iter()
                .map(|episode| {
                    if !episode_matches(
                        episode,
                        target_season,
                        target_number,
                        target_mapping.as_ref(),
                        season.number,
                    ) {
                        return episode.clone();
                    }
                    matched = true;
                    was_already_watched = episode.watched_at.is_some();
                    SimklEpisode {
                        watched_at: Some(committed_at.to_string()),
                        tvdb: target_mapping.clone().or(episode.tvdb.clone()),
                        ..episode.clone()
                    }
                })
                .collect();
            if !matched && season.number == Some(target_season) {
                matched = true;
                episodes.push(SimklEpisode {
                    number: Some(target_number),
                    watched_at: Some(committed_at.to_string()),
                    tvdb: target_mapping.clone(),
                    ..SimklEpisode::default()
                });
            }
            SimklSeason {
                episodes,
                ..season.clone()
            }
        })
        .collect();
    if !matched {
        updated.push(SimklSeason {
            number: Some(target_season),
            episodes: vec![SimklEpisode {
                number: Some(target_number),
                watched_at: Some(committed_at.to_string()),
                tvdb: target_mapping,
                ..SimklEpisode::default()
            }],
        });
    }
    (updated, was_already_watched)
}

fn episode_matches(
    episode: &SimklEpisode,
    target_season: i32,
    target_number: i32,
    target_mapping: Option<&SimklEpisodeMapping>,
    season_number: Option<i32>,
) -> bool {
    if let Some(mapping) = target_mapping
        && mapping.season.is_some()
        && mapping.episode.is_some()
        && episode
            .tvdb
            .as_ref()
            .is_some_and(|tvdb| tvdb.season == mapping.season && tvdb.episode == mapping.episode)
    {
        return true;
    }
    season_number == Some(target_season) && episode.number == Some(target_number)
}

fn merge_missing_episode(
    episode: &SimklPlaybackEpisode,
    fallback: Option<&SimklPlaybackEpisode>,
) -> SimklPlaybackEpisode {
    let Some(fallback) = fallback else {
        return episode.clone();
    };
    SimklPlaybackEpisode {
        season: episode.season.or(fallback.season),
        number: episode.number.or(fallback.number),
        title: episode
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .or_else(|| fallback.title.clone()),
        tvdb_season: episode.tvdb_season.or(fallback.tvdb_season),
        tvdb_number: episode.tvdb_number.or(fallback.tvdb_number),
    }
}

// ---- Watched marks ----

/// Content types that stand on their own and need no episode to be a real mark.
const MOVIE_LIKE_WATCHED_TYPES: [&str; 2] = ["movie", "film"];

/// `simklHistoryPushItems`: what may travel to Simkl as a watched mark. A mark without episode
/// coordinates describes a whole series, which Simkl answers by marking every episode watched;
/// only films go through without coordinates (anime marks without an episode are dropped too).
pub fn simkl_history_push_items(items: &[WatchedItem]) -> Vec<WatchedItem> {
    items
        .iter()
        .filter(|item| {
            let whole_series = item.season.is_none()
                && item.episode.is_none()
                && !MOVIE_LIKE_WATCHED_TYPES.contains(&item.kind.trim().to_lowercase().as_str());
            !whole_series
        })
        .cloned()
        .collect()
}

// ---- Service ----

fn invalid_request(message: &str) -> SimklApiError {
    SimklApiError::Api {
        status: None,
        error_code: None,
        message: message.to_string(),
    }
}

/// `SimklMutationService`: the requests; committing a receipt to the snapshot is the caller's
/// (`onMutationCommitted`).
pub struct SimklMutationService<E: SimklHttpEngine> {
    client: Arc<SimklApiClient<E>>,
}

impl<E: SimklHttpEngine> SimklMutationService<E> {
    pub fn new(client: Arc<SimklApiClient<E>>) -> Self {
        Self { client }
    }

    fn validated(items: &[TrackingMediaReference]) -> Result<(), SimklApiError> {
        if items.iter().all(TrackingMediaReference::has_resolvable_identity) {
            Ok(())
        } else {
            Err(invalid_request(
                "Simkl mutation requires a media ID or title for every item",
            ))
        }
    }

    fn write_request(path: &str, body: String) -> SimklApiRequest {
        let mut request = SimklApiRequest::new(SimklHttpMethod::Post, path);
        request.body = body;
        request.retry_policy = SimklRetryPolicy::SyncWrite;
        request
    }

    /// `moveToList`; `None` when there was nothing to send.
    pub async fn move_to_list(
        &self,
        items: &[TrackingMediaReference],
        destination: TrackingListStatus,
    ) -> Result<Option<SimklMutationReceipt>, SimklApiError> {
        Self::validated(items)?;
        if items.is_empty() {
            return Ok(None);
        }
        let response = self
            .client
            .execute(&Self::write_request(
                "/sync/add-to-list",
                build_list_mutation_body(items, destination),
            ))
            .await?;
        Ok(Some(list_mutation_receipt(&response, items)))
    }

    /// `addToHistory`.
    pub async fn add_to_history(
        &self,
        items: &[TrackingHistoryItem],
    ) -> Result<Option<SimklMutationReceipt>, SimklApiError> {
        if !items.iter().all(|item| item.media.has_resolvable_identity()) {
            return Err(invalid_request(
                "Simkl mutation requires a media ID or title for every item",
            ));
        }
        if items.is_empty() {
            return Ok(None);
        }
        let response = self
            .client
            .execute(&Self::write_request(
                "/sync/history",
                build_history_mutation_body(items),
            ))
            .await?;
        Ok(Some(history_mutation_receipt(&response, items)))
    }

    /// `removeFromHistory` (also `removeFromList`).
    pub async fn remove_from_history(
        &self,
        items: &[TrackingMediaReference],
    ) -> Result<Option<SimklMutationReceipt>, SimklApiError> {
        Self::validated(items)?;
        if items.is_empty() {
            return Ok(None);
        }
        let response = self
            .client
            .execute(&Self::write_request(
                "/sync/history/remove",
                build_history_removal_body(items),
            ))
            .await?;
        Ok(Some(history_removal_receipt(&response, items)))
    }

    /// `scrobble`: never retried; the next player event tries again.
    pub async fn scrobble(
        &self,
        action: TrackingScrobbleAction,
        event: &TrackingScrobbleEvent,
    ) -> Result<SimklScrobbleResult, SimklApiError> {
        if !event.media.has_resolvable_identity() {
            return Err(invalid_request("Simkl scrobble requires a media ID or title"));
        }
        if event.media.kind != TrackingMediaKind::Movie && event.media.episode.is_none() {
            return Err(invalid_request("Simkl series scrobble requires an episode"));
        }
        let mut request = SimklApiRequest::new(
            SimklHttpMethod::Post,
            format!("/scrobble/{}", action.wire_value()),
        );
        request.body = build_scrobble_body(event);
        request.retry_policy = SimklRetryPolicy::Never;
        request.scrobble_stop_conflict_is_success = action == TrackingScrobbleAction::Stop;
        let response = self.client.execute(&request).await?;
        Ok(scrobble_result(&response, action, event))
    }
}

/// `TrackingMutationResult(attemptedCount = 0)` for an empty write.
pub fn receipt_result(receipt: Option<&SimklMutationReceipt>) -> TrackingMutationResult {
    receipt.map(|receipt| receipt.result.clone()).unwrap_or_default()
}

#[cfg(test)]
#[path = "mutations_tests.rs"]
mod tests;
