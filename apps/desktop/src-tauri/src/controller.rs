//! `DesktopControllerInput` shell bridge: forwards normalized controller events to the WebView.

use std::sync::Mutex;

use nuvio_platform::{
    ControllerDirection, ControllerEvent, ControllerInputHandle, ControllerMessage, XboxButton,
    start_controller_input,
};
use nuvio_player::PlayerBackend;
use tauri::{AppHandle, Emitter, Manager};

use crate::controller_sound::{ControllerSoundShell, SoundKind};
use crate::player_host::{PlayerHost, schedule_progress_sync_after_seek};

pub const EVENT_CONTROLLER: &str = "controller-event";
pub const EVENT_CONTROLLER_CONNECTED: &str = "controller-connected";
/// `PLAYER_VOLUME_STEP` (`PlayerScreenRuntimeUi.kt:1382`): 0.05 of the 0..1 volume range,
/// which maps to 5 points of libmpv's 0..100 volume property.
const PLAYER_VOLUME_STEP_POINTS: f32 = 5.0;
const PLAYER_SEEK_STEP_MS: i64 = 10_000;

#[derive(Default)]
pub struct ControllerShell {
    input: Mutex<Option<ControllerInputHandle>>,
}

impl ControllerShell {
    pub fn start(&self, app: &AppHandle) {
        let app = app.clone();
        let handle = start_controller_input(move |message| {
            handle_controller_message(&app, message);
        });
        *self.input.lock().unwrap_or_else(|error| error.into_inner()) = Some(handle);
    }

    pub fn shutdown(&self) {
        if let Some(mut handle) = self
            .input
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            handle.stop();
        }
    }
}

/// Routes one input message: to the native player while it is active, otherwise to the WebView.
pub(crate) fn handle_controller_message(app: &AppHandle, message: ControllerMessage) {
    match message {
        ControllerMessage::Event(event) => {
            // While the native player is on screen, keyboard/gamepad drive playback instead
            // of the hidden app shell (`PlayerScreenContent.kt:98-133`).
            if app.state::<PlayerHost>().is_active() {
                route_player_controller_event(app, &event);
                return;
            }
            let _ = app.emit(EVENT_CONTROLLER, event);
        }
        ControllerMessage::Connected(count) => {
            let _ = app.emit(EVENT_CONTROLLER_CONNECTED, serde_json::json!({ "count": count }));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayerControllerAction {
    SeekBack,
    SeekForward,
    VolumeUp,
    VolumeDown,
    TogglePlayback,
    Back,
    Audio,
    Subtitles,
    Episodes,
    Sources,
}

/// `PlayerScreenContent.kt:104-128`: gamepad events the player consumes.
fn player_controller_action(event: &ControllerEvent) -> Option<PlayerControllerAction> {
    match event {
        ControllerEvent::Navigate { direction, .. } => match direction {
            ControllerDirection::Left => Some(PlayerControllerAction::SeekBack),
            ControllerDirection::Right => Some(PlayerControllerAction::SeekForward),
            ControllerDirection::Up => Some(PlayerControllerAction::VolumeUp),
            ControllerDirection::Down => Some(PlayerControllerAction::VolumeDown),
        },
        ControllerEvent::ButtonPressed { button } => match button {
            XboxButton::A => Some(PlayerControllerAction::TogglePlayback),
            XboxButton::B => Some(PlayerControllerAction::Back),
            XboxButton::X => Some(PlayerControllerAction::Audio),
            XboxButton::Y => Some(PlayerControllerAction::Subtitles),
            XboxButton::LB | XboxButton::LT => Some(PlayerControllerAction::SeekBack),
            XboxButton::RB | XboxButton::RT => Some(PlayerControllerAction::SeekForward),
            XboxButton::Menu => Some(PlayerControllerAction::Episodes),
            XboxButton::View => Some(PlayerControllerAction::Sources),
            _ => None,
        },
        ControllerEvent::ButtonReleased { .. } | ControllerEvent::AnalogScroll { .. } => None,
    }
}

/// Clicks the overlay's HUD command button (`data-command`), which opens the same modal/sheet
/// unconditionally like the upstream `PlayerControllerBridge` actions.
fn overlay_command_script(command: &str) -> String {
    format!("document.querySelector('[data-command=\"{command}\"]')?.click();")
}

fn route_player_controller_event(app: &AppHandle, event: &ControllerEvent) {
    let Some(action) = player_controller_action(event) else {
        return;
    };
    let host = app.state::<PlayerHost>();
    let Some(player) = host.current() else {
        return;
    };
    match action {
        PlayerControllerAction::SeekBack => {
            seek_player(app, &host, &player, -PLAYER_SEEK_STEP_MS);
            app.state::<ControllerSoundShell>().play(SoundKind::Navigate);
        }
        PlayerControllerAction::SeekForward => {
            seek_player(app, &host, &player, PLAYER_SEEK_STEP_MS);
            app.state::<ControllerSoundShell>().play(SoundKind::Navigate);
        }
        PlayerControllerAction::VolumeUp => {
            host.adjust_volume_level(app, &player, f64::from(PLAYER_VOLUME_STEP_POINTS) / 100.0);
            app.state::<ControllerSoundShell>().play(SoundKind::Navigate);
        }
        PlayerControllerAction::VolumeDown => {
            host.adjust_volume_level(app, &player, -f64::from(PLAYER_VOLUME_STEP_POINTS) / 100.0);
            app.state::<ControllerSoundShell>().play(SoundKind::Navigate);
        }
        PlayerControllerAction::TogglePlayback => {
            let paused = player.snapshot().paused;
            player.set_paused(!paused);
        }
        PlayerControllerAction::Back => {
            host.close(app, "back");
        }
        PlayerControllerAction::Audio => host.execute_overlay_script(&overlay_command_script("audio")),
        PlayerControllerAction::Subtitles => {
            host.execute_overlay_script(&overlay_command_script("subtitles"))
        }
        PlayerControllerAction::Episodes => host.execute_overlay_script(&overlay_command_script("episodes")),
        PlayerControllerAction::Sources => host.execute_overlay_script(&overlay_command_script("sources")),
    }
}

fn seek_player(app: &AppHandle, host: &PlayerHost, player: &nuvio_player::NativePlayer, offset_ms: i64) {
    let snapshot = player.snapshot();
    host.seek_by_with_pending(&snapshot, offset_ms);
    player.seek_by(offset_ms);
    schedule_progress_sync_after_seek(app, host);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_controller_mapping_matches_player_screen_content() {
        let button = |button| ControllerEvent::ButtonPressed { button };
        let navigate = |direction| ControllerEvent::Navigate {
            direction,
            is_repeat: false,
        };
        assert_eq!(
            player_controller_action(&navigate(ControllerDirection::Left)),
            Some(PlayerControllerAction::SeekBack)
        );
        assert_eq!(
            player_controller_action(&navigate(ControllerDirection::Right)),
            Some(PlayerControllerAction::SeekForward)
        );
        assert_eq!(
            player_controller_action(&navigate(ControllerDirection::Up)),
            Some(PlayerControllerAction::VolumeUp)
        );
        assert_eq!(
            player_controller_action(&navigate(ControllerDirection::Down)),
            Some(PlayerControllerAction::VolumeDown)
        );
        assert_eq!(
            player_controller_action(&button(XboxButton::A)),
            Some(PlayerControllerAction::TogglePlayback)
        );
        assert_eq!(
            player_controller_action(&button(XboxButton::B)),
            Some(PlayerControllerAction::Back)
        );
        assert_eq!(
            player_controller_action(&button(XboxButton::X)),
            Some(PlayerControllerAction::Audio)
        );
        assert_eq!(
            player_controller_action(&button(XboxButton::Y)),
            Some(PlayerControllerAction::Subtitles)
        );
        for seek_back in [XboxButton::LB, XboxButton::LT] {
            assert_eq!(
                player_controller_action(&button(seek_back)),
                Some(PlayerControllerAction::SeekBack)
            );
        }
        for seek_forward in [XboxButton::RB, XboxButton::RT] {
            assert_eq!(
                player_controller_action(&button(seek_forward)),
                Some(PlayerControllerAction::SeekForward)
            );
        }
        assert_eq!(
            player_controller_action(&button(XboxButton::Menu)),
            Some(PlayerControllerAction::Episodes)
        );
        assert_eq!(
            player_controller_action(&button(XboxButton::View)),
            Some(PlayerControllerAction::Sources)
        );
        assert_eq!(player_controller_action(&button(XboxButton::DPadUp)), None);
        assert_eq!(
            player_controller_action(&ControllerEvent::ButtonReleased {
                button: XboxButton::A
            }),
            None
        );
    }

    #[test]
    fn overlay_scripts_click_controls_js_command_buttons() {
        assert!(overlay_command_script("audio").contains("[data-command=\"audio\"]"));
        assert!(overlay_command_script("subtitles").contains("[data-command=\"subtitles\"]"));
        assert!(overlay_command_script("episodes").contains("[data-command=\"episodes\"]"));
        assert!(overlay_command_script("sources").contains("[data-command=\"sources\"]"));
    }
}

#[tauri::command]
pub fn controller_input_get(api: tauri::State<'_, crate::auth::ActiveApi>) -> Result<bool, String> {
    Ok(api
        .get_setting("controller_input_enabled")
        .ok()
        .flatten()
        .map(|value| value != "false")
        .unwrap_or(true))
}

#[tauri::command]
pub fn controller_input_set(
    api: tauri::State<'_, crate::auth::ActiveApi>,
    enabled: bool,
) -> Result<bool, String> {
    api.set_setting("controller_input_enabled", &enabled.to_string())
        .map_err(|error| error.to_string())?;
    nuvio_platform::set_controller_input_enabled(enabled);
    Ok(enabled)
}
