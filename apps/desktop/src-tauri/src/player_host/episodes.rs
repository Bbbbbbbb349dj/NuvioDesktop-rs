//! The player's Episodes panel: `buildPlayerControlEpisodeItems`,
//! `buildPlayerControlSeasonItems`, `requestEpisodeStreamsForPlayerControls`
//! (`PlayerStreamsRepository.loadEpisodeStreams`) and `"selectEpisodeStream"` →
//! `switchToEpisodeStream`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use nuvio_core::meta::{MetaDetails, MetaVideo};
use nuvio_trackers::WatchProgressPlaybackSession;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use super::sources::{Group, group_filters, group_items};
use super::{PlayerHost, PlayerOpenRequest, lock};

#[derive(Default)]
pub(super) struct State {
    session: u64,
    generation: u64,
    show_episodes: bool,
    current: (Option<i32>, Option<i32>),
    meta: Option<MetaDetails>,
    watched: Vec<bool>,
    /// `episodeStreamsPanelState.selectedEpisode`, as an index into `meta.videos`.
    selected: Option<usize>,
    pub(super) groups: Vec<Group>,
}

fn season_sort_key(season: Option<i32>) -> i32 {
    match season {
        Some(value) if value > 0 => value,
        _ => i32::MAX,
    }
}

fn meta_video_viewing_order(a: &MetaVideo, b: &MetaVideo) -> std::cmp::Ordering {
    season_sort_key(a.season)
        .cmp(&season_sort_key(b.season))
        .then_with(|| a.episode.unwrap_or(i32::MAX).cmp(&b.episode.unwrap_or(i32::MAX)))
        .then_with(|| {
            a.released
                .as_deref()
                .unwrap_or("")
                .cmp(b.released.as_deref().unwrap_or(""))
        })
        .then_with(|| a.title.cmp(&b.title))
}

impl State {
    pub(super) fn merge_badges(
        &mut self,
        matched: &std::collections::HashMap<String, Vec<nuvio_core::badges::StreamBadge>>,
    ) -> bool {
        let mut changed = false;
        for group in &mut self.groups {
            for stream in &mut group.streams {
                if let Some(badges) = matched.get(&nuvio_core::badges::match_key(stream)) {
                    let updated = nuvio_core::badges::with_badges(stream.clone(), badges);
                    if updated.badges != stream.badges {
                        *stream = updated;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub(super) fn memory_stats(&self) -> (usize, usize) {
        let videos = self.meta.as_ref().map_or(0, |meta| meta.videos.len());
        let stream_count: usize = self.groups.iter().map(|group| group.streams.len()).sum();
        let meta_bytes = self
            .meta
            .as_ref()
            .and_then(|meta| serde_json::to_vec(meta).ok())
            .map_or(0, |bytes| bytes.len());
        let group_bytes = self
            .groups
            .iter()
            .map(|group| {
                group
                    .streams
                    .iter()
                    .map(|stream| serde_json::to_vec(stream).map(|value| value.len()).unwrap_or(0))
                    .sum::<usize>()
                    + group.addon_id.len()
                    + group.addon_name.len()
                    + 64
            })
            .sum::<usize>();
        (videos + stream_count, meta_bytes + group_bytes)
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `formatReleaseDateForDisplay`: `d MMMM y`, else the raw value.
fn format_release_date(raw: &str) -> String {
    let Some(date) = nuvio_core::release_date::parse_iso_calendar_date(raw.get(..10).unwrap_or(raw)) else {
        return raw.to_owned();
    };
    let (year, month, day) = (&date[0..4], &date[5..7], &date[8..10]);
    let month = month
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month - 1))
        .copied()
        .unwrap_or("");
    format!("{} {month} {year}", day.trim_start_matches('0'))
}

/// `playerControlsEpisodeCode`.
fn episode_code(video: &MetaVideo) -> String {
    match (video.season, video.episode) {
        (Some(season), Some(episode)) => format!("S{season} E{episode}"),
        (None, Some(episode)) => format!("E{episode}"),
        _ => String::new(),
    }
}

impl State {
    fn fields(
        &self,
        can_resolve_debrid: bool,
        badge_settings: &nuvio_core::badges::StreamBadgeSettings,
        texts: &super::hud_labels::HudTexts,
    ) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("showEpisodes".into(), self.show_episodes.into());
        let videos = self
            .meta
            .as_ref()
            .map(|meta| meta.videos.as_slice())
            .unwrap_or_default();
        let mut items: Vec<(usize, &MetaVideo)> = videos
            .iter()
            .enumerate()
            .filter(|(_, video)| video.season.is_some() || video.episode.is_some())
            .collect();
        // Numbered episodes in viewing order, keeping the original index for selection.
        items.sort_by(|(_, a), (_, b)| meta_video_viewing_order(a, b));
        let episode_items: Vec<Value> = items
            .iter()
            .map(|(index, video)| {
                json!({
                    "index": index,
                    "id": video.id,
                    "title": video.title,
                    "code": episode_code(video),
                    "overview": video.overview.clone().unwrap_or_default(),
                    "thumbnail": video.thumbnail.clone().unwrap_or_default(),
                    "released": video.released.as_deref().filter(|raw| !raw.trim().is_empty()).map(format_release_date).unwrap_or_default(),
                    "season": video.season.unwrap_or(0).max(0),
                    "episode": video.episode.unwrap_or(0),
                    "isCurrent": (video.season, video.episode) == self.current,
                    "isWatched": self.watched.get(*index).copied().unwrap_or(false),
                })
            })
            .collect();
        // Seasons ascending, specials (0) last.
        let mut seasons: Vec<i32> = items
            .iter()
            .map(|(_, video)| video.season.unwrap_or(0).max(0))
            .collect();
        seasons.dedup();
        seasons.sort_unstable();
        seasons.dedup();
        if seasons.first() == Some(&0) {
            seasons.remove(0);
            seasons.push(0);
        }
        let season_items: Vec<Value> = seasons
            .iter()
            .map(|season| {
                json!({
                    "season": season,
                    "label": if *season == 0 {
                        texts.text(super::hud_labels::EPISODES_SPECIALS)
                    } else {
                        texts.format(super::hud_labels::EPISODES_SEASON, &[season.to_string()])
                    },
                    "isSelected": self.current.0 == Some(*season),
                })
            })
            .collect();
        fields.insert("episodeItems".into(), Value::Array(episode_items));
        fields.insert("episodeSeasons".into(), Value::Array(season_items));
        let selected = self.selected.and_then(|index| videos.get(index));
        fields.insert("episodeStreamsVisible".into(), selected.is_some().into());
        fields.insert(
            "episodeStreamsIsLoading".into(),
            self.groups.iter().any(|group| group.loading).into(),
        );
        let label = selected
            .map(|video| {
                let code = episode_code(video);
                match (code.is_empty(), video.title.trim().is_empty()) {
                    (_, true) => code,
                    (true, false) => video.title.clone(),
                    (false, false) => format!("{code} • {}", video.title),
                }
            })
            .unwrap_or_default();
        fields.insert("selectedEpisodeLabel".into(), label.into());
        fields.insert(
            "episodeStreamFilters".into(),
            Value::Array(group_filters(&self.groups)),
        );
        fields.insert(
            "episodeStreamItems".into(),
            Value::Array(group_items(
                &self.groups,
                can_resolve_debrid,
                badge_settings,
                texts,
                |_| false,
            )),
        );
        fields
    }
}

impl PlayerHost {
    pub(super) fn init_episodes(&self, session: u64, request: &PlayerOpenRequest) {
        let mut state = lock(&self.episodes);
        let progress = request.progress.as_ref();
        *state = State {
            session,
            generation: state.generation + 1,
            show_episodes: progress.is_some_and(|progress| {
                // `PlayerScreenRuntimeState.isSeries`: parentMetaType == "series".
                progress.parent_meta_type == "series"
            }),
            current: progress.map_or((None, None), |progress| {
                (progress.season_number, progress.episode_number)
            }),
            ..State::default()
        };
        lock(&self.controls).episode_fields = state.fields(
            false,
            &nuvio_core::badges::StreamBadgeSettings::default(),
            &self.hud_texts(),
        );
    }

    pub(super) fn push_episode_fields(&self, app: &AppHandle) {
        let (can_resolve, badge_settings) = app
            .state::<crate::auth::Shell>()
            .active()
            .map(|api| {
                (
                    crate::debrid::load_settings(&api).can_resolve_playable_links(),
                    crate::api::load_stream_badge_settings(&api),
                )
            })
            .unwrap_or_else(|| (false, nuvio_core::badges::StreamBadgeSettings::default()));
        let texts = self.hud_texts();
        let fields = lock(&self.episodes).fields(can_resolve, &badge_settings, &texts);
        lock(&self.controls).episode_fields = fields;
        self.push_controls(false);
    }

    /// `openEpisodesPanel`: the series' episodes, fetched once per session; `then` runs with
    /// them loaded.
    pub(super) fn load_episodes(&self, app: &AppHandle, then: Option<String>) {
        self.load_episodes_then(app, then.map(|video_id| (video_id, false)));
    }

    /// `load_episodes`, then the episode `then.0` is selected (its sources searched again when
    /// `then.1`).
    pub(super) fn load_episodes_then(&self, app: &AppHandle, then: Option<(String, bool)>) {
        let session = self.session.load(Ordering::SeqCst);
        let Some(progress) = super::progress_session(self, session) else {
            return;
        };
        if lock(&self.episodes).meta.is_some() {
            crate::api::resume_player_stream_badges("episodes");
            self.push_episode_fields(app);
            if let Some((video_id, force_refresh)) = then {
                self.select_episode_by_id(app, &video_id, force_refresh);
            }
            return;
        }
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let Ok(meta) =
                crate::api::fetch_meta(&api, &progress.parent_meta_type, &progress.parent_meta_id).await
            else {
                return;
            };
            let entries = crate::watch_progress::current_entries(&app, &api);
            let context =
                crate::watched::EpisodeWatchContext::load(&app, &api, api.profile(), &meta, entries);
            let watched = meta
                .videos
                .iter()
                .map(|video| context.is_episode_watched(&meta, video))
                .collect();
            let host = app.state::<PlayerHost>();
            {
                let mut state = lock(&host.episodes);
                if state.session != session {
                    return;
                }
                state.meta = Some(meta);
                state.watched = watched;
            }
            host.push_episode_fields(&app);
            if let Some((video_id, force_refresh)) = then {
                host.select_episode_by_id(&app, &video_id, force_refresh);
            }
        });
    }

    fn select_episode_by_id(&self, app: &AppHandle, video_id: &str, force_refresh: bool) {
        let index = lock(&self.episodes)
            .meta
            .as_ref()
            .and_then(|meta| meta.videos.iter().position(|video| video.id == video_id));
        if let Some(index) = index {
            self.select_episode(app, index, force_refresh);
        }
    }

    /// `"selectEpisode"` / `"reloadEpisodeStreams"`: the episode's sources, searched like the
    /// Streams screen.
    pub(super) fn select_episode(&self, app: &AppHandle, index: usize, force_refresh: bool) {
        let session = self.session.load(Ordering::SeqCst);
        let Some(progress) = super::progress_session(self, session) else {
            return;
        };
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let selected_video = {
            let state = lock(&self.episodes);
            state
                .meta
                .as_ref()
                .and_then(|meta| meta.videos.get(index))
                .cloned()
        };
        let Some(selected_video) = selected_video else {
            return;
        };
        let active_api = crate::auth::ActiveApi::from_shared(Arc::clone(&api));
        if let Some(item) = crate::downloads::find_playable_download(
            app,
            &active_api,
            &progress.parent_meta_id,
            selected_video.season,
            selected_video.episode,
            Some(&selected_video.id),
        ) {
            switch_to_downloaded_episode(app, session, &api, &progress, &item, &selected_video);
            return;
        }
        let (video, generation) = {
            let mut state = lock(&self.episodes);
            let Some(video) = state
                .meta
                .as_ref()
                .and_then(|meta| meta.videos.get(index))
                .cloned()
            else {
                return;
            };
            if state.selected == Some(index) && !force_refresh && !state.groups.is_empty() {
                return;
            }
            // Addon and server groups show as loading at once; the plugin groups join them when
            // the search's targets are known.
            let is_native_server =
                nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&video.id));
            let stream_addons = if is_native_server {
                Vec::new()
            } else {
                crate::stream_search::installed_stream_targets(&api, &progress.content_type, &video.id)
            };
            let server_sources = crate::servers_streams::server_sources(
                &api,
                &progress.content_type,
                &video.id,
                video.season,
                video.episode,
            );
            let preferred: std::collections::HashSet<String> = server_sources
                .iter()
                .filter(|source| source.preferred)
                .map(|source| source.addon_id.clone())
                .collect();
            let installed: Vec<String> = stream_addons
                .iter()
                .map(|addon| addon.addon_name.clone())
                .collect();
            let placeholders: Vec<Group> = stream_addons
                .iter()
                .map(|addon| Group::loading(&addon.addon_id, &addon.addon_name))
                .chain(
                    server_sources
                        .iter()
                        .map(|source| Group::loading(&source.addon_id, &source.addon_name)),
                )
                .collect();
            state.selected = Some(index);
            state.generation += 1;
            state.groups =
                nuvio_core::stream_auto_play::order_addon_streams(placeholders, &installed, &preferred);
            (video, state.generation)
        };
        self.push_episode_fields(app);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let host = app.state::<PlayerHost>();
            // `PlayerStreamsRepository.loadEpisodeStreams`: the shared search of the episode, the
            // one the next-episode preload and auto-play start or join.
            let targets = crate::stream_search::build_targets(
                &app,
                &api,
                &progress.content_type,
                &video.id,
                video.season,
                video.episode,
                Some(&progress.parent_meta_id),
            )
            .await;
            let (mut merge, groups) = crate::stream_search::SearchMerge::new(&targets);
            {
                let mut state = lock(&host.episodes);
                if state.session != session || state.generation != generation {
                    return;
                }
                state.groups = groups;
            }
            host.push_episode_fields(&app);
            if targets.is_empty() {
                return;
            }
            let debrid_settings = crate::debrid::load_settings(&api);
            let badge_rules = crate::api::load_stream_badge_settings(&api).rules;
            let badges = crate::api::new_player_stream_badges(
                &app,
                "episodes",
                &progress.content_type,
                &video.id,
                &badge_rules,
                true,
            );
            let apis = app.state::<crate::debrid::DebridShell>().apis();
            let mut search = crate::stream_search::search(&api, apis, targets, force_refresh);
            while let Some(completion) = search.next().await {
                let completion = crate::stream_search::presented(&completion, |streams| {
                    crate::stream_search::present_streams(streams, &badges, &debrid_settings)
                });
                {
                    let mut state = lock(&host.episodes);
                    if state.session != session || state.generation != generation {
                        return;
                    }
                    merge.apply(&mut state.groups, completion);
                }
                host.push_episode_fields(&app);
            }
            {
                let mut state = lock(&host.episodes);
                if state.session != session || state.generation != generation {
                    return;
                }
                crate::stream_search::settle_pending(&mut state.groups);
            }
            host.push_episode_fields(&app);
        });
    }

    pub(super) fn reload_episode_streams(&self, app: &AppHandle) {
        let selected = lock(&self.episodes).selected;
        if let Some(index) = selected {
            self.select_episode(app, index, true);
        }
    }

    /// `"backToEpisodes"`: the list again, without the episode's sources.
    pub(super) fn back_to_episodes(&self, app: &AppHandle) {
        crate::api::cancel_player_stream_badges_panel("episodes");
        {
            let mut state = lock(&self.episodes);
            state.selected = None;
            state.groups.clear();
            state.generation += 1;
        }
        self.push_episode_fields(app);
    }

    /// `"selectEpisodeStream"` → `switchToEpisodeStream`.
    pub(super) fn select_episode_stream(&self, app: &AppHandle, index: usize) {
        let session = self.session.load(Ordering::SeqCst);
        let (stream, video, shown) = {
            let state = lock(&self.episodes);
            let video = state
                .selected
                .and_then(|selected| state.meta.as_ref()?.videos.get(selected).cloned());
            let shown: Vec<nuvio_core::streams::StreamItem> = state
                .groups
                .iter()
                .flat_map(|group| group.streams.iter().cloned())
                .collect();
            (shown.get(index).cloned(), video, shown)
        };
        let (Some(stream), Some(video)) = (stream, video) else {
            return;
        };
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            super::sources::switch_to_source(app, session, stream, Some(video), shown).await;
        });
    }
}

/// `switchToDownloadedEpisode`: play a completed local download in the current player with its
/// local subtitles and stored resume state (no stream search).
fn switch_to_downloaded_episode(
    app: &AppHandle,
    session: u64,
    api: &Arc<crate::api::ApiState>,
    progress: &WatchProgressPlaybackSession,
    item: &nuvio_core::downloads::DownloadItem,
    video: &MetaVideo,
) {
    let host = app.state::<PlayerHost>();
    let Some(request) = host.current_open_request(session) else {
        return;
    };
    let active_api = crate::auth::ActiveApi::from_shared(Arc::clone(api));
    let Some(local_uri) = crate::downloads::playable_uri_for_id(app, &active_api, &item.id) else {
        return;
    };
    let subtitles = crate::downloads::local_subtitles_for_uri(&local_uri);
    let resolved_video_id = resolved_downloaded_video_id(progress, video);
    let entry = saved_episode_progress(
        app,
        api,
        &progress.parent_meta_id,
        &resolved_video_id,
        video.season,
        video.episode,
    );
    let resume = nuvio_trackers::progress::resolve_episode_resume(entry.as_ref());
    let next_progress = downloaded_episode_progress(progress, item, video, &resolved_video_id, &local_uri);
    let mut replacement = request;
    // `PlayerScreenArgs.title` stays the series name; the episode is `episodeText` (TST-04).
    replacement.title = Some(next_progress.title.clone());
    replacement.progress = Some(next_progress);
    replacement.source = local_uri;
    replacement.headers = Vec::new();
    replacement.behavior_hints = Default::default();
    replacement.external_subtitles = subtitles;
    replacement.start_position_ms = resume.position_ms.unwrap_or(0);
    replacement.start_progress_fraction = resume.progress_fraction;
    replacement.is_auto_play = false;
    replacement.source_auto_selected = false;
    replacement.source_fallback_tried = Vec::new();
    replacement.source_fallback_attempts = 0;
    replacement.is_server_restart = false;
    replacement.torrent = None;
    replacement.stream = None;
    replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
    let app = app.clone();
    std::thread::spawn(move || {
        let host = app.state::<PlayerHost>();
        crate::p2p::stop_active_stream(&app);
        if let Err(error) = host.open(&app, replacement) {
            log::warn!("switching to downloaded episode failed: {error}");
        }
    });
}

/// `episodeProgress` (`PlayerScreenRuntimeSourceActions.kt:661-674`): the saved row of an episode
/// of this title, looked up by its id (the built playback id when it has none).
pub(super) fn saved_episode_progress(
    app: &AppHandle,
    api: &Arc<crate::api::ApiState>,
    parent_meta_id: &str,
    video_id: &str,
    season: Option<i32>,
    episode: Option<i32>,
) -> Option<nuvio_trackers::WatchProgressEntry> {
    let video_id = if video_id.trim().is_empty() {
        nuvio_trackers::progress::build_playback_video_id(parent_meta_id, season, episode, Some(video_id))
    } else {
        video_id.to_owned()
    };
    let entries = crate::watch_progress::current_entries(app, api);
    nuvio_trackers::progress::progress_for_video(&entries, &video_id, Some(parent_meta_id), season, episode)
}

pub(super) fn resolved_downloaded_video_id(
    progress: &WatchProgressPlaybackSession,
    video: &MetaVideo,
) -> String {
    if !video.id.trim().is_empty() {
        video.id.clone()
    } else {
        format!(
            "{}:{}:{}",
            progress.parent_meta_id,
            video.season.unwrap_or(-1),
            video.episode.unwrap_or(-1)
        )
    }
}

pub(super) fn downloaded_episode_progress(
    progress: &WatchProgressPlaybackSession,
    item: &nuvio_core::downloads::DownloadItem,
    video: &MetaVideo,
    video_id: &str,
    local_uri: &str,
) -> WatchProgressPlaybackSession {
    let mut next_progress = progress.clone();
    next_progress.video_id = video_id.to_string();
    next_progress.season_number = video.season;
    next_progress.episode_number = video.episode;
    next_progress.episode_title = Some(video.title.clone());
    next_progress.episode_thumbnail = video.thumbnail.clone();
    next_progress.provider_name = Some(if item.provider_name.trim().is_empty() {
        "Downloaded".to_string()
    } else {
        item.provider_name.clone()
    });
    next_progress.provider_addon_id = item.provider_addon_id.clone();
    // `activePauseDescription = episode.overview` (`PlayerScreenRuntimeSourceActions.kt:557`).
    next_progress.pause_description = video.overview.clone();
    next_progress.last_stream_title = Some(if !item.stream_title.trim().is_empty() {
        item.stream_title.clone()
    } else if !video.title.trim().is_empty() {
        video.title.clone()
    } else {
        progress.title.clone()
    });
    next_progress.last_stream_subtitle = item
        .stream_subtitle
        .clone()
        .filter(|value| !value.trim().is_empty());
    next_progress.last_source_url = Some(local_uri.to_string());
    next_progress
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_are_sorted_in_viewing_order_with_specials_last() {
        let video = |season: Option<i32>, episode: Option<i32>, title: &str| MetaVideo {
            season,
            episode,
            title: title.into(),
            ..Default::default()
        };
        let mut items: Vec<(usize, MetaVideo)> = vec![
            video(Some(2), Some(2), "S2E2"),
            video(None, None, "Extra"),
            video(Some(0), Some(1), "Special"),
            video(Some(1), Some(2), "S1E2"),
            video(Some(1), Some(1), "S1E1"),
            video(Some(2), Some(1), "S2E1"),
        ]
        .into_iter()
        .enumerate()
        .filter(|(_, video)| video.season.is_some() || video.episode.is_some())
        .collect();
        items.sort_by(|(_, a), (_, b)| meta_video_viewing_order(a, b));
        assert_eq!(
            items.iter().map(|(_, v)| v.title.as_str()).collect::<Vec<_>>(),
            vec!["S1E1", "S1E2", "S2E1", "S2E2", "Special"]
        );
        assert_eq!(items[0].0, 4);
        assert_eq!(items[1].0, 3);
        assert_eq!(items[2].0, 5);
        assert_eq!(items[3].0, 0);
        assert_eq!(items[4].0, 2);
    }

    #[test]
    fn release_dates_and_codes_read_like_the_player() {
        assert_eq!(format_release_date("2024-03-05T00:00:00.000Z"), "5 March 2024");
        assert_eq!(format_release_date("soon"), "soon");
        let video = MetaVideo {
            season: Some(2),
            episode: Some(7),
            ..Default::default()
        };
        assert_eq!(episode_code(&video), "S2 E7");
    }

    #[test]
    fn downloaded_episode_progress_uses_local_file_and_episode_metadata() {
        let base = WatchProgressPlaybackSession {
            parent_meta_id: "series-1".into(),
            parent_meta_type: "series".into(),
            title: "Series".into(),
            pause_description: Some("old".into()),
            ..Default::default()
        };
        let item = nuvio_core::downloads::DownloadItem {
            provider_name: String::new(),
            stream_title: String::new(),
            stream_subtitle: Some("   ".into()),
            ..Default::default()
        };
        let video = MetaVideo {
            id: "ep-2".into(),
            title: "Pilot".into(),
            season: Some(1),
            episode: Some(2),
            thumbnail: Some("https://img.invalid/ep2.jpg".into()),
            ..Default::default()
        };
        let video_id = resolved_downloaded_video_id(&base, &video);
        assert_eq!(video_id, "ep-2");
        let progress =
            downloaded_episode_progress(&base, &item, &video, &video_id, "file:///downloads/ep2.mp4");
        assert_eq!(progress.video_id, "ep-2");
        assert_eq!(progress.season_number, Some(1));
        assert_eq!(progress.episode_number, Some(2));
        assert_eq!(progress.episode_title.as_deref(), Some("Pilot"));
        assert_eq!(
            progress.episode_thumbnail.as_deref(),
            Some("https://img.invalid/ep2.jpg")
        );
        assert_eq!(progress.provider_name.as_deref(), Some("Downloaded"));
        assert_eq!(progress.last_stream_title.as_deref(), Some("Pilot"));
        assert!(progress.last_stream_subtitle.is_none());
        assert_eq!(
            progress.last_source_url.as_deref(),
            Some("file:///downloads/ep2.mp4")
        );
        assert!(progress.pause_description.is_none());
        let with_overview = MetaVideo {
            overview: Some("Plot".into()),
            ..video.clone()
        };
        let progress = downloaded_episode_progress(
            &base,
            &item,
            &with_overview,
            &video_id,
            "file:///downloads/ep2.mp4",
        );
        assert_eq!(progress.pause_description.as_deref(), Some("Plot"));

        let blank = MetaVideo {
            id: " ".into(),
            title: String::new(),
            season: Some(1),
            episode: Some(2),
            ..Default::default()
        };
        assert_eq!(resolved_downloaded_video_id(&base, &blank), "series-1:1:2");
        let named = nuvio_core::downloads::DownloadItem {
            provider_name: "Provider".into(),
            stream_title: "1080p".into(),
            stream_subtitle: Some("WEB-DL".into()),
            provider_addon_id: Some("server:c1".into()),
            ..Default::default()
        };
        let progress =
            downloaded_episode_progress(&base, &named, &blank, "series-1:1:2", "file:///downloads/ep.mp4");
        assert_eq!(progress.provider_name.as_deref(), Some("Provider"));
        assert_eq!(progress.last_stream_title.as_deref(), Some("1080p"));
        assert_eq!(progress.last_stream_subtitle.as_deref(), Some("WEB-DL"));
        assert_eq!(progress.provider_addon_id.as_deref(), Some("server:c1"));
    }
}
