//! The pure half of `TraktWatchedSyncAdapter` and `TraktWatchedProjection`: the watched pull
//! projection (movies and the shared show snapshot into watched items plus alias keys) and the
//! `/sync/history` add/remove request bodies with their remap-retry checks.

use crate::trakt_progress::{
    TraktWatchedShowSnapshotItem, TraktWatchedSnapshotIds, TraktWatchedSnapshotMedia,
};
use crate::watched::{WatchedItem, normalize_watched_marked_at_epoch_ms, watched_item_key};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// One page item of `/sync/watched/movies` (`TraktWatchedMovieDto`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TraktWatchedMovie {
    #[serde(default)]
    pub plays: Option<i32>,
    #[serde(default)]
    pub last_watched_at: Option<String>,
    #[serde(default)]
    pub movie: Option<TraktWatchedSnapshotMedia>,
}

/// `TraktWatchedProjectionCandidate`.
#[derive(Debug, Clone, PartialEq)]
pub struct TraktWatchedProjectionCandidate {
    pub item: WatchedItem,
    pub content_ids: Vec<String>,
}

/// `TraktWatchedProjection`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraktWatchedProjection {
    pub items: Vec<WatchedItem>,
    pub extra_watched_keys: BTreeSet<String>,
}

/// `traktWatchedContentIds`: imdb, `tmdb:`, `trakt:`, slug, `tvdb:`, distinct.
pub fn trakt_watched_content_ids(ids: Option<&TraktWatchedSnapshotIds>) -> Vec<String> {
    let Some(ids) = ids else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    let mut push = |value: String| {
        if !out.contains(&value) {
            out.push(value);
        }
    };
    if let Some(imdb) = ids
        .imdb
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        push(imdb.to_string());
    }
    if let Some(tmdb) = ids.tmdb {
        push(format!("tmdb:{tmdb}"));
    }
    if let Some(trakt) = ids.trakt {
        push(format!("trakt:{trakt}"));
    }
    if let Some(slug) = ids
        .slug
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        push(slug.to_string());
    }
    if let Some(tvdb) = ids.tvdb {
        push(format!("tvdb:{tvdb}"));
    }
    out
}

/// `ambiguousTraktWatchedShowIds`: ids found on more than one show.
pub fn ambiguous_trakt_watched_show_ids(content_ids_by_show: &[Vec<String>]) -> BTreeSet<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for ids in content_ids_by_show {
        let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        for id in unique {
            *counts.entry(id).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(id, _)| id.to_string())
        .collect()
}

/// `buildTraktWatchedProjection`: one item per key (newest mark wins), newest first, plus the
/// keys of each candidate's other ids.
pub fn build_trakt_watched_projection(
    candidates: &[TraktWatchedProjectionCandidate],
) -> TraktWatchedProjection {
    let mut by_key: IndexMap<String, &WatchedItem> = IndexMap::new();
    for candidate in candidates {
        let item = &candidate.item;
        let key = watched_item_key(&item.kind, &item.id, item.season, item.episode);
        match by_key.get(&key) {
            Some(existing) if existing.marked_at_epoch_ms >= item.marked_at_epoch_ms => {}
            _ => {
                by_key.insert(key, item);
            }
        }
    }
    let mut items: Vec<WatchedItem> = by_key.into_values().cloned().collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.marked_at_epoch_ms));
    let mut extra_watched_keys = BTreeSet::new();
    for candidate in candidates {
        let item = &candidate.item;
        let stored = watched_item_key(&item.kind, &item.id, item.season, item.episode);
        for content_id in &candidate.content_ids {
            let key = watched_item_key(&item.kind, content_id, item.season, item.episode);
            if key != stored {
                extra_watched_keys.insert(key);
            }
        }
    }
    TraktWatchedProjection {
        items,
        extra_watched_keys,
    }
}

/// `rankedTimestamp` of the watched adapter: the ISO time, else 0.
fn watched_ranked_timestamp(iso_date: Option<&str>) -> i64 {
    iso_date
        .filter(|date| !date.trim().is_empty())
        .and_then(nuvio_core::release_date::parse_zoned_iso_date_time_to_epoch_ms)
        .unwrap_or(0)
}

/// The candidate building of `TraktWatchedSyncAdapter.pull`.
pub fn project_trakt_watched(
    movies: &[TraktWatchedMovie],
    shows: &[TraktWatchedShowSnapshotItem],
) -> TraktWatchedProjection {
    let mut candidates = Vec::new();
    for entry in movies {
        let Some(movie) = &entry.movie else {
            continue;
        };
        let content_ids = trakt_watched_content_ids(movie.ids.as_ref());
        let Some(id) = content_ids.first().cloned() else {
            continue;
        };
        let name = movie.title.clone().unwrap_or_else(|| id.clone());
        candidates.push(TraktWatchedProjectionCandidate {
            item: WatchedItem {
                marked_at_epoch_ms: watched_ranked_timestamp(entry.last_watched_at.as_deref()),
                ..WatchedItem::new(&id, "movie", &name, None, None)
            },
            content_ids,
        });
    }
    let with_ids: Vec<(&TraktWatchedShowSnapshotItem, Vec<String>)> = shows
        .iter()
        .map(|item| {
            let ids = trakt_watched_content_ids(item.show.as_ref().and_then(|show| show.ids.as_ref()));
            (item, ids)
        })
        .collect();
    let ambiguous =
        ambiguous_trakt_watched_show_ids(&with_ids.iter().map(|(_, ids)| ids.clone()).collect::<Vec<_>>());
    for (item, content_ids) in with_ids {
        let Some(show) = &item.show else {
            continue;
        };
        let safe_ids: Vec<String> = content_ids
            .into_iter()
            .filter(|id| !ambiguous.contains(id))
            .collect();
        let Some(show_id) = safe_ids.first().cloned() else {
            continue;
        };
        let show_name = show.title.clone().unwrap_or_else(|| show_id.clone());
        for season in item.seasons.iter().flatten() {
            let Some(season_number) = season.number else {
                continue;
            };
            for episode in season.episodes.iter().flatten() {
                let Some(episode_number) = episode.number else {
                    continue;
                };
                if episode.plays.unwrap_or(1) <= 0 {
                    continue;
                }
                let watched_at = episode
                    .last_watched_at
                    .as_deref()
                    .or(item.last_watched_at.as_deref());
                candidates.push(TraktWatchedProjectionCandidate {
                    item: WatchedItem {
                        marked_at_epoch_ms: watched_ranked_timestamp(watched_at),
                        ..WatchedItem::new(
                            &show_id,
                            "series",
                            &show_name,
                            Some(season_number),
                            Some(episode_number),
                        )
                    },
                    content_ids: safe_ids.clone(),
                });
            }
        }
    }
    build_trakt_watched_projection(&candidates)
}

/// `TraktSyncIdsDto`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraktSyncIds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trakt: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmdb: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tvdb: Option<i64>,
}

fn parse_int(value: &str) -> Option<i64> {
    value.parse::<i32>().ok().map(i64::from)
}

fn strip_prefix_ignore_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

/// `parseIds`.
pub fn parse_history_ids(raw_id: &str) -> Option<TraktSyncIds> {
    let trimmed = raw_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("tt") {
        let imdb = trimmed.split(':').next().unwrap_or(trimmed);
        return Some(TraktSyncIds {
            imdb: Some(imdb.to_string()),
            ..TraktSyncIds::default()
        });
    }
    // `substringAfter(':')`: everything after the first `:`.
    let after_colon = |value: &str| value.split_once(':').map(|(_, rest)| rest.to_string());
    if strip_prefix_ignore_case(trimmed, "tmdb:").is_some() {
        let value = parse_int(&after_colon(trimmed)?)?;
        return Some(TraktSyncIds {
            tmdb: Some(value),
            ..TraktSyncIds::default()
        });
    }
    if strip_prefix_ignore_case(trimmed, "tvdb:").is_some() {
        let value = parse_int(&after_colon(trimmed)?)?;
        return Some(TraktSyncIds {
            tvdb: Some(value),
            ..TraktSyncIds::default()
        });
    }
    if strip_prefix_ignore_case(trimmed, "trakt:").is_some() {
        let value = parse_int(&after_colon(trimmed)?)?;
        return Some(TraktSyncIds {
            trakt: Some(value),
            ..TraktSyncIds::default()
        });
    }
    if let Some(numeric) = parse_int(trimmed.split(':').next().unwrap_or(trimmed)) {
        return Some(TraktSyncIds {
            trakt: Some(numeric),
            ..TraktSyncIds::default()
        });
    }
    if !trimmed.contains(':') {
        return Some(TraktSyncIds {
            slug: Some(trimmed.to_string()),
            ..TraktSyncIds::default()
        });
    }
    None
}

fn is_movie_type(kind: &str) -> bool {
    matches!(kind.trim().to_lowercase().as_str(), "movie" | "film")
}

/// `WatchedItem.shouldSyncToTraktHistory`.
pub fn should_sync_to_trakt_history(item: &WatchedItem) -> bool {
    is_movie_type(&item.kind) || (item.season.is_some() && item.episode.is_some())
}

/// Whether the item is an episode mark (the remap-retry filter).
pub fn is_history_episode_item(item: &WatchedItem) -> bool {
    item.season.is_some() && item.episode.is_some() && !is_movie_type(&item.kind)
}

/// `parseYear`: the first `(19|20)\d{2}` in the release info.
pub fn parse_year(value: Option<&str>) -> Option<i32> {
    let bytes = value.filter(|value| !value.trim().is_empty())?.as_bytes();
    bytes.windows(4).find_map(|window| {
        let digits = window.iter().all(u8::is_ascii_digit);
        let century = matches!(&window[..2], b"19" | b"20");
        (digits && century).then(|| std::str::from_utf8(window).ok()?.parse().ok())?
    })
}

/// `epochMsToIso` of the watched adapter: `unknown` for unset or non-millisecond values.
pub fn history_epoch_ms_to_iso(epoch_ms: i64) -> String {
    let normalized = normalize_watched_marked_at_epoch_ms(epoch_ms);
    if normalized <= 0 || normalized < 10_000_000_000 {
        return "unknown".to_string();
    }
    crate::trakt_progress::epoch_ms_to_trakt_iso(normalized)
}

/// `TraktHistoryEpisodeRequestDto`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraktHistoryEpisodeRequest {
    pub number: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watched_at: Option<String>,
}

/// `TraktHistorySeasonRequestDto`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraktHistorySeasonRequest {
    pub number: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episodes: Option<Vec<TraktHistoryEpisodeRequest>>,
}

/// `TraktHistoryMovieRequestDto`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraktHistoryMovieRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    pub ids: TraktSyncIds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watched_at: Option<String>,
}

/// `TraktHistoryShowRequestDto`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraktHistoryShowRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    pub ids: TraktSyncIds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seasons: Option<Vec<TraktHistorySeasonRequest>>,
}

/// `TraktHistoryAddRequestDto` / `TraktHistoryRemoveRequestDto`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TraktHistoryRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movies: Option<Vec<TraktHistoryMovieRequest>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shows: Option<Vec<TraktHistoryShowRequest>>,
}

impl TraktHistoryRequest {
    pub fn is_empty(&self) -> bool {
        self.movies.is_none() && self.shows.is_none()
    }

    pub fn has_shows(&self) -> bool {
        self.shows.is_some()
    }

    fn from_parts(movies: Vec<TraktHistoryMovieRequest>, shows: Vec<TraktHistoryShowRequest>) -> Self {
        Self {
            movies: (!movies.is_empty()).then_some(movies),
            shows: (!shows.is_empty()).then_some(shows),
        }
    }
}

fn watched_at(item: &WatchedItem) -> Option<String> {
    (item.marked_at_epoch_ms > 0).then(|| history_epoch_ms_to_iso(item.marked_at_epoch_ms))
}

fn title(item: &WatchedItem) -> Option<String> {
    (!item.name.trim().is_empty()).then(|| item.name.clone())
}

/// Adds one episode to the show with the same ids, or a new show entry (`push` grouping).
fn add_grouped_episode(
    shows: &mut Vec<TraktHistoryShowRequest>,
    item: &WatchedItem,
    ids: TraktSyncIds,
    season: i32,
    episode: i32,
) {
    let episode = TraktHistoryEpisodeRequest {
        number: episode,
        watched_at: watched_at(item),
    };
    if let Some(existing) = shows.iter_mut().find(|show| show.ids == ids) {
        let seasons = existing.seasons.get_or_insert_with(Vec::new);
        if let Some(season_entry) = seasons.iter_mut().find(|entry| entry.number == season) {
            season_entry.episodes.get_or_insert_with(Vec::new).push(episode);
        } else {
            seasons.push(TraktHistorySeasonRequest {
                number: season,
                episodes: Some(vec![episode]),
            });
        }
        return;
    }
    shows.push(TraktHistoryShowRequest {
        title: title(item),
        year: parse_year(item.release_info.as_deref()),
        ids,
        seasons: Some(vec![TraktHistorySeasonRequest {
            number: season,
            episodes: Some(vec![episode]),
        }]),
    });
}

/// The `push` body: items paired with their resolved ids (`resolveHistoryIds`), filtered by
/// `shouldSyncToTraktHistory`; episodes grouped per show and season.
pub fn build_history_add(items: &[(WatchedItem, TraktSyncIds)]) -> TraktHistoryRequest {
    let mut movies = Vec::new();
    let mut shows = Vec::new();
    for (item, ids) in items {
        if !should_sync_to_trakt_history(item) {
            continue;
        }
        if is_movie_type(&item.kind) {
            movies.push(TraktHistoryMovieRequest {
                title: title(item),
                year: parse_year(item.release_info.as_deref()),
                ids: ids.clone(),
                watched_at: watched_at(item),
            });
        } else if let (Some(season), Some(episode)) = (item.season, item.episode) {
            add_grouped_episode(&mut shows, item, ids.clone(), season, episode);
        }
    }
    TraktHistoryRequest::from_parts(movies, shows)
}

/// `retryWithRemappedEpisodes`: items paired with their ids and mapped (season, episode).
pub fn build_history_add_remapped(items: &[(WatchedItem, TraktSyncIds, i32, i32)]) -> TraktHistoryRequest {
    let mut shows = Vec::new();
    for (item, ids, season, episode) in items {
        add_grouped_episode(&mut shows, item, ids.clone(), *season, *episode);
    }
    TraktHistoryRequest::from_parts(Vec::new(), shows)
}

fn remove_show_entry(
    item: &WatchedItem,
    ids: TraktSyncIds,
    season: i32,
    episode: i32,
) -> TraktHistoryShowRequest {
    TraktHistoryShowRequest {
        title: title(item),
        year: parse_year(item.release_info.as_deref()),
        ids,
        seasons: Some(vec![TraktHistorySeasonRequest {
            number: season,
            episodes: Some(vec![TraktHistoryEpisodeRequest {
                number: episode,
                watched_at: None,
            }]),
        }]),
    }
}

/// The `delete` body: one show entry per episode, no `watched_at`.
pub fn build_history_remove(items: &[(WatchedItem, TraktSyncIds)]) -> TraktHistoryRequest {
    let mut movies = Vec::new();
    let mut shows = Vec::new();
    for (item, ids) in items {
        if !should_sync_to_trakt_history(item) {
            continue;
        }
        if is_movie_type(&item.kind) {
            movies.push(TraktHistoryMovieRequest {
                title: title(item),
                year: parse_year(item.release_info.as_deref()),
                ids: ids.clone(),
                watched_at: None,
            });
        } else if let (Some(season), Some(episode)) = (item.season, item.episode) {
            shows.push(remove_show_entry(item, ids.clone(), season, episode));
        }
    }
    TraktHistoryRequest::from_parts(movies, shows)
}

/// `retryDeleteWithRemappedEpisodes`.
pub fn build_history_remove_remapped(items: &[(WatchedItem, TraktSyncIds, i32, i32)]) -> TraktHistoryRequest {
    let shows = items
        .iter()
        .map(|(item, ids, season, episode)| remove_show_entry(item, ids.clone(), *season, *episode))
        .collect();
    TraktHistoryRequest::from_parts(Vec::new(), shows)
}

#[derive(Debug, Default, Deserialize)]
struct MutationCount {
    #[serde(default)]
    movies: Option<i32>,
    #[serde(default)]
    episodes: Option<i32>,
    #[serde(default)]
    shows: Option<i32>,
    #[serde(default)]
    seasons: Option<i32>,
}

#[derive(Debug, Default, Deserialize)]
struct NotFound {
    #[serde(default)]
    movies: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    shows: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    seasons: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    episodes: Option<Vec<serde_json::Value>>,
}

impl NotFound {
    fn any(&self) -> bool {
        [&self.movies, &self.shows, &self.seasons, &self.episodes]
            .iter()
            .any(|list| list.as_ref().is_some_and(|list| !list.is_empty()))
    }
}

#[derive(Debug, Default, Deserialize)]
struct HistoryResponse {
    #[serde(default)]
    added: Option<MutationCount>,
    #[serde(default)]
    deleted: Option<MutationCount>,
    #[serde(default)]
    not_found: Option<NotFound>,
}

fn decode_history_response(body: Option<&str>) -> Option<HistoryResponse> {
    body.filter(|body| !body.trim().is_empty())
        .and_then(|body| serde_json::from_str(body).ok())
}

fn success_status(status: Option<u16>) -> bool {
    status.is_some_and(|status| (200..=299).contains(&status))
}

/// The `push` remap-retry check (only consulted when the request had shows): no response,
/// non-2xx, anything not found, or nothing added.
pub fn should_retry_history_add(status: Option<u16>, body: Option<&str>) -> bool {
    let response = decode_history_response(body);
    let not_found = response
        .as_ref()
        .and_then(|response| response.not_found.as_ref())
        .is_some_and(NotFound::any);
    let added = response
        .as_ref()
        .and_then(|response| response.added.as_ref())
        .is_some_and(|added| {
            added.movies.unwrap_or(0)
                + added.episodes.unwrap_or(0)
                + added.shows.unwrap_or(0)
                + added.seasons.unwrap_or(0)
                > 0
        });
    !success_status(status) || not_found || !added
}

/// The `delete` remap-retry check (only consulted when episode items exist): no response,
/// non-2xx, anything not found, or no episode deleted.
pub fn should_retry_history_remove(status: Option<u16>, body: Option<&str>) -> bool {
    let response = decode_history_response(body);
    let not_found = response
        .as_ref()
        .and_then(|response| response.not_found.as_ref())
        .is_some_and(NotFound::any);
    let deleted_episodes = response
        .as_ref()
        .and_then(|response| response.deleted.as_ref())
        .and_then(|deleted| deleted.episodes)
        .unwrap_or(0);
    !success_status(status) || not_found || deleted_episodes == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trakt_progress::{TraktWatchedSnapshotEpisode, TraktWatchedSnapshotSeason};
    use serde_json::json;

    fn ids(imdb: Option<&str>, tmdb: Option<i64>, trakt: Option<i64>) -> TraktWatchedSnapshotIds {
        TraktWatchedSnapshotIds {
            trakt,
            slug: None,
            imdb: imdb.map(String::from),
            tmdb,
            tvdb: None,
        }
    }

    fn show(
        title: &str,
        ids: TraktWatchedSnapshotIds,
        episodes: &[(i32, Option<i32>)],
    ) -> TraktWatchedShowSnapshotItem {
        TraktWatchedShowSnapshotItem {
            plays: None,
            last_watched_at: Some("2024-01-02T03:04:05.000Z".into()),
            show: Some(TraktWatchedSnapshotMedia {
                title: Some(title.into()),
                year: None,
                ids: Some(ids),
            }),
            seasons: Some(vec![TraktWatchedSnapshotSeason {
                number: Some(1),
                episodes: Some(
                    episodes
                        .iter()
                        .map(|(number, plays)| TraktWatchedSnapshotEpisode {
                            number: Some(*number),
                            plays: *plays,
                            last_watched_at: None,
                        })
                        .collect(),
                ),
            }]),
        }
    }

    #[test]
    fn content_ids_follow_the_upstream_order() {
        let all = TraktWatchedSnapshotIds {
            trakt: Some(3),
            slug: Some(" slug ".into()),
            imdb: Some("tt1".into()),
            tmdb: Some(2),
            tvdb: Some(4),
        };
        assert_eq!(
            trakt_watched_content_ids(Some(&all)),
            ["tt1", "tmdb:2", "trakt:3", "slug", "tvdb:4"]
        );
        assert!(trakt_watched_content_ids(None).is_empty());
    }

    #[test]
    fn projection_drops_ambiguous_show_ids_and_keeps_aliases() {
        let shows = vec![
            show("A", ids(Some("tt1"), Some(10), None), &[(1, None), (2, Some(0))]),
            show("B", ids(Some("tt2"), Some(10), None), &[(1, Some(2))]),
        ];
        let movies = vec![TraktWatchedMovie {
            plays: Some(1),
            last_watched_at: Some("2024-02-01T00:00:00.000Z".into()),
            movie: Some(TraktWatchedSnapshotMedia {
                title: None,
                year: None,
                ids: Some(ids(None, Some(7), Some(8))),
            }),
        }];
        let projection = project_trakt_watched(&movies, &shows);
        assert_eq!(projection.items.len(), 3);
        assert_eq!(projection.items[0].id, "tmdb:7");
        assert_eq!(projection.items[0].name, "tmdb:7");
        assert!(projection.items.iter().all(|item| item.episode != Some(2)));
        assert_eq!(
            projection.extra_watched_keys.iter().collect::<Vec<_>>(),
            ["movie:trakt:8:-1:-1"]
        );
    }

    #[test]
    fn projection_keeps_the_newest_duplicate() {
        let older = TraktWatchedProjectionCandidate {
            item: WatchedItem {
                marked_at_epoch_ms: 1,
                ..WatchedItem::new("tt1", "movie", "Old", None, None)
            },
            content_ids: vec!["tt1".into()],
        };
        let newer = TraktWatchedProjectionCandidate {
            item: WatchedItem {
                marked_at_epoch_ms: 2,
                ..WatchedItem::new("tt1", "movie", "New", None, None)
            },
            content_ids: vec!["tt1".into()],
        };
        let projection = build_trakt_watched_projection(&[older, newer]);
        assert_eq!(projection.items.len(), 1);
        assert_eq!(projection.items[0].name, "New");
    }

    #[test]
    fn history_ids_parse_like_upstream() {
        assert_eq!(
            parse_history_ids("tt123:1:2").unwrap().imdb.as_deref(),
            Some("tt123")
        );
        assert_eq!(parse_history_ids("TMDB:55").unwrap().tmdb, Some(55));
        assert_eq!(parse_history_ids("tvdb:9").unwrap().tvdb, Some(9));
        assert_eq!(parse_history_ids("trakt:4").unwrap().trakt, Some(4));
        assert_eq!(parse_history_ids("42:1:1").unwrap().trakt, Some(42));
        assert_eq!(
            parse_history_ids("some-slug").unwrap().slug.as_deref(),
            Some("some-slug")
        );
        assert_eq!(parse_history_ids("tmdb:x"), None);
        assert_eq!(parse_history_ids("kitsu:1"), None);
        assert_eq!(parse_history_ids("  "), None);
    }

    #[test]
    fn year_and_iso_follow_the_adapter_rules() {
        assert_eq!(parse_year(Some("Released 2019-2021")), Some(2019));
        assert_eq!(parse_year(Some("1850")), None);
        assert_eq!(parse_year(None), None);
        assert_eq!(history_epoch_ms_to_iso(0), "unknown");
        assert_eq!(history_epoch_ms_to_iso(9_999_999_999), "unknown");
        assert_eq!(
            history_epoch_ms_to_iso(1_704_164_645_000),
            "2024-01-02T03:04:05.000Z"
        );
        assert_eq!(
            history_epoch_ms_to_iso(20_240_102_030_405),
            "2024-01-02T03:04:05.000Z"
        );
    }

    #[test]
    fn add_groups_episodes_and_remove_keeps_one_entry_per_episode() {
        let show_ids = TraktSyncIds {
            imdb: Some("tt9".into()),
            ..TraktSyncIds::default()
        };
        let movie_ids = TraktSyncIds {
            tmdb: Some(5),
            ..TraktSyncIds::default()
        };
        let episode = |number: i32| WatchedItem {
            marked_at_epoch_ms: 1_704_164_645_000,
            release_info: Some("2020".into()),
            ..WatchedItem::new("tt9", "series", "Show", Some(1), Some(number))
        };
        let items = vec![
            (episode(1), show_ids.clone()),
            (episode(2), show_ids.clone()),
            (WatchedItem::new("tmdb:5", "movie", "", None, None), movie_ids),
            (WatchedItem::new("tt9", "series", "Show", None, None), show_ids),
        ];
        let add = serde_json::to_value(build_history_add(&items)).unwrap();
        assert_eq!(
            add,
            json!({
                "movies": [{"ids": {"tmdb": 5}}],
                "shows": [{"title": "Show", "year": 2020, "ids": {"imdb": "tt9"}, "seasons": [{"number": 1, "episodes": [
                    {"number": 1, "watched_at": "2024-01-02T03:04:05.000Z"},
                    {"number": 2, "watched_at": "2024-01-02T03:04:05.000Z"}
                ]}]}]
            })
        );
        let remove = build_history_remove(&items);
        assert_eq!(remove.shows.as_ref().unwrap().len(), 2);
        assert!(
            serde_json::to_string(&remove)
                .unwrap()
                .find("watched_at")
                .is_none()
        );
        assert!(build_history_add(&[]).is_empty());
    }

    #[test]
    fn retry_checks_match_the_adapter() {
        assert!(should_retry_history_add(None, None));
        assert!(should_retry_history_add(
            Some(500),
            Some(r#"{"added":{"episodes":1}}"#)
        ));
        assert!(should_retry_history_add(
            Some(201),
            Some(r#"{"added":{"episodes":0}}"#)
        ));
        assert!(should_retry_history_add(
            Some(201),
            Some(r#"{"added":{"episodes":1},"not_found":{"episodes":[{}]}}"#)
        ));
        assert!(!should_retry_history_add(
            Some(201),
            Some(r#"{"added":{"episodes":1}}"#)
        ));
        assert!(should_retry_history_remove(
            Some(200),
            Some(r#"{"deleted":{"movies":1}}"#)
        ));
        assert!(!should_retry_history_remove(
            Some(200),
            Some(r#"{"deleted":{"episodes":1}}"#)
        ));
    }
}
