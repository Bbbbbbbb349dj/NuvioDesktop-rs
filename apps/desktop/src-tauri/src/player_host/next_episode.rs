use super::hud_labels::{
    HudTexts, NEXT_EPISODE_FINDING_SOURCE, NEXT_EPISODE_HEADER, NEXT_EPISODE_PLAY, NEXT_EPISODE_PLAYING_VIA,
    NEXT_EPISODE_UNAIRED, STILL_WATCHING_COUNTDOWN, STILL_WATCHING_EXIT, STILL_WATCHING_TITLE,
};
use super::{PlayerHost, lock};
use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_player::PlayerBackend;
use nuvio_player::content_end::credits_start_seconds;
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
    /// `contentEndIntervals`: the API intervals, known even while the skip buttons are off.
    content_end_intervals: Vec<SkipInterval>,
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
    /// `isScrubbingTimeline`: the timeline is being dragged.
    scrubbing: bool,
    /// The last `playbackSnapshot.isEnded`: the end of playback brings a dismissed card back once.
    ended: bool,
    /// `nextEpisodeAutoPlayAutomatic`: the running search was started by the card, not the user.
    auto_play_automatic: bool,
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
            content_end_intervals: Vec::new(),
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
            scrubbing: false,
            ended: false,
            auto_play_automatic: false,
            auto_play_searching: false,
            auto_play_source_name: None,
            auto_play_countdown: None,
            auto_play_generation: 0,
            still_watching_countdown: None,
            still_watching_playback_paused: false,
        }
    }
}

/// What `isAtNextEpisodeThreshold` reads from the player besides the card's own state.
#[derive(Debug, Clone, Copy)]
struct CardPlayback {
    position_ms: i64,
    duration_ms: i64,
    loading: bool,
    /// The content reached its end; a stream that broke has not (REV-01).
    ended: bool,
    /// Without it the position is only where the episode would have started (REV-05).
    has_played: bool,
    /// `initialSeekApplied`: until then the position is not the one the session starts at.
    initial_seek_applied: bool,
    /// `errorMessage != null`.
    error_shown: bool,
}

impl CardPlayback {
    fn of(snapshot: &PlayerPlaybackSnapshot, initial_seek_applied: bool, error_shown: bool) -> Self {
        Self {
            position_ms: snapshot.reached_ms(),
            duration_ms: snapshot.duration_ms,
            loading: snapshot.loading,
            ended: nuvio_trackers::completion::is_finished(snapshot, None),
            has_played: snapshot.has_played,
            initial_seek_applied,
            error_shown,
        }
    }
}

/// What the card's effect asks the player to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardStep {
    None,
    PauseForStillWatching,
    ExitStillWatching,
    StartAutoPlay,
}

impl State {
    /// The guards of `isAtNextEpisodeThreshold` (`PlayerNextEpisodeAutoPlay.kt:30-33`): while one
    /// holds, the position says nothing about the end of the episode, even if `ended` is set.
    fn threshold_open(&self, playback: &CardPlayback) -> bool {
        !playback.loading
            && playback.has_played
            && playback.initial_seek_applied
            && !self.scrubbing
            && !playback.error_shown
            && !nuvio_trackers::progress::is_short_placeholder_duration(playback.duration_ms)
    }

    /// `isAtNextEpisodeThreshold` (`PlayerNextEpisodeAutoPlay.kt:29-66`), without the preload.
    fn at_threshold(&self, playback: &CardPlayback) -> bool {
        self.threshold_open(playback)
            && (playback.ended
                || should_show_next_episode_card(
                    playback.position_ms,
                    playback.duration_ms,
                    &self.skip_intervals,
                    self.settings.threshold_mode,
                    self.settings.threshold_percent,
                    self.settings.threshold_minutes_before_end,
                ))
    }

    /// `cancelNextEpisodeAutoPlay`: the running search stops at its next generation check.
    fn cancel_auto_play(&mut self) {
        self.auto_play_generation += 1;
        self.auto_play_automatic = false;
        self.auto_play_searching = false;
        self.auto_play_source_name = None;
        self.auto_play_countdown = None;
    }

    /// The next-episode card effect (`PlayerScreenRuntimeEffects.kt:919-970`) and the countdown of
    /// `enterStillWatchingPrompt`, once per poll. Also says whether the card's fields changed.
    fn update_card(&mut self, playback: &CardPlayback, consecutive_auto_play_count: i32) -> (CardStep, bool) {
        let just_ended = playback.ended && !self.ended;
        self.ended = playback.ended;
        let Some(has_aired) = self.info.as_ref().map(|info| info.has_aired) else {
            return (CardStep::None, false);
        };
        if just_ended && self.settings.auto_play_next_episode_enabled && has_aired {
            self.dismissed = false;
        }
        // The prompt keeps the card and counts down whatever the player does meanwhile.
        if let Some(remaining) = self.still_watching_countdown {
            if remaining > 1 {
                self.still_watching_countdown = Some(remaining - 1);
                return (CardStep::None, true);
            }
            self.still_watching_countdown = None;
            self.still_watching_playback_paused = false;
            self.visible = false;
            return (CardStep::ExitStillWatching, true);
        }
        let should_show = !self.dismissed && self.at_threshold(playback);
        let mut changed = false;
        if self.auto_play_automatic && !should_show {
            self.cancel_auto_play();
            changed = true;
        }
        if should_show == self.visible {
            return (CardStep::None, changed);
        }
        self.visible = should_show;
        if !should_show {
            return (CardStep::None, true);
        }
        if should_enter_still_watching_prompt(
            self.settings.still_watching_enabled,
            self.settings.auto_play_next_episode_enabled,
            has_aired,
            consecutive_auto_play_count,
            self.settings.still_watching_episode_threshold,
        ) {
            self.still_watching_countdown = Some(STILL_WATCHING_COUNTDOWN_SECONDS);
            self.still_watching_playback_paused = false;
            return (CardStep::PauseForStillWatching, true);
        }
        // `playNextEpisode(automatic = true)` does nothing while a search or countdown runs.
        if self.settings.auto_play_next_episode_enabled
            && has_aired
            && !self.auto_play_searching
            && self.auto_play_countdown.is_none()
        {
            self.auto_play_automatic = true;
            self.auto_play_searching = true;
            self.auto_play_generation += 1;
            // `playNextEpisode` resets `nextEpisodePreloadTriggered`.
            self.preload_triggered = false;
            return (CardStep::StartAutoPlay, true);
        }
        (CardStep::None, true)
    }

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

    /// `contentEndMarkerIntervals().creditsStartSeconds()`: the credits of the chapters, or of the
    /// API where the chapters have none.
    pub(super) fn credits_start_seconds(&self) -> Option<f64> {
        credits_start_seconds(&merge_skip_intervals(
            &self.content_end_intervals,
            &self.chapter_skip_intervals,
            self.is_movie,
        ))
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
        // `nextEpisodeForControls` (`PlayerScreenRuntimeUi.kt:263-266`).
        let show = self.info.is_some()
            && (self.visible
                || self.auto_play_searching
                || self.auto_play_countdown.is_some()
                || in_still_watching);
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

    /// `isScrubbingTimeline`: set while the timeline is dragged, cleared when the drag ends.
    pub(super) fn set_timeline_scrubbing(&self, scrubbing: bool) {
        lock(&self.next_episode).scrubbing = scrubbing;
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
        // through `SkipIntroRepository`. They are read with the skip buttons off too: the credits
        // marker says where the playback ends for the trackers (`contentEndIntervals`).
        {
            let skip_app = app.clone();
            let skip_api = api.clone();
            let parent_meta_id = progress.parent_meta_id.clone();
            let video_id = progress.video_id.clone();
            let (season, episode) = (progress.season_number, progress.episode_number);
            let parent_meta_type = progress.parent_meta_type.clone();
            let skip_settings = skip_settings.clone();
            tauri::async_runtime::spawn(async move {
                let imdb_from_content = crate::skip_segments::imdb_from_content(
                    &skip_api,
                    &parent_meta_type,
                    &parent_meta_id,
                    &video_id,
                    season,
                    episode,
                )
                .await;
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
                if skip_settings.skip_intro_enabled {
                    state.api_skip_intervals = intervals.clone();
                    state.recompute_merged_skip_intervals();
                }
                state.content_end_intervals = intervals;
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
            // `progressForVideo(buildPlaybackVideoId(…))`, then the watched marks.
            let is_watched = nuvio_trackers::progress::progress_for_video(
                &entries,
                &nuvio_trackers::progress::build_playback_video_id(
                    &parent_id,
                    Some(next_season),
                    Some(next_episode),
                    Some(&next_video.id),
                ),
                Some(&parent_id),
                Some(next_season),
                Some(next_episode),
            )
            .is_some_and(|entry| entry.is_effectively_completed())
                || watched_state.is_watched(&parent_id, &parent_type, Some(next_season), Some(next_episode));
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
        if self.session.load(Ordering::SeqCst) != session {
            return;
        }
        let playback = CardPlayback::of(
            snapshot,
            self.initial_seek_applied.load(Ordering::SeqCst),
            self.playback_error_shown(session),
        );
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
            if !snapshot.loading && state.skip_settings.skip_intro_enabled && !state.skip_intervals.is_empty()
            {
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
            // past the threshold's guards; `preloadNextEpisodeSources` needs an aired episode and
            // the content type.
            let mut preload = None;
            if !state.dismissed
                && state.threshold_open(&playback)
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

            if matches!(action, Action::None) {
                let count = self.consecutive_auto_play_count.load(Ordering::SeqCst);
                let (step, card_changed) = state.update_card(&playback, count);
                changed |= card_changed;
                action = match step {
                    CardStep::None => Action::None,
                    CardStep::PauseForStillWatching => {
                        lock(&self.controls).controls_visible = false;
                        Action::PauseForStillWatching
                    }
                    CardStep::ExitStillWatching => Action::ExitStillWatching,
                    CardStep::StartAutoPlay => match state.info.clone() {
                        Some(info) => {
                            Action::StartAutoPlay(Box::new(state.auto_play_target(session, info, true)))
                        }
                        None => Action::None,
                    },
                };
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
            state.auto_play_automatic = false;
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
            state.cancel_auto_play();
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

#[cfg(test)]
mod tests {
    use super::*;

    const DURATION_MS: i64 = 1_885_000;

    fn state(auto_play: bool) -> State {
        State {
            settings: UpNextSettings {
                auto_play_next_episode_enabled: auto_play,
                ..UpNextSettings::default()
            },
            info: Some(NextEpisodeInfo {
                video_id: "tmdb:1:1:2".into(),
                season: 1,
                episode: 2,
                title: "Second".into(),
                thumbnail: None,
                has_aired: true,
                is_watched: false,
            }),
            ..State::default()
        }
    }

    fn playing(position_ms: i64) -> CardPlayback {
        CardPlayback {
            position_ms,
            duration_ms: DURATION_MS,
            loading: false,
            ended: false,
            has_played: true,
            initial_seek_applied: true,
            error_shown: false,
        }
    }

    fn at_end() -> CardPlayback {
        CardPlayback {
            ended: true,
            ..playing(DURATION_MS)
        }
    }

    fn card_shown(state: &State) -> bool {
        state.controls_fields(&HudTexts::default())["nextEpisodeVisible"] == Value::Bool(true)
    }

    /// REV-01: a stream that breaks at 35 % also "ends" for the engine, and starts nothing.
    #[test]
    fn a_broken_stream_brings_no_next_episode() {
        let mut state = state(true);
        let ended_at = |position_ms| {
            let snapshot = PlayerPlaybackSnapshot {
                position_ms,
                duration_ms: DURATION_MS,
                loading: false,
                ended: true,
                has_played: true,
                ..PlayerPlaybackSnapshot::default()
            };
            CardPlayback::of(&snapshot, true, false)
        };
        for broken in [0, DURATION_MS * 35 / 100] {
            assert_eq!(state.update_card(&ended_at(broken), 0), (CardStep::None, false));
            assert!(!card_shown(&state));
        }
        assert_eq!(
            state.update_card(&ended_at(DURATION_MS - 400), 0),
            (CardStep::StartAutoPlay, true)
        );
    }

    /// REV-05: neither does a seek near the end while it shows nothing.
    #[test]
    fn a_seek_brings_the_card_once_it_lands() {
        let mut state = state(true);
        let sought = |unlanded_seek_from_ms| {
            let snapshot = PlayerPlaybackSnapshot {
                position_ms: DURATION_MS - 1_000,
                duration_ms: DURATION_MS,
                loading: false,
                has_played: true,
                unlanded_seek_from_ms,
                ..PlayerPlaybackSnapshot::default()
            };
            CardPlayback::of(&snapshot, true, false)
        };
        state.update_card(&sought(Some(15_000)), 0);
        assert!(!card_shown(&state));
        state.update_card(&sought(None), 0);
        assert!(card_shown(&state));
    }

    // TST-36: a source that ends before its first frame reports the end of the episode; playing
    // again from the start then buffers for as long as the source takes.
    #[test]
    fn the_card_goes_away_while_playback_loads_again_after_the_end() {
        let mut state = state(false);
        assert_eq!(state.update_card(&at_end(), 0), (CardStep::None, true));
        assert!(card_shown(&state));

        let loading = CardPlayback {
            loading: true,
            ..playing(15_000)
        };
        assert_eq!(state.update_card(&loading, 0), (CardStep::None, true));
        assert!(!card_shown(&state), "0:15 of 31:25 is not near the end");
        assert_eq!(state.update_card(&loading, 0), (CardStep::None, false));

        state.update_card(&playing(15_000), 0);
        assert!(!card_shown(&state));
        state.update_card(&playing(DURATION_MS - 1_000), 0);
        assert!(card_shown(&state), "the real end still shows it");
    }

    // `isAtNextEpisodeThreshold` returns before it looks at `isEnded` (`PlayerNextEpisodeAutoPlay.kt:30-33`).
    #[test]
    fn the_card_waits_for_the_initial_seek_a_real_duration_and_no_error() {
        for blocked in [
            CardPlayback {
                initial_seek_applied: false,
                ..at_end()
            },
            // REV-05: a resume near the end whose source gave nothing.
            CardPlayback {
                has_played: false,
                ended: false,
                ..at_end()
            },
            CardPlayback {
                error_shown: true,
                ..at_end()
            },
            CardPlayback {
                position_ms: 60_000,
                duration_ms: 60_000,
                ..at_end()
            },
        ] {
            let mut state = state(true);
            assert_eq!(
                state.update_card(&blocked, 0),
                (CardStep::None, false),
                "{blocked:?}"
            );
            assert!(!card_shown(&state), "{blocked:?}");
        }
        let mut state = state(false);
        state.scrubbing = true;
        state.update_card(&playing(DURATION_MS - 1_000), 0);
        assert!(
            !card_shown(&state),
            "dragging the timeline over the end is not reaching it"
        );
        state.scrubbing = false;
        state.update_card(&playing(DURATION_MS - 1_000), 0);
        assert!(card_shown(&state));
    }

    // `nextEpisodeAutoPlayAutomatic && !shouldShow` → `cancelNextEpisodeAutoPlay` (`PlayerScreenRuntimeEffects.kt:944-948`).
    #[test]
    fn seeking_back_cancels_the_automatic_next_episode_and_the_end_starts_it_again() {
        let mut state = state(true);
        assert_eq!(state.update_card(&at_end(), 0), (CardStep::StartAutoPlay, true));
        let generation = state.auto_play_generation;
        assert_eq!(state.update_card(&at_end(), 0), (CardStep::None, false));
        assert_eq!(state.auto_play_generation, generation);

        assert_eq!(state.update_card(&playing(15_000), 0), (CardStep::None, true));
        assert_ne!(
            state.auto_play_generation, generation,
            "the running search must stop"
        );
        assert!(!state.auto_play_searching);
        assert!(!card_shown(&state));

        assert_eq!(state.update_card(&at_end(), 0), (CardStep::StartAutoPlay, true));
    }

    #[test]
    fn a_next_episode_the_user_asked_for_keeps_searching_away_from_the_end() {
        let mut state = state(true);
        state.auto_play_searching = true;
        let generation = state.auto_play_generation;
        state.update_card(&playing(15_000), 0);
        assert_eq!(state.auto_play_generation, generation);
        assert!(card_shown(&state), "the card shows the search it runs");
        // Reaching the end does not start a second search over it.
        assert_eq!(
            state.update_card(&playing(DURATION_MS - 1_000), 0),
            (CardStep::None, true)
        );
        assert_eq!(state.auto_play_generation, generation);
    }

    // `LaunchedEffect(playbackSnapshot.isEnded)` (`PlayerScreenRuntimeEffects.kt:919-926`).
    #[test]
    fn the_end_brings_a_dismissed_card_back_once_with_auto_play_only() {
        let mut manual = state(false);
        manual.dismissed = true;
        manual.update_card(&at_end(), 0);
        assert!(!card_shown(&manual));

        let mut automatic = state(true);
        automatic.dismissed = true;
        automatic.update_card(&playing(DURATION_MS - 1_000), 0);
        assert!(!card_shown(&automatic));
        assert_eq!(
            automatic.update_card(&at_end(), 0),
            (CardStep::StartAutoPlay, true)
        );
        automatic.cancel_auto_play();
        automatic.visible = false;
        automatic.dismissed = true;
        assert_eq!(automatic.update_card(&at_end(), 0), (CardStep::None, false));
    }

    #[test]
    fn the_still_watching_prompt_counts_down_whatever_the_player_does() {
        let mut state = state(true);
        state.settings.still_watching_enabled = true;
        let count = state.settings.still_watching_episode_threshold;
        assert_eq!(
            state.update_card(&playing(DURATION_MS - 1_000), count),
            (CardStep::PauseForStillWatching, true)
        );
        let loading = CardPlayback {
            loading: true,
            ..playing(DURATION_MS - 1_000)
        };
        for remaining in (1..STILL_WATCHING_COUNTDOWN_SECONDS).rev() {
            assert_eq!(state.update_card(&loading, count), (CardStep::None, true));
            assert_eq!(state.still_watching_countdown, Some(remaining));
            assert!(card_shown(&state));
        }
        assert_eq!(
            state.update_card(&loading, count),
            (CardStep::ExitStillWatching, true)
        );
        assert!(!card_shown(&state));
    }

    #[test]
    fn a_timeline_drag_reaches_the_card() {
        let host = PlayerHost::new(crate::natives::NativeLocator::discover(None));
        host.set_timeline_scrubbing(true);
        assert!(lock(&host.next_episode).scrubbing);
        host.set_timeline_scrubbing(false);
        assert!(!lock(&host.next_episode).scrubbing);
    }
}
