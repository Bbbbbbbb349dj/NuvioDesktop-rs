//! `LocalAccountDataCleaner.wipe` for the app-level state.
//!
//! `Accounts` clears the account tables (`Database::replace_session`) on every way out of a
//! session: sign-out, account deletion and a lost session (a rejected refresh, or
//! `auth::sign_out_if_session_invalid`). The caches below live outside those tables, in
//! process-wide state keyed by the profile index, so every one of those paths runs this one
//! function, as upstream runs the same `wipe()` from `signOut`, `deleteAccount` and
//! `resetAfterLostSession`.

use crate::api::ApiState;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// The port's names for what `DesktopStorage.wipe` (`DesktopStorage.kt:35-47`) deletes under the
/// upstream data root (`%APPDATA%\Nuvio`), which is every store and folder of the desktop app.
/// Only these entries of the port's data root (`%APPDATA%\Nuvio-rs`) are deleted; the account
/// database stays (its rows are cleared by `Accounts`), and `custom_server` / `client_instance_id`
/// are database rows (`Shell::forget_custom_server`, `Accounts::reset`).
pub(crate) const WIPED_DATA_ENTRIES: &[&str] = &[
    // `DownloadsPlatformDownloader.desktop.kt:32`: the downloaded videos and `.part` files.
    "downloads",
    // `DesktopAsrModel.kt:55` (`audiosync/asr`): the speech model.
    "audiosync",
    // `SubtitleFonts.desktop.kt:24`: imported subtitle fonts.
    "subtitle-fonts",
    // `P2pStreamingEngine.desktop.kt:368` (`nuvio-engine/state`) and the legacy `torrserver`.
    "nuvio-engine",
    "torrserver",
    // `ThemeSettingsStorage.desktop.kt:42` (`selected_app_language`).
    "nuvio_theme_settings.properties",
    // `DiscordRichPresenceStorage.desktop.kt:11`.
    "nuvio_discord_rich_presence.properties",
    // `ControllerSoundSettingsStorage.desktop.kt:11`.
    "nuvio_controller_sound.properties",
    // `DesktopTraySettings.desktop.kt:14` (`nuvio_desktop_tray_settings`, `1e3982b6a`).
    "nuvio_desktop_tray_settings.properties",
    // `DesktopPlayerVolumeStorage.kt:10` (`nuvio_player_runtime`).
    "nuvio_player_runtime.properties",
    // `AppIconPlatform.desktop.kt:14` (`nuvio_app_icon`).
    "app_icon.json",
    // `DesktopWindowModeStorage.kt:36` (`nuvio_window_state`).
    "window_state.json",
];

/// Deletes `WIPED_DATA_ENTRIES` under `root` and returns the entries that could not be deleted.
/// A link is removed itself, never followed, so nothing outside `root` is touched.
pub(crate) fn remove_wiped_entries(root: &Path) -> Vec<PathBuf> {
    let mut failed = Vec::new();
    for name in WIPED_DATA_ENTRIES {
        let path = root.join(name);
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let removed = if metadata.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))
        };
        if removed.is_err() && std::fs::symlink_metadata(&path).is_ok() {
            failed.push(path);
        }
    }
    failed
}

/// The device-file half of `DesktopStorage.wipe`, run after the session ended (sign-out after the
/// remote sign-out, account deletion, lost session). Downloads were stopped by
/// `clear_local_account_state`; a file an aborted transfer still holds is retried for up to 2 s,
/// then left, as upstream ignores files it cannot delete (`runCatching`).
pub(crate) async fn wipe_device_data(app: &AppHandle) {
    app.state::<crate::auth::Shell>().forget_custom_server();
    let Some(root) = crate::app_data_dir(app) else {
        return;
    };
    for attempt in 0..10 {
        let root_for_task = root.clone();
        let failed = tauri::async_runtime::spawn_blocking(move || remove_wiped_entries(&root_for_task))
            .await
            .unwrap_or_default();
        if failed.is_empty() {
            return;
        }
        if attempt == 9 {
            log::warn!("account wipe left {} entries it could not delete", failed.len());
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Clears the signed-out account's app-level state. `api` is the session still installed when
/// the caller has it open (sign-out, account deletion); its stored keys go too. A lost session
/// detected by `Shell::restore` passes `None`: its tables are already gone, so only the
/// in-memory state is reset.
pub(crate) fn clear_local_account_state(app: &AppHandle, api: Option<&ApiState>) {
    // `SyncManager.cancelAccountSync` (also drops the watch progress / watched freshness).
    app.state::<crate::cloud::CloudSync>().cancel(app);
    // The held source searches (`StreamSearchSessions`) belong to the signed-out account.
    crate::stream_search::clear();
    // `LocalAccountDataCleaner.kt:85`: `UsenetRepository.clearLocalState()`.
    crate::usenet::clear_local_state(api);
    if let Some(platform) = crate::usenet_platform::shared() {
        platform.forget_loaded_state();
    }
    match api {
        Some(api) => {
            crate::servers::clear_local_state(api);
            crate::shuffle::clear_local_state(api);
            crate::calendar::clear_local_state(api);
            crate::notifications::clear_local_state(api);
        }
        None => {
            crate::servers::clear_runtime();
            crate::shuffle::clear();
            crate::calendar::clear_runtime();
        }
    }
    app.state::<crate::downloads::DownloadsShell>()
        .clear_local_state();
    if nuvio_core::app_feature_policy::DESKTOP.plugins_enabled {
        app.state::<crate::plugins::PluginsShell>().clear_local_state();
    }
    app.state::<crate::membership::MembershipShell>()
        .clear_local_state(app);
    // `TrackingProviderRegistry.clearLocalState()` (`LocalAccountDataCleaner.kt:80`): the Trakt
    // device-code sign-in stops, so its approval never lands in the next session.
    crate::trakt::clear_local_state(app);
    // `WatchProgressRepository.clearLocalState()` clears every progress provider
    // (`WatchProgressRepository.kt:364`): the Trakt rows of this account never reach the next one.
    app.state::<crate::trakt_progress::TraktProgress>().clear_all(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// Destructive-ops DEL-05/DEL-06: the wipe deletes exactly the listed entries of the data root
    /// (`DesktopStorage.wipe`'s stores and folders) and nothing else, inside or outside it.
    #[test]
    fn the_wipe_deletes_only_the_listed_entries_of_the_data_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Nuvio-rs");
        let outside = dir.path().join("outside");
        write(&outside.join("keep.mkv"), b"outside");
        for name in WIPED_DATA_ENTRIES {
            if name.contains('.') {
                write(&root.join(name), b"x");
            } else {
                write(&root.join(name).join("nested").join("file.bin"), b"x");
            }
        }
        write(&root.join("downloads").join("Movie_1.mkv"), b"video");
        write(&root.join("downloads").join("Show S01E01_2.mkv.part"), b"partial");
        write(
            &root
                .join("downloads")
                .join("Movie_1.mkv.subtitles")
                .join("manifest.json"),
            b"{}",
        );
        let kept = [
            "account.db",
            "account.db-wal",
            "account.lock",
            "server.db",
            "nuvio.db",
            "WebView2/Default/Preferences",
            "unknown.properties",
            "downloads-old/file.mkv",
        ];
        for name in kept {
            write(&root.join(name), b"keep");
        }
        assert!(remove_wiped_entries(&root).is_empty());
        for name in WIPED_DATA_ENTRIES {
            assert!(!root.join(name).exists(), "{name} was kept");
        }
        for name in kept {
            assert!(root.join(name).exists(), "{name} was deleted");
        }
        assert!(root.is_dir());
        assert_eq!(std::fs::read(outside.join("keep.mkv")).unwrap(), b"outside");
    }

    /// A link inside the downloads folder is removed itself; its target outside the data root
    /// survives.
    #[cfg(windows)]
    #[test]
    fn the_wipe_never_follows_links_out_of_the_downloads_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Nuvio-rs");
        let outside = dir.path().join("outside");
        write(&outside.join("keep.mkv"), b"outside");
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        let link = root.join("downloads").join("linked");
        let junction = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output();
        if !junction.is_ok_and(|output| output.status.success()) {
            return;
        }
        assert!(link.join("keep.mkv").exists());
        assert!(remove_wiped_entries(&root).is_empty());
        assert!(!root.join("downloads").exists());
        assert_eq!(std::fs::read(outside.join("keep.mkv")).unwrap(), b"outside");
    }

    /// The data root itself being a missing folder is not an error.
    #[test]
    fn a_missing_data_root_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert!(remove_wiped_entries(&dir.path().join("missing")).is_empty());
    }

    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output();
        assert!(
            made.is_ok_and(|output| output.status.success()),
            "mklink /J failed"
        );
    }

    /// A listed entry that is itself a junction (`downloads` moved to another drive,
    /// `nuvio-engine` linked elsewhere) is unlinked; the target folders keep their files.
    #[cfg(windows)]
    #[test]
    fn listed_entries_that_are_junctions_are_unlinked_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Nuvio-rs");
        std::fs::create_dir_all(&root).unwrap();
        let videos = dir.path().join("videos");
        let engine = dir.path().join("engine");
        write(&videos.join("Movie_1.mkv"), b"video");
        write(&engine.join("state").join("db"), b"state");
        junction(&root.join("downloads"), &videos);
        junction(&root.join("nuvio-engine"), &engine);
        assert!(root.join("downloads").join("Movie_1.mkv").exists());
        assert!(remove_wiped_entries(&root).is_empty());
        assert!(std::fs::symlink_metadata(root.join("downloads")).is_err());
        assert!(std::fs::symlink_metadata(root.join("nuvio-engine")).is_err());
        assert_eq!(std::fs::read(videos.join("Movie_1.mkv")).unwrap(), b"video");
        assert_eq!(std::fs::read(engine.join("state").join("db")).unwrap(), b"state");
    }

    /// A video still held open without delete sharing (an external player, an aborted transfer not
    /// dropped yet) is reported and kept; every other listed entry is deleted; a later pass, once
    /// the handle is closed, finishes the folder (what `wipe_device_data` retries).
    #[cfg(windows)]
    #[test]
    fn a_locked_video_is_reported_and_retried_without_blocking_the_rest() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Nuvio-rs");
        write(&root.join("downloads").join("Movie_1.mkv"), b"video");
        write(&root.join("downloads").join("Show_2.mkv"), b"video");
        write(&root.join("subtitle-fonts").join("custom-1.ttf"), b"font");
        write(&root.join("app_icon.json"), b"{}");
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join("downloads").join("Movie_1.mkv"))
            .unwrap();
        let failed = remove_wiped_entries(&root);
        assert_eq!(failed, vec![root.join("downloads")]);
        assert!(root.join("downloads").join("Movie_1.mkv").exists());
        assert!(!root.join("subtitle-fonts").exists());
        assert!(!root.join("app_icon.json").exists());
        drop(held);
        assert!(remove_wiped_entries(&root).is_empty());
        assert!(!root.join("downloads").exists());
    }
}
