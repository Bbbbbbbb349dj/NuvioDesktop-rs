//! The platform-neutral player contract (`NativePlayerBridge.kt` surface).

use std::sync::Arc;

use nuvio_core::{
    MpvTrack, PlayerError, PlayerEvent, PlayerInitConfig, PlayerPlaybackSnapshot, ResizeMode,
    SubtitleAppearance, SubtitleStyle,
};

/// A raw native host handle: the top-level `HWND` on Windows (Tauri `window.hwnd()`),
/// or a token registered on the GTK thread on Linux (never a raw pointer/XID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeHostHandle(pub isize);

impl NativeHostHandle {
    pub const fn from_raw(raw: isize) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> isize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// Receives player events. Called from the player's own threads (UI thread for
/// overlay messages, event thread for libmpv events): implementations must return quickly
/// and must never call [`PlayerBackend::dispose`] synchronously from inside the callback.
pub type PlayerEventCallback = Arc<dyn Fn(PlayerEvent) + Send + Sync + 'static>;

/// Full surface of NuvioDesktop's `NativePlayerBridge` for one playback session.
///
/// All methods are callable from any thread. Methods that touch native windows hop onto
/// the platform UI thread; libmpv calls are made directly (the client API is
/// thread-safe). After [`dispose`](PlayerBackend::dispose) every method is a no-op.
pub trait PlayerBackend: Send + Sync {
    /// Creates the native surface on `host`, starts libmpv and loads the overlay page.
    fn create(
        host: NativeHostHandle,
        cfg: PlayerInitConfig,
        on_event: PlayerEventCallback,
    ) -> Result<Self, PlayerError>
    where
        Self: Sized;

    /// Tears everything down with bounded waits (never hangs). Idempotent.
    fn dispose(&self);

    /// Pushes `window.playerControls(...)` state (buffered until `controlsReady`).
    fn update_controls_json(&self, controls_json: &str);
    /// Overrides the tracks sent in `window.playerUpdate` (media-server transcoding lists
    /// replace libmpv's tracks; `None` restores libmpv's own lists).
    fn set_track_overrides(
        &self,
        _audio_tracks: Option<Vec<MpvTrack>>,
        _subtitle_tracks: Option<Vec<MpvTrack>>,
    ) {
    }
    /// Moves keyboard focus into the overlay (`#playerRoot`).
    fn request_focus(&self);
    /// Re-lays out the native surface; `width`/`height` are the host client size in physical
    /// pixels when known (0 means "read it from the host").
    fn layout_subviews(&self, width: u32, height: u32);
    /// Moves the native surface to another host (Picture-in-Picture window).
    fn reparent_surface(&self, new_host: NativeHostHandle) -> Result<(), PlayerError>;

    fn set_paused(&self, paused: bool);
    fn seek_to(&self, position_ms: i64);
    fn seek_by(&self, offset_ms: i64);
    fn set_speed(&self, speed: f32);
    /// `level` is 0.0..=2.0 (200 %).
    fn set_volume(&self, level: f32);
    /// `delta` is in percent points (e.g. `10.0`).
    fn adjust_volume(&self, delta: f32);
    fn set_resize_mode(&self, mode: ResizeMode);
    /// Selects an audio track by libmpv id; negative disables audio.
    fn select_audio_track(&self, track_id: i32);
    fn set_audio_languages(&self, languages_csv: &str);
    /// Selects a subtitle track by libmpv id; negative disables subtitles.
    fn select_subtitle_track(&self, track_id: i32);
    fn add_subtitle_url(&self, url: &str);
    /// Loads `url` into a player opened without a source (a P2P route resolved after the
    /// player opened), starting at `start_ms`, or else at `start_fraction` of the duration.
    fn load_source(&self, url: &str, start_ms: i64, start_fraction: Option<f32>);
    /// Removes external subtitles, then selects `select_track_id` (or disables subtitles).
    fn clear_external_subtitles(&self, select_track_id: Option<i32>);
    fn set_subtitle_visible(&self, visible: bool);
    fn set_subtitle_delay_ms(&self, delay_ms: i32);
    fn apply_subtitle_style(&self, style: &SubtitleStyle);
    fn set_subtitle_appearance(&self, appearance: &SubtitleAppearance);
    /// Reads any libmpv property as a string (empty properties return `None`).
    fn string_property(&self, name: &str) -> Option<String>;
    fn snapshot(&self) -> PlayerPlaybackSnapshot;
    /// System now-playing metadata (macOS Control Center, Linux MPRIS); no-op elsewhere.
    fn set_now_playing_metadata(&self, title: &str, subtitle: &str, artwork_url: &str);

    /// Tells the overlay an interactive resize started (`window.nuvioNativeViewportChanged`).
    fn notify_resize_started(&self) {}
    /// Tells the overlay an interactive resize ended (`window.nuvioNativeResizeEnded`).
    fn notify_resize_ended(&self) {}
    /// Runs a script in the overlay WebView (controller-driven player actions).
    fn execute_overlay_script(&self, _script: &str) {}
    /// Whether the player has been disposed.
    fn is_disposed(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_handle_reports_null() {
        assert!(NativeHostHandle::from_raw(0).is_null());
        assert_eq!(NativeHostHandle::from_raw(42).raw(), 42);
    }
}
