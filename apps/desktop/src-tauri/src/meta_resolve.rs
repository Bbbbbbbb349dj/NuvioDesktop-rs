//! `MetaDetailsRepository.resolveMetaFromManifests` (`MetaDetailsRepository.kt:573-604`): the
//! first addon's meta wins, except for a series whose meta has no numbered episodes. Then the
//! next addon with numbered episodes supplies the videos, and the first meta keeps its name,
//! artwork, description and ids.

use nuvio_core::meta::MetaDetails;

/// `normalizeMoreLikeThisType(requestedType) == "series"`.
fn is_series_request(kind: &str) -> bool {
    matches!(
        kind.trim().to_ascii_lowercase().as_str(),
        "series" | "show" | "tv" | "tvshow"
    )
}

/// `groupedEpisodesForDisplay().isNotEmpty()` on the meta forced to `series`: a video with a
/// season or an episode number.
fn has_numbered_episodes(meta: &MetaDetails) -> bool {
    meta.videos
        .iter()
        .any(|video| video.season.is_some() || video.episode.is_some())
}

fn non_blank(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

/// Folds the metas the addons return, in manifest order.
pub(crate) struct MetaResolver {
    is_series: bool,
    preferred: Option<MetaDetails>,
}

impl MetaResolver {
    pub(crate) fn new(requested_kind: &str) -> Self {
        Self {
            is_series: is_series_request(requested_kind),
            preferred: None,
        }
    }

    /// One addon's meta. `Some` when the search is over.
    pub(crate) fn offer(&mut self, meta: MetaDetails) -> Option<MetaDetails> {
        if !self.is_series {
            return Some(meta);
        }
        if !has_numbered_episodes(&meta) {
            if self.preferred.is_none() {
                self.preferred = Some(meta);
            }
            return None;
        }
        let mut series = meta;
        series.kind = "series".to_owned();
        let Some(first) = self.preferred.take() else {
            return Some(series);
        };
        Some(merge(first, series))
    }

    /// `return preferred`: the first meta without episodes, when no addon had any.
    pub(crate) fn finish(self) -> Option<MetaDetails> {
        self.preferred
    }
}

fn merge(first: MetaDetails, series: MetaDetails) -> MetaDetails {
    // `series.seasonPosters + first.seasonPosters`: the first meta's posters win per season.
    let mut season_posters = series.season_posters;
    for (season, url) in first.season_posters.iter().cloned() {
        if let Some(entry) = season_posters.iter_mut().find(|(number, _)| *number == season) {
            entry.1 = url;
        } else {
            season_posters.push((season, url));
        }
    }
    MetaDetails {
        kind: "series".to_owned(),
        name: if first.name.trim().is_empty() {
            series.name
        } else {
            first.name.clone()
        },
        poster: non_blank(first.poster.clone()).or(series.poster),
        background: non_blank(first.background.clone()).or(series.background),
        logo: non_blank(first.logo.clone()).or(series.logo),
        description: non_blank(first.description.clone()).or(series.description),
        imdb_id: non_blank(first.imdb_id.clone()).or(series.imdb_id),
        default_video_id: non_blank(first.default_video_id.clone()).or(series.default_video_id),
        videos: series.videos,
        season_posters,
        has_scheduled_videos: first.has_scheduled_videos || series.has_scheduled_videos,
        ..first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::meta::MetaVideo;

    fn meta(kind: &str, name: &str, episodes: &[(Option<i32>, Option<i32>)]) -> MetaDetails {
        MetaDetails {
            id: "tt1".into(),
            kind: kind.into(),
            name: name.into(),
            videos: episodes
                .iter()
                .enumerate()
                .map(|(index, (season, episode))| MetaVideo {
                    id: format!("v{index}"),
                    season: *season,
                    episode: *episode,
                    ..MetaVideo::default()
                })
                .collect(),
            ..MetaDetails::default()
        }
    }

    #[test]
    fn movies_take_the_first_meta() {
        let mut resolver = MetaResolver::new("movie");
        let first = resolver.offer(meta("movie", "A", &[])).expect("first");
        assert_eq!(first.name, "A");
    }

    #[test]
    fn a_series_with_episodes_wins_at_once_as_series() {
        let mut resolver = MetaResolver::new("tv");
        let found = resolver
            .offer(meta("tv", "A", &[(Some(1), Some(1))]))
            .expect("found");
        assert_eq!(found.kind, "series");
        assert_eq!(found.videos.len(), 1);
    }

    #[test]
    fn a_series_without_episodes_borrows_the_next_addons_videos() {
        let mut resolver = MetaResolver::new("series");
        let mut first = meta("series", "First", &[(None, None)]);
        first.poster = Some("first-poster".into());
        first.logo = Some(" ".into());
        first.season_posters = vec![(1, "first-s1".into())];
        assert!(resolver.offer(first).is_none());
        let mut second = meta("series", "Second", &[(Some(1), Some(1)), (Some(1), Some(2))]);
        second.poster = Some("second-poster".into());
        second.logo = Some("second-logo".into());
        second.season_posters = vec![(1, "second-s1".into()), (2, "second-s2".into())];
        second.has_scheduled_videos = true;
        let merged = resolver.offer(second).expect("merged");
        assert_eq!(merged.name, "First");
        assert_eq!(merged.kind, "series");
        assert_eq!(merged.poster.as_deref(), Some("first-poster"));
        assert_eq!(merged.logo.as_deref(), Some("second-logo"));
        assert_eq!(merged.videos.len(), 2);
        assert!(merged.has_scheduled_videos);
        assert_eq!(
            merged.season_posters,
            vec![(1, "first-s1".to_string()), (2, "second-s2".to_string())]
        );
    }

    #[test]
    fn no_addon_with_episodes_keeps_the_first_meta() {
        let mut resolver = MetaResolver::new("series");
        assert!(resolver.offer(meta("series", "First", &[])).is_none());
        assert!(resolver.offer(meta("series", "Second", &[])).is_none());
        assert_eq!(resolver.finish().expect("preferred").name, "First");
    }
}
