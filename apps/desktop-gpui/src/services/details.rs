//! Local title/episode actions use the same normalized watched/progress payloads as the shipping client.
use super::*;
mod personal_rating;
use nuvio_core::meta::MetaVideo;
use nuvio_trackers::{
    WatchProgressEntry, WatchedState,
    primary_action::{SeriesPrimaryAction, series_primary_action},
    progress::is_series_like,
    series::{
        episode_playback_id, episode_watched_item, has_watched_all_main_season_episodes,
        released_main_season_episodes, series_watched_item,
    },
};
use personal_rating::CachedMovieRating;
#[derive(Clone, Default)]
pub(crate) struct DetailsState {
    pub episode_progress: std::collections::HashMap<String, f32>,
    pub season_text_mode: bool,
    pub watched: bool,
    pub watched_episodes: std::collections::HashSet<String>,
    pub target: Option<String>,
    /// The episode the play button opens and whether it resumes, follows or starts there.
    pub series_action: Option<SeriesPrimaryAction>,
    pub movie_resume: bool,
    /// How its episodes are shuffled; `None` where that is not offered.
    pub shuffle: Option<nuvio_trackers::shuffle::EpisodeShuffleSettings>,
    pub personal_rating: Option<CachedMovieRating>,
}
impl Data {
    pub(crate) fn details_state(&self, m: &MetaDetails) -> Result<DetailsState> {
        let seen = WatchedState::decode(self.db.watched_payload(self.profile).map_err(err)?.as_deref());
        self.show_watched_posters(&seen);
        let progress = self.progress()?;
        let mut watched_episodes = std::collections::HashSet::new();
        let mut episode_progress = std::collections::HashMap::new();
        let entries = progress.entries();
        let mut by_video = std::collections::HashMap::new();
        let mut by_episode = std::collections::HashMap::new();
        for entry in &entries {
            if entry.parent_meta_id != m.id || !entry.parent_meta_type.eq_ignore_ascii_case(&m.kind) {
                continue;
            }
            by_video
                .entry(entry.video_id.as_str())
                .and_modify(|saved: &mut &WatchProgressEntry| {
                    if saved.last_updated_epoch_ms < entry.last_updated_epoch_ms {
                        *saved = entry;
                    }
                })
                .or_insert(entry);
            if let Some(key) = entry.season_number.zip(entry.episode_number) {
                by_episode
                    .entry(key)
                    .and_modify(|saved: &mut &WatchProgressEntry| {
                        if saved.last_updated_epoch_ms < entry.last_updated_epoch_ms {
                            *saved = entry;
                        }
                    })
                    .or_insert(entry);
            }
        }
        for video in &m.videos {
            let item = by_video
                .get(episode_playback_id(m, video).as_str())
                .or_else(|| by_video.get(video.id.as_str()))
                .or_else(|| {
                    video
                        .season
                        .zip(video.episode)
                        .and_then(|key| by_episode.get(&key))
                });
            if seen.is_watched(&m.id, &m.kind, video.season, video.episode)
                || item.is_some_and(|p| p.is_effectively_completed())
            {
                watched_episodes.insert(video.id.clone());
            }
            if let Some(fraction) = item
                .filter(|p| p.duration_ms > 0 && !p.is_completed)
                .map(|p| p.progress_fraction())
                .filter(|p| p.is_finite())
            {
                episode_progress.insert(video.id.clone(), fraction);
            }
        }
        let season_text_mode = self
            .db
            .get_setting(&nuvio_storage::profile_setting_key(
                "season_view_mode",
                self.profile,
            ))
            .map_err(err)?
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("text"));
        let series = is_series_like(&m.kind, true)
            || m.videos.iter().any(|v| v.season.is_some() || v.episode.is_some());
        let shuffle = self.shuffle_settings(m);
        let shuffled = shuffle.filter(|settings| settings.enabled);
        let series_action = if let Some(settings) = shuffled {
            self.shuffled_action(m, settings, &entries, &seen)
        } else if series {
            series_primary_action(
                m,
                &entries,
                &seen.items(),
                |v| seen.is_watched(&m.id, &m.kind, v.season, v.episode),
                &nuvio_core::release_date::today_iso_date(),
                now(),
                self.continue_preferences()?.up_next_from_furthest_episode,
                false,
                true,
            )
        } else {
            None
        };
        let target = if let Some(action) = &series_action {
            let pair = action.season_number.zip(action.episode_number);
            Some(
                m.videos
                    .iter()
                    .find(|v| match pair {
                        Some(_) => v.season.zip(v.episode) == pair,
                        None => episode_playback_id(m, v) == action.video_id,
                    })
                    .map(|v| v.id.clone())
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| action.video_id.clone()),
            )
        } else if m.kind == "movie" {
            Some(m.default_video_id.clone().unwrap_or_else(|| m.id.clone()))
        } else {
            m.default_video_id.clone().filter(|_| m.videos.is_empty())
        };
        let movie_resume = !series
            && entries.iter().any(|e| {
                e.parent_meta_id == m.id
                    && e.parent_meta_type.eq_ignore_ascii_case(&m.kind)
                    && e.is_in_progress_for_continue_watching()
            });
        Ok(DetailsState {
            episode_progress,
            season_text_mode,
            watched: seen.is_watched(&m.id, &m.kind, None, None)
                || seen.is_fully_watched_series(&m.id, &m.kind),
            watched_episodes,
            target,
            series_action,
            movie_resume,
            shuffle,
            personal_rating: self.cached_personal_movie_rating(m, now()),
        })
    }
    pub(crate) fn set_season_text_mode(&self, enabled: bool) -> Result<()> {
        self.db
            .set_setting(
                &nuvio_storage::profile_setting_key("season_view_mode", self.profile),
                if enabled { "text" } else { "posters" },
            )
            .map_err(err)
    }
    pub(crate) fn toggle_title_watched(
        &self,
        m: &MetaDetails,
        ep: Option<&MetaVideo>,
    ) -> Result<DetailsState> {
        let series = is_series_like(&m.kind, true);
        let available = released_main_season_episodes(m, now());
        let mut items = vec![];
        let mut ids = vec![];
        if let Some(ep) = ep {
            if !nuvio_trackers::series::is_released_by(ep.released.as_deref(), ep.available, now()) {
                return Err("This episode has not been released.".into());
            }
            items.push(episode_watched_item(m, ep));
            ids.push(episode_playback_id(m, ep));
        } else {
            items.push(series_watched_item(m));
            if series {
                for v in &available {
                    items.push(episode_watched_item(m, v));
                    ids.push(episode_playback_id(m, v))
                }
            } else {
                ids.push(m.default_video_id.clone().unwrap_or_else(|| m.id.clone()))
            }
        }
        let stamp = now();
        let marked = self
            .db
            .update_watched_with_progress(self.profile, |w, p| {
                let mut watched = WatchedState::decode(w);
                let mut progress = WatchProgressState::decode(p);
                let mut clear_ids = ids.clone();
                let previously = if let Some(e) = ep {
                    let mut completed = false;
                    for entry in progress.entries().into_iter().filter(|entry| {
                        entry.parent_meta_id == m.id
                            && entry.parent_meta_type.eq_ignore_ascii_case(&m.kind)
                            && (entry.video_id == e.id
                                || ids.contains(&entry.video_id)
                                || e.season.zip(e.episode).is_some_and(|key| {
                                    entry.season_number.zip(entry.episode_number) == Some(key)
                                }))
                    }) {
                        completed |= entry.is_effectively_completed();
                        clear_ids.push(entry.video_id);
                    }
                    watched.is_watched(&m.id, &m.kind, e.season, e.episode) || completed
                } else {
                    watched.is_watched(&m.id, &m.kind, None, None)
                        || watched.is_fully_watched_series(&m.id, &m.kind)
                };
                if !previously && series && ep.is_none() && available.is_empty() {
                    return (None, None, false);
                }
                if previously {
                    watched.unmark(&items);
                } else {
                    watched.mark(&items, stamp);
                }
                if series && (ep.is_none() || previously) {
                    watched.set_fully_watched_series(&m.kind, &m.id, !previously && ep.is_none());
                }
                let changed = !progress.clear_progress(&clear_ids, Some(&m.id)).is_empty();
                (
                    Some(watched.encode()),
                    changed.then(|| progress.encode()),
                    !previously,
                )
            })
            .map_err(err)?;
        if marked && series {
            self.clear_next_up_dismissal(&m.id)?;
            self.note_finished_series(m)?;
        }
        self.details_state(m)
    }

    /// Marks the series itself once every released episode of its seasons has been watched. The
    /// opposite is left to the watched actions: here the history may not be complete yet.
    pub(crate) fn note_finished_series(&self, meta: &MetaDetails) -> Result<()> {
        if !is_series_like(&meta.kind, true) {
            return Ok(());
        }
        let stamp = now();
        self.db
            .update_watched_with_progress(self.profile, |w, p| {
                let mut watched = WatchedState::decode(w);
                let entries = WatchProgressState::decode(p).entries();
                let finished = has_watched_all_main_season_episodes(meta, stamp, |ep| {
                    watched.is_watched(&meta.id, &meta.kind, ep.season, ep.episode)
                        || entries
                            .iter()
                            .any(|e| e.is_effectively_completed() && progress_matches_episode(e, meta, ep))
                });
                if !finished {
                    return (None, None, ());
                }
                let has_mark = watched.is_watched(&meta.id, &meta.kind, None, None);
                if !watched.set_fully_watched_series(&meta.kind, &meta.id, true) && has_mark {
                    return (None, None, ());
                }
                if !has_mark {
                    watched.mark(&[series_watched_item(meta)], stamp);
                }
                (Some(watched.encode()), None, ())
            })
            .map_err(err)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_actions_preserve_profile_and_unreleased_episodes() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let main = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db, 2, 2).unwrap();
        let mut movie = MetaDetails {
            id: "fixture".into(),
            kind: "movie".into(),
            name: "Movie".into(),
            ..Default::default()
        };
        main.set_season_text_mode(true).unwrap();
        assert!(main.details_state(&movie).unwrap().season_text_mode);
        assert!(!other.details_state(&movie).unwrap().season_text_mode);
        assert!(main.toggle_title_watched(&movie, None).unwrap().watched);
        assert!(!other.details_state(&movie).unwrap().watched);
        assert!(!main.toggle_title_watched(&movie, None).unwrap().watched);
        movie.kind = "series".into();
        movie.videos = vec![
            MetaVideo {
                id: "released".into(),
                available: true,
                season: Some(1),
                episode: Some(1),
                released: Some("2005-01-01".into()),
                ..Default::default()
            },
            MetaVideo {
                id: "future".into(),
                available: true,
                season: Some(2),
                episode: Some(1),
                released: Some("2099-01-01".into()),
                ..Default::default()
            },
        ];
        assert_eq!(
            main.details_state(&movie).unwrap().target.as_deref(),
            Some("released")
        );
        assert!(main.toggle_title_watched(&movie, Some(&movie.videos[1])).is_err());
        let status = main.toggle_title_watched(&movie, None).unwrap();
        assert!(status.watched && status.watched_episodes.contains("released"));
    }

    #[test]
    fn play_follows_the_watched_episodes_instead_of_the_first_gap() {
        use nuvio_trackers::primary_action::SeriesPrimaryActionKind as Kind;
        let db = Arc::new(Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let episode = |season, episode| MetaVideo {
            id: format!("source-{season}-{episode}"),
            available: true,
            season: Some(season),
            episode: Some(episode),
            released: Some("2005-01-01".into()),
            ..Default::default()
        };
        let show = MetaDetails {
            id: "show".into(),
            kind: "series".into(),
            videos: vec![
                episode(1, 1),
                episode(1, 2),
                episode(2, 1),
                episode(2, 2),
                episode(2, 3),
            ],
            ..Default::default()
        };
        let state = data.details_state(&show).unwrap();
        assert_eq!(state.target.as_deref(), Some("source-1-1"));
        assert_eq!(state.series_action.unwrap().kind, Kind::Play);

        let mut prefs = data.continue_preferences().unwrap();
        prefs.add_dismissed("show");
        data.store_dismissals(&prefs).unwrap();
        let state = data.toggle_title_watched(&show, Some(&show.videos[3])).unwrap();
        assert!(!data.continue_preferences().unwrap().is_dismissed("show"));
        assert_eq!(state.target.as_deref(), Some("source-2-3"));
        assert_eq!(state.series_action.unwrap().kind, Kind::UpNext);

        let mut row = WatchProgressEntry::new("series", "show", "series", "show:1:2", "Show");
        (row.season_number, row.episode_number) = (Some(1), Some(2));
        (row.last_position_ms, row.duration_ms) = (300_000, 1_200_000);
        row.last_updated_epoch_ms = now() + 1_000;
        db.update_watch_progress(1, |_| {
            let mut state = nuvio_trackers::WatchProgressState::default();
            state.apply_external_progress(vec![row.clone()]);
            (Some(state.encode()), ())
        })
        .unwrap();
        let state = data.details_state(&show).unwrap();
        assert_eq!(state.target.as_deref(), Some("source-1-2"));
        assert_eq!(state.series_action.unwrap().kind, Kind::Resume);

        for i in [0, 1, 2] {
            assert!(
                !data
                    .toggle_title_watched(&show, Some(&show.videos[i]))
                    .unwrap()
                    .watched
            );
        }
        assert!(
            data.toggle_title_watched(&show, Some(&show.videos[4]))
                .unwrap()
                .watched
        );
    }
}

#[derive(Clone, Copy)]
pub(crate) enum EpisodeScope {
    Previous,
    Season,
}

pub(crate) fn scoped_episodes<'a>(
    meta: &'a MetaDetails,
    target: &str,
    scope: EpisodeScope,
    stamp: i64,
) -> Result<Vec<&'a MetaVideo>> {
    use nuvio_trackers::series::{
        is_released_by, previous_released_episodes_before, released_episodes_for_season,
    };
    if !is_series_like(&meta.kind, true) {
        return Err("Episode group actions require an episodic title.".into());
    }
    let mut ids = std::collections::HashMap::new();
    let mut coordinates = std::collections::HashMap::new();
    for video in &meta.videos {
        *ids.entry(video.id.as_str()).or_insert(0_u32) += 1;
        if let Some(pair) = video.season.zip(video.episode) {
            *coordinates.entry(pair).or_insert(0_u32) += 1;
        }
    }
    let known = |ep: &MetaVideo| {
        if ep.id.is_empty() || ids.get(ep.id.as_str()) != Some(&1) {
            return false;
        }
        ep.season.zip(ep.episode).is_some_and(|(season, episode)| {
            season >= 0 && episode > 0 && coordinates.get(&(season, episode)) == Some(&1)
        })
    };
    let target = meta
        .videos
        .iter()
        .find(|ep| {
            ep.id == target && known(ep) && is_released_by(ep.released.as_deref(), ep.available, stamp)
        })
        .ok_or("The selected episode cannot be identified safely.")?;
    let result = match scope {
        EpisodeScope::Previous => previous_released_episodes_before(meta, target, stamp),
        EpisodeScope::Season => released_episodes_for_season(meta, target.season, stamp),
    };
    if result.len() > 2_048
        || !result
            .iter()
            .all(|ep| known(ep) && is_released_by(ep.released.as_deref(), ep.available, stamp))
    {
        return Err("Some released episodes cannot be identified safely.".into());
    }
    Ok(result)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeasonScope {
    Current,
    Previous,
}

pub(crate) fn scoped_season(
    meta: &MetaDetails,
    season: i32,
    scope: SeasonScope,
    stamp: i64,
) -> Result<Vec<&MetaVideo>> {
    use nuvio_trackers::series::{
        is_released_by, released_episodes_before_season, released_episodes_for_season,
    };
    if season <= 0 || !is_series_like(&meta.kind, true) {
        return Err("Choose an identifiable regular season.".into());
    }
    let mut ids = std::collections::HashMap::new();
    let mut coordinates = std::collections::HashMap::new();
    for video in &meta.videos {
        *ids.entry(video.id.as_str()).or_insert(0_u32) += 1;
        if let Some(pair) = video.season.zip(video.episode) {
            *coordinates.entry(pair).or_insert(0_u32) += 1;
        }
    }
    let safe = |set: &[&MetaVideo]| {
        set.len() <= 2_048
            && set.iter().all(|ep| {
                !ep.id.trim().is_empty()
                    && ids.get(ep.id.as_str()) == Some(&1)
                    && ep
                        .season
                        .zip(ep.episode)
                        .is_some_and(|(s, e)| s > 0 && e > 0 && coordinates.get(&(s, e)) == Some(&1))
                    && is_released_by(ep.released.as_deref(), ep.available, stamp)
            })
    };
    let current = released_episodes_for_season(meta, Some(season), stamp);
    if current.is_empty() || !safe(&current) {
        return Err("This season has no safely identifiable released episodes.".into());
    }
    if scope == SeasonScope::Current {
        return Ok(current);
    }
    let earlier = released_episodes_before_season(meta, season, stamp);
    if !safe(&earlier) {
        return Err("Earlier seasons contain ambiguous episode identities.".into());
    }
    Ok(earlier)
}

fn progress_matches_episode(entry: &WatchProgressEntry, meta: &MetaDetails, ep: &MetaVideo) -> bool {
    if entry.parent_meta_id != meta.id || !entry.parent_meta_type.eq_ignore_ascii_case(&meta.kind) {
        return false;
    }
    if let Some(coords) = entry.season_number.zip(entry.episode_number) {
        return Some(coords) == ep.season.zip(ep.episode);
    }
    entry.video_id == ep.id || entry.video_id == episode_playback_id(meta, ep)
}

impl Data {
    pub(crate) fn toggle_episode_group(
        &self,
        meta: &MetaDetails,
        target: &str,
        scope: EpisodeScope,
        expected: &[(String, bool)],
    ) -> Result<DetailsState> {
        let stamp = now();
        let episodes = scoped_episodes(meta, target, scope, stamp)?;
        self.update_episode_membership(meta, &episodes, expected, false, stamp)
    }

    pub(crate) fn update_season_watched(
        &self,
        meta: &MetaDetails,
        season: i32,
        scope: SeasonScope,
        expected: &[(String, bool)],
    ) -> Result<DetailsState> {
        let stamp = now();
        let episodes = scoped_season(meta, season, scope, stamp)?;
        self.update_episode_membership(meta, &episodes, expected, scope == SeasonScope::Previous, stamp)
    }

    fn update_episode_membership(
        &self,
        meta: &MetaDetails,
        episodes: &[&MetaVideo],
        expected: &[(String, bool)],
        mark_only: bool,
        stamp: i64,
    ) -> Result<DetailsState> {
        if episodes.is_empty() {
            return Err("There are no released episodes in this group.".into());
        }
        let applied = self
            .db
            .update_watched_with_progress(self.profile, |w, p| {
                let mut watched = WatchedState::decode(w);
                let mut progress = WatchProgressState::decode(p);
                let entries = progress.entries();
                let status = |ep: &MetaVideo, watched: &WatchedState, entries: &[WatchProgressEntry]| {
                    watched.is_watched(&meta.id, &meta.kind, ep.season, ep.episode)
                        || entries
                            .iter()
                            .any(|e| e.is_effectively_completed() && progress_matches_episode(e, meta, ep))
                };
                let current: Vec<_> = episodes
                    .iter()
                    .map(|ep| (ep.id.clone(), status(ep, &watched, &entries)))
                    .collect();
                let all_marked = current.iter().all(|(_, marked)| *marked);
                if current.as_slice() != expected || mark_only && all_marked {
                    return (None, None, false);
                }
                // A mark-only action must not re-stamp watched rows or remove
                // completed progress that made an already-watched row visible.
                let changed: Vec<_> = episodes
                    .iter()
                    .zip(&current)
                    .filter(|(_, (_, marked))| !mark_only || !marked)
                    .map(|(ep, _)| *ep)
                    .collect();
                let items: Vec<_> = changed.iter().map(|ep| episode_watched_item(meta, ep)).collect();
                if all_marked {
                    watched.unmark(&items);
                } else {
                    watched.mark(&items, stamp);
                }
                let mut changed_progress = false;
                for entry in entries
                    .iter()
                    .filter(|entry| changed.iter().any(|ep| progress_matches_episode(entry, meta, ep)))
                {
                    // Evaluate every match, and only clear progress for episodes changed in this transaction.
                    changed_progress |= progress.remove_confirmed_history_entry(entry);
                }
                let remaining = if changed_progress {
                    progress.entries()
                } else {
                    entries
                };
                let main = released_main_season_episodes(meta, stamp);
                if !main.is_empty() {
                    let full = main.iter().all(|ep| status(ep, &watched, &remaining));
                    watched.set_fully_watched_series(&meta.kind, &meta.id, full);
                    let title = [series_watched_item(meta)];
                    let has_title = watched.is_watched(&meta.id, &meta.kind, None, None);
                    if full && !has_title {
                        watched.mark(&title, stamp);
                    } else if !full && has_title {
                        watched.unmark(&title);
                    }
                }
                (
                    Some(watched.encode()),
                    changed_progress.then(|| progress.encode()),
                    true,
                )
            })
            .map_err(err)?;
        if !applied {
            return Err("Watched activity changed. Reopen the watched actions and try again.".into());
        }
        if expected.iter().any(|(_, marked)| !marked) {
            self.clear_next_up_dismissal(&meta.id)?;
        }
        self.details_state(meta)
    }
}

#[cfg(test)]
mod episode_group_service_tests {
    use super::*;
    #[test]
    fn episode_group_rejects_stale_and_ambiguous_actions_and_keeps_other_progress() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let mut meta = MetaDetails {
            kind: "series".into(),
            id: "tt1234567".into(),
            name: "Synthetic title".into(),
            videos: (1..=3)
                .map(|e| MetaVideo {
                    id: format!("alt-{e}"),
                    season: Some(1),
                    episode: Some(e),
                    available: true,
                    released: Some(if e == 3 { "2099-01-01" } else { "2000-01-01" }.into()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let row = |video: &str, episode| {
            let mut p = WatchProgressEntry::new("series", &meta.id, "series", video, "Fixture");
            p.season_number = Some(1);
            p.episode_number = Some(episode);
            p.last_position_ms = 25_000;
            p.duration_ms = 120_000;
            p.last_updated_epoch_ms = now();
            p
        };
        let mut p = WatchProgressState::default();
        p.apply_playback(row("old-provider-id", 1), false);
        p.apply_playback(row("alt-2", 2), false);
        db.update_watch_progress(1, |_| (Some(p.encode()), ())).unwrap();
        let expected = vec![("alt-1".into(), false)];
        let view = data
            .toggle_episode_group(&meta, "alt-2", EpisodeScope::Previous, &expected)
            .unwrap();
        assert_eq!(view.watched_episodes.len(), 1);
        assert!(view.watched_episodes.contains("alt-1"));
        assert_eq!(data.progress().unwrap().entries().len(), 1);
        assert_eq!(data.progress().unwrap().entries()[0].video_id, "alt-2");
        assert!(other.details_state(&meta).unwrap().watched_episodes.is_empty());
        let prior = db.watched_payload(1).unwrap();
        assert!(
            data.toggle_episode_group(&meta, "alt-2", EpisodeScope::Previous, &expected)
                .is_err()
        );
        let mut duplicate = meta.videos[1].clone();
        duplicate.id = "ambiguous-alt".into();
        meta.videos.push(duplicate);
        assert!(
            data.toggle_episode_group(&meta, "alt-2", EpisodeScope::Season, &expected)
                .is_err()
        );
        assert_eq!(db.watched_payload(1).unwrap(), prior);
    }
}

#[cfg(test)]
mod season_actions_service_tests {
    use super::*;

    #[test]
    fn previous_seasons_marks_only_unseen_released_main_members_and_rejects_stale_requests() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let mut meta = MetaDetails {
            kind: "series".into(),
            id: "tt1234567".into(),
            name: "Synthetic title".into(),
            videos: [
                (0, 1, "2005-01-01"),
                (1, 1, "2005-01-01"),
                (1, 2, "2005-01-02"),
                (1, 3, "2099-01-01"),
                (2, 1, "2005-01-01"),
                (3, 1, "2005-01-01"),
            ]
            .into_iter()
            .map(|(s, e, release)| MetaVideo {
                id: format!("episode-{s}-{e}"),
                season: Some(s),
                episode: Some(e),
                available: true,
                released: Some(release.into()),
                ..Default::default()
            })
            .collect(),
            ..Default::default()
        };
        let row = |s, e, completed| {
            let video = format!("previous-provider-{s}-{e}");
            let mut p = WatchProgressEntry::new("series", &meta.id, "series", &video, "Fixture");
            p.season_number = Some(s);
            p.episode_number = Some(e);
            p.last_position_ms = if completed { 117_000 } else { 25_000 };
            p.is_completed = completed;
            p.duration_ms = 120_000;
            p.last_updated_epoch_ms = now();
            p
        };
        let mut progress = WatchProgressState::default();
        for (s, e, done) in [
            (0, 1, false),
            (1, 1, true),
            (1, 2, false),
            (1, 3, false),
            (2, 1, false),
            (3, 1, false),
        ] {
            progress.apply_playback(row(s, e, done), false);
        }
        db.update_watch_progress(1, |_| (Some(progress.encode()), ()))
            .unwrap();
        let expected = vec![("episode-1-1".into(), true), ("episode-1-2".into(), false)];
        assert!(scoped_season(&meta, 0, SeasonScope::Current, now()).is_err());
        assert!(
            scoped_season(&meta, 1, SeasonScope::Previous, now())
                .unwrap()
                .is_empty()
        );
        let result = data
            .update_season_watched(&meta, 2, SeasonScope::Previous, &expected)
            .unwrap();
        assert_eq!(result.watched_episodes.len(), 2);
        for id in ["episode-1-1", "episode-1-2"] {
            assert!(result.watched_episodes.contains(id));
        }
        let remaining_progress = || {
            data.progress()
                .unwrap()
                .entries()
                .into_iter()
                .map(|r| (r.season_number.unwrap(), r.episode_number.unwrap()))
                .collect::<std::collections::BTreeSet<_>>()
        };
        let remaining = [(0, 1), (1, 1), (1, 3), (2, 1), (3, 1)].into_iter().collect();
        assert_eq!(remaining_progress(), remaining);
        let watched = db.watched_payload(1).unwrap();
        assert!(
            data.update_season_watched(&meta, 2, SeasonScope::Previous, &expected)
                .is_err()
        );
        let all_seen = vec![("episode-1-1".into(), true), ("episode-1-2".into(), true)];
        assert!(
            data.update_season_watched(&meta, 2, SeasonScope::Previous, &all_seen)
                .is_err()
        );
        let mut duplicate = meta.videos[1].clone();
        duplicate.id = "ambiguous-alt".into();
        meta.videos.push(duplicate);
        assert!(
            data.update_season_watched(&meta, 2, SeasonScope::Previous, &all_seen)
                .is_err()
        );
        assert_eq!(db.watched_payload(1).unwrap(), watched);
        assert_eq!(remaining_progress(), remaining);
        assert!(other.details_state(&meta).unwrap().watched_episodes.is_empty());
        assert!(other.progress().unwrap().entries().is_empty());
    }
}
