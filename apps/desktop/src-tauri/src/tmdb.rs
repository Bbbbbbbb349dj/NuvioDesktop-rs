//! `TmdbSettingsRepository` for the active profile: Settings → Integrations → TMDB Enrichment.

use nuvio_metadata::tmdb::settings::TmdbWrites;
use nuvio_metadata::tmdb::{TmdbSettings, TmdbSettingsPatch};
use tauri::AppHandle;

use crate::api::{ApiState, Change};
use crate::auth::ActiveApi;

/// `TmdbConfig.API_KEY`: `TMDB_API_KEY` from the build environment, or in debug builds
/// `.env.local` and the process environment (which wins), read once. Empty when none is set.
pub fn bundled_api_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        #[allow(unused_mut)]
        let mut key = option_env!("TMDB_API_KEY").unwrap_or_default().to_owned();
        #[cfg(debug_assertions)]
        {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.env.local");
            if let Ok(entries) = dotenvy::from_path_iter(path) {
                for (name, value) in entries.flatten() {
                    if name == "TMDB_API_KEY" {
                        key = value;
                    }
                }
            }
        }
        crate::build_env::runtime_override("TMDB_API_KEY")
            .unwrap_or(key)
            .trim()
            .to_owned()
    })
}

/// `snapshot`: the active profile's stored values over the defaults.
pub fn load(api: &ApiState) -> TmdbSettings {
    TmdbSettings::load(|key| api.get_setting(key).ok().flatten())
}

#[tauri::command]
pub async fn tmdb_settings_get(api: ActiveApi) -> TmdbSettings {
    load(&api)
}

/// The `set*` setters: stores what changed, lets the profile settings blob push it and, when
/// the personal key changed, drops the held metas and the Continue Watching enrichment cache
/// (`invalidateMetadata`).
#[tauri::command]
pub async fn tmdb_settings_update(
    app: AppHandle,
    api: ActiveApi,
    patch: TmdbSettingsPatch,
) -> Result<TmdbSettings, String> {
    let current = load(&api);
    let TmdbWrites {
        writes,
        api_key_changed,
    } = patch.writes(&current);
    if writes.is_empty() {
        return Ok(current);
    }
    for (key, value) in &writes {
        api.set_setting(key, value).map_err(|error| error.to_string())?;
    }
    if api_key_changed {
        // `invalidateMetadata`: `MetaDetailsRepository.clear()` and the enrichment cache.
        api.clear_meta_caches();
        crate::watch_progress::clear_enrichment_cache(&app, &api, api.profile());
        api.notify(Change::ProviderCredentials);
    }
    api.notify(Change::ProfileSettings);
    Ok(load(&api))
}
