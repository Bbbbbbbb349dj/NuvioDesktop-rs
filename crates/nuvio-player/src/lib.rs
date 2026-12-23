//! Embedded libmpv player for NuvioDesktop-rs.
//!
//! The player follows NuvioDesktop's proven model (`windows/player_bridge.cpp`,
//! `NativePlayerBridge.kt`, `NativePlayerController.kt` at `upstream/Dev` @ `3bc13a527`):
//! a native surface exists only during playback, libmpv renders into it (Win32
//! `wid` or the GTK render API), and a transparent WebView loads the unmodified
//! `player-ui/controls.html` on top.
//!
//! This crate has no dependency on `tauri`, `wry` or `tao`; the shell passes raw window
//! handles in and receives [`nuvio_core::PlayerEvent`]s through a callback.

pub mod audiosync;
pub mod autosync;
pub mod backend;
pub mod chapters;
pub mod content_end;
pub mod controls;
pub mod languages;
pub mod macos_config;
pub mod mpv_errors;
pub mod mpv_ffi;
pub mod mpv_session;
pub mod next_episode;
pub mod player_http;
pub mod skip_intro;
pub mod skip_sources;
pub mod subtitle_cues;
pub mod subtitle_matching;
pub mod subtitle_selection;
pub mod track_selection;
pub mod tracks;
pub mod web_message;

#[cfg(all(feature = "native-host", windows))]
mod win32_host;
#[cfg(all(feature = "native-host", windows))]
mod win32_util;
#[cfg(all(feature = "native-host", windows))]
mod win32_warmup;

#[cfg(all(feature = "native-host", target_os = "linux"))]
mod linux_host;
#[cfg(all(feature = "native-host", target_os = "linux"))]
mod linux_render;
#[cfg(all(feature = "native-host", target_os = "macos"))]
mod macos_host;

#[cfg(all(
    feature = "native-host",
    not(any(windows, target_os = "linux", target_os = "macos"))
))]
mod unsupported_host;

pub use backend::{NativeHostHandle, PlayerBackend, PlayerEventCallback};
pub use player_http::PlayerUiServer;

/// The native player implementation for the current platform.
#[cfg(all(feature = "native-host", windows))]
pub type NativePlayer = win32_host::Win32Player;
/// The native player implementation for the current platform.
#[cfg(all(feature = "native-host", target_os = "linux"))]
pub type NativePlayer = linux_host::LinuxPlayer;
/// The native player implementation for the current platform.
#[cfg(all(feature = "native-host", target_os = "macos"))]
pub type NativePlayer = macos_host::MacPlayer;
/// Stub for platforms without a native player backend.
#[cfg(all(
    feature = "native-host",
    not(any(windows, target_os = "linux", target_os = "macos"))
))]
pub type NativePlayer = unsupported_host::UnsupportedPlayer;

/// Without a native host the session is all there is: the client shows its picture and controls.
#[cfg(not(feature = "native-host"))]
pub type NativePlayer = mpv_session::MpvSession;

/// Starts warming up the overlay WebView engine so the first player open is fast.
/// Blocks for at most ~5 s and returns whether the warmup page reported ready.
#[cfg(feature = "native-host")]
pub fn warmup_overlay_webview(controls_page_url: &str) -> bool {
    #[cfg(windows)]
    {
        win32_warmup::start(controls_page_url)
    }
    #[cfg(not(windows))]
    {
        let _ = controls_page_url;
        false
    }
}

/// Stops the warmup WebView started by [`warmup_overlay_webview`] (bounded).
#[cfg(feature = "native-host")]
pub fn shutdown_overlay_warmup() {
    #[cfg(windows)]
    win32_warmup::stop();
}
