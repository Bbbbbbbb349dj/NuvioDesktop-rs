//! Episode release notifications (`EpisodeReleaseNotificationsRepository.kt`). The desktop
//! platform has no system notifications (`EpisodeReleaseNotificationPlatform.desktop.kt`:
//! authorization false, scheduling no-op), so the state keeps the synced preference and reports
//! the permission warning without scheduling anything.

use serde::Serialize;

use crate::api::ApiState;
use crate::auth::ActiveApi;

const SETTING_KEY: &str = "episode_release_alerts_enabled";
const PERMISSION_DISABLED: &str = "settings_notifications_permission_disabled";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeReleaseNotificationsUiState {
    pub is_enabled: bool,
    pub is_loading: bool,
    pub permission_granted: bool,
    pub error_message: Option<String>,
}

fn stored_enabled(api: &ApiState) -> bool {
    api.get_setting(SETTING_KEY)
        .ok()
        .flatten()
        .is_some_and(|value| value.trim() == "true")
}

/// The active profile's stored (synced) episode release alerts preference
/// (`EpisodeReleaseNotificationsUiState.isEnabled`).
pub(crate) fn alerts_enabled(api: &ApiState) -> bool {
    stored_enabled(api)
}

fn persist(api: &ApiState, enabled: bool) -> Result<(), String> {
    api.set_setting(SETTING_KEY, if enabled { "true" } else { "false" })
        .map_err(|error| error.to_string())
}

fn state(api: &ApiState) -> EpisodeReleaseNotificationsUiState {
    let enabled = stored_enabled(api);
    EpisodeReleaseNotificationsUiState {
        is_enabled: enabled,
        is_loading: false,
        permission_granted: false,
        error_message: enabled.then(|| PERMISSION_DISABLED.to_string()),
    }
}

pub(crate) fn clear_local_state(api: &ApiState) {
    for profile in 1..=nuvio_sync::MAX_PROFILES {
        let _ = api.store_remove(&nuvio_storage::profile_setting_key(SETTING_KEY, profile));
    }
}

pub(crate) fn remove_profile(api: &ApiState, profile: i32) {
    let _ = api.store_remove(&nuvio_storage::profile_setting_key(SETTING_KEY, profile));
}

/// `EpisodeReleaseNotificationsRepository.ensureLoaded` + `uiState`.
#[tauri::command]
pub fn episode_release_notifications_get(api: ActiveApi) -> EpisodeReleaseNotificationsUiState {
    state(&api)
}

/// `setEnabled`: desktop `requestAuthorization()` is false, so enabling stays off with warning.
#[tauri::command]
pub fn episode_release_notifications_set(
    api: ActiveApi,
    enabled: bool,
) -> EpisodeReleaseNotificationsUiState {
    if enabled {
        let _ = persist(&api, false);
        let mut result = state(&api);
        result.error_message = Some(PERMISSION_DISABLED.to_string());
        result
    } else {
        let _ = persist(&api, false);
        state(&api)
    }
}

/// `refreshAsync`: desktop clears scheduled notifications (no-op) and re-reads authorization.
#[tauri::command]
pub fn episode_release_notifications_refresh(api: ActiveApi) -> EpisodeReleaseNotificationsUiState {
    state(&api)
}
