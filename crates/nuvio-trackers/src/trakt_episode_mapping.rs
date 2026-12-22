//! The pure half of `TraktEpisodeMappingService.kt`: mapping episode numbers between addon
//! metadata (multi-season, often for anime) and Trakt (often absolute numbering), by a unique
//! normalized title, else by the global sorted index. The shell fetches and caches the lists.

use std::collections::HashMap;
use std::sync::LazyLock;

use nuvio_core::meta::MetaVideo;
use regex::Regex;
use serde::Deserialize;

use crate::trakt_ids::parse_trakt_content_ids;

/// `EpisodeMappingEntry`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EpisodeMappingEntry {
    pub season: i32,
    pub episode: i32,
    pub title: Option<String>,
    pub video_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktSeasonEpisodeDto {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub season: Option<i32>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TraktSeasonDto {
    #[serde(default)]
    pub number: Option<i32>,
    #[serde(default)]
    pub episodes: Option<Vec<TraktSeasonEpisodeDto>>,
}

/// `hasSameSeasonStructure`: the same episode count in every season.
pub fn has_same_season_structure(addon: &[EpisodeMappingEntry], trakt: &[EpisodeMappingEntry]) -> bool {
    let counts = |episodes: &[EpisodeMappingEntry]| {
        let mut per_season: HashMap<i32, usize> = HashMap::new();
        for episode in episodes {
            *per_season.entry(episode.season).or_default() += 1;
        }
        per_season
    };
    counts(addon) == counts(trakt)
}

static NON_ALPHANUMERIC: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^a-z0-9]+").unwrap());
static COLLAPSED_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static GENERIC_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(episode|ep|e) \d+$").unwrap());

/// `normalizeEpisodeTitle`.
pub fn normalize_episode_title(title: Option<&str>) -> String {
    let Some(title) = title else { return String::new() };
    let lowered = title.to_lowercase();
    let spaced = NON_ALPHANUMERIC.replace_all(&lowered, " ");
    COLLAPSED_SPACES.replace_all(spaced.trim(), " ").into_owned()
}

/// `isUsefulEpisodeTitle`: not blank and not a generic "Episode 3".
pub fn is_useful_episode_title(normalized: &str) -> bool {
    !normalized.trim().is_empty() && !GENERIC_TITLE.is_match(normalized)
}

fn sorted(episodes: &[EpisodeMappingEntry]) -> Vec<&EpisodeMappingEntry> {
    let mut ordered: Vec<&EpisodeMappingEntry> = episodes.iter().collect();
    ordered.sort_by_key(|episode| (episode.season, episode.episode));
    ordered
}

/// `remapEpisodeBetweenLists`.
fn remap_between_lists(
    requested_season: i32,
    requested_episode: i32,
    requested_video_id: Option<&str>,
    requested_title: Option<&str>,
    source: &[EpisodeMappingEntry],
    target: &[EpisodeMappingEntry],
) -> Option<EpisodeMappingEntry> {
    if source.is_empty() || target.is_empty() {
        return None;
    }
    let ordered_source = sorted(source);
    let ordered_target = sorted(target);
    let current = requested_video_id
        .filter(|id| !id.trim().is_empty())
        .and_then(|id| {
            ordered_source
                .iter()
                .find(|episode| episode.video_id.as_deref() == Some(id))
        })
        .or_else(|| {
            ordered_source
                .iter()
                .find(|episode| episode.season == requested_season && episode.episode == requested_episode)
        })
        .copied()?;
    let title = normalize_episode_title(requested_title.or(current.title.as_deref()));
    if is_useful_episode_title(&title) {
        let matches: Vec<&&EpisodeMappingEntry> = ordered_target
            .iter()
            .filter(|episode| normalize_episode_title(episode.title.as_deref()) == title)
            .collect();
        if matches.len() == 1 {
            return Some((**matches[0]).clone());
        }
    }
    let index = ordered_source.iter().position(|episode| *episode == current)?;
    ordered_target.get(index).map(|episode| (*episode).clone())
}

/// `remapEpisodeByTitleOrIndex`: addon → Trakt.
pub fn remap_episode_by_title_or_index(
    requested_season: i32,
    requested_episode: i32,
    requested_video_id: Option<&str>,
    requested_title: Option<&str>,
    addon: &[EpisodeMappingEntry],
    trakt: &[EpisodeMappingEntry],
) -> Option<EpisodeMappingEntry> {
    remap_between_lists(
        requested_season,
        requested_episode,
        requested_video_id,
        requested_title,
        addon,
        trakt,
    )
}

/// `reverseRemapEpisodeByTitleOrIndex`: Trakt → addon.
pub fn reverse_remap_episode_by_title_or_index(
    requested_season: i32,
    requested_episode: i32,
    requested_title: Option<&str>,
    addon: &[EpisodeMappingEntry],
    trakt: &[EpisodeMappingEntry],
) -> Option<EpisodeMappingEntry> {
    remap_between_lists(
        requested_season,
        requested_episode,
        None,
        requested_title,
        trakt,
        addon,
    )
}

/// `parseTraktSeasonsPayload`: every episode of the numbered seasons (specials left out).
pub fn parse_trakt_seasons_payload(payload: &str) -> Vec<EpisodeMappingEntry> {
    let Ok(mut seasons) = serde_json::from_str::<Vec<TraktSeasonDto>>(payload) else {
        return Vec::new();
    };
    seasons.retain(|season| season.number.unwrap_or(0) > 0);
    seasons.sort_by_key(|season| season.number);
    seasons
        .iter()
        .flat_map(|season| {
            season.episodes.iter().flatten().filter_map(move |episode| {
                Some(EpisodeMappingEntry {
                    season: episode.season.or(season.number)?,
                    episode: episode.number?,
                    title: episode.title.clone(),
                    video_id: None,
                })
            })
        })
        .collect()
}

/// `toEpisodeMappingEntries`: the numbered episodes of an addon meta, once each, in order.
pub fn addon_episode_entries(videos: &[MetaVideo]) -> Vec<EpisodeMappingEntry> {
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<EpisodeMappingEntry> = videos
        .iter()
        .filter_map(|video| {
            let season = video.season.filter(|season| *season > 0)?;
            let episode = video.episode?;
            Some(EpisodeMappingEntry {
                season,
                episode,
                title: Some(video.title.clone()).filter(|title| !title.trim().is_empty()),
                video_id: Some(video.id.clone()).filter(|id| !id.trim().is_empty()),
            })
        })
        .filter(|entry| {
            seen.insert(
                entry
                    .video_id
                    .clone()
                    .unwrap_or_else(|| format!("{}:{}", entry.season, entry.episode)),
            )
        })
        .collect();
    entries.sort_by_key(|entry| (entry.season, entry.episode));
    entries
}

/// `resolveShowLookupId`: imdb, Trakt id or slug of the content id, else of the video id.
pub fn resolve_show_lookup_id(content_id: Option<&str>, video_id: Option<&str>) -> Option<String> {
    let pick = |raw: Option<&str>| {
        let ids = parse_trakt_content_ids(raw.unwrap_or_default());
        let has_any = ids.imdb.as_deref().is_some_and(|imdb| !imdb.trim().is_empty())
            || ids.trakt.is_some()
            || ids.slug.as_deref().is_some_and(|slug| !slug.trim().is_empty());
        (
            has_any,
            ids.imdb
                .filter(|imdb| !imdb.trim().is_empty())
                .or_else(|| ids.trakt.map(|trakt| trakt.to_string()))
                .or_else(|| ids.slug.filter(|slug| !slug.trim().is_empty())),
        )
    };
    let (content_has_any, content) = pick(content_id);
    if content_has_any {
        return content;
    }
    pick(video_id).1
}

/// The meta ids `fetchAddonEpisodes` tries: the id, and what follows `tmdb:` / `trakt:`.
pub fn addon_episode_id_candidates(content_id: &str) -> Vec<String> {
    let mut ids = vec![content_id.to_owned()];
    for prefix in ["tmdb:", "trakt:"] {
        if let Some(rest) = content_id.strip_prefix(prefix) {
            // `substringAfter(':')`: everything after the first colon.
            ids.push(rest.to_owned());
        }
    }
    ids.dedup();
    ids
}

/// The meta types `fetchAddonEpisodes` tries.
pub fn addon_episode_type_candidates(content_type: &str) -> Vec<String> {
    let normalized = content_type.to_lowercase();
    let mut types = Vec::new();
    if !normalized.trim().is_empty() {
        types.push(normalized.clone());
    }
    if matches!(normalized.as_str(), "series" | "tv") {
        types.push("series".into());
        types.push("tv".into());
    }
    let mut unique = Vec::new();
    for value in types {
        if !unique.contains(&value) {
            unique.push(value);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    fn episode(
        season: i32,
        episode: i32,
        title: Option<&str>,
        video_id: Option<&str>,
    ) -> EpisodeMappingEntry {
        EpisodeMappingEntry {
            season,
            episode,
            title: title.map(str::to_owned),
            video_id: video_id.map(str::to_owned),
        }
    }

    fn plain(season: i32, number: i32) -> EpisodeMappingEntry {
        episode(season, number, None, None)
    }

    #[test]
    fn same_structure_compares_per_season_episode_counts() {
        let addon = [plain(1, 1), plain(1, 2), plain(2, 1)];
        assert!(!has_same_season_structure(
            &addon,
            &[plain(1, 1), plain(2, 1), plain(2, 2)]
        ));
        assert!(has_same_season_structure(
            &addon,
            &[plain(1, 1), plain(1, 2), plain(2, 1)]
        ));
    }

    #[test]
    fn forward_mapping_uses_global_sorted_index_for_anime_numbering() {
        let addon = [
            episode(1, 1, None, Some("show:1:1")),
            episode(1, 2, None, Some("show:1:2")),
            episode(2, 1, None, Some("show:2:1")),
            episode(2, 2, None, Some("show:2:2")),
        ];
        let trakt = [plain(1, 1), plain(1, 2), plain(1, 3), plain(1, 4)];
        let mapped = remap_episode_by_title_or_index(2, 1, None, None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (1, 3));
    }

    #[test]
    fn reverse_mapping_uses_global_sorted_index_for_trakt_absolute_numbering() {
        let addon = [plain(1, 1), plain(1, 2), plain(2, 1), plain(2, 2)];
        let trakt = [plain(1, 1), plain(1, 2), plain(1, 3), plain(1, 4)];
        let mapped = reverse_remap_episode_by_title_or_index(1, 3, None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (2, 1));
    }

    #[test]
    fn unique_normalized_title_wins_over_index() {
        let addon = [
            episode(1, 1, Some("The Storm"), None),
            episode(1, 2, Some("Aftermath"), None),
        ];
        let trakt = [
            episode(1, 1, Some("Aftermath"), None),
            episode(1, 2, Some("The Storm!"), None),
        ];
        let mapped = remap_episode_by_title_or_index(1, 1, None, None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (1, 2));
    }

    #[test]
    fn generic_title_falls_back_to_index() {
        let addon = [
            episode(1, 1, Some("Episode 1"), None),
            episode(2, 1, Some("Actual Title"), None),
        ];
        let trakt = [
            episode(1, 1, Some("Actual Title"), None),
            episode(1, 2, Some("Episode 1"), None),
        ];
        let mapped = remap_episode_by_title_or_index(1, 1, None, None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (1, 1));
    }

    #[test]
    fn duplicate_title_falls_back_to_index() {
        let addon = [
            episode(1, 1, Some("Pilot"), None),
            episode(2, 1, Some("Other"), None),
        ];
        let trakt = [
            episode(1, 1, Some("Pilot"), None),
            episode(1, 2, Some("Pilot"), None),
        ];
        let mapped = remap_episode_by_title_or_index(1, 1, None, None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (1, 1));
    }

    #[test]
    fn video_id_selects_source_episode_before_season_episode() {
        let addon = [
            episode(1, 1, None, Some("show:1:1")),
            episode(2, 1, None, Some("show:2:1")),
        ];
        let trakt = [plain(1, 1), plain(1, 2)];
        let mapped = remap_episode_by_title_or_index(1, 1, Some("show:2:1"), None, &addon, &trakt).unwrap();
        assert_eq!((mapped.season, mapped.episode), (1, 2));
    }

    #[test]
    fn index_outside_target_range_returns_none() {
        let addon = [plain(1, 1), plain(1, 2)];
        let trakt = [plain(1, 1)];
        assert!(remap_episode_by_title_or_index(1, 2, None, None, &addon, &trakt).is_none());
    }

    #[test]
    fn seasons_payload_and_lookup_ids() {
        let parsed = parse_trakt_seasons_payload(
            r#"[{"number":2,"episodes":[{"number":1,"title":"B"}]},{"number":0,"episodes":[{"number":1}]},
                {"number":1,"episodes":[{"number":1,"season":1,"title":"A"}]}]"#,
        );
        assert_eq!(
            parsed.iter().map(|e| (e.season, e.episode)).collect::<Vec<_>>(),
            [(1, 1), (2, 1)]
        );
        assert_eq!(resolve_show_lookup_id(Some("tt5"), None).as_deref(), Some("tt5"));
        assert_eq!(
            resolve_show_lookup_id(Some("tmdb:5"), Some("trakt:9")).as_deref(),
            Some("9")
        );
        assert_eq!(addon_episode_id_candidates("tmdb:42"), ["tmdb:42", "42"]);
        assert_eq!(addon_episode_type_candidates("tv"), ["tv", "series"]);
        assert_eq!(normalize_episode_title(Some("  The  Storm!! ")), "the storm");
        assert!(!is_useful_episode_title("ep 4"));
    }
}
