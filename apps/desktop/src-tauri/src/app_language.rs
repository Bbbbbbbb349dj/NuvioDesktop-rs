//! App language preference (`AppLanguage.kt`, `ThemeSettingsStorage.desktop.kt`).
//!
//! The desktop storage keeps `selected_app_language` in the global `nuvio_theme_settings`
//! store (not profile-scoped and not part of the profile sync payload).

use nuvio_storage::app_language::{
    FILE_NAME as STORE_FILE, load as load_selected_language, save as save_selected_language,
};
use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

const DEVICE_CODE: &str = "device";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLanguageState {
    pub selected: String,
    pub device_tags: Vec<String>,
}

pub struct AppLanguageStore {
    path: PathBuf,
}

impl AppLanguageStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            path: data_dir.join(STORE_FILE),
        }
    }

    fn state(&self) -> AppLanguageState {
        let device_tags = nuvio_platform::device_language_tags();
        let selected = load_selected_language(&self.path)
            .filter(|code| !code.trim().is_empty())
            .unwrap_or_else(|| {
                device_tags
                    .first()
                    .cloned()
                    .unwrap_or_else(|| DEVICE_CODE.to_string())
            });
        AppLanguageState {
            selected,
            device_tags,
        }
    }

    fn set(&self, code: &str) -> Result<AppLanguageState, String> {
        save_selected_language(&self.path, code.trim()).map_err(|error| error.to_string())?;
        Ok(self.state())
    }
}

#[tauri::command]
pub fn app_language_state(shell: State<'_, AppLanguageStore>) -> AppLanguageState {
    shell.state()
}

#[tauri::command]
pub fn app_language_set(
    shell: State<'_, AppLanguageStore>,
    code: String,
) -> Result<AppLanguageState, String> {
    shell.set(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_language_round_trips_and_preserves_other_keys() {
        let dir = std::env::temp_dir().join(format!("nuvio-language-test-{}", std::process::id()));
        let path = dir.join(STORE_FILE);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "nav_bar_style=adaptive\n").unwrap();
        save_selected_language(&path, "pt-BR").unwrap();
        assert_eq!(load_selected_language(&path).as_deref(), Some("pt-BR"));
        save_selected_language(&path, "ar").unwrap();
        assert_eq!(load_selected_language(&path).as_deref(), Some("ar"));
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("nav_bar_style=adaptive"));
        assert_eq!(content.matches("selected_app_language=").count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
