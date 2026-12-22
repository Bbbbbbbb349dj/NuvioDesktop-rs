//! Compile-clean placeholder for macOS and Linux.
//!
//! Milestone 3 replaces this with the macOS (`player_bridge.mm` shim) and Linux (X11 `wid`
//! + WebKitGTK) hosts. The platform-neutral pieces (`mpv_ffi`, `mpv_session`,
//! `player_http`, `controls`, `web_message`) are already shared.

use nuvio_core::{
    PlayerError, PlayerInitConfig, PlayerPlaybackSnapshot, ResizeMode, SubtitleAppearance, SubtitleStyle,
};

use crate::backend::{NativeHostHandle, PlayerBackend, PlayerEventCallback};

/// Placeholder player that always fails to create.
#[derive(Debug)]
pub struct UnsupportedPlayer;

impl UnsupportedPlayer {
    pub fn video_size(&self) -> (i32, i32) {
        (0, 0)
    }
}

impl PlayerBackend for UnsupportedPlayer {
    fn create(
        _host: NativeHostHandle,
        cfg: PlayerInitConfig,
        _on_event: PlayerEventCallback,
    ) -> Result<Self, PlayerError> {
        cfg.validate()?;
        Err(PlayerError::Unsupported(
            "the embedded player is available on Windows, macOS and Linux".into(),
        ))
    }

    fn dispose(&self) {}
    fn update_controls_json(&self, _controls_json: &str) {}
    fn request_focus(&self) {}
    fn layout_subviews(&self, _width: u32, _height: u32) {}
    fn reparent_surface(&self, _new_host: NativeHostHandle) -> Result<(), PlayerError> {
        Err(PlayerError::Unsupported("reparent_surface".into()))
    }
    fn set_paused(&self, _paused: bool) {}
    fn seek_to(&self, _position_ms: i64) {}
    fn seek_by(&self, _offset_ms: i64) {}
    fn set_speed(&self, _speed: f32) {}
    fn set_volume(&self, _level: f32) {}
    fn adjust_volume(&self, _delta: f32) {}
    fn set_resize_mode(&self, _mode: ResizeMode) {}
    fn select_audio_track(&self, _track_id: i32) {}
    fn set_audio_languages(&self, _languages_csv: &str) {}
    fn select_subtitle_track(&self, _track_id: i32) {}
    fn add_subtitle_url(&self, _url: &str) {}
    fn load_source(&self, _url: &str, _start_ms: i64, _start_fraction: Option<f32>) {}
    fn clear_external_subtitles(&self, _select_track_id: Option<i32>) {}
    fn set_subtitle_visible(&self, _visible: bool) {}
    fn set_subtitle_delay_ms(&self, _delay_ms: i32) {}
    fn apply_subtitle_style(&self, _style: &SubtitleStyle) {}
    fn set_subtitle_appearance(&self, _appearance: &SubtitleAppearance) {}
    fn string_property(&self, _name: &str) -> Option<String> {
        None
    }
    fn snapshot(&self) -> PlayerPlaybackSnapshot {
        PlayerPlaybackSnapshot::default()
    }
    fn set_now_playing_metadata(&self, _title: &str, _subtitle: &str, _artwork_url: &str) {}
    fn is_disposed(&self) -> bool {
        true
    }
}
