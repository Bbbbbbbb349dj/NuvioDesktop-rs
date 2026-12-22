//! The shared subtitle style (`PlayerSettingsRepository.subtitleStyle` / `assSubtitleStyle`):
//! stored per profile under the upstream `subtitle_*` and `subtitle_ass_style` keys, synced in
//! `player_settings`, edited by the player HUD and by Settings → Playback → Subtitles → "Subtitle
//! rendering" (`PlaybackSubtitleSettings.kt:133-180`, `SubtitleAppearanceSettings.kt`).

use std::sync::Arc;

use nuvio_core::subtitle_style::{self, SubtitleStyleAppearance, SubtitleStyleState};
use nuvio_storage::{Database, profile_setting_key};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::api::Change;
use crate::auth::ActiveApi;
use crate::player_host::styling::fonts;

/// The private `[plain, ass]` pair earlier builds of this port kept per profile; migrated once.
const LEGACY_STYLES_KEY: &str = "subtitleStyles";
/// `useLibassKey` (`PlayerSettingsStorage.desktop.kt:112`).
pub(crate) const USE_LIBASS_KEY: &str = "use_libass";
/// `androidPlaybackEngineKey` (`PlayerSettingsStorage.desktop.kt:72`).
pub(crate) const ANDROID_PLAYBACK_ENGINE_KEY: &str = "android_playback_engine";

/// The per-profile storage of the shared style.
pub(crate) struct SubtitleStyleStore {
    db: Arc<Database>,
    profile: i32,
}

impl SubtitleStyleStore {
    pub(crate) fn new(db: Arc<Database>, profile: i32) -> Self {
        Self { db, profile }
    }

    fn get(&self, key: &str) -> Option<String> {
        self.db
            .get_setting(&profile_setting_key(key, self.profile))
            .ok()
            .flatten()
    }

    fn set(&self, key: &str, value: &str) {
        if self
            .db
            .set_setting(&profile_setting_key(key, self.profile), value)
            .is_err()
        {
            log::warn!("Could not save the subtitle style ({key})");
        }
    }

    /// `subtitleStyle` as `PlayerSettingsRepository` loads it.
    pub(crate) fn load_plain(&self) -> SubtitleStyleState {
        SubtitleStyleState::load(|key| self.get(key))
    }

    /// `PlayerSettingsRepository` loading: a font saved before ids came from the file content moves
    /// to the id the same font has now. Only the appearance key is written, as upstream (the ASS
    /// style is left as it is there too). Returns whether it saved.
    pub(crate) fn map_legacy_font(&self, fonts_root: &std::path::Path) -> bool {
        let saved = SubtitleStyleAppearance::decode(self.get(subtitle_style::APPEARANCE_KEY).as_deref());
        let font_id = fonts::current_id(fonts_root, &saved.font_id);
        if font_id == saved.font_id {
            return false;
        }
        let mapped = SubtitleStyleAppearance { font_id, ..saved };
        self.set(subtitle_style::APPEARANCE_KEY, &mapped.encode());
        true
    }

    /// `assSubtitleStyle` (`decodeAssSubtitleStyle`).
    pub(crate) fn load_ass(&self) -> SubtitleStyleState {
        SubtitleStyleState::decode_ass(self.get(subtitle_style::ASS_STYLE_KEY).as_deref())
    }

    /// `setSubtitleStyle` (the three subtitle flags stay with the language rows): saves every key
    /// of the normalized style unless it equals the stored one. Returns whether it saved.
    pub(crate) fn save_plain(&self, style: &SubtitleStyleState) -> bool {
        let normalized = style.normalized();
        if normalized == self.load_plain() {
            return false;
        }
        for (key, value) in normalized.storage_values() {
            self.set(key, &value);
        }
        true
    }

    /// `setAssSubtitleStyle`: `subtitle_ass_style` unless the normalized style is unchanged.
    pub(crate) fn save_ass(&self, style: &SubtitleStyleState) -> bool {
        let normalized = style.normalized();
        if normalized == self.load_ass() {
            return false;
        }
        self.set(subtitle_style::ASS_STYLE_KEY, &normalized.encode_ass());
        true
    }

    /// Moves the private `subtitleStyles` pair of earlier builds into the shared keys, once, for a
    /// profile without account sync: the pair is used only when the profile has no shared style
    /// yet, and it is removed either way. Returns whether a style was written.
    pub(crate) fn migrate_legacy(&self) -> bool {
        self.migrate_legacy_with(true)
    }

    /// The same for a synced profile, after its settings pull of this run (RPLH-03): a style pulled
    /// from the account wins and the pair is dropped; otherwise the pair is written into the shared
    /// keys and kept until a push carries them ([`Self::forget_legacy_once_shared`]), so a later
    /// pull of a blob without them (which clears owned keys, as upstream) cannot lose the style.
    pub(crate) fn migrate_legacy_pending_push(&self) -> bool {
        self.migrate_legacy_with(false)
    }

    fn migrate_legacy_with(&self, confirmed: bool) -> bool {
        let Some(raw) = self.get(LEGACY_STYLES_KEY) else {
            return false;
        };
        let has_shared = self.has_shared_style();
        let mut written = false;
        if !has_shared && let Some([plain, ass]) = legacy_styles(&raw) {
            written |= self.save_plain(&plain);
            written |= self.save_ass(&ass);
        }
        if has_shared || confirmed || legacy_styles(&raw).is_none() {
            self.remove_legacy();
        }
        written
    }

    /// After a push (or a pull equal to the local export): the account holds the shared style, so
    /// the legacy pair can go.
    pub(crate) fn forget_legacy_once_shared(&self) {
        if self.get(LEGACY_STYLES_KEY).is_some() && self.has_shared_style() {
            self.remove_legacy();
        }
    }

    fn has_shared_style(&self) -> bool {
        subtitle_style::KEYS.iter().any(|key| self.get(key).is_some())
    }

    fn remove_legacy(&self) {
        if self
            .db
            .remove_setting(&profile_setting_key(LEGACY_STYLES_KEY, self.profile))
            .is_err()
        {
            log::warn!("Could not remove the legacy subtitle styles");
        }
    }

    fn has_legacy(&self) -> bool {
        self.get(LEGACY_STYLES_KEY).is_some()
    }
}

/// Whether the legacy pair may be migrated now (RPLH-03): always without account sync; with it,
/// only once the profile's settings pull of this run has applied the account's blob (the pull
/// itself migrates then and pushes).
fn legacy_migration_allowed(account_synced: bool, settings_pulled: bool) -> bool {
    !account_synced || settings_pulled
}

/// Migrates the legacy pair of the active profile when that is safe (see
/// [`legacy_migration_allowed`]). Returns whether a style was written.
pub(crate) async fn migrate_legacy_when_safe(app: &AppHandle, api: &Arc<crate::api::ApiState>) -> bool {
    let store = SubtitleStyleStore::new(api.database().clone(), api.profile());
    if !store.has_legacy() {
        return false;
    }
    let account_synced = match app.state::<crate::auth::Shell>().accounts() {
        Ok(accounts) => accounts.cloud_database().await.is_some(),
        Err(_) => false,
    };
    let pulled = app
        .state::<crate::cloud::CloudSync>()
        .settings_pulled(api.profile());
    if !legacy_migration_allowed(account_synced, pulled) {
        return false;
    }
    if account_synced {
        store.migrate_legacy_pending_push()
    } else {
        store.migrate_legacy()
    }
}

/// The legacy per-profile style (`styling::Style` before the shared keys): the outline width
/// was fixed at 2 and there was no background roundness.
#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct LegacyStyle {
    text_color: String,
    background_color: String,
    outline_color: String,
    outline_enabled: bool,
    bold: bool,
    font_size_sp: i32,
    bottom_offset: i32,
    font_id: String,
    shadow_enabled: bool,
    shadow_opacity: i32,
    shadow_size: i32,
    customize_ass: bool,
}

impl Default for LegacyStyle {
    fn default() -> Self {
        let defaults = SubtitleStyleState::default();
        Self {
            text_color: defaults.text_color,
            background_color: defaults.background_color,
            outline_color: defaults.outline_color,
            outline_enabled: defaults.outline_enabled,
            bold: defaults.bold,
            font_size_sp: defaults.font_size_sp,
            bottom_offset: defaults.bottom_offset,
            font_id: defaults.appearance.font_id,
            shadow_enabled: defaults.appearance.shadow_enabled,
            shadow_opacity: defaults.appearance.shadow_opacity,
            shadow_size: defaults.appearance.shadow_size,
            customize_ass: defaults.appearance.customize_ass,
        }
    }
}

impl LegacyStyle {
    /// The old loader replaced a style with an unreadable color by the default style.
    fn into_shared(self) -> SubtitleStyleState {
        let valid = [&self.text_color, &self.background_color, &self.outline_color]
            .iter()
            .all(|color| {
                color.len() == 9
                    && color.starts_with('#')
                    && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        if !valid {
            return SubtitleStyleState::default();
        }
        SubtitleStyleState {
            text_color: self.text_color,
            background_color: self.background_color,
            outline_color: self.outline_color,
            outline_enabled: self.outline_enabled,
            outline_width: subtitle_style::OUTLINE_WIDTH_DEFAULT,
            bold: self.bold,
            font_size_sp: self.font_size_sp,
            bottom_offset: self.bottom_offset,
            appearance: SubtitleStyleAppearance {
                font_id: self.font_id,
                shadow_enabled: self.shadow_enabled,
                shadow_opacity: self.shadow_opacity,
                shadow_size: self.shadow_size,
                customize_ass: self.customize_ass,
                ..SubtitleStyleAppearance::default()
            },
        }
        .normalized()
    }
}

fn legacy_styles(raw: &str) -> Option<[SubtitleStyleState; 2]> {
    let [plain, ass]: [LegacyStyle; 2] = serde_json::from_str(raw).ok()?;
    Some([plain.into_shared(), ass.into_shared()])
}

/// The "Subtitle rendering" section state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleRenderingSettings {
    pub style: SubtitleStyleState,
    /// `useLibass` (`PlayerSettingsRepository`, default true).
    pub use_libass: bool,
    /// `!isIos && androidPlaybackEngine != Libmpv` (`PlaybackSubtitleSettings.kt:140`).
    pub show_libass: bool,
}

fn store_of(state: &ActiveApi) -> SubtitleStyleStore {
    SubtitleStyleStore::new(state.database().clone(), state.profile())
}

async fn rendering_settings(app: &AppHandle, state: &ActiveApi) -> SubtitleRenderingSettings {
    if migrate_legacy_when_safe(app, &state.shared()).await {
        state.notify(Change::ProfileSettings);
    }
    let store = store_of(state);
    if map_legacy_font(app, &store) {
        state.notify(Change::ProfileSettings);
    }
    let read = |key: &str| state.get_setting(key).ok().flatten();
    // `AndroidPlaybackEngine.valueOf(stored) ?: ExoPlayer`.
    let engine = read(ANDROID_PLAYBACK_ENGINE_KEY).unwrap_or_default();
    SubtitleRenderingSettings {
        style: store.load_plain(),
        use_libass: read(USE_LIBASS_KEY)
            .and_then(|value| value.trim().parse::<bool>().ok())
            .unwrap_or(true),
        show_libass: engine != "Libmpv",
    }
}

#[tauri::command]
pub async fn subtitle_rendering_get(
    app: AppHandle,
    state: ActiveApi,
) -> Result<SubtitleRenderingSettings, String> {
    Ok(rendering_settings(&app, &state).await)
}

/// `PlayerSettingsRepository.setSubtitleStyle` from the settings section.
#[tauri::command]
pub async fn subtitle_style_set(
    app: AppHandle,
    state: ActiveApi,
    style: SubtitleStyleState,
) -> Result<SubtitleRenderingSettings, String> {
    if store_of(&state).save_plain(&style) {
        state.notify(Change::ProfileSettings);
    }
    Ok(rendering_settings(&app, &state).await)
}

/// `PlayerSettingsRepository.setUseLibass`: saved only when it changes.
#[tauri::command]
pub async fn subtitle_use_libass_set(
    app: AppHandle,
    state: ActiveApi,
    enabled: bool,
) -> Result<SubtitleRenderingSettings, String> {
    if rendering_settings(&app, &state).await.use_libass != enabled {
        state
            .set_setting(USE_LIBASS_KEY, &enabled.to_string())
            .map_err(|error| error.to_string())?;
        state.notify(Change::ProfileSettings);
    }
    Ok(rendering_settings(&app, &state).await)
}

/// `SubtitleFonts.installed()`: the imported fonts of this device.
#[derive(Debug, Clone, Serialize)]
pub struct SubtitleFontEntry {
    pub id: String,
    pub name: String,
}

fn fonts_root(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    crate::app_data_dir(app)
        .map(|path| path.join("subtitle-fonts"))
        .ok_or_else(|| "no app data directory".to_owned())
}

/// [`SubtitleStyleStore::map_legacy_font`] with this device's fonts.
pub(crate) fn map_legacy_font(app: &AppHandle, store: &SubtitleStyleStore) -> bool {
    fonts_root(app).is_ok_and(|root| store.map_legacy_font(&root))
}

#[tauri::command]
pub async fn subtitle_fonts_list(app: AppHandle) -> Result<Vec<SubtitleFontEntry>, String> {
    let root = fonts_root(&app)?;
    Ok(fonts::installed(&root)
        .unwrap_or_default()
        .into_iter()
        .map(|font| SubtitleFontEntry {
            id: font.id,
            name: font.name,
        })
        .collect())
}

/// `rememberSubtitleFontImporter`: the file picker, then `SubtitleFonts.import`. `Ok(None)` when
/// the picker was cancelled.
#[tauri::command]
pub async fn subtitle_font_import(app: AppHandle) -> Result<Option<String>, String> {
    let root = fonts_root(&app)?;
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter("Fonts", &["ttf", "otf"])
            .pick_file()
    })
    .await
    .map_err(|error| error.to_string())?;
    let Some(path) = picked else {
        return Ok(None);
    };
    fonts::import(&root, &path)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// `SubtitleFonts.remove`.
#[tauri::command]
pub async fn subtitle_font_remove(app: AppHandle, id: String) -> Result<(), String> {
    let root = fonts_root(&app)?;
    fonts::remove(&root, &id).map_err(|error| error.to_string())
}

/// The bytes of an imported font, for `rememberSubtitleFontFamily` in the WebView.
#[tauri::command]
pub async fn subtitle_font_file(app: AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
    let root = fonts_root(&app)?;
    if !fonts::installed(&root)
        .unwrap_or_default()
        .iter()
        .any(|font| font.id == id)
    {
        return Err("unknown font".into());
    }
    std::fs::read(root.join(&id))
        .map(tauri::ipc::Response::new)
        .map_err(|error| error.to_string())
}

/// The store of the active profile, for the player.
pub(crate) fn active_store(app: &AppHandle) -> Option<SubtitleStyleStore> {
    app.state::<crate::auth::Shell>()
        .active()
        .map(|api| SubtitleStyleStore::new(api.database().clone(), api.profile()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SubtitleStyleStore) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::open(&dir.path().join("test.db")).unwrap());
        (dir, SubtitleStyleStore::new(db, 2))
    }

    #[test]
    fn a_saved_legacy_font_moves_to_the_content_id() {
        let (_dir, store) = store();
        let fonts_root = tempfile::tempdir().unwrap();
        let legacy = "custom-0b7c2f1e-5a3d-4c6b-9e8f-1a2b3c4d5e6f";
        std::fs::write(fonts_root.path().join(legacy), b"font bytes").unwrap();
        std::fs::write(
            fonts_root.path().join("fonts.json"),
            format!(r#"[{{"id":"{legacy}","name":"Old"}}]"#),
        )
        .unwrap();
        // Nothing saved yet, or a built-in font: nothing is written.
        assert!(!store.map_legacy_font(fonts_root.path()));
        store.set(subtitle_style::APPEARANCE_KEY, r#"{"fontId":"serif"}"#);
        assert!(!store.map_legacy_font(fonts_root.path()));

        store.set(
            subtitle_style::APPEARANCE_KEY,
            &format!(r#"{{"fontId":"{legacy}","shadowEnabled":true}}"#),
        );
        assert!(store.map_legacy_font(fonts_root.path()));
        let id = fonts::font_id(b"font bytes");
        assert_eq!(
            store.load_plain().appearance,
            SubtitleStyleAppearance {
                font_id: id,
                shadow_enabled: true,
                ..SubtitleStyleAppearance::default()
            }
        );
        assert!(store.get(subtitle_style::TEXT_COLOR_KEY).is_none());
        assert!(!store.map_legacy_font(fonts_root.path()));
    }

    #[test]
    fn saves_only_changes_under_the_upstream_keys() {
        let (_dir, store) = store();
        assert!(!store.save_plain(&SubtitleStyleState::default()));
        assert!(store.get(subtitle_style::TEXT_COLOR_KEY).is_none());
        let style = SubtitleStyleState {
            outline_width: 4,
            bottom_offset: 300,
            ..SubtitleStyleState::default()
        };
        assert!(store.save_plain(&style));
        assert_eq!(store.get(subtitle_style::OUTLINE_WIDTH_KEY).as_deref(), Some("4"));
        assert_eq!(
            store.get(subtitle_style::BOTTOM_OFFSET_KEY).as_deref(),
            Some("200")
        );
        assert_eq!(store.get(subtitle_style::APPEARANCE_KEY).as_deref(), Some("{}"));
        assert_eq!(store.load_plain().outline_width, 4);
        assert!(!store.save_plain(&store.load_plain()));
        let ass = SubtitleStyleState {
            font_size_sp: 30,
            ..SubtitleStyleState::default()
        };
        assert!(store.save_ass(&ass));
        assert_eq!(store.load_ass(), ass);
        assert!(!store.save_ass(&ass));
    }

    #[test]
    fn migrates_the_legacy_pair_once_unless_a_shared_style_exists() {
        let (_dir, store) = store();
        store.set(
            LEGACY_STYLES_KEY,
            r##"[{"textColor":"#80FFD700","fontSizeSp":24,"fontId":"serif","shadowEnabled":true},{"customizeAss":true,"bottomOffset":61}]"##,
        );
        assert!(store.migrate_legacy());
        assert!(store.get(LEGACY_STYLES_KEY).is_none());
        let plain = store.load_plain();
        assert_eq!(plain.text_color, "#80FFD700");
        assert_eq!(plain.font_size_sp, 24);
        assert_eq!(plain.outline_width, 2);
        assert_eq!(plain.appearance.font_id, "serif");
        assert!(plain.appearance.shadow_enabled);
        let ass = store.load_ass();
        assert!(ass.appearance.customize_ass);
        assert_eq!(ass.bottom_offset, 61);
        assert!(!store.migrate_legacy());

        let (_dir, store) = store_with_shared();
        assert!(!store.migrate_legacy());
        assert!(store.get(LEGACY_STYLES_KEY).is_none());
        assert_eq!(store.load_plain().text_color, "#FF00E5FF");
    }

    /// The profile's settings as `cloud.rs` `Store(api)` sees them.
    struct ProfileView<'a>(&'a SubtitleStyleStore);

    impl nuvio_sync::settings_blob::SettingsStore for ProfileView<'_> {
        fn get(&self, key: &str) -> Option<String> {
            self.0.get(key)
        }

        fn set(&self, key: &str, value: Option<&str>) {
            match value {
                Some(value) => self.0.set(key, value),
                None => {
                    let _ = self
                        .0
                        .db
                        .remove_setting(&profile_setting_key(key, self.0.profile));
                }
            }
        }
    }

    // RPLH-03 (review 2026-12-18): with account sync the migration waits for the profile's
    // settings pull of the run; without it, it runs at once.
    #[test]
    fn legacy_migration_waits_for_the_first_pull_when_synced() {
        assert!(!legacy_migration_allowed(true, false));
        assert!(legacy_migration_allowed(true, true));
        assert!(legacy_migration_allowed(false, false));
    }

    // RPLH-03: a pull of a blob without the subtitle keys clears them (owned keys, as upstream).
    // The pair stays until a push carries the keys, so the next migration brings the style back.
    #[test]
    fn a_pending_push_migration_survives_a_pull_without_the_keys() {
        let (_dir, store) = store();
        store.set(
            LEGACY_STYLES_KEY,
            r##"[{"textColor":"#80FFD700","fontSizeSp":24},{}]"##,
        );
        assert!(store.migrate_legacy_pending_push());
        assert_eq!(store.load_plain().text_color, "#80FFD700");
        assert!(store.get(LEGACY_STYLES_KEY).is_some(), "kept until a push");
        let remote = serde_json::json!({ "features": { "player_settings": {} } });
        nuvio_sync::settings_blob::apply_blob(&ProfileView(&store), &remote);
        assert_eq!(
            store.load_plain().text_color,
            "#FFFFFFFF",
            "the pull cleared the keys"
        );
        assert!(store.migrate_legacy_pending_push());
        assert_eq!(
            store.load_plain().text_color,
            "#80FFD700",
            "the migrated style must not be lost to a pull"
        );
        store.forget_legacy_once_shared();
        assert!(
            store.get(LEGACY_STYLES_KEY).is_none(),
            "dropped once the keys were pushed"
        );
        assert_eq!(store.load_plain().text_color, "#80FFD700");
    }

    // RPLH-03: a style pulled from the account wins over the pair, which is dropped.
    #[test]
    fn a_pulled_style_wins_over_the_pending_pair() {
        let (_shared_dir, shared) = store_with_shared();
        assert!(!shared.migrate_legacy_pending_push());
        assert!(shared.get(LEGACY_STYLES_KEY).is_none());
        assert_eq!(shared.load_plain().text_color, "#FF00E5FF");
        // Nothing to forget without a pair or without shared keys.
        let (_dir, empty) = store();
        empty.set(LEGACY_STYLES_KEY, r##"[{"textColor":"#80FFD700"},{}]"##);
        empty.forget_legacy_once_shared();
        assert!(empty.get(LEGACY_STYLES_KEY).is_some());
    }

    fn store_with_shared() -> (tempfile::TempDir, SubtitleStyleStore) {
        let (dir, store) = store();
        store.set(subtitle_style::TEXT_COLOR_KEY, "#FF00E5FF");
        store.set(LEGACY_STYLES_KEY, r##"[{"textColor":"#80FFD700"},{}]"##);
        (dir, store)
    }

    #[test]
    fn an_unreadable_legacy_pair_is_dropped() {
        let (_dir, store) = store();
        store.set(LEGACY_STYLES_KEY, "not json");
        assert!(!store.migrate_legacy());
        assert!(store.get(LEGACY_STYLES_KEY).is_none());
        store.set(LEGACY_STYLES_KEY, r##"[{"textColor":"red"},{}]"##);
        assert!(!store.migrate_legacy());
        assert_eq!(store.load_plain(), SubtitleStyleState::default());
    }
}
