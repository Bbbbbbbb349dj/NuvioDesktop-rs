use super::hud_labels::{
    HudTexts, NEXT_EPISODE_FINDING_SOURCE, NEXT_EPISODE_HEADER, NEXT_EPISODE_PLAY, NEXT_EPISODE_PLAYING_VIA,
    NEXT_EPISODE_UNAIRED, STILL_WATCHING_COUNTDOWN, STILL_WATCHING_EXIT, STILL_WATCHING_TITLE,
};
use super::{PlayerHost, lock};
use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_player::PlayerBackend;
use nuvio_player::next_episode::{
    NextEpisodeInfo, STILL_WATCHING_COUNTDOWN_SECONDS, SkipInterval, UpNextSettings,
    next_consecutive_auto_play_count, resolve_next_episode, should_enter_still_watching_prompt,
    should_preload_next_episode_sources, should_show_next_episode_card,
};
use nuvio_player::skip_intro::{
    SkipSegmentsSettings, active_skip_interval, auto_skip_key, auto_skip_keys_completed_by,
    intervals_at_seek_positions, should_auto_skip, skip_prompt_label_key,
};
use nuvio_player::skip_sources::merge_skip_intervals;
use nuvio_trackers::WatchProgressPlaybackSession;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

pub(super) struct State {
    settings: UpNextSettings,
    skip_settings: SkipSegmentsSettings,
    /// The merged `skipIntervals` (chapters win per category, API fills the gaps).
    skip_intervals: Vec<SkipInterval>,
    /// `apiSkipIntervals`.
    api_skip_intervals: Vec<SkipInterval>,
    /// `chapterSkipIntervals`.
    chapter_skip_intervals: Vec<SkipInterval>,
    /// `isMovie` of `recomputeMergedSkipIntervals`.
    is_movie: bool,
    /// `PlayerSettingsRepository.pauseOverlayEnabled` (false while "Are you still watching?").
    pause_overlay_enabled: bool,
    /// `activeInitialPositionMs` / the initial progress fraction: intervals behind it are
    /// consumed for auto-skip.
    initial_position_ms: i64,
    initial_progress_fraction: Option<f32>,
    /// `autoSkippedIntervals`: the intervals a manual seek crossed or skipped earlier.
    auto_skipped_intervals: Vec<SkipInterval>,
    /// `lastManualSkipSeekPositions`: the old and new positions of the last manual seek.
    last_manual_skip_seek_positions: Option<(i64, i64)>,
    active_skip_target_ms: Option<i64>,
    active_skip_key: Option<String>,
    skip_prompt_visible: bool,
    /// The i18n key of the skip prompt text (`skip_prompt_label_key`).
    skip_prompt_label: &'static str,
    skip_prompt_start_ms: i64,
    skip_prompt_end_ms: i64,
    skip_prompt_dismissed: bool,
    auto_skipped_keys: HashSet<String>,
    blur_unwatched_episodes: bool,
    info: Option<NextEpisodeInfo>,
    /// The next episode's `MetaVideo`: auto-play plays it like `switchToEpisodeStream(stream, episode)`.
    next_video: Option<nuvio_core::meta::MetaVideo>,
    parent_meta_id: String,
    parent_meta_type: String,
    /// The playing item's `contentType`, the type the preload searches with.
    content_type: String,
    series_title: String,
    /// `streamAutoPlayTimeoutSeconds`, which sets how early the preload starts.
    auto_play_timeout_seconds: i32,
    /// `nextEpisodePreloadTriggered`.
    preload_triggered: bool,
    /// `currentStreamBingeGroup`.
    current_binge_group: Option<String>,
    visible: bool,
    dismissed: bool,
    auto_play_started: bool,
    auto_play_searching: bool,
    auto_play_source_name: Option<String>,
    auto_play_countdown: Option<i32>,
    auto_play_generation: u64,
    still_watching_countdown: Option<i32>,
    still_watching_playback_paused: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: UpNextSettings::default(),
            skip_settings: SkipSegmentsSettings::default(),
            skip_intervals: Vec::new(),
            api_skip_intervals: Vec::new(),
            chapter_skip_intervals: Vec::new(),
            is_movie: false,
            // `pauseOverlayEnabled` defaults to true until `init_next_episode` reads the setting.
            pause_overlay_enabled: true,
            initial_position_ms: 0,
            initial_progress_fraction: None,
            auto_skipped_intervals: Vec::new(),
            last_manual_skip_seek_positions: None,
            active_skip_target_ms: None,
            active_skip_key: None,
            skip_prompt_visible: false,
            skip_prompt_label: "",
            skip_prompt_start_ms: 0,
            skip_prompt_end_ms: 0,
            skip_prompt_dismissed: false,
            auto_skipped_keys: HashSet::new(),
            blur_unwatched_episodes: false,
            info: None,
            next_video: None,
            parent_meta_id: String::new(),
            parent_meta_type: String::new(),
            content_type: String::new(),
            series_title: String::new(),
            auto_play_timeout_seconds: nuvio_core::stream_auto_play::StreamAutoPlaySettings::default()
                .timeout_seconds,
            preload_triggered: false,
            current_binge_group: None,
            visible: false,
            dismissed: false,
            auto_play_started: false,
            auto_play_searching: false,
            auto_play_source_name: None,
            auto_play_countdown: None,
            auto_play_generation: 0,
            still_watching_countdown: None,
            still_watching_playback_paused: false,
        }
    }
}

impl State {
    pub(super) fn skip_intro_enabled(&self) -> bool {
        self.skip_settings.skip_intro_enabled
    }

    /// `setChapterSkipIntervals` + `recomputeMergedSkipIntervals`.
    pub(super) fn set_chapter_skip_intervals(&mut self, intervals: Vec<SkipInterval>) {
        self.chapter_skip_intervals = intervals;
        self.recompute_merged_skip_intervals();
    }

    /// `recomputeMergedSkipIntervals`: chapters (priority) + API (gap-fill).
    pub(super) fn recompute_merged_skip_intervals(&mut self) {
        self.skip_intervals = merge_skip_intervals(
            &self.api_skip_intervals,
            &self.chapter_skip_intervals,
            self.is_movie,
        );
    }

    pub(super) fn auto_play_generation(&self) -> u64 {
        self.auto_play_generation
    }

    fn auto_play_target(
        &self,
        session: u64,
        info: NextEpisodeInfo,
        automatic: bool,
    ) -> super::next_episode_auto_play::AutoPlayTarget {
        let video = self
            .next_video
            .clone()
            .unwrap_or_else(|| nuvio_core::meta::MetaVideo {
                id: info.video_id.clone(),
                title: info.title.clone(),
                season: Some(info.season),
                episode: Some(info.episode),
                thumbnail: info.thumbnail.clone(),
                ..Default::default()
            });
        super::next_episode_auto_play::AutoPlayTarget {
            session,
            generation: self.auto_play_generation,
            info,
            video,
            parent_meta_id: self.parent_meta_id.clone(),
            parent_meta_type: self.parent_meta_type.clone(),
            series_title: self.series_title.clone(),
            current_binge_group: self.current_binge_group.clone(),
            next_episode_enabled: self.settings.auto_play_next_episode_enabled,
            next_episode_fallback_enabled: self.settings.auto_play_next_episode_fallback_enabled,
            automatic,
        }
    }

    fn controls_fields(&self, texts: &HudTexts) -> Map<String, Value> {
        let mut fields = Map::new();
        // `pauseOverlayEnabled = setting && stillWatchingCountdown == null`.
        fields.insert(
            "pauseOverlayEnabled".into(),
            (self.pause_overlay_enabled && self.still_watching_countdown.is_none()).into(),
        );
        fields.insert("skipPromptVisible".into(), self.skip_prompt_visible.into());
        fields.insert(
            "skipPromptLabel".into(),
            texts
                .skip_label(if self.skip_prompt_label.is_empty() {
                    "player_skip"
                } else {
                    self.skip_prompt_label
                })
                .into(),
        );
        fields.insert("skipPromptStartMs".into(), self.skip_prompt_start_ms.into());
        fields.insert("skipPromptEndMs".into(), self.skip_prompt_end_ms.into());
        fields.insert("skipPromptDismissed".into(), self.skip_prompt_dismissed.into());

        let in_still_watching = self.still_watching_countdown.is_some();
        let show = self.info.is_some() && (self.visible || in_still_watching);
        fields.insert("nextEpisodeVisible".into(), show.into());
        if let Some(info) = &self.info {
            fields.insert(
                "nextEpisodeHeaderLabel".into(),
                texts
                    .text(if in_still_watching {
                        STILL_WATCHING_TITLE
                    } else {
                        NEXT_EPISODE_HEADER
                    })
                    .into(),
            );
            fields.insert(
                "nextEpisodeTitle".into(),
                texts.episode_title(info.season, info.episode, &info.title).into(),
            );
            fields.insert(
                "nextEpisodeThumbnail".into(),
                info.thumbnail.clone().unwrap_or_default().into(),
            );
            fields.insert(
                "nextEpisodeThumbnailBlurred".into(),
                (self.blur_unwatched_episodes && !info.is_watched).into(),
            );
            // `nextEpisodeStatus` (`PlayerScreenRuntimeUi.kt:267-281`).
            let source = self
                .auto_play_source_name
                .as_deref()
                .filter(|name| !name.trim().is_empty());
            let status = if let Some(remaining) = self.still_watching_countdown {
                texts.format(STILL_WATCHING_COUNTDOWN, &[remaining.to_string()])
            } else if self.auto_play_searching {
                texts.text(NEXT_EPISODE_FINDING_SOURCE)
            } else if let (Some(source), Some(remaining)) = (source, self.auto_play_countdown) {
                texts.format(
                    NEXT_EPISODE_PLAYING_VIA,
                    &[source.to_owned(), remaining.to_string()],
                )
            } else {
                String::new()
            };
            fields.insert("nextEpisodeStatus".into(), status.into());
            fields.insert(
                "nextEpisodeActionLabel".into(),
                texts
                    .text(if info.has_aired {
                        NEXT_EPISODE_PLAY
                    } else {
                        NEXT_EPISODE_UNAIRED
                    })
                    .into(),
            );
            fields.insert("nextEpisodePlayable".into(), info.has_aired.into());
            fields.insert(
                "nextEpisodeExitLabel".into(),
                if in_still_watching {
                    texts.text(STILL_WATCHING_EXIT)
                } else {
                    String::new()
                }
                .into(),
            );
        }
        fields
    }
}

/// The initial position of the session (`activeInitialPositionMs`/`activeInitialProgressFraction`).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct InitialPosition {
    pub position_ms: i64,
    pub progress_fraction: Option<f32>,
}

impl PlayerHost {
    /// `lastManualSkipSeekPositions`: a manual seek consumes the skip intervals between the
    /// old and the new position for auto-skip.
    pub(crate) fn record_manual_skip_seek(&self, from_ms: i64, to_ms: i64) {
        lock(&self.next_episode).last_manual_skip_seek_positions = Some((from_ms, to_ms));
    }

    pub(super) fn init_next_episode(
        &self,
        app: &AppHandle,
        session: u64,
        progress: &WatchProgressPlaybackSession,
        is_auto_play: bool,
        binge_group: Option<String>,
        initial: InitialPosition,
    ) {
        let next_count = next_consecutive_auto_play_count(
            self.consecutive_auto_play_count.load(Ordering::SeqCst),
            is_auto_play,
        );
        self.consecutive_auto_play_count
            .store(next_count, Ordering::SeqCst);

        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let settings = crate::api::load_up_next_settings(&api).unwrap_or_default();
        let skip_settings = crate::api::load_skip_segments_settings(&api).unwrap_or_default();
        let player_settings = crate::api::load_player_settings(&api).unwrap_or_default();
        let auto_play_timeout_seconds = crate::api::load_stream_auto_play_settings(&api)
            .map(|settings| settings.timeout_seconds)
            .unwrap_or_else(|_| {
                nuvio_core::stream_auto_play::StreamAutoPlaySettings::default().timeout_seconds
            });
        let blur_unwatched = crate::api::load_meta_screen_settings(&api)
            .map(|meta| meta.blur_unwatched_episodes)
            .unwrap_or(false);
        let is_movie = progress.content_type.eq_ignore_ascii_case("movie")
            || (progress.content_type.trim().is_empty()
                && progress.parent_meta_type.eq_ignore_ascii_case("movie"));
        {
            let mut state = lock(&self.next_episode);
            *state = State {
                settings,
                skip_settings: skip_settings.clone(),
                is_movie,
                pause_overlay_enabled: player_settings.pause_overlay_enabled,
                initial_position_ms: initial.position_ms.max(0),
                initial_progress_fraction: initial
                    .progress_fraction
                    .map(|fraction| fraction.clamp(0.0, 1.0))
                    .filter(|fraction| *fraction > 0.0),
                blur_unwatched_episodes: blur_unwatched,
                parent_meta_id: progress.parent_meta_id.clone(),
                parent_meta_type: progress.parent_meta_type.clone(),
                content_type: progress.content_type.clone(),
                series_title: progress.title.clone(),
                auto_play_timeout_seconds,
                current_binge_group: binge_group,
                ..State::default()
            };
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
        }
        self.push_controls(false);
        self.init_submit_intro(session, progress, &skip_settings);

        // The skip segments (`PlayerScreenRuntimeEffects`): IntroDB, AniSkip and Anime-Skip
        // through `SkipIntroRepository`.
        if skip_settings.skip_intro_enabled {
            let skip_app = app.clone();
            let skip_api = api.clone();
            let parent_meta_id = progress.parent_meta_id.clone();
            let video_id = progress.video_id.clone();
            let (season, episode) = (progress.season_number, progress.episode_number);
            let imdb_from_content = parent_meta_id.starts_with("tt").then(|| parent_meta_id.clone());
            let skip_settings = skip_settings.clone();
            tauri::async_runtime::spawn(async move {
                let intervals = skip_app
                    .state::<crate::skip_segments::SkipSegments>()
                    .intervals_for(
                        &skip_api,
                        &skip_settings,
                        is_movie,
                        &parent_meta_id,
                        &video_id,
                        season,
                        episode,
                        imdb_from_content,
                    )
                    .await;
                let host = skip_app.state::<PlayerHost>();
                let mut state = lock(&host.next_episode);
                if host.session.load(Ordering::SeqCst) != session || !host.is_active() {
                    return;
                }
                state.api_skip_intervals = intervals;
                state.recompute_merged_skip_intervals();
            });
        }

        let (Some(season), Some(episode)) = (progress.season_number, progress.episode_number) else {
            return;
        };
        let parent_id = progress.parent_meta_id.clone();
        let parent_type = progress.parent_meta_type.clone();
        if parent_id.trim().is_empty() {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let Ok(meta) = crate::api::fetch_meta(&api, &parent_type, &parent_id).await else {
                return;
            };
            let profile = api.profile();
            let shuffle_settings = crate::shuffle::load_profile(&api).settings(&parent_id, &parent_type);
            let entries = crate::watch_progress::current_entries(&app, &api);
            let watched_state = crate::watched::load(&api, profile);
            let next_video = if shuffle_settings.enabled {
                let watched = nuvio_trackers::shuffle::watched_shuffle_episodes(&meta.videos, |video| {
                    watched_state.is_watched(&parent_id, &parent_type, video.season, video.episode)
                });
                let progress = nuvio_trackers::shuffle::shuffle_episode_progress(&parent_id, &entries);
                crate::shuffle::with_shuffle(|shuffle| {
                    shuffle.select(
                        profile,
                        &parent_id,
                        &meta.videos,
                        shuffle_settings.include_watched,
                        &watched,
                        &progress,
                        nuvio_trackers::shuffle::ShuffleSurface::Playback,
                        Some((season, episode)),
                        0,
                        None,
                    )
                })
            } else {
                crate::shuffle::with_shuffle(|shuffle| {
                    shuffle.clear_selection(
                        profile,
                        &parent_id,
                        nuvio_trackers::shuffle::ShuffleSurface::Playback,
                    )
                });
                resolve_next_episode(&meta.videos, Some(season), Some(episode)).cloned()
            };
            let Some(next_video) = next_video else {
                return;
            };
            let (Some(next_season), Some(next_episode)) = (next_video.season, next_video.episode) else {
                return;
            };
            let has_aired = nuvio_core::release_date::is_episode_release_aired(
                next_video.released.as_deref(),
                nuvio_core::release_date::now_epoch_ms(),
            )
            .unwrap_or(true);
            let is_watched = entries.iter().any(|entry| {
                entry.parent_meta_id == parent_id
                    && entry.season_number == Some(next_season)
                    && entry.episode_number == Some(next_episode)
                    && entry.is_effectively_completed()
            }) || watched_state.is_watched(
                &parent_id,
                &parent_type,
                Some(next_season),
                Some(next_episode),
            );
            let info = NextEpisodeInfo {
                video_id: next_video.id.clone(),
                season: next_season,
                episode: next_episode,
                title: next_video.title.clone(),
                thumbnail: next_video.thumbnail.clone().or_else(|| meta.background.clone()),
                has_aired,
                is_watched,
            };
            let host = app.state::<PlayerHost>();
            {
                let mut state = lock(&host.next_episode);
                if host.session.load(Ordering::SeqCst) != session || !host.is_active() {
                    return;
                }
                state.info = Some(info);
                state.next_video = Some(next_video);
                lock(&host.controls).next_episode_fields = state.controls_fields(&host.hud_texts());
            }
            host.push_controls(false);
        });
    }

    pub(super) fn tick_next_episode(&self, app: &AppHandle, session: u64, snapshot: &PlayerPlaybackSnapshot) {
        if self.session.load(Ordering::SeqCst) != session || snapshot.loading {
            return;
        }
        enum Action {
            None,
            AutoSkipTo(i64),
            PauseForStillWatching,
            ExitStillWatching,
            StartAutoPlay(Box<super::next_episode_auto_play::AutoPlayTarget>),
        }

        // `initialSeekApplied` in the skip effect: while the resume-by-fraction seek is pending
        // the position is still 0, so an intro at 0 must not be auto-skipped yet.
        let initial_fraction_pending = lock(&self.initial_progress_fraction).is_some();
        let (action, changed, preload) = {
            let mut state = lock(&self.next_episode);
            let mut changed = false;
            let mut action = Action::None;

            // Evaluate IntroDB skip segments (prompt and automatic skipping).
            if state.skip_settings.skip_intro_enabled && !state.skip_intervals.is_empty() {
                // `autoSkippedIntervalKeys += skipIntervals.autoSkipKeysCompletedBy(initialPlaybackPositionMs)`.
                let initial_position_ms = if state.initial_position_ms > 0 {
                    state.initial_position_ms
                } else if let (Some(fraction), true) =
                    (state.initial_progress_fraction, snapshot.duration_ms > 0)
                {
                    (snapshot.duration_ms as f64 * fraction as f64) as i64
                } else {
                    0
                };
                let completed = auto_skip_keys_completed_by(&state.skip_intervals, initial_position_ms);
                state.auto_skipped_keys.extend(completed);
                // `autoSkippedIntervals += skipIntervals.intervalsAtSeekPositions(fromMs, toMs)`.
                if let Some((from_ms, to_ms)) = state.last_manual_skip_seek_positions {
                    let consumed: Vec<SkipInterval> =
                        intervals_at_seek_positions(&state.skip_intervals, from_ms, to_ms)
                            .into_iter()
                            .cloned()
                            .collect();
                    for interval in consumed {
                        if !state.auto_skipped_intervals.contains(&interval) {
                            state.auto_skipped_intervals.push(interval);
                        }
                    }
                }
                let active =
                    active_skip_interval(&state.skip_intervals, snapshot.position_ms, snapshot.duration_ms)
                        .map(|(interval, act)| {
                            (
                                interval.clone(),
                                auto_skip_key(interval),
                                skip_prompt_label_key(interval, act),
                                (interval.start_time * 1000.0).max(0.0) as i64,
                                act.target_ms.max(0),
                                should_auto_skip(interval, &state.skip_settings.auto_skip_segment_types),
                            )
                        });
                match active {
                    Some((interval, key, label, start_ms, end_ms, auto)) => {
                        if auto
                            && !initial_fraction_pending
                            && !state.auto_skipped_intervals.contains(&interval)
                            && state.auto_skipped_keys.insert(key.clone())
                        {
                            state.auto_skipped_intervals.push(interval);
                            state.skip_prompt_visible = false;
                            state.active_skip_target_ms = None;
                            state.active_skip_key = None;
                            action = Action::AutoSkipTo(end_ms);
                            changed = true;
                        } else {
                            let same_key = state.active_skip_key.as_deref() == Some(key.as_str());
                            if !same_key {
                                state.active_skip_key = Some(key);
                                state.skip_prompt_dismissed = false;
                                changed = true;
                            }
                            if !state.skip_prompt_visible
                                || state.skip_prompt_label != label
                                || state.skip_prompt_start_ms != start_ms
                                || state.skip_prompt_end_ms != end_ms
                            {
                                state.skip_prompt_visible = true;
                                state.skip_prompt_label = label;
                                state.skip_prompt_start_ms = start_ms;
                                state.skip_prompt_end_ms = end_ms;
                                state.active_skip_target_ms = Some(end_ms);
                                changed = true;
                            }
                        }
                    }
                    None => {
                        if state.skip_prompt_visible || state.active_skip_key.is_some() {
                            state.skip_prompt_visible = false;
                            state.active_skip_key = None;
                            state.active_skip_target_ms = None;
                            state.skip_prompt_dismissed = false;
                            changed = true;
                        }
                    }
                }
            }

            // The preload of `isAtNextEpisodeThreshold` (`PlayerNextEpisodeAutoPlay.kt:34-57`),
            // checked while the card is not dismissed (`PlayerScreenRuntimeEffects.kt:943`) and
            // once the initial seek is applied; `preloadNextEpisodeSources` needs an aired
            // episode and the content type.
            let mut preload = None;
            if !state.dismissed
                && !initial_fraction_pending
                && state.settings.preload_next_episode_sources
                && !state.preload_triggered
                && !state.content_type.trim().is_empty()
                && let Some(info) = state.info.clone().filter(|info| info.has_aired)
                && should_preload_next_episode_sources(
                    snapshot.position_ms,
                    snapshot.duration_ms,
                    &state.skip_intervals,
                    state.settings.threshold_mode,
                    state.settings.threshold_percent,
                    state.settings.threshold_minutes_before_end,
                    state.auto_play_timeout_seconds,
                )
            {
                state.preload_triggered = true;
                preload = Some((info, state.content_type.clone()));
            }

            if matches!(action, Action::None)
                && let Some(info) = state.info.clone()
            {
                if let Some(remaining) = state.still_watching_countdown {
                    if remaining <= 1 {
                        state.still_watching_countdown = None;
                        state.still_watching_playback_paused = false;
                        state.visible = false;
                        action = Action::ExitStillWatching;
                    } else {
                        state.still_watching_countdown = Some(remaining - 1);
                    }
                    changed = true;
                } else if !state.dismissed {
                    let should_show = snapshot.ended
                        || should_show_next_episode_card(
                            snapshot.position_ms,
                            snapshot.duration_ms,
                            &state.skip_intervals,
                            state.settings.threshold_mode,
                            state.settings.threshold_percent,
                            state.settings.threshold_minutes_before_end,
                        );
                    if should_show && !state.visible {
                        let count = self.consecutive_auto_play_count.load(Ordering::SeqCst);
                        if should_enter_still_watching_prompt(
                            state.settings.still_watching_enabled,
                            state.settings.auto_play_next_episode_enabled,
                            info.has_aired,
                            count,
                            state.settings.still_watching_episode_threshold,
                        ) {
                            state.still_watching_countdown = Some(STILL_WATCHING_COUNTDOWN_SECONDS);
                            state.still_watching_playback_paused = false;
                            state.visible = true;
                            lock(&self.controls).controls_visible = false;
                            action = Action::PauseForStillWatching;
                        } else {
                            state.visible = true;
                            if state.settings.auto_play_next_episode_enabled
                                && info.has_aired
                                && !state.auto_play_started
                            {
                                state.auto_play_started = true;
                                state.auto_play_searching = true;
                                state.auto_play_generation += 1;
                                // `playNextEpisode` resets `nextEpisodePreloadTriggered`.
                                state.preload_triggered = false;
                                action = Action::StartAutoPlay(Box::new(
                                    state.auto_play_target(session, info, true),
                                ));
                            }
                        }
                        changed = true;
                    } else if !should_show && state.visible {
                        state.visible = false;
                        changed = true;
                    }
                }
            }

            if changed {
                lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
            }
            (action, changed, preload)
        };

        if changed {
            self.push_controls(false);
        }
        if let Some((info, kind)) = preload {
            preload_next_episode_sources(app, info, kind);
        }

        match action {
            Action::None => {}
            Action::AutoSkipTo(target_ms) => {
                if let Some(player) = self.current() {
                    player.seek_to(target_ms);
                    // `PlayerScreenRuntimeEffects`: auto skip calls `scheduleProgressSyncAfterSeek`.
                    super::schedule_progress_sync_after_seek(app, self);
                }
            }
            Action::PauseForStillWatching => {
                if let Some(player) = self.current() {
                    player.set_paused(true);
                }
            }
            Action::ExitStillWatching => {
                self.exit_still_watching(app);
            }
            Action::StartAutoPlay(target) => {
                super::next_episode_auto_play::spawn(app.clone(), *target);
            }
        }
    }

    pub(super) fn on_playback_state_for_still_watching(&self, paused: bool) {
        let changed = {
            let mut state = lock(&self.next_episode);
            if state.still_watching_countdown.is_none() {
                return;
            }
            if paused {
                state.still_watching_playback_paused = true;
                false
            } else if state.still_watching_playback_paused {
                state.still_watching_countdown = None;
                state.still_watching_playback_paused = false;
                state.dismissed = true;
                state.visible = false;
                self.consecutive_auto_play_count.store(0, Ordering::SeqCst);
                lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
                true
            } else {
                false
            }
        };
        if changed {
            self.push_controls(false);
        }
    }

    pub(super) fn handle_skip_interval(&self, app: &AppHandle, player: &nuvio_player::NativePlayer) {
        let target = {
            let mut state = lock(&self.next_episode);
            let target = state.active_skip_target_ms.take();
            if target.is_some() {
                state.skip_prompt_visible = false;
                state.skip_prompt_dismissed = true;
                lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
            }
            target
        };
        if let Some(target_ms) = target {
            player.seek_to(target_ms);
            // `PlayerScreenRuntimeGestureActions.skipInterval` calls `scheduleProgressSyncAfterSeek`.
            super::schedule_progress_sync_after_seek(app, self);
            self.push_controls(false);
        }
    }

    /// `playNextEpisode()`: the same source selection as automatic auto-play, started by the
    /// user (or by "Are you still watching?" → continue).
    pub(super) fn handle_play_next_episode(&self, app: &AppHandle) {
        let target = {
            let mut state = lock(&self.next_episode);
            let in_still_watching = state.still_watching_countdown.is_some();
            if in_still_watching {
                state.still_watching_countdown = None;
                state.still_watching_playback_paused = false;
                self.consecutive_auto_play_count.store(0, Ordering::SeqCst);
            } else if state.auto_play_searching || state.auto_play_countdown.is_some() {
                return;
            }
            let Some(info) = state.info.clone().filter(|i| i.has_aired) else {
                return;
            };
            state.auto_play_started = true;
            state.auto_play_searching = true;
            state.auto_play_generation += 1;
            state.preload_triggered = false;
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
            state.auto_play_target(self.session.load(Ordering::SeqCst), info, false)
        };
        self.push_controls(false);
        super::next_episode_auto_play::spawn(app.clone(), target);
    }

    /// Updates the card's "Finding source…" / countdown status.
    pub(super) fn update_auto_play_status(
        &self,
        searching: bool,
        source: Option<String>,
        countdown: Option<i32>,
    ) {
        {
            let mut state = lock(&self.next_episode);
            state.auto_play_searching = searching;
            state.auto_play_source_name = source;
            state.auto_play_countdown = countdown;
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
        }
        self.push_controls(false);
    }

    /// `onNextEpisodeCardVisibleChanged(false)` + `nextEpisodeCardDismissed`.
    pub(super) fn hide_next_episode_card(&self) {
        {
            let mut state = lock(&self.next_episode);
            state.visible = false;
            state.dismissed = true;
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
        }
        self.push_controls(false);
    }

    pub(super) fn handle_dismiss_next_episode(&self, app: &AppHandle) {
        let is_still_watching = lock(&self.next_episode).still_watching_countdown.is_some();
        if is_still_watching {
            self.exit_still_watching(app);
            return;
        }
        {
            let mut state = lock(&self.next_episode);
            state.auto_play_generation += 1;
            state.auto_play_searching = false;
            state.auto_play_source_name = None;
            state.auto_play_countdown = None;
            state.dismissed = true;
            state.visible = false;
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
        }
        self.push_controls(false);
    }

    pub(super) fn exit_still_watching(&self, app: &AppHandle) {
        {
            let mut state = lock(&self.next_episode);
            state.still_watching_countdown = None;
            state.still_watching_playback_paused = false;
            state.visible = false;
            lock(&self.controls).next_episode_fields = state.controls_fields(&self.hud_texts());
        }
        self.consecutive_auto_play_count.store(0, Ordering::SeqCst);
        self.push_controls(false);
        let app = app.clone();
        std::thread::spawn(move || {
            app.state::<PlayerHost>().close(&app, "still-watching-exit");
        });
    }
}

/// `preloadNextEpisodeSources` → `PlayerStreamsRepository.loadEpisodeStreams`: starts the next
/// episode's shared source search, which auto-play, the Episodes panel and the Streams screen
/// join instead of searching again.
fn preload_next_episode_sources(app: &AppHandle, info: NextEpisodeInfo, kind: String) {
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let targets = crate::stream_search::build_targets(
            &app,
            &api,
            &kind,
            &info.video_id,
            Some(info.season),
            Some(info.episode),
            // The preload knows the episode only; the built-in Usenet search reads the title's
            // own id from its held meta instead.
            None,
        )
        .await;
        if targets.is_empty() {
            return;
        }
        let apis = app.state::<crate::debrid::DebridShell>().apis();
        // Nobody listens yet: the search carries on by itself until it is joined or expires.
        drop(crate::stream_search::search(&api, apis, targets, false));
    });
}
