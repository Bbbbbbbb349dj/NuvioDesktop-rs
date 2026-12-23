//! Tauri IPC commands exposed to the Svelte UI.

use std::path::PathBuf;

use nuvio_core::paths::HostOs;
use nuvio_core::{ResizeMode, SubtitleAppearance, SubtitleStyle};
use nuvio_player::PlayerBackend;
use nuvio_player::mpv_ffi;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::natives::LocatedFile;
use crate::player_host::{PlayerHost, PlayerOpenRequest, PlayerOpenResponse};

async fn blocking<T: Send + 'static>(
    app: AppHandle,
    job: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || job(&app))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn player_open(
    app: AppHandle,
    mut request: PlayerOpenRequest,
    session: crate::auth::ActiveApi,
) -> Result<PlayerOpenResponse, String> {
    if let Some(progress) = request.progress.as_mut() {
        progress.profile_id = session.profile();
        // `trackersPrepared`: the player surface waits for the answer to "start a rewatch?". Only the
        // opened title is asked about, not the episodes the player moves on to.
        let media = crate::mdblist_tracking::playback_reference(progress);
        let percent = f64::from(request.start_progress_fraction.unwrap_or(0.0)) * 100.0;
        crate::simkl_tracking::prepare_playback(&app, &session.shared(), &media, percent).await;
    }
    blocking(app, move |app| app.state::<PlayerHost>().open(app, request)).await
}

#[tauri::command]
pub async fn player_close(app: AppHandle) -> Result<bool, String> {
    blocking(app, |app| {
        crate::p2p::stop_active_stream(app);
        Ok(app.state::<PlayerHost>().close(app, "closed-by-ui"))
    })
    .await
}

/// Direct player commands (all non-blocking except `snapshot`/`getProperty` reads).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    SetPaused { paused: bool },
    SeekTo { position_ms: i64 },
    SeekBy { offset_ms: i64 },
    SetSpeed { speed: f32 },
    SetVolume { level: f32 },
    AdjustVolume { delta: f32 },
    SetResizeMode { mode: ResizeMode },
    SelectAudioTrack { track_id: i32 },
    SetAudioLanguages { languages: String },
    SelectSubtitleTrack { track_id: i32 },
    AddSubtitleUrl { url: String },
    ClearExternalSubtitles { select_track_id: Option<i32> },
    SetSubtitleVisible { visible: bool },
    SetSubtitleDelayMs { delay_ms: i32 },
    ApplySubtitleStyle { style: SubtitleStyle },
    SetSubtitleAppearance { appearance: SubtitleAppearance },
    RequestFocus,
    Snapshot,
    GetProperty { name: String },
}

#[tauri::command]
pub async fn player_command(app: AppHandle, command: PlayerCommand) -> Result<Value, String> {
    blocking(app, move |app| {
        let player = app.state::<PlayerHost>().current().ok_or("no active player")?;
        let result = match command {
            PlayerCommand::SetPaused { paused } => {
                player.set_paused(paused);
                Value::Null
            }
            PlayerCommand::SeekTo { position_ms } => {
                let from_ms = player.snapshot().position_ms;
                app.state::<PlayerHost>()
                    .record_manual_skip_seek(from_ms, position_ms);
                player.seek_to(position_ms);
                crate::player_host::schedule_progress_sync_after_seek(app, &app.state::<PlayerHost>());
                Value::Null
            }
            PlayerCommand::SeekBy { offset_ms } => {
                let snapshot = player.snapshot();
                app.state::<PlayerHost>()
                    .seek_by_with_pending(&snapshot, offset_ms);
                player.seek_by(offset_ms);
                crate::player_host::schedule_progress_sync_after_seek(app, &app.state::<PlayerHost>());
                Value::Null
            }
            PlayerCommand::SetSpeed { speed } => {
                player.set_speed(speed);
                Value::Null
            }
            // Volume goes through the host so it is remembered (`adjustVolumeBy` →
            // `adjustFallbackVolume`, `NativePlayerController.kt:752-770`) and the HUD follows.
            PlayerCommand::SetVolume { level } => {
                app.state::<PlayerHost>()
                    .set_volume_from_command(app, &player, f64::from(level));
                Value::Null
            }
            PlayerCommand::AdjustVolume { delta } => {
                app.state::<PlayerHost>()
                    .adjust_volume_level(app, &player, f64::from(delta) / 100.0);
                Value::Null
            }
            PlayerCommand::SetResizeMode { mode } => {
                // `supportedOnCurrentPlatform()` on desktop: Fill becomes Zoom.
                player.set_resize_mode(mode.supported_on_desktop());
                Value::Null
            }
            PlayerCommand::SelectAudioTrack { track_id } => {
                player.select_audio_track(track_id);
                Value::Null
            }
            PlayerCommand::SetAudioLanguages { languages } => {
                player.set_audio_languages(&languages);
                Value::Null
            }
            PlayerCommand::SelectSubtitleTrack { track_id } => {
                player.select_subtitle_track(track_id);
                Value::Null
            }
            PlayerCommand::AddSubtitleUrl { url } => {
                player.add_subtitle_url(&url);
                Value::Null
            }
            PlayerCommand::ClearExternalSubtitles { select_track_id } => {
                player.clear_external_subtitles(select_track_id);
                Value::Null
            }
            PlayerCommand::SetSubtitleVisible { visible } => {
                player.set_subtitle_visible(visible);
                Value::Null
            }
            PlayerCommand::SetSubtitleDelayMs { delay_ms } => {
                player.set_subtitle_delay_ms(delay_ms);
                Value::Null
            }
            PlayerCommand::ApplySubtitleStyle { style } => {
                player.apply_subtitle_style(&style);
                Value::Null
            }
            PlayerCommand::SetSubtitleAppearance { appearance } => {
                player.set_subtitle_appearance(&appearance);
                Value::Null
            }
            PlayerCommand::RequestFocus => {
                player.request_focus();
                Value::Null
            }
            PlayerCommand::Snapshot => {
                serde_json::to_value(player.snapshot()).map_err(|error| error.to_string())?
            }
            PlayerCommand::GetProperty { name } => {
                player.string_property(&name).map_or(Value::Null, Value::String)
            }
        };
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn player_push_controls(app: AppHandle, controls: Value) -> Result<(), String> {
    blocking(app, move |app| app.state::<PlayerHost>().merge_controls(controls)).await
}

#[tauri::command]
pub fn player_toggle_fullscreen(app: AppHandle) -> Result<(), String> {
    app.state::<PlayerHost>().toggle_fullscreen(&app, false);
    Ok(())
}

/// `isDesktopAppFullscreen` as `FullscreenActionButton` reads it when composed: the current
/// state, not only the changes `EVENT_STATE` reports after the button mounts.
#[tauri::command]
pub fn player_fullscreen_get(app: AppHandle) -> bool {
    app.state::<PlayerHost>().app_fullscreen(&app)
}

#[tauri::command]
pub fn player_toggle_pip(app: AppHandle) -> Result<(), String> {
    app.state::<PlayerHost>().toggle_pip(&app);
    Ok(())
}

#[tauri::command]
pub fn player_exit_pip(app: AppHandle) -> Result<(), String> {
    app.state::<PlayerHost>().exit_pip(&app);
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeLibraryStatus {
    pub file_name: String,
    pub located: Option<LocatedFile>,
    pub loaded: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub platform: &'static str,
    pub arch: &'static str,
    pub app_version: String,
    pub libmpv: NativeLibraryStatus,
    pub nuvio_engine: NativeLibraryStatus,
    pub player_ui_dir: Option<String>,
    pub player_ui_upstream_sha: Option<String>,
    pub controls_url: Option<String>,
    pub app_data_dir: Option<String>,
    pub player_webview_data_dir: Option<String>,
    pub player_active: bool,
    pub fullscreen: bool,
    pub display_sleep_inhibited: bool,
}

#[tauri::command]
pub async fn player_diagnostics(app: AppHandle) -> Result<Diagnostics, String> {
    blocking(app, |app| {
        let host = app.state::<PlayerHost>();
        // Loading libmpv here also validates it; failures are reported, not raised.
        let load = host.ensure_libmpv();
        let libmpv = NativeLibraryStatus {
            file_name: mpv_ffi::library_file_names()[0].to_string(),
            located: mpv_ffi::global_api()
                .map(|api| LocatedFile {
                    path: api.path().display().to_string(),
                    source: "loaded",
                })
                .or_else(|| host.locator.locate_libmpv()),
            loaded: load.is_ok(),
            detail: Some(match &load {
                Ok(api) => {
                    let (major, minor) = api.client_api_version();
                    format!("client API {major}.{minor}")
                }
                Err(error) => error.clone(),
            }),
        };
        let nuvio_engine = NativeLibraryStatus {
            file_name: crate::natives::engine_file_name().to_string(),
            located: host.locator.locate_engine(),
            loaded: false,
            detail: Some("File discovery only; the P2P engine is loaded on demand".into()),
        };
        let _ = host.ensure_server();
        Ok(Diagnostics {
            platform: HostOs::current().as_str(),
            arch: std::env::consts::ARCH,
            app_version: app.package_info().version.to_string(),
            libmpv,
            nuvio_engine,
            player_ui_dir: host
                .locator
                .player_ui_dir
                .as_ref()
                .map(|dir| dir.display().to_string()),
            player_ui_upstream_sha: host.locator.player_ui_upstream_sha(),
            controls_url: host.controls_url(),
            app_data_dir: crate::app_data_dir(app).map(|dir| dir.display().to_string()),
            player_webview_data_dir: if cfg!(windows) {
                crate::local_data_subdir(app, "WebView2").map(|dir| dir.display().to_string())
            } else {
                None // GTK's HUD uses an ephemeral WebKit context.
            },
            player_active: host.is_active(),
            fullscreen: host.is_fullscreen(),
            display_sleep_inhibited: nuvio_platform::is_display_sleep_inhibited(),
        })
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub platform: &'static str,
    pub arch: &'static str,
    pub app_data_dir: Option<PathBuf>,
}

#[tauri::command]
pub fn get_platform_info(app: AppHandle) -> PlatformInfo {
    PlatformInfo {
        platform: nuvio_platform::platform_name(),
        arch: std::env::consts::ARCH,
        app_data_dir: crate::app_data_dir(&app),
    }
}

/// Reads `AppleActionOnDoubleClick` like MacosTitleBarDoubleClick.kt (500 ms timeout,
/// fallback Maximize for unrecognised values).
#[tauri::command]
pub fn macos_title_bar_double_click_action() -> i32 {
    static ACTION: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *ACTION.get_or_init(read_macos_title_bar_double_click_action)
}

fn read_macos_title_bar_double_click_action() -> i32 {
    #[cfg(target_os = "macos")]
    {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let Ok(mut child) = Command::new("defaults")
            .args(["read", "-g", "AppleActionOnDoubleClick"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return 1;
        };
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        return 1;
                    }
                    let mut output = String::new();
                    if let Some(mut stdout) = child.stdout.take() {
                        let _ = stdout.read_to_string(&mut output);
                    }
                    return match output.trim().to_ascii_lowercase().as_str() {
                        "minimize" => 2,
                        "none" => 3,
                        _ => 1,
                    };
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return 1;
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_commands_deserialize_from_ui_payloads() {
        let seek: PlayerCommand = serde_json::from_str(r#"{"type":"seekBy","offsetMs":-10000}"#).unwrap();
        assert!(matches!(seek, PlayerCommand::SeekBy { offset_ms: -10_000 }));
        let mode: PlayerCommand = serde_json::from_str(r#"{"type":"setResizeMode","mode":"zoom"}"#).unwrap();
        assert!(matches!(
            mode,
            PlayerCommand::SetResizeMode {
                mode: ResizeMode::Zoom
            }
        ));
        let clear: PlayerCommand =
            serde_json::from_str(r#"{"type":"clearExternalSubtitles","selectTrackId":null}"#).unwrap();
        assert!(matches!(
            clear,
            PlayerCommand::ClearExternalSubtitles {
                select_track_id: None
            }
        ));
        let snapshot: PlayerCommand = serde_json::from_str(r#"{"type":"snapshot"}"#).unwrap();
        assert!(matches!(snapshot, PlayerCommand::Snapshot));
    }
}
