//! The localized texts of the player HUD (`PlayerControlsState`, `PlayerScreenRuntimeUi.kt:319-575`),
//! the opening status (`PlayerLoadingStatus.kt`) and the playback errors
//! (`PlaybackErrorExplanations.kt`, `player_error_*`). The main UI resolves every i18n key below
//! and sends them with the open request (`stream_info_labels`); a missing or blank key keeps the
//! English resource.

use std::collections::HashMap;

use nuvio_player::mpv_errors::PlaybackErrorTexts;
use serde_json::{Map, Value};

/// `PlayerControlsState` fields set from one `stringResource` each: (field, i18n key, English).
/// The PiP, lock, chapter, AutoSync and P2P consent texts are sent by their own code paths.
pub(super) const HUD_LABELS: [(&str, &str, &str); 83] = [
    ("streamInfoLabel", "cd_stream_info", "Stream info"),
    (
        "pauseOverlayWatchingLabel",
        "compose_player_youre_watching",
        "You're watching",
    ),
    ("subtitlesLabel", "compose_player_subs", "Subs"),
    ("audioLabel", "compose_player_audio", "Audio"),
    ("sourcesLabel", "compose_player_sources", "Sources"),
    ("episodesLabel", "compose_player_episodes", "Episodes"),
    (
        "externalPlayerLabel",
        "streams_open_external_player",
        "Open in external player",
    ),
    ("playLabel", "detail_btn_play", "Play"),
    ("pauseLabel", "compose_action_pause", "Pause"),
    ("closeLabel", "compose_player_close", "Close player"),
    ("mutedLabel", "compose_player_muted", "Muted"),
    ("muteLabel", "compose_player_mute", "Mute"),
    ("unmuteLabel", "compose_player_unmute", "Unmute"),
    (
        "showRemainingTimeLabel",
        "compose_player_show_remaining_time",
        "Show remaining time",
    ),
    (
        "showElapsedTimeLabel",
        "compose_player_show_elapsed_time",
        "Show elapsed time",
    ),
    ("submitIntroLabel", "submit_intro_action", "Submit Intro"),
    (
        "videoSettingsLabel",
        "player_action_video_settings",
        "Video settings",
    ),
    (
        "tapToUnlockLabel",
        "compose_player_tap_to_unlock",
        "Tap to unlock",
    ),
    (
        "pipPlaceholderTitle",
        "compose_player_pip_placeholder_title",
        "Video playing in Picture-in-Picture",
    ),
    (
        "pipRestoreLabel",
        "compose_player_pip_restore",
        "Restore to Main Player",
    ),
    (
        "pipWindowTitle",
        "compose_player_pip_window_title",
        "Nuvio • Picture-in-Picture",
    ),
    (
        "playbackErrorTitle",
        "compose_player_playback_error",
        "Playback error",
    ),
    ("playbackErrorActionLabel", "compose_player_go_back", "Go back"),
    ("sourcesPanelTitle", "compose_player_panel_sources", "Sources"),
    ("episodesPanelTitle", "compose_player_panel_episodes", "Episodes"),
    ("streamsPanelTitle", "compose_player_panel_streams", "Streams"),
    ("allFilterLabel", "collections_tab_all", "All"),
    ("reloadLabel", "compose_action_reload", "Reload"),
    ("backLabel", "action_back", "Back"),
    ("panelCloseLabel", "action_close", "Close"),
    ("cancelLabel", "action_cancel", "Cancel"),
    ("playingLabel", "compose_player_playing", "Playing"),
    (
        "noStreamsLabel",
        "compose_player_no_streams_found",
        "No streams found",
    ),
    (
        "noEpisodesLabel",
        "compose_player_no_episodes_available",
        "No episodes available",
    ),
    ("submitIntroPanelTitle", "submit_intro_title", "Submit Timestamps"),
    (
        "submitIntroSegmentTypeLabel",
        "submit_intro_segment_type_label",
        "SEGMENT TYPE",
    ),
    (
        "submitIntroSegmentIntroLabel",
        "submit_intro_segment_intro",
        "Intro",
    ),
    (
        "submitIntroSegmentRecapLabel",
        "submit_intro_segment_recap",
        "Recap",
    ),
    (
        "submitIntroSegmentOutroLabel",
        "submit_intro_segment_outro",
        "Outro",
    ),
    (
        "submitIntroStartTimeLabel",
        "submit_intro_start_time_label",
        "START TIME (MM:SS)",
    ),
    (
        "submitIntroEndTimeLabel",
        "submit_intro_end_time_label",
        "END TIME (MM:SS)",
    ),
    (
        "submitIntroCaptureLabel",
        "submit_intro_capture_button",
        "Capture",
    ),
    ("submitIntroSubmitLabel", "submit_intro_button_submit", "Submit"),
    ("speedPanelTitle", "compose_player_speed", "Playback speed"),
    (
        "audioTracksPanelTitle",
        "compose_player_audio_tracks",
        "Audio Tracks",
    ),
    (
        "noAudioTracksLabel",
        "compose_player_no_audio_tracks_available",
        "No audio tracks available",
    ),
    ("subtitlesPanelTitle", "compose_player_subtitles", "Subtitles"),
    ("subtitleLanguagesLabel", "compose_player_languages", "Languages"),
    ("subtitleBuiltInTabLabel", "compose_player_built_in", "Built-in"),
    ("subtitleAddonsTabLabel", "addon_title", "Addons"),
    ("subtitleStyleTabLabel", "compose_player_style", "Style"),
    (
        "customSubtitleStyleLabel",
        "subtitle_customize_ass",
        "Customize ASS/SSA styling",
    ),
    ("forcedLabel", "settings_playback_option_forced", "Forced"),
    ("noneLabel", "compose_player_none", "None"),
    (
        "noSubtitlesLabel",
        "compose_player_no_subtitles_found",
        "No subtitles found",
    ),
    (
        "subtitleDelayLabel",
        "compose_player_subtitle_delay",
        "Subtitle Delay",
    ),
    ("resetLabel", "compose_player_reset", "Reset"),
    ("autoSyncLabel", "compose_player_auto_sync", "Auto Sync"),
    ("reloadSmallLabel", "compose_player_reload", "Reload"),
    ("captureLineLabel", "compose_player_capture_line", "Capture"),
    (
        "selectAddonSubtitleFirstLabel",
        "compose_player_select_addon_subtitle_first",
        "Select an addon subtitle first",
    ),
    (
        "loadingSubtitleLinesLabel",
        "compose_player_loading_lines",
        "Loading subtitle lines...",
    ),
    ("fontSizeLabel", "compose_player_font_size", "Font Size"),
    ("outlineLabel", "compose_player_outline", "Outline"),
    ("boldLabel", "compose_player_bold", "Bold"),
    (
        "bottomOffsetLabel",
        "compose_player_bottom_offset",
        "Bottom Offset",
    ),
    ("colorLabel", "compose_player_color", "Color"),
    ("textOpacityLabel", "compose_player_text_opacity", "Text Opacity"),
    (
        "outlineColorLabel",
        "compose_player_outline_color",
        "Outline Color",
    ),
    ("fontLabel", "subtitle_font", "Font"),
    (
        "backgroundColorLabel",
        "settings_playback_subtitle_background_color",
        "Background Color",
    ),
    (
        "backgroundOpacityLabel",
        "subtitle_background_opacity",
        "Background opacity",
    ),
    ("fontImportLabel", "subtitle_font_import", "Import font"),
    (
        "fontImportHint",
        "subtitle_font_import_hint",
        "Choose a .ttf or .otf file, up to 10 MB. Imported fonts stay on this device.",
    ),
    (
        "fontImportError",
        "subtitle_font_import_error",
        "Could not import this font. Choose a valid .ttf or .otf file under 10 MB.",
    ),
    ("doneLabel", "action_done", "Done"),
    ("shadowLabel", "subtitle_shadow", "Drop shadow"),
    ("shadowOpacityLabel", "subtitle_shadow_opacity", "Shadow opacity"),
    ("shadowSizeLabel", "subtitle_shadow_size", "Shadow size"),
    (
        "noSubtitleLinesFoundLabel",
        "compose_player_no_subtitle_lines_found",
        "No subtitle lines found",
    ),
    (
        "resetDefaultsLabel",
        "subtitle_reset_appearance",
        "Reset appearance",
    ),
    ("onLabel", "compose_action_on", "On"),
    ("offLabel", "compose_action_off", "Off"),
];

/// `volumeLevelLabelFormat = stringResource(compose_player_volume_level, "%s")` and
/// `fontRemoveLabel = stringResource(subtitle_font_remove, "{name}")`: (field, key, English, argument).
pub(super) const HUD_FORMAT_LABELS: [(&str, &str, &str, &str); 2] = [
    (
        "volumeLevelLabelFormat",
        "compose_player_volume_level",
        "Volume %1$s",
        "%s",
    ),
    ("fontRemoveLabel", "subtitle_font_remove", "Remove %1$s", "{name}"),
];

/// `PlayerResizeMode.labelRes` (`PlayerLayout.kt:158-164`), by `ResizeMode::as_i32`.
pub(super) const RESIZE_MODE_LABELS: [(&str, &str); 4] = [
    ("compose_player_resize_fit", "Fit"),
    ("compose_player_resize_fill", "Fill"),
    ("compose_player_resize_zoom", "Zoom"),
    ("compose_player_resize_stretch", "Stretch"),
];

/// `playerLoadingStatusResource` (`PlayerLoadingStatus.kt:21-29`).
pub(super) const LOADING_BUILDING: (&str, &str) = ("player_loading_building", "Building player…");
pub(super) const LOADING_STARTING: (&str, &str) = ("player_loading_starting", "Starting stream…");
pub(super) const LOADING_BUFFERING: (&str, &str) = ("player_loading_buffering", "Buffering…");
/// `PlayerScreenRuntimeEffects.kt:230, 246`.
pub(super) const ERROR_FAILED_START_TORRENT: (&str, &str) = (
    "player_error_failed_start_torrent",
    "Failed to start torrent: %1$s",
);
pub(super) const ERROR_TORRENT: (&str, &str) = ("player_error_torrent", "Torrent error: %1$s");
/// The P2P opening texts (`p2pInitialLoadingMessage`, `p2pConnectingPhaseLabel`,
/// `PlayerScreenRuntimeUi.kt:118-160, 788-799`).
pub(super) const P2P_FETCHING_METADATA: (&str, &str) =
    ("player_torrent_fetching_metadata", "Fetching torrent metadata…");
/// `localizedP2pUnknownTorrentError` (`LocalizedUiText.kt:177-178`).
pub(super) const P2P_ERROR_UNKNOWN: (&str, &str) = ("p2p_error_unknown", "Unknown torrent error");
pub(super) const P2P_PREPARING_STREAM: (&str, &str) =
    ("player_torrent_preparing_stream", "Preparing torrent stream…");
pub(super) const P2P_STARTING_ENGINE: (&str, &str) =
    ("player_torrent_starting_engine", "Starting P2P engine…");
pub(super) const P2P_PEER_INFO: (&str, &str) = ("player_torrent_peer_info", "%1$d seeds · %2$d peers");
pub(super) const P2P_CONNECTING_STATUS: (&str, &str) =
    ("player_torrent_connecting_status", "%1$s · %2$s · %3$s");
pub(super) const P2P_LOADING_STATUS: (&str, &str) =
    ("player_torrent_loading_status", "%1$s downloaded · %2$s · %3$s");
/// `episodeText` / `nextEpisodeTitle` and `pauseOverlayEpisodeInfo`.
pub(super) const EPISODE_TITLE_FORMAT: (&str, &str) =
    ("compose_player_episode_title_format", "S%1$d E%2$d • %3$s");
pub(super) const EPISODE_CODE_FULL: (&str, &str) = ("compose_player_episode_code_full", "S%1$d E%2$d");
/// `buildPlayerControlSeasonItems` (`PlayerScreenRuntimeUi.kt:2028-2052`).
pub(super) const EPISODES_SEASON: (&str, &str) = ("episodes_season", "Season %1$d");
pub(super) const EPISODES_SPECIALS: (&str, &str) = ("episodes_specials", "Specials");
/// The next-episode card (`PlayerScreenRuntimeUi.kt:267-281, 548-575`).
pub(super) const NEXT_EPISODE_HEADER: (&str, &str) = ("player_next_episode", "Next Episode");
pub(super) const STILL_WATCHING_TITLE: (&str, &str) =
    ("player_still_watching_title", "Are you still watching?");
pub(super) const NEXT_EPISODE_PLAY: (&str, &str) = ("detail_btn_play", "Play");
pub(super) const NEXT_EPISODE_UNAIRED: (&str, &str) = ("player_next_episode_unaired", "Unaired");
pub(super) const STILL_WATCHING_EXIT: (&str, &str) = ("player_still_watching_exit", "Exit");
pub(super) const STILL_WATCHING_COUNTDOWN: (&str, &str) =
    ("player_still_watching_countdown", "Stopping in %1$d");
pub(super) const NEXT_EPISODE_FINDING_SOURCE: (&str, &str) =
    ("player_next_episode_finding_source", "Finding source…");
pub(super) const NEXT_EPISODE_PLAYING_VIA: (&str, &str) = (
    "player_next_episode_playing_via_countdown",
    "Playing via %1$s in %2$ds…",
);

/// The built-in Usenet wording the search writes into stream texts as `ui_text` markers
/// (`UsenetLabels`), shown in the player's source rows.
pub(super) const USENET_MARKERS: [(&str, &str); 8] = [
    (
        "usenet_preparation_budget_exhausted",
        "Usenet preparation time budget exhausted",
    ),
    (
        "usenet_preparation_timed_out",
        "Usenet source preparation timed out",
    ),
    (
        "usenet_indexer_search_paused",
        "%1$s: indexer limit reached, paused until %2$s.",
    ),
    (
        "usenet_indexer_search_failed",
        "%1$s: indexer search failed. Check the API URL, key and limits.",
    ),
    (
        "usenet_size_season_share",
        "%1$s whole season (~%2$s per episode)",
    ),
    ("usenet_size_pack_share", "%1$s whole pack (~%2$s per episode)"),
    ("usenet_size_season", "%1$s (whole season)"),
    ("usenet_size_pack", "%1$s (whole pack)"),
];

/// `UsenetPlayback.exhaustedMessage` and `failureMessage` (the player's in-player fallback).
pub(super) const USENET_FALLBACK_EXHAUSTED: (&str, &str) = (
    "usenet_fallback_exhausted",
    "No other Usenet release opened. Choose another source or retry.",
);
pub(super) const USENET_FAILED: (&str, &str) =
    ("usenet_failed", "The Usenet stream could not be opened: %1$s");
const USENET_FAILURE_EXPLANATIONS: [(&str, (&str, &str)); 6] = [
    (
        "missing-article",
        (
            "usenet_error_missing_parts",
            "This release is missing parts on your Usenet provider (removed or incomplete upload). Try a different release.",
        ),
    ),
    (
        "hole-limit",
        (
            "usenet_error_missing_parts",
            "This release is missing parts on your Usenet provider (removed or incomplete upload). Try a different release.",
        ),
    ),
    (
        "invalid-article",
        (
            "usenet_error_damaged_parts",
            "Parts of this release are damaged on your Usenet provider, or packed in a way that cannot be streamed. Try a different release.",
        ),
    ),
    (
        "provider-authentication",
        (
            "usenet_error_provider_login",
            "Your Usenet provider refused the login. Check the provider’s username and password in the Usenet settings.",
        ),
    ),
    (
        "provider-quota",
        (
            "usenet_error_provider_quota",
            "Your Usenet provider’s download quota is used up. Check your account with the provider.",
        ),
    ),
    (
        "blank-content",
        (
            "usenet_error_empty_release",
            "This release has no real video in it. Try a different release.",
        ),
    ),
];

/// The texts of one player session, resolved from the labels map of its open request.
#[derive(Debug, Clone, Default)]
pub(super) struct HudTexts {
    labels: HashMap<String, String>,
}

impl HudTexts {
    pub(super) fn new(labels: HashMap<String, String>) -> Self {
        Self { labels }
    }

    /// `stringResource(key)`, or the English resource.
    pub(super) fn text(&self, (key, english): (&str, &str)) -> String {
        self.labels
            .get(key)
            .filter(|value| !value.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| english.to_owned())
    }

    /// `stringResource(key, args…)` with positional `%1$s` / `%1$d` arguments.
    pub(super) fn format(&self, resource: (&str, &str), args: &[String]) -> String {
        let args: Vec<String> = args.iter().map(|arg| self.localize_markers(arg)).collect();
        crate::party::format_template(&self.text(resource), &args)
    }

    /// `UsenetPlayback.failureMessage`: plain advice for an engine failure kind, else the message.
    pub(super) fn usenet_failure_message(
        &self,
        error: &nuvio_engines::usenet::error::UsenetPlaybackError,
    ) -> String {
        if let Some((_, resource)) = USENET_FAILURE_EXPLANATIONS
            .iter()
            .find(|(kind, _)| Some(*kind) == error.failure.as_deref())
        {
            return self.text(*resource);
        }
        self.format(USENET_FAILED, std::slice::from_ref(&error.message))
    }

    /// `UsenetPlayback.exhaustedMessage(session, otherwise)`: no release opened; says why the last
    /// one failed, else that the time budget ran out, else `otherwise`.
    pub(super) fn usenet_exhausted_message(
        &self,
        failure: &nuvio_engines::usenet::fallback::UsenetFallbackFailure,
        otherwise: &str,
    ) -> String {
        let last = failure
            .last_failure
            .as_ref()
            .map(|error| self.usenet_failure_message(error))
            .or_else(|| failure.budget_exhausted.then(|| self.text(USENET_MARKERS[0])))
            .or_else(|| (!otherwise.is_empty()).then(|| otherwise.to_owned()));
        match last {
            Some(last) => format!("{}\n{last}", self.text(USENET_FALLBACK_EXHAUSTED)),
            None => self.text(USENET_FALLBACK_EXHAUSTED),
        }
    }

    /// Resolve `nuvio_core::ui_text` markers inside a Rust-built HUD message through this session's
    /// label map. A known marker falls back to its English resource like [`Self::text`]; any other
    /// marker is kept as it is.
    pub(super) fn localize_markers(&self, text: &str) -> String {
        use nuvio_core::ui_text::{END, SEPARATOR, START};

        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find(START) {
            out.push_str(&rest[..start]);
            let after = &rest[start + START.len_utf8()..];
            let Some(end) = after.find(END) else {
                out.push_str(&rest[start..]);
                return out;
            };
            let raw_end = start + START.len_utf8() + end + END.len_utf8();
            let mut parts = after[..end].split(SEPARATOR);
            let key = parts.next().unwrap_or_default();
            let args: Vec<String> = parts.map(str::to_owned).collect();
            let known = if key == P2P_ERROR_UNKNOWN.0 {
                Some(P2P_ERROR_UNKNOWN)
            } else {
                USENET_MARKERS.iter().copied().find(|(name, _)| *name == key)
            };
            if let Some(resource) = known {
                out.push_str(&crate::party::format_template(&self.text(resource), &args));
            } else {
                out.push_str(&rest[start..raw_end]);
            }
            rest = &rest[raw_end..];
        }
        out.push_str(rest);
        out
    }

    /// The fields of [`HUD_LABELS`] and [`HUD_FORMAT_LABELS`].
    pub(super) fn label_fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        for (field, key, english) in HUD_LABELS {
            fields.insert(field.into(), self.text((key, english)).into());
        }
        for (field, key, english, argument) in HUD_FORMAT_LABELS {
            fields.insert(
                field.into(),
                self.format((key, english), &[argument.to_owned()]).into(),
            );
        }
        fields
    }

    /// The `resizeModeLabel` of each mode.
    pub(super) fn resize_mode_labels(&self) -> [String; 4] {
        RESIZE_MODE_LABELS.map(|resource| self.text(resource))
    }

    /// `playerLoadingStatusMessage(showStatus = true, controllerReady, snapshot)`; on desktop
    /// `isOpening` is `isLoading`.
    pub(super) fn loading_status(&self, controller_ready: bool, loading: bool) -> String {
        if !controller_ready {
            self.text(LOADING_BUILDING)
        } else if loading {
            self.text(LOADING_STARTING)
        } else {
            self.text(LOADING_BUFFERING)
        }
    }

    /// `p2pConnectingPhaseLabel` (`PlayerScreenRuntimeUi.kt:788-799`).
    pub(super) fn p2p_phase_label(&self, phase: &str) -> String {
        self.text(match phase {
            "add_magnet" => P2P_FETCHING_METADATA,
            "prepare_stream" | "attach_route" => P2P_PREPARING_STREAM,
            _ => P2P_STARTING_ENGINE,
        })
    }

    /// `player_torrent_peer_info` (seeds, peers).
    pub(super) fn p2p_peer_info(&self, seeds: u32, peers: u32) -> String {
        self.format(P2P_PEER_INFO, &[seeds.to_string(), peers.to_string()])
    }

    pub(super) fn error_texts(&self) -> PlaybackErrorTexts {
        PlaybackErrorTexts::from_lookup(|key| self.labels.get(key).cloned())
    }

    /// `compose_player_episode_title_format`.
    pub(super) fn episode_title(&self, season: i32, episode: i32, title: &str) -> String {
        self.format(
            EPISODE_TITLE_FORMAT,
            &[season.to_string(), episode.to_string(), title.to_owned()],
        )
    }

    /// `compose_player_episode_code_full`.
    pub(super) fn episode_code(&self, season: i32, episode: i32) -> String {
        self.format(EPISODE_CODE_FULL, &[season.to_string(), episode.to_string()])
    }

    /// The skip prompt text of an i18n key from `skip_prompt_label_key`.
    pub(super) fn skip_label(&self, key: &str) -> String {
        let english = nuvio_player::skip_intro::SKIP_PROMPT_LABELS
            .iter()
            .find(|(candidate, _)| *candidate == key)
            .map_or("Skip", |(_, english)| english);
        self.text((key, english))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usenet_exhaustion_names_the_last_failure_or_the_budget() {
        use nuvio_engines::usenet::error::{UsenetFailureScope, UsenetPlaybackError};
        use nuvio_engines::usenet::fallback::UsenetFallbackFailure;
        let error = |failure: Option<&str>, message: &str| UsenetPlaybackError {
            message: message.into(),
            failure: failure.map(str::to_owned),
            scope: UsenetFailureScope::Source,
        };
        let exhausted = |last: Option<UsenetPlaybackError>, budget: bool| UsenetFallbackFailure {
            error: error(None, ""),
            exhausted: true,
            last_failure: last,
            budget_exhausted: budget,
        };
        let texts = HudTexts::default();
        assert_eq!(
            texts.usenet_exhausted_message(&exhausted(Some(error(Some("hole-limit"), "x")), true), "mpv"),
            "No other Usenet release opened. Choose another source or retry.\nThis release is missing parts on your Usenet provider (removed or incomplete upload). Try a different release."
        );
        let timed_out = nuvio_core::ui_text::marker("usenet_preparation_timed_out");
        assert_eq!(
            texts.usenet_exhausted_message(&exhausted(Some(error(None, &timed_out)), false), "mpv"),
            "No other Usenet release opened. Choose another source or retry.\nThe Usenet stream could not be opened: Usenet source preparation timed out"
        );
        assert_eq!(
            texts.usenet_exhausted_message(&exhausted(None, true), "mpv"),
            "No other Usenet release opened. Choose another source or retry.\nUsenet preparation time budget exhausted"
        );
        assert_eq!(
            texts.usenet_exhausted_message(&exhausted(None, false), "Playback failed (mpv)"),
            "No other Usenet release opened. Choose another source or retry.\nPlayback failed (mpv)"
        );
    }

    #[test]
    fn usenet_stream_texts_are_localized_in_source_rows() {
        let marker = nuvio_core::ui_text::marker_with("usenet_size_season", &["12.4 GB"]);
        let text = format!("1080p\n{marker}");
        assert_eq!(
            HudTexts::default().localize_markers(&text),
            "1080p\n12.4 GB (whole season)"
        );
        let texts = HudTexts::new(HashMap::from([(
            "usenet_size_season".to_owned(),
            "%1$s (temporada completa)".to_owned(),
        )]));
        assert_eq!(
            texts.localize_markers(&text),
            "1080p\n12.4 GB (temporada completa)"
        );
        let unknown = nuvio_core::ui_text::marker("not_a_usenet_key");
        assert_eq!(HudTexts::default().localize_markers(&unknown), unknown);
    }

    fn pt() -> HudTexts {
        HudTexts::new(HashMap::from([
            (
                "compose_player_playback_error".to_owned(),
                "Erro de reprodução".to_owned(),
            ),
            ("compose_player_volume_level".to_owned(), "Volume %1$s".to_owned()),
            ("subtitle_font_remove".to_owned(), "Remover %1$s".to_owned()),
            (
                "player_loading_starting".to_owned(),
                "A iniciar fonte…".to_owned(),
            ),
            (
                "compose_player_episode_title_format".to_owned(),
                "T%1$d E%2$d • %3$s".to_owned(),
            ),
            ("player_skip_intro".to_owned(), "Saltar introdução".to_owned()),
            ("compose_player_mute".to_owned(), " ".to_owned()),
        ]))
    }

    #[test]
    fn label_fields_send_every_upstream_text_localized_or_english() {
        let fields = pt().label_fields();
        assert_eq!(fields.len(), HUD_LABELS.len() + HUD_FORMAT_LABELS.len());
        assert_eq!(fields["playbackErrorTitle"], "Erro de reprodução");
        assert_eq!(fields["playbackErrorActionLabel"], "Go back");
        assert_eq!(fields["muteLabel"], "Mute");
        assert_eq!(fields["volumeLevelLabelFormat"], "Volume %s");
        assert_eq!(fields["fontRemoveLabel"], "Remover {name}");
        let english = HudTexts::default().label_fields();
        assert_eq!(english["fontRemoveLabel"], "Remove {name}");
        assert_eq!(english["externalPlayerLabel"], "Open in external player");
    }

    // RPLH-01 (review 2026-12-18): the P2P opening texts come from `player_torrent_*`
    // (`PlayerScreenRuntimeUi.kt:118-160, 788-799`), English only as the last resort.
    #[test]
    fn p2p_opening_texts_are_localized() {
        let texts = HudTexts::new(HashMap::from([
            (
                "player_torrent_fetching_metadata".to_owned(),
                "A obter metadados do torrent…".to_owned(),
            ),
            (
                "player_torrent_peer_info".to_owned(),
                "%1$d fontes · %2$d pares".to_owned(),
            ),
            (
                "player_torrent_loading_status".to_owned(),
                "%1$s transferidos · %2$s · %3$s".to_owned(),
            ),
        ]));
        assert_eq!(
            texts.p2p_phase_label("add_magnet"),
            "A obter metadados do torrent…"
        );
        assert_eq!(texts.p2p_phase_label("attach_route"), "Preparing torrent stream…");
        assert_eq!(texts.p2p_phase_label("start"), "Starting P2P engine…");
        assert_eq!(texts.p2p_peer_info(3, 12), "3 fontes · 12 pares");
        assert_eq!(
            texts.format(
                P2P_LOADING_STATUS,
                &[
                    "5.0 MB".to_owned(),
                    texts.p2p_peer_info(1, 2),
                    "1 MB/s".to_owned()
                ]
            ),
            "5.0 MB transferidos · 1 fontes · 2 pares · 1 MB/s"
        );
        assert_eq!(
            HudTexts::default().format(
                P2P_CONNECTING_STATUS,
                &[
                    "Starting P2P engine…".to_owned(),
                    "0 seeds · 0 peers".to_owned(),
                    "0 B/s".to_owned()
                ]
            ),
            "Starting P2P engine… · 0 seeds · 0 peers · 0 B/s"
        );
    }

    #[test]
    fn loading_status_follows_the_player_state() {
        let texts = pt();
        assert_eq!(texts.loading_status(false, true), "Building player…");
        assert_eq!(texts.loading_status(true, true), "A iniciar fonte…");
        assert_eq!(texts.loading_status(true, false), "Buffering…");
    }

    #[test]
    fn formats_episode_and_skip_texts() {
        let texts = pt();
        assert_eq!(texts.episode_title(1, 2, "Pilot"), "T1 E2 • Pilot");
        assert_eq!(texts.episode_code(3, 4), "S3 E4");
        assert_eq!(texts.format(EPISODES_SEASON, &["2".to_owned()]), "Season 2");
        assert_eq!(texts.text(EPISODES_SPECIALS), "Specials");
        assert_eq!(texts.skip_label("player_skip_intro"), "Saltar introdução");
        assert_eq!(texts.skip_label("player_skip_recap"), "Skip Recap");
        assert_eq!(
            texts.format(ERROR_TORRENT, &["timeout".to_owned()]),
            "Torrent error: timeout"
        );
    }

    #[test]
    fn p2p_unknown_torrent_error_marker_is_localized() {
        let texts = HudTexts::new(HashMap::from([
            (
                "player_error_torrent".to_owned(),
                "Erro de torrent: %1$s".to_owned(),
            ),
            (
                "p2p_error_unknown".to_owned(),
                "Erro de torrent desconhecido".to_owned(),
            ),
        ]));
        let marker = nuvio_core::ui_text::marker("p2p_error_unknown");
        assert_eq!(
            texts.format(ERROR_TORRENT, std::slice::from_ref(&marker)),
            "Erro de torrent: Erro de torrent desconhecido"
        );
        assert_eq!(
            HudTexts::default().format(ERROR_TORRENT, &[marker]),
            "Torrent error: Unknown torrent error"
        );
    }
}
