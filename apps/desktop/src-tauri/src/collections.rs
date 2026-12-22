//! Shell-side Collections commands: per-profile SQLite persistence, available addon catalogs
//! for the editor, JSON import/export, and Supabase sync push/pull.

use nuvio_core::addons::ManagedAddon;
use nuvio_core::collections::{
    COLLECTION_MOBILE_SETTINGS_KEY, Collection, CollectionMobileSettings, CollectionValidationResult,
    collections_for_editor, collections_from_editor, decode_collections, deduplicated_by_id,
    merge_collections_json, validate_collections_json,
};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::api::ApiState;
use crate::auth::{ActiveApi, Shell};

pub const EVENT_COLLECTIONS_CHANGED: &str = "collections-changed";
pub const KEY_COLLECTIONS_JSON: &str = "collections_json";

pub fn load_collections(api: &ApiState) -> Vec<Collection> {
    api.get_setting(KEY_COLLECTIONS_JSON)
        .ok()
        .flatten()
        .and_then(|raw| decode_collections(&raw).ok())
        .unwrap_or_default()
}

/// `CollectionRepository.rawCollectionsJson`: the stored array (the last merged, pulled or
/// imported JSON), which keeps the keys this client does not model.
fn stored_collections_json(api: &ApiState) -> Value {
    api.get_setting(KEY_COLLECTIONS_JSON)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .filter(Value::is_array)
        .unwrap_or_else(|| Value::Array(Vec::new()))
}

/// `CollectionRepository.persist`: stores `CollectionJsonPreserver.merge(raw, list)` over the
/// stored JSON and returns what was stored (what a push sends).
pub fn save_collections_local(api: &ApiState, list: &[Collection]) -> Result<Value, String> {
    save_collections_over(api, &stored_collections_json(api), list)
}

/// `persist` with `rawCollectionsJson = raw` (a pull or an import replaces the raw JSON first).
fn save_collections_over(api: &ApiState, raw: &Value, list: &[Collection]) -> Result<Value, String> {
    let merged = merge_collections_json(raw, list);
    api.set_setting(KEY_COLLECTIONS_JSON, &merged.to_string())
        .map_err(|e| e.to_string())?;
    Ok(merged)
}

/// `CollectionRepository.exportToJson`: the collections merged over the stored JSON.
pub fn export_collections_json(api: &ApiState) -> Value {
    merge_collections_json(&stored_collections_json(api), &load_collections(api))
}

/// `CollectionSyncService.pullFromServer` + `CollectionRepository.applyFromRemote`: a remote
/// array that differs from the local export replaces the collections (de-duplicated by id) and
/// becomes the raw JSON, without a push. Returns the applied collections.
pub fn apply_remote_collections(api: &ApiState, remote: &Value) -> Result<Option<Vec<Collection>>, String> {
    let remote = if remote.is_null() {
        Value::Array(Vec::new())
    } else {
        remote.clone()
    };
    if remote == export_collections_json(api) {
        return Ok(None);
    }
    let parsed = deduplicated_by_id(decode_collections(&remote.to_string())?);
    save_collections_over(api, &remote, &parsed)?;
    Ok(Some(parsed))
}

/// `CollectionMobileSettingsRepository` of the active profile (`loadFromDisk`).
pub fn load_mobile_settings(api: &ApiState) -> CollectionMobileSettings {
    CollectionMobileSettings::decode(
        api.get_setting(COLLECTION_MOBILE_SETTINGS_KEY)
            .ok()
            .flatten()
            .as_deref(),
    )
}

/// The stored mobile settings payload, compared before and after a settings pull.
pub fn mobile_settings_payload(api: &ApiState) -> Option<String> {
    api.get_setting(COLLECTION_MOBILE_SETTINGS_KEY).ok().flatten()
}

/// The collections as `collections-changed` carries them and the commands return them: every
/// folder as `withSources(resolvedSources)` (`collections_for_editor`) and with its
/// `mobileFocusGifEnabled` (`applyToCollections`). `CollectionsPage` keeps this list and saves it
/// again through `collections_from_editor`, so a folder with only legacy `catalogSources` must
/// arrive with them as `sources`, or an unrelated save would empty it (review finding RCOL-01).
/// Home and Home Layout read `resolvedSources`, which is unchanged.
pub fn changed_payload(api: &ApiState, collections: Vec<Collection>) -> Vec<Collection> {
    load_mobile_settings(api).apply_to_collections(collections_for_editor(collections))
}

/// `CollectionEditorRepository.save`: `replaceCollectionFolderGifSettings(collection.id,
/// collection.folders)` before the collection is stored; `persist` only when it changed (the
/// `uiState` flow, which `ProfileSettingsSync` observes, ignores an equal value).
fn replace_folder_gif_settings(api: &ApiState, collection: &Collection) -> Result<bool, String> {
    let mut settings = load_mobile_settings(api);
    let before = settings.clone();
    settings.replace_collection_folder_gif_settings(&collection.id, &collection.folders);
    if settings == before {
        return Ok(false);
    }
    api.set_setting(COLLECTION_MOBILE_SETTINGS_KEY, &settings.encode())
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableCollectionCatalog {
    pub addon_id: String,
    pub addon_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub catalog_id: String,
    pub catalog_name: String,
    pub genres: Vec<String>,
    pub genre_required: bool,
    /// The manifest `default` of a required `genre`, the folder source's first genre.
    pub default_genre: Option<String>,
}

#[tauri::command]
pub async fn collections_list(api: ActiveApi) -> Result<Vec<Collection>, String> {
    // The editor edits each folder's `resolvedSources` (`CollectionEditorRepository`).
    Ok(changed_payload(&api, load_collections(&api)))
}

#[tauri::command]
pub async fn collections_available_catalogs(
    api: ActiveApi,
) -> Result<Vec<AvailableCollectionCatalog>, String> {
    let addons = api.repository().active_addons().map_err(|e| e.to_string())?;
    Ok(available_catalogs_for_addons(&addons))
}

/// `CollectionRepository.getAvailableCatalogs` (`CollectionRepository.kt:182-213`): enabled
/// addons, catalogs without any required extra other than `genre`, the `genre` extra with
/// options first, the required-genre default, and `ManagedAddon::display_title` for renamed
/// addons.
pub fn available_catalogs_for_addons(addons: &[ManagedAddon]) -> Vec<AvailableCollectionCatalog> {
    let mut out = Vec::new();
    for addon in addons {
        if !addon.is_active() {
            continue;
        }
        let Some(m) = &addon.manifest else {
            continue;
        };
        let addon_name = addon.display_title();
        for cat in &m.catalogs {
            if !cat
                .required_extra_names()
                .iter()
                .all(|name| name.eq_ignore_ascii_case("genre"))
            {
                continue;
            }
            let genre_extras: Vec<_> = cat
                .extra
                .iter()
                .filter(|extra| extra.name.trim().eq_ignore_ascii_case("genre"))
                .collect();
            let genre_extra = genre_extras
                .iter()
                .find(|extra| !extra.options.is_empty())
                .or_else(|| genre_extras.first());
            let genres = genre_extra.map(|e| e.options.clone()).unwrap_or_default();
            out.push(AvailableCollectionCatalog {
                addon_id: m.id.clone(),
                addon_name: addon_name.clone(),
                kind: cat.kind.clone(),
                catalog_id: cat.id.clone(),
                catalog_name: if cat.name.trim().is_empty() {
                    cat.id.clone()
                } else {
                    cat.name.clone()
                },
                genres,
                genre_required: cat.requires_extra("genre"),
                default_genre: cat.required_genre_default(),
            });
        }
    }
    out
}

#[tauri::command]
pub async fn collections_save(
    app: AppHandle,
    api: ActiveApi,
    collections: Vec<Collection>,
    edited_collection_id: Option<String>,
) -> Result<Vec<Collection>, String> {
    // The editor's save keeps its folders' "Show GIF when configured" on this device only
    // (review finding RCOL-05); deleting or reordering collections does not touch it.
    if let Some(collection) = edited_collection_id
        .as_deref()
        .and_then(|id| collections.iter().find(|collection| collection.id == id))
        && replace_folder_gif_settings(&api, collection)?
    {
        api.notify(crate::api::Change::ProfileSettings);
    }
    // `withSources`: the catalog sources follow the edited sources, so a removed source never
    // returns through `resolvedSources` (review finding RCS-01).
    save_and_push(app, api, None, collections_from_editor(collections))
}

/// Stores the collections (over `raw` when given, else over the stored JSON) and schedules the
/// push of the merged JSON.
fn save_and_push(
    app: AppHandle,
    api: ActiveApi,
    raw: Option<Value>,
    collections: Vec<Collection>,
) -> Result<Vec<Collection>, String> {
    match &raw {
        Some(raw) => save_collections_over(&api, raw, &collections)?,
        None => save_collections_local(&api, &collections)?,
    };
    let collections = changed_payload(&api, collections);
    let _ = app.emit(EVENT_COLLECTIONS_CHANGED, &collections);
    // `localChangeEvents`: the cloud push follows after `CollectionSyncService`'s debounce.
    api.notify(crate::api::Change::Collections);
    Ok(collections)
}

#[tauri::command]
pub async fn collections_export_json(api: ActiveApi) -> Result<String, String> {
    // `exportToJson()`: `mergedCollectionsJson().toString()`, compact and with the keys other
    // clients wrote (review finding RCOL-02).
    Ok(export_collections_json(&api).to_string())
}

#[tauri::command]
pub fn collections_validate_json(raw: String) -> CollectionValidationResult {
    validate_collections_json(&raw)
}

#[tauri::command]
pub async fn collections_import_json(
    app: AppHandle,
    api: ActiveApi,
    raw: String,
) -> Result<Vec<Collection>, String> {
    // `importFromJson`: the imported text becomes the raw JSON.
    let parsed = deduplicated_by_id(decode_collections(&raw)?);
    let raw = serde_json::from_str::<Value>(raw.trim())
        .ok()
        .filter(Value::is_array);
    save_and_push(app, api, raw, parsed)
}

#[tauri::command]
pub async fn collections_pull_remote(app: AppHandle, api: ActiveApi) -> Result<Vec<Collection>, String> {
    let accounts = app.state::<Shell>().accounts().map_err(|e| e.to_string())?;
    if accounts.cloud_database().await.is_none() {
        return Ok(changed_payload(&api, load_collections(&api)));
    }
    if let Some(remote) = accounts
        .pull_collections(api.profile())
        .await
        .map_err(|e| e.to_string())?
        && let Ok(Some(applied)) = apply_remote_collections(&api, &remote)
    {
        let applied = changed_payload(&api, applied);
        let _ = app.emit(EVENT_COLLECTIONS_CHANGED, &applied);
        return Ok(applied);
    }
    Ok(changed_payload(&api, load_collections(&api)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::addons::{
        AddonBehaviorHints, AddonCatalog, AddonExtraProperty, AddonManifest, AddonResource,
    };
    use nuvio_net::{HttpClient, ImageCache, NetConfig};
    use nuvio_storage::Database;
    use serde_json::json;
    use std::sync::Arc;

    fn state(root: &std::path::Path) -> ApiState {
        let database = Arc::new(Database::open(&root.join("nuvio.db")).unwrap());
        let http = HttpClient::new(NetConfig::default()).unwrap();
        let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        ApiState::new(database, http, images)
    }

    fn addon_with_catalogs(renamed: Option<&str>) -> ManagedAddon {
        let mut addon = ManagedAddon::pending("https://addon.invalid/manifest.json", true);
        addon.user_set_name = renamed.map(str::to_string);
        addon.manifest = Some(AddonManifest {
            id: "org.example".into(),
            name: "Manifest Name".into(),
            description: String::new(),
            version: "1.0.0".into(),
            logo_url: None,
            resources: vec![AddonResource {
                name: "catalog".into(),
                types: vec!["movie".into(), "series".into()],
                id_prefixes: Vec::new(),
            }],
            types: vec!["movie".into(), "series".into()],
            id_prefixes: Vec::new(),
            catalogs: vec![
                AddonCatalog {
                    kind: "movie".into(),
                    id: "search".into(),
                    name: "Search Only".into(),
                    extra: vec![AddonExtraProperty {
                        name: "search".into(),
                        is_required: true,
                        options: Vec::new(),
                        options_limit: None,
                        default_value: None,
                    }],
                    extra_required: Vec::new(),
                    show_in_home: None,
                },
                AddonCatalog {
                    kind: "movie".into(),
                    id: "genre".into(),
                    name: "By Genre".into(),
                    extra: vec![AddonExtraProperty {
                        name: "genre".into(),
                        is_required: true,
                        options: vec!["Action".into(), "Drama".into()],
                        options_limit: None,
                        default_value: None,
                    }],
                    extra_required: Vec::new(),
                    show_in_home: None,
                },
                AddonCatalog {
                    kind: "series".into(),
                    id: "genre-case".into(),
                    name: "Genre Case".into(),
                    extra: vec![AddonExtraProperty {
                        name: "Genre".into(),
                        is_required: false,
                        options: vec!["Comedy".into()],
                        options_limit: None,
                        default_value: None,
                    }],
                    extra_required: Vec::new(),
                    show_in_home: None,
                },
                AddonCatalog {
                    kind: "series".into(),
                    id: "plain".into(),
                    name: "Plain".into(),
                    extra: Vec::new(),
                    extra_required: Vec::new(),
                    show_in_home: None,
                },
            ],
            behavior_hints: AddonBehaviorHints::default(),
            transport_url: "https://addon.invalid/manifest.json".into(),
        });
        addon
    }

    #[test]
    fn available_catalogs_match_upstream_filters_titles_and_genre_extra() {
        let addons = vec![addon_with_catalogs(Some("My Addon"))];
        let catalogs = available_catalogs_for_addons(&addons);
        assert_eq!(catalogs.len(), 3);
        assert!(catalogs.iter().all(|catalog| catalog.catalog_id != "search"));
        assert!(catalogs.iter().all(|catalog| catalog.addon_name == "My Addon"));

        let genre = catalogs
            .iter()
            .find(|catalog| catalog.catalog_id == "genre")
            .unwrap();
        assert!(genre.genre_required);
        assert_eq!(genre.genres, vec!["Action".to_string(), "Drama".to_string()]);

        let genre_case = catalogs
            .iter()
            .find(|catalog| catalog.catalog_id == "genre-case")
            .unwrap();
        assert!(!genre_case.genre_required);
        // The `genre` extra matches in any case (`CollectionRepository.kt:196-198`, PR #3069).
        assert_eq!(genre_case.genres, vec!["Comedy".to_string()]);
    }

    /// Cloud sync audit CS-03: a pulled array becomes the raw JSON, so the next local save (and
    /// its push) keeps the keys this client does not model; an unchanged pull applies nothing.
    #[test]
    fn pulled_collections_keep_other_clients_fields_through_a_local_save() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let remote = json!([{"id": "c1", "title": "C", "otherClientFlag": true,
            "folders": [{"id": "f1", "title": "F", "otherClientLayout": "wide"}]}]);
        let applied = apply_remote_collections(&api, &remote).unwrap().unwrap();
        assert_eq!(applied.len(), 1);
        let local = merge_collections_json(&remote, &load_collections(&api));
        assert_eq!(apply_remote_collections(&api, &local).unwrap(), None);

        let mut edited = load_collections(&api);
        edited[0].title = "Renamed".into();
        let pushed = save_collections_local(&api, &edited).unwrap();
        assert_eq!(pushed[0]["title"], "Renamed");
        assert_eq!(pushed[0]["otherClientFlag"], true);
        assert_eq!(pushed[0]["folders"][0]["otherClientLayout"], "wide");

        // A null remote row is the empty list (`JsonNull` -> `JsonArray(emptyList())`).
        assert_eq!(
            apply_remote_collections(&api, &Value::Null).unwrap(),
            Some(Vec::new())
        );
        assert!(load_collections(&api).is_empty());
    }

    /// Review RCOL-05: "Show GIF when configured" is this profile's local override; the synced
    /// `focusGifEnabled` keeps the value other clients wrote.
    #[test]
    fn folder_gif_switch_stays_out_of_the_collections_json() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let remote = json!([{"id": "c1", "title": "C", "folders": [
            {"id": "f1", "title": "F", "focusGifUrl": "https://g/a.gif", "focusGifEnabled": true}]}]);
        let mut page = changed_payload(&api, apply_remote_collections(&api, &remote).unwrap().unwrap());
        assert!(page[0].folders[0].mobile_focus_gif_enabled);
        page[0].folders[0].mobile_focus_gif_enabled = false;
        assert!(replace_folder_gif_settings(&api, &page[0]).unwrap());
        assert!(!replace_folder_gif_settings(&api, &page[0]).unwrap());
        let pushed = save_collections_local(&api, &collections_from_editor(page)).unwrap();
        assert_eq!(pushed[0]["folders"][0]["focusGifEnabled"], true);
        assert!(pushed[0]["folders"][0].get("mobileFocusGifEnabled").is_none());
        assert_eq!(
            mobile_settings_payload(&api).as_deref(),
            Some(r#"{"folder_gif_overrides":[{"collection_id":"c1","folder_id":"f1","enabled":false}]}"#)
        );
        assert!(!changed_payload(&api, load_collections(&api))[0].folders[0].mobile_focus_gif_enabled);
    }

    /// Review RCOL-02: "Copy JSON" is the stored JSON, compact, with other clients' keys.
    #[test]
    fn copy_json_keeps_other_clients_keys() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let remote = json!([{"id": "c1", "title": "C", "otherClientFlag": true,
            "folders": [{"id": "f1", "title": "F", "otherClientLayout": "wide"}]}]);
        apply_remote_collections(&api, &remote).unwrap();
        let copied = export_collections_json(&api).to_string();
        assert!(!copied.contains('\n'));
        let copied: Value = serde_json::from_str(&copied).unwrap();
        assert_eq!(copied[0]["otherClientFlag"], true);
        assert_eq!(copied[0]["folders"][0]["otherClientLayout"], "wide");
    }

    /// Review RCOL-01: after a pull (or an import) the page keeps the `collections-changed`
    /// payload and saves it again for an unrelated change. A folder with only legacy
    /// `catalogSources` must keep them through that save and the push that follows.
    #[test]
    fn an_unrelated_save_after_a_pull_keeps_legacy_catalog_sources() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let remote = json!([
            {"id": "keep", "title": "Legacy", "folders": [{"id": "f", "title": "F",
                "catalogSources": [{"addonId": "org.b", "type": "series", "catalogId": "b",
                    "genre": null, "otherClient": 1}]}]},
            {"id": "gone", "title": "Other", "folders": []}
        ]);
        let emitted = changed_payload(&api, apply_remote_collections(&api, &remote).unwrap().unwrap());
        assert_eq!(emitted[0].folders[0].sources.len(), 1);
        // `deleteCollection` saves what the page holds, without the deleted collection.
        let page: Vec<Collection> = emitted.into_iter().filter(|c| c.id != "gone").collect();
        let pushed = save_collections_local(&api, &collections_from_editor(page)).unwrap();
        let folder = &pushed[0]["folders"][0];
        assert_eq!(folder["catalogSources"].as_array().map(Vec::len), Some(1));
        assert_eq!(folder["catalogSources"][0]["addonId"], "org.b");
        assert_eq!(folder["catalogSources"][0]["otherClient"], 1);
        assert_eq!(folder["sources"][0]["catalogId"], "b");
        assert_eq!(load_collections(&api)[0].folders[0].resolved_sources().len(), 1);
    }
}
