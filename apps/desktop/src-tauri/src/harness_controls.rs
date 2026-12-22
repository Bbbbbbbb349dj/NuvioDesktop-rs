//! Minimal `window.playerControls(...)` state for the Milestone 0 harness.
//!
//! Only structural fields are sent; playback state flows through `window.playerUpdate`.
//! Chrome visibility is owned by the native side, as in NuvioDesktop: `controls.js` reports
//! `cursorActivity`, `keepChromeVisible`, `hideChrome` and `toggleChrome`, and the host mirrors
//! them into `controlsVisible` (see [`HarnessControls::apply_chrome_event`]).

use nuvio_core::ResizeMode;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone)]
pub struct HarnessControls {
    pub title: String,
    pub episode_text: String,
    pub stream_title: String,
    pub provider_name: String,
    pub is_fullscreen: bool,
    pub is_in_pip: bool,
    /// Localized `PlayerControlsState.pipLabel` / lock labels.
    pub pip_label: String,
    pub lock_label: String,
    pub unlock_label: String,
    pub volume_level: f64,
    pub resize_mode: ResizeMode,
    /// `stringResource(resizeMode.labelRes)` for Fit, Fill, Zoom and Stretch.
    pub resize_mode_labels: [String; 4],
    pub speed: f32,
    /// `showPlayerLoadingStatus`: when off the opening overlay has no status text.
    pub show_player_loading_status: bool,
    /// `PlayerControlsState.pauseOverlayEnabled` (`pauseOverlayEnabled` setting, false while
    /// "Are you still watching?" counts down).
    pub pause_overlay_enabled: bool,
    /// `PlayerControlsState.holdToSpeedEnabled` / `holdToSpeedValue`.
    pub hold_to_speed_enabled: bool,
    pub hold_to_speed_value: f32,
    pub controls_visible: bool,
    pub show_parental_guide: bool,
    pub parental_warnings: Vec<Value>,
    pub show_opening_overlay: bool,
    pub opening_artwork: String,
    pub opening_logo: String,
    pub opening_title: String,
    pub opening_message: String,
    pub pause_overlay_logo: String,
    pub pause_overlay_episode_info: String,
    pub pause_overlay_episode_title: String,
    pub pause_overlay_description: String,
    /// `rememberPlayerBadges`: the image badges under the player title.
    pub badges: Vec<Value>,
    /// The localized `PlayerControlsState` texts (`player_host::hud_labels`).
    pub label_fields: Map<String, Value>,
    /// Subtitle modal fields built from libmpv's tracks
    /// ([`nuvio_player::subtitle_selection::SubtitleSelection`]).
    pub subtitle_fields: Map<String, Value>,
    pub style_fields: Map<String, Value>,
    pub next_episode_fields: Map<String, Value>,
    /// The chapter panel fields (`player_host::chapters`).
    pub chapter_fields: Map<String, Value>,
    pub source_fields: Map<String, Value>,
    pub episode_fields: Map<String, Value>,
    /// The Submit Timestamps panel (`player_host::submit_intro`).
    pub submit_intro_fields: Map<String, Value>,
    /// Arbitrary fields pushed by the harness UI (`player_push_controls`), merged last.
    pub overrides: Map<String, Value>,
}

impl Default for HarnessControls {
    fn default() -> Self {
        Self {
            title: String::new(),
            episode_text: String::new(),
            stream_title: String::new(),
            provider_name: String::new(),
            is_fullscreen: false,
            is_in_pip: false,
            pip_label: "Picture in picture".into(),
            lock_label: "Lock player controls".into(),
            unlock_label: "Unlock player controls".into(),
            volume_level: 1.0,
            resize_mode: ResizeMode::Fit,
            resize_mode_labels: [
                ResizeMode::Fit,
                ResizeMode::Fill,
                ResizeMode::Zoom,
                ResizeMode::Stretch,
            ]
            .map(|mode| mode.label().to_owned()),
            speed: 1.0,
            show_player_loading_status: true,
            pause_overlay_enabled: true,
            hold_to_speed_enabled: true,
            hold_to_speed_value: 2.0,
            controls_visible: true,
            show_parental_guide: false,
            parental_warnings: Vec::new(),
            show_opening_overlay: false,
            opening_artwork: String::new(),
            opening_logo: String::new(),
            opening_title: String::new(),
            opening_message: String::new(),
            pause_overlay_logo: String::new(),
            pause_overlay_episode_info: String::new(),
            pause_overlay_episode_title: String::new(),
            pause_overlay_description: String::new(),
            badges: Vec::new(),
            label_fields: Map::new(),
            subtitle_fields: Map::new(),
            style_fields: Map::new(),
            next_episode_fields: Map::new(),
            chapter_fields: Map::new(),
            source_fields: Map::new(),
            episode_fields: Map::new(),
            submit_intro_fields: Map::new(),
            overrides: Map::new(),
        }
    }
}

/// `1x`, `1.25x`, `1.5x`, `2x` (same format as NuvioDesktop's speed label).
pub fn speed_label(speed: f32) -> String {
    let rounded = (speed * 100.0).round() / 100.0;
    if (rounded - rounded.trunc()).abs() < f32::EPSILON {
        format!("{}x", rounded as i32)
    } else {
        format!("{rounded}x")
    }
}

/// `NativePlayerController.kt:1778-1787`: the HUD hides the PiP button when `pipLabel` is
/// empty; upstream sends `""` on platforms without PiP (Linux). The port has a GTK PiP and, by
/// the user's decision of 2026-12-19, shows the button on Linux too (reverses PIP-05 there).
fn pip_button_label(supported: bool, localized_label: &str) -> String {
    if !supported {
        String::new()
    } else {
        localized_label.to_string()
    }
}

/// `overrides` that belong to the app, not to one playback session: upstream derives them on every
/// composition of a new `PlayerScreen` (`party = rememberPartyControlsState()`,
/// `PlayerScreenRuntimeUi.kt:282,525`), so the port keeps the last value pushed while the
/// controls are rebuilt for the next session. `party` is merged by `party::push_overlay`, also
/// while no player is open.
const APP_OVERRIDES: [&str; 1] = ["party"];

impl HarnessControls {
    /// Replaces the controls with `next` for a new playback session, keeping [`APP_OVERRIDES`].
    pub fn begin_session(&mut self, next: HarnessControls) {
        let kept: Vec<(&str, Value)> = APP_OVERRIDES
            .iter()
            .filter_map(|key| self.overrides.remove(*key).map(|value| (*key, value)))
            .collect();
        *self = next;
        for (key, value) in kept {
            self.overrides.entry(key).or_insert(value);
        }
    }

    /// Mirrors NuvioDesktop's shared player handling of the chrome events sent by `controls.js`.
    /// Returns `true` when `controlsVisible` changed and the state must be pushed again.
    pub fn apply_chrome_event(&mut self, name: &str) -> bool {
        let visible = match name {
            "cursorActivity" | "keepChromeVisible" | "setPlaybackState" | "togglePlayback" | "seekBack"
            | "seekForward" => true,
            "hideChrome" => false,
            "toggleChrome" => !self.controls_visible,
            _ => return false,
        };
        let changed = self.controls_visible != visible;
        self.controls_visible = visible;
        changed
    }

    /// `tryShowParentalGuide` (`PlayerScreenRuntimePlaybackActions.kt:366-373`): stores the
    /// fetched warnings and enables the one-shot overlay when the setting is on and playback is
    /// not already in Picture-in-Picture.
    pub fn apply_parental_guide_loaded(&mut self, warnings: Vec<Value>, setting_enabled: bool) {
        self.parental_warnings = warnings;
        if setting_enabled && !self.is_in_pip {
            self.show_parental_guide = true;
        }
    }

    /// `PlayerScreenRuntimeUi.kt:1370-1371` (`"parentalGuideComplete"`): clears `showParentalGuide`
    /// once the HUD animation completes so later controls pushes or HUD reloads never replay it.
    pub fn complete_parental_guide(&mut self) -> bool {
        if self.show_parental_guide {
            self.show_parental_guide = false;
            true
        } else {
            false
        }
    }

    /// Marks the session as in Picture-in-Picture and dismisses any in-flight parental guide so
    /// leaving PiP (including a Wayland HUD recreation) never shows it again for this playback.
    pub fn enter_pip(&mut self) {
        self.is_in_pip = true;
        self.show_parental_guide = false;
    }

    /// Leaves Picture-in-Picture without re-arming `show_parental_guide`.
    pub fn exit_pip(&mut self) {
        self.is_in_pip = false;
    }

    pub fn to_value(&self) -> Value {
        let mut value = json!({
            "title": self.title,
            "episodeText": self.episode_text,
            "streamTitle": self.stream_title,
            "providerName": self.provider_name,
            "isFullscreen": self.is_fullscreen,
            "isInPip": self.is_in_pip,
            "pipLabel": pip_button_label(
                cfg!(any(windows, target_os = "macos", target_os = "linux")),
                &self.pip_label,
            ),
            "lockLabel": self.lock_label,
            "unlockLabel": self.unlock_label,
            "volumeLevel": self.volume_level,
            "resizeModeLabel": self.resize_mode_labels[self.resize_mode.as_i32() as usize],
            "playbackSpeedLabel": speed_label(self.speed),
            "pauseOverlayEnabled": self.pause_overlay_enabled,
            "holdToSpeedEnabled": self.hold_to_speed_enabled,
            "holdToSpeedValue": self.hold_to_speed_value,
            "controlsVisible": self.controls_visible,
            "showParentalGuide": self.show_parental_guide,
            "parentalWarnings": self.parental_warnings,
            "showOpeningOverlay": self.show_opening_overlay,
            "openingArtwork": self.opening_artwork,
            "openingLogo": self.opening_logo,
            "openingTitle": self.opening_title,
            "openingMessage": self.opening_message,
            "pauseOverlayLogo": self.pause_overlay_logo,
            "pauseOverlayEpisodeInfo": self.pause_overlay_episode_info,
            "pauseOverlayEpisodeTitle": self.pause_overlay_episode_title,
            "pauseOverlayDescription": self.pause_overlay_description,
            "badges": self.badges.clone(),
        });
        if let Value::Object(map) = &mut value {
            for (key, field) in self
                .label_fields
                .iter()
                .chain(&self.subtitle_fields)
                .chain(&self.style_fields)
                .chain(&self.next_episode_fields)
                .chain(&self.chapter_fields)
                .chain(&self.source_fields)
                .chain(&self.episode_fields)
                .chain(&self.submit_intro_fields)
            {
                map.insert(key.clone(), field.clone());
            }
            for (key, override_value) in &self.overrides {
                map.insert(key.clone(), override_value.clone());
            }
        }
        value
    }

    pub fn to_json(&self) -> String {
        self.to_value().to_string()
    }
}

/// Title shown in the HUD for a source: the file name for local paths and URLs.
pub fn title_for_source(source: &str) -> String {
    let trimmed = source.trim().trim_end_matches(['/', '\\']);
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    without_query
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_labels() {
        assert_eq!(speed_label(1.0), "1x");
        assert_eq!(speed_label(1.25), "1.25x");
        assert_eq!(speed_label(1.5), "1.5x");
        assert_eq!(speed_label(2.0), "2x");
    }

    #[test]
    fn controls_json_uses_controls_js_keys_and_overrides() {
        let mut controls = HarnessControls {
            title: "Sample".into(),
            is_fullscreen: true,
            resize_mode: ResizeMode::Zoom,
            ..HarnessControls::default()
        };
        controls.overrides.insert("episodeText".into(), json!("S01E01"));
        let value = controls.to_value();
        assert_eq!(value["title"], "Sample");
        assert_eq!(value["isFullscreen"], true);
        assert_eq!(value["resizeModeLabel"], "Zoom");
        assert_eq!(value["episodeText"], "S01E01");
        assert_eq!(value["controlsVisible"], true);
        assert!(value.get("positionMs").is_none());
    }

    #[test]
    fn chrome_events_mirror_controls_visibility() {
        let mut controls = HarnessControls::default();
        assert!(!controls.apply_chrome_event("cursorActivity"));
        assert!(controls.apply_chrome_event("hideChrome"));
        assert!(!controls.controls_visible);
        assert!(!controls.apply_chrome_event("hideChrome"));
        assert!(controls.apply_chrome_event("cursorActivity"));
        assert!(controls.controls_visible);
        assert!(controls.apply_chrome_event("toggleChrome"));
        assert!(!controls.controls_visible);
        assert!(controls.apply_chrome_event("setPlaybackState"));
        assert!(!controls.apply_chrome_event("setPlaybackStateQuiet"));
        assert!(!controls.apply_chrome_event("keyboardSeekForward"));
        assert!(controls.controls_visible);
    }

    #[test]
    fn titles_from_sources() {
        assert_eq!(
            title_for_source(r"C:\Videos\Movie (2024).mkv"),
            "Movie (2024).mkv"
        );
        assert_eq!(
            title_for_source("https://example.invalid/media/clip.mp4?token=x"),
            "clip.mp4"
        );
        assert_eq!(title_for_source("https://example.invalid/"), "example.invalid");
    }

    #[test]
    fn the_pip_button_shows_where_the_port_has_pip() {
        assert_eq!(pip_button_label(false, "Picture in picture"), "");
        assert_eq!(pip_button_label(true, "Picture in picture"), "Picture in picture");
        let controls = HarnessControls {
            pip_label: "Imagem em imagem".into(),
            lock_label: "Bloquear".into(),
            unlock_label: "Desbloquear".into(),
            is_in_pip: true,
            ..HarnessControls::default()
        }
        .to_value();
        assert_eq!(controls["lockLabel"], "Bloquear");
        assert_eq!(controls["unlockLabel"], "Desbloquear");
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        assert_eq!(controls["pipLabel"], "Imagem em imagem");
    }

    // The PiP window shares the HUD WebView, so `push_controls` (including on `enter_pip` and
    // in-player reopens) must serialize the same `PlayerControlsState.theme*` overrides as the
    // main HUD (`PlayerScreenRuntimeUi.kt:443-465`).
    #[test]
    fn pip_controls_payload_carries_the_theme_keys() {
        const THEME_KEYS: [&str; 21] = [
            "themeAccentColor",
            "themeAccentGradientColors",
            "themeAccentStrongColor",
            "themeOnAccentColor",
            "themeFocusColor",
            "themeSelectedSurfaceColor",
            "themeSelectedSurfaceHoverColor",
            "themeSelectedRingColor",
            "themeTimelineFillColor",
            "themeTimelineTrackColor",
            "themeBufferingColor",
            "themeBufferingTrackColor",
            "themeControlForegroundColor",
            "themeSurfaceElevatedColor",
            "themeSurfaceCardColor",
            "themeSurfacePopoverColor",
            "themeTextPrimaryColor",
            "themeTextSecondaryColor",
            "themeTextMutedColor",
            "themeBorderDefaultColor",
            "themeDangerColor",
        ];
        let mut controls = HarnessControls {
            is_in_pip: true,
            ..HarnessControls::default()
        };
        for key in THEME_KEYS {
            let value = if key == "themeAccentGradientColors" {
                json!(["#F5F5F5", "#E0E0E0"])
            } else {
                json!("#F5F5F5")
            };
            controls.overrides.insert(key.into(), value);
        }
        let value = controls.to_value();
        assert_eq!(value["isInPip"], true);
        for key in THEME_KEYS {
            assert_eq!(
                value.get(key),
                Some(&controls.overrides[key]),
                "PiP controls payload is missing {key}"
            );
        }
        let json = controls.to_json();
        for key in THEME_KEYS {
            assert!(json.contains(&format!("\"{key}\":")), "JSON is missing {key}");
        }
        assert_eq!(value["themeAccentColor"], "#F5F5F5");
    }

    /// `party::push_overlay` merges the Watch Party overlay into `overrides`, also before any
    /// player exists. A new session (`PlayerHost::open`) must keep it: `party.js` shows
    /// `#partyButton` only from `state.party.available`, the HUD of a new session starts empty,
    /// and nothing pushes the overlay again unless a Watch Party event or a window focus happens.
    #[test]
    fn a_new_session_keeps_the_watch_party_overlay() {
        let party = json!({ "available": true, "active": false, "panelToken": 2, "messageToken": 3 });
        let mut controls = HarnessControls {
            title: "Previous".into(),
            ..HarnessControls::default()
        };
        controls.overrides.insert("party".into(), party.clone());
        controls
            .overrides
            .insert("showExternalPlayer".into(), json!(true));
        controls
            .overrides
            .insert("themeAccentColor".into(), json!("#F5F5F5"));
        controls
            .overrides
            .insert("playbackErrorMessage".into(), json!("failed"));

        controls.begin_session(HarnessControls {
            title: "Next".into(),
            ..HarnessControls::default()
        });
        let first_push = controls.to_value();
        assert_eq!(first_push["title"], "Next");
        assert_eq!(first_push["party"], party);
        // Session fields of the previous session are gone; `open` sets them again.
        for key in ["showExternalPlayer", "themeAccentColor", "playbackErrorMessage"] {
            assert!(first_push.get(key).is_none(), "{key} leaked into the new session");
        }

        // What `open` adds after the reset (`showExternalPlayer`, the `theme*` keys of the open
        // request) and the Watch Party sync recompute (`refresh_external_player_visibility`)
        // never replace the overlay.
        controls
            .overrides
            .insert("showExternalPlayer".into(), json!(true));
        controls
            .overrides
            .insert("themeAccentColor".into(), json!("#F5F5F5"));
        controls
            .overrides
            .insert("showExternalPlayer".into(), json!(false));
        let value = controls.to_value();
        assert_eq!(value["party"]["available"], true);
        assert_eq!(value["showExternalPlayer"], false);

        // The overlay pushed while a session runs wins over the kept one on the next session.
        let newer = json!({ "available": false });
        controls.overrides.insert("party".into(), newer.clone());
        controls.begin_session(HarnessControls::default());
        assert_eq!(controls.to_value()["party"], newer);

        // Without a pushed overlay nothing is invented.
        let mut empty = HarnessControls::default();
        empty.begin_session(HarnessControls::default());
        assert!(empty.to_value().get("party").is_none());
    }

    /// TST-21: `"parentalGuideComplete"` (`PlayerScreenRuntimeUi.kt:1370-1371`) clears
    /// `showParentalGuide`, and entering/leaving PiP never re-arms it for the same playback.
    #[test]
    fn parental_guide_never_replays_after_complete_or_pip_round_trip() {
        let warnings = vec![json!({ "label": "Violence", "severity": "Moderate" })];

        // Normal start -> HUD finishes animation -> enter PiP -> exit PiP.
        let mut controls = HarnessControls::default();
        controls.apply_parental_guide_loaded(warnings.clone(), true);
        assert_eq!(controls.to_value()["showParentalGuide"], true);
        assert_eq!(controls.to_value()["parentalWarnings"], json!(warnings));

        assert!(controls.complete_parental_guide());
        assert!(
            !controls.complete_parental_guide(),
            "second completion is a no-op"
        );
        assert_eq!(controls.to_value()["showParentalGuide"], false);

        controls.enter_pip();
        assert_eq!(controls.to_value()["isInPip"], true);
        assert_eq!(controls.to_value()["showParentalGuide"], false);

        controls.exit_pip();
        assert_eq!(controls.to_value()["isInPip"], false);
        assert_eq!(controls.to_value()["showParentalGuide"], false);

        // Entering PiP mid-animation (before `parentalGuideComplete`) -> exiting PiP also keeps it off.
        let mut mid_anim = HarnessControls::default();
        mid_anim.apply_parental_guide_loaded(warnings.clone(), true);
        assert_eq!(mid_anim.to_value()["showParentalGuide"], true);
        mid_anim.enter_pip();
        assert_eq!(mid_anim.to_value()["showParentalGuide"], false);
        mid_anim.exit_pip();
        assert_eq!(mid_anim.to_value()["showParentalGuide"], false);

        // Warnings arriving while already in PiP stay stored without popping up on PiP restore.
        let mut in_pip = HarnessControls::default();
        in_pip.enter_pip();
        in_pip.apply_parental_guide_loaded(warnings.clone(), true);
        assert_eq!(in_pip.to_value()["showParentalGuide"], false);
        assert_eq!(in_pip.to_value()["parentalWarnings"], json!(warnings));
        in_pip.exit_pip();
        assert_eq!(in_pip.to_value()["showParentalGuide"], false);

        // A new playback session starts fresh and can show the guide once again.
        controls.begin_session(HarnessControls::default());
        assert_eq!(controls.to_value()["showParentalGuide"], false);
        controls.apply_parental_guide_loaded(warnings, true);
        assert_eq!(controls.to_value()["showParentalGuide"], true);
    }
}
