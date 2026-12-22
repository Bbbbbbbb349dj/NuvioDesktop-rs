//! Profile commands (`ProfileRepository`, `AvatarRepository`) on top of the account session.
//! Switching a profile repoints the data commands of the active session at it.

use crate::auth::Shell;
use crate::cloud::CloudSync;
use nuvio_sync::{
    Avatar, PinVerifyResult, ProfileCreateResponse, ProfileDraft, ProfileLockState, ProfileState,
};
use tauri::{AppHandle, Manager, State};

fn error(error: nuvio_sync::AuthError) -> String {
    error.to_string()
}

/// `AuthRepository.signOutIfSessionInvalid`: end a session the backend no longer accepts (a
/// rejected refresh or a deleted account) before reporting the profile failure, so the UI can
/// distinguish a lost session from a retryable profile error instead of retrying forever with the
/// same user; a 401 after a successful refresh is retryable.
async fn profile_error(app: &AppHandle, error: nuvio_sync::AuthError) -> String {
    crate::auth::sign_out_if_session_invalid(app, &error).await;
    error.to_string()
}

impl Shell {
    /// Keeps the addon profile in step with the active profile's "Use Primary Addons".
    fn follow(&self, state: &ProfileState) {
        if let Some(api) = self.active() {
            let profile = api.profile();
            let addons = state.addon_profile(profile);
            if api.addon_profile() != addons {
                api.set_profile(profile, addons);
            }
        }
    }
}

/// The cached profiles. The data commands follow the last active profile, so the gate shows
/// that profile's theme before one is picked (`ThemeSettingsRepository.onProfileChanged`).
#[tauri::command]
pub async fn profiles_state(app: AppHandle, shell: State<'_, Shell>) -> Result<ProfileState, String> {
    let state = match shell.accounts()?.profile_state().await {
        Ok(state) => state,
        Err(error) => return Err(profile_error(&app, error).await),
    };
    if let Some(api) = shell.active() {
        let active = state.active_profile_index;
        if api.profile() != active {
            api.set_profile(active, state.addon_profile(active));
            crate::trakt::on_profile_changed(&app, &api);
            crate::usenet::on_profile_changed(&api);
        }
    }
    shell.follow(&state);
    crate::audiosync::sync_shell_from_api(&app);
    Ok(state)
}

#[tauri::command]
pub async fn profiles_pull(app: AppHandle, shell: State<'_, Shell>) -> Result<ProfileState, String> {
    let state = match shell.accounts()?.pull_profiles().await {
        Ok(state) => state,
        Err(error) => return Err(profile_error(&app, error).await),
    };
    shell.follow(&state);
    crate::audiosync::sync_shell_from_api(&app);
    Ok(state)
}

/// `selectProfile`: repoints the data commands, then starts the profile's cloud pull
/// (`SyncManager.pullAllForProfile`) and routes later local changes to the cloud pushes.
#[tauri::command]
pub async fn profiles_switch(
    app: AppHandle,
    shell: State<'_, Shell>,
    index: i32,
) -> Result<ProfileState, String> {
    let (state, active) = match shell.accounts()?.switch_profile(index).await {
        Ok(result) => result,
        Err(error) => return Err(profile_error(&app, error).await),
    };
    let api = shell.active().ok_or("No active account")?;
    api.set_profile(active, state.addon_profile(active));
    // `TrackingProviderRegistry.onProfileChanged()` (`ProfileRepository.kt:198`): the Trakt
    // device-code sign-in of the previous profile stops.
    crate::trakt::on_profile_changed(&app, &api);
    crate::audiosync::sync_shell_from_api(&app);
    crate::servers::on_profile_changed(&api);
    // `ProfileRepository.kt:212`: `UsenetRepository.onProfileChanged()`.
    crate::usenet::on_profile_changed(&api);
    // `ProfileRepository.selectProfile` → `DownloadsRepository.onProfileChanged`.
    crate::downloads::on_profile_changed(&app, &crate::auth::ActiveApi::from_shared(api.clone()));
    let notifier_app = app.clone();
    api.set_notifier(Some(std::sync::Arc::new(move |change| {
        if change == crate::api::Change::ProfileSettings {
            notifier_app
                .state::<crate::player_host::PlayerHost>()
                .sync_chapter_title_from_settings(&notifier_app);
        }
        if change == crate::api::Change::Addons {
            // `AddonRepository.uiState` -> `retryMetadataResolutionWhenAddonMetaProvidersReady`.
            crate::watch_progress::on_addons_changed(&notifier_app);
        }
        notifier_app.state::<CloudSync>().changed(&notifier_app, change);
    })));
    app.state::<CloudSync>().pull_profile(&app);
    Ok(state)
}

#[tauri::command]
pub async fn profiles_remember_last(shell: State<'_, Shell>, enabled: bool) -> Result<ProfileState, String> {
    shell
        .accounts()?
        .set_remember_last_profile(enabled)
        .await
        .map_err(error)
}

#[tauri::command]
pub async fn profiles_save(shell: State<'_, Shell>, draft: ProfileDraft) -> Result<ProfileState, String> {
    let state = shell.accounts()?.save_profile(draft).await.map_err(error)?;
    shell.follow(&state);
    Ok(state)
}

#[tauri::command]
pub async fn profiles_create(
    shell: State<'_, Shell>,
    draft: ProfileDraft,
) -> Result<ProfileCreateResponse, String> {
    let response = shell
        .accounts()?
        .create_profile_result(draft)
        .await
        .map_err(error)?;
    if let Some(state) = &response.state {
        shell.follow(state);
    }
    Ok(response)
}

#[tauri::command]
pub async fn profiles_delete(
    app: AppHandle,
    shell: State<'_, Shell>,
    index: i32,
) -> Result<ProfileState, String> {
    let state = shell.accounts()?.delete_profile(index).await.map_err(error)?;
    // Deleting the active profile moves to the first remaining one, as upstream does.
    if let Some(api) = shell.active()
        && api.profile() == index
    {
        let active = state.active_profile_index;
        api.set_profile(active, state.addon_profile(active));
        crate::trakt::on_profile_changed(&app, &api);
    }
    shell.follow(&state);
    crate::audiosync::sync_shell_from_api(&app);
    if let Some(api) = shell.active() {
        crate::servers::remove_profile(&api, index);
        // `ProfileRepository.kt:348`: the deleted profile's sources and credentials leave this device.
        crate::usenet::remove_profile(&api, index);
        crate::shuffle::remove_profile(&api, index);
        crate::calendar::remove_profile(&api, index);
        crate::notifications::remove_profile(&api, index);
    }
    Ok(state)
}

#[tauri::command]
pub async fn profiles_verify_pin(
    shell: State<'_, Shell>,
    index: i32,
    pin: String,
) -> Result<PinVerifyResult, String> {
    shell.accounts()?.verify_pin(index, &pin).await.map_err(error)
}

#[tauri::command]
pub async fn profiles_set_pin(
    shell: State<'_, Shell>,
    index: i32,
    pin: String,
    current: Option<String>,
) -> Result<PinVerifyResult, String> {
    shell
        .accounts()?
        .set_pin(index, &pin, current.as_deref())
        .await
        .map_err(error)
}

#[tauri::command]
pub async fn profiles_clear_pin(
    shell: State<'_, Shell>,
    index: i32,
    current: Option<String>,
) -> Result<PinVerifyResult, String> {
    shell
        .accounts()?
        .clear_pin(index, current.as_deref())
        .await
        .map_err(error)
}

#[tauri::command]
pub async fn profiles_clear_pin_with_password(
    shell: State<'_, Shell>,
    index: i32,
    password: String,
) -> Result<ProfileState, String> {
    shell
        .accounts()?
        .clear_pin_with_password(index, &password)
        .await
        .map_err(error)
}

#[tauri::command]
pub async fn profiles_locks(shell: State<'_, Shell>) -> Result<Vec<ProfileLockState>, String> {
    Ok(shell.accounts()?.pull_profile_locks().await)
}

#[tauri::command]
pub async fn profiles_avatars(
    shell: State<'_, Shell>,
    membership: State<'_, crate::membership::MembershipShell>,
    force: bool,
) -> Result<Vec<Avatar>, String> {
    let accounts = shell.accounts()?;
    let mut avatars = accounts.avatars(force).await.map_err(error)?;
    if let Ok(member) = membership.member_avatars(&accounts, force).await {
        avatars.extend(member);
    }
    Ok(avatars)
}
