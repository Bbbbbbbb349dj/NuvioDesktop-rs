//! Discord Rich Presence shell (`DiscordRichPresenceRepository`,
//! `DiscordRichPresenceStorage.desktop.kt`): the global `enabled` preference and the publisher
//! commands. The IPC client and presence mapping live in `nuvio_platform::discord`.

use std::path::{Path, PathBuf};

use nuvio_platform::discord::{DiscordPresenceManager, PresenceSnapshot};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

const STORE_FILE: &str = "nuvio_discord_rich_presence.properties";
const ENABLED_KEY: &str = "enabled";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordRpcState {
    pub supported: bool,
    pub enabled: bool,
}

pub struct DiscordShell {
    store_path: PathBuf,
    manager: DiscordPresenceManager,
}

impl DiscordShell {
    pub fn new(data_dir: PathBuf) -> Self {
        let store_path = data_dir.join(STORE_FILE);
        let enabled = load_enabled(&store_path).unwrap_or(false);
        Self {
            store_path,
            manager: DiscordPresenceManager::new(enabled),
        }
    }

    pub fn enabled(&self) -> bool {
        self.manager.enabled()
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        if self.manager.enabled() == enabled {
            return Ok(());
        }
        save_enabled(&self.store_path, enabled).map_err(|error| error.to_string())?;
        self.manager.set_enabled(enabled);
        Ok(())
    }

    pub fn publish_base(&self, snapshot: PresenceSnapshot) {
        self.manager.publish_base(Some(snapshot));
    }

    pub fn publish_player(&self, snapshot: PresenceSnapshot) {
        self.manager.set_player(Some(snapshot));
    }

    pub fn clear_player(&self) {
        self.manager.set_player(None);
    }

    pub fn shutdown(&self) {
        self.manager.shutdown();
    }
}

fn load_enabled(path: &Path) -> Option<bool> {
    let content = std::fs::read_to_string(path).ok()?;
    content.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == ENABLED_KEY).then(|| value.trim() == "true")
    })
}

fn save_enabled(path: &Path, enabled: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = format!("{ENABLED_KEY}={enabled}\n");
    std::fs::write(path, content)
}

/// `DiscordRichPresenceRepository.isSupported`: true on desktop.
#[tauri::command]
pub fn discord_rpc_state(shell: State<'_, DiscordShell>) -> DiscordRpcState {
    DiscordRpcState {
        supported: true,
        enabled: shell.enabled(),
    }
}

#[tauri::command]
pub fn discord_rpc_set_enabled(
    shell: State<'_, DiscordShell>,
    enabled: bool,
) -> Result<DiscordRpcState, String> {
    shell.set_enabled(enabled)?;
    Ok(DiscordRpcState {
        supported: true,
        enabled: shell.enabled(),
    })
}

/// `AppPresenceState.publish`: the tab/details snapshot while the player is not active.
#[tauri::command]
pub fn discord_presence_publish(
    shell: State<'_, DiscordShell>,
    snapshot: PresenceSnapshot,
) -> Result<(), String> {
    shell.publish_base(snapshot);
    Ok(())
}

pub fn publish_player(app: &AppHandle, snapshot: PresenceSnapshot) {
    if let Some(shell) = app.try_state::<DiscordShell>() {
        shell.publish_player(snapshot);
    }
}

pub fn clear_player(app: &AppHandle) {
    if let Some(shell) = app.try_state::<DiscordShell>() {
        shell.clear_player();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_preference_round_trips_properties_file() {
        let dir = std::env::temp_dir().join(format!("nuvio-discord-test-{}", std::process::id()));
        let path = dir.join(STORE_FILE);
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_enabled(&path), None);
        save_enabled(&path, true).unwrap();
        assert_eq!(load_enabled(&path), Some(true));
        save_enabled(&path, false).unwrap();
        assert_eq!(load_enabled(&path), Some(false));
        let _ = std::fs::remove_dir_all(dir);
    }
}
