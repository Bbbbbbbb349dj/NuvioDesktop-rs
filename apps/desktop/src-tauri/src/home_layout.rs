//! The stored Home layout (`home_catalog_settings`), kept like `HomeCatalogSettingsRepository`
//! keeps its one live copy (audit LAY-01..LAY-04).
//!
//! Upstream has a single in-memory repository per profile: `syncCatalogs` and `syncCollections`
//! normalize that copy and only `persist()` it, `applyFromRemote` (the cloud pull) changes the
//! same copy, and only the user's own setters call `HomeCatalogSettingsSyncService.triggerPush`.
//! The port's screens each hold a copy they read earlier over IPC, so every write here names the
//! revision of the stored copy it was built from and is refused when that copy changed meanwhile
//! (a pull, another screen, a profile switch). A refused writer starts again from the newest copy.
//! Normalizations stay on this device; only a user change asks for a cloud push.

use crate::api::{ApiState, Change};
use nuvio_core::home_catalog::HomeCatalogSettings;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub(crate) const HOME_CATALOG_KEY: &str = "home_catalog_settings";

/// Whether `key` is the Home layout of some profile (`home_catalog_settings` or
/// `home_catalog_settings_<profile>`): only this module writes it.
pub(crate) fn is_layout_key(key: &str) -> bool {
    key == HOME_CATALOG_KEY
        || key
            .strip_prefix(HOME_CATALOG_KEY)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|profile| !profile.is_empty() && profile.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The stored layout of one profile and the revision a later write must name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeLayoutSnapshot {
    pub profile: i32,
    pub revision: String,
    pub settings: HomeCatalogSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HomeLayoutStatus {
    /// The layout was stored.
    Written,
    /// The stored layout already was this one: nothing written, nothing pushed.
    Unchanged,
    /// The stored layout is no longer the copy the write was built from: nothing written. The
    /// snapshot is the newest copy to start again from.
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeLayoutWrite {
    pub status: HomeLayoutStatus,
    pub snapshot: HomeLayoutSnapshot,
}

/// Who writes: a normalization stays local (`syncCatalogs` / `syncCollections` → `persist()`),
/// a user change pushes when upstream's setter calls `triggerPush()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writer {
    Normalize,
    User { push: bool },
}

fn storage_key(profile: i32) -> String {
    nuvio_storage::profile_setting_key(HOME_CATALOG_KEY, profile)
}

fn stored_raw(api: &ApiState, profile: i32) -> Result<Option<String>, String> {
    api.database()
        .get_setting(&storage_key(profile))
        .map_err(|error| error.to_string())
}

fn revision(profile: i32, raw: Option<&str>) -> String {
    let mut hasher = Sha256::new();
    match raw {
        Some(raw) => {
            hasher.update(b"stored:");
            hasher.update(raw.as_bytes());
        }
        None => hasher.update(b"absent"),
    }
    let digest = hasher.finalize();
    let hex: String = digest[..16].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{profile}:{hex}")
}

fn snapshot(profile: i32, raw: Option<&str>) -> HomeLayoutSnapshot {
    HomeLayoutSnapshot {
        profile,
        revision: revision(profile, raw),
        settings: HomeCatalogSettings::decode(raw),
    }
}

/// The stored layout of `profile` (the push and the pull name their profile explicitly, so a
/// profile switch while they run never reads or writes another profile's layout).
pub(crate) fn stored(api: &ApiState, profile: i32) -> Result<HomeCatalogSettings, String> {
    Ok(HomeCatalogSettings::decode(stored_raw(api, profile)?.as_deref()))
}

/// The active profile's stored layout and its revision.
pub(crate) fn read(api: &ApiState) -> Result<HomeLayoutSnapshot, String> {
    let _guard = api.home_layout_lock();
    let profile = api.profile();
    Ok(snapshot(profile, stored_raw(api, profile)?.as_deref()))
}

/// Stores `settings` for the active profile if its stored layout is still `base_revision`.
/// A user change that asks for it is pushed (`Change::HomeCatalog`); a normalization never is.
pub(crate) fn write(
    api: &ApiState,
    base_revision: &str,
    settings: HomeCatalogSettings,
    writer: Writer,
) -> Result<HomeLayoutWrite, String> {
    let result = {
        let _guard = api.home_layout_lock();
        let profile = api.profile();
        let raw = stored_raw(api, profile)?;
        let current = snapshot(profile, raw.as_deref());
        if current.revision != base_revision {
            return Ok(HomeLayoutWrite {
                status: HomeLayoutStatus::Conflict,
                snapshot: current,
            });
        }
        let encoded = settings.encode();
        if raw.as_deref() == Some(encoded.as_str()) {
            return Ok(HomeLayoutWrite {
                status: HomeLayoutStatus::Unchanged,
                snapshot: current,
            });
        }
        api.database()
            .set_setting(&storage_key(profile), &encoded)
            .map_err(|error| error.to_string())?;
        HomeLayoutWrite {
            status: HomeLayoutStatus::Written,
            snapshot: snapshot(profile, Some(&encoded)),
        }
    };
    if writer == (Writer::User { push: true }) {
        api.notify(Change::HomeCatalog);
    }
    Ok(result)
}

/// Replaces the active profile's layout outright, under the lock: the guest-only legacy import
/// (`legacy_import_refusal` refuses it for a registered account).
pub(crate) fn replace(api: &ApiState, settings: HomeCatalogSettings) -> Result<(), String> {
    let _guard = api.home_layout_lock();
    api.database()
        .set_setting(&storage_key(api.profile()), &settings.encode())
        .map_err(|error| error.to_string())
}

/// `HomeCatalogSettingsRepository.applyFromRemote` on `profile`'s stored copy, under the same lock
/// as the screens' writes, so neither replaces the other with an older copy. Never pushes.
/// Returns whether the stored layout changed; `Err` when the active profile is no longer
/// `profile`.
pub(crate) fn apply_remote(
    api: &ApiState,
    profile: i32,
    remote: &Value,
    known_keys: &[String],
) -> Result<bool, String> {
    let _guard = api.home_layout_lock();
    if api.profile() != profile {
        return Err("profile changed".into());
    }
    let raw = stored_raw(api, profile)?;
    let local = HomeCatalogSettings::decode(raw.as_deref());
    let Some(payload) = nuvio_sync::decode_home_catalog_payload(remote, &local) else {
        return Ok(false);
    };
    let applied = local.clone().apply_sync_payload(&payload, known_keys);
    if applied == local {
        return Ok(false);
    }
    api.database()
        .set_setting(&storage_key(profile), &applied.encode())
        .map_err(|error| error.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::home_catalog::{HomeCatalogPreference, SyncCatalogItem, SyncHomeCatalogPayload};
    use nuvio_net::{HttpClient, ImageCache, NetConfig};
    use nuvio_storage::Database;
    use std::sync::{Arc, Mutex};

    fn state(root: &std::path::Path) -> ApiState {
        let database = Arc::new(Database::open(&root.join("account.db")).unwrap());
        let http = HttpClient::new(NetConfig::default()).unwrap();
        let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
        ApiState::new(database, http, images)
    }

    fn pushes(api: &ApiState) -> Arc<Mutex<Vec<Change>>> {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&log);
        api.set_notifier(Some(Arc::new(move |change| {
            sink.lock().unwrap().push(change);
        })));
        log
    }

    fn preference(key: &str, order: i32, enabled: bool, title: &str) -> HomeCatalogPreference {
        HomeCatalogPreference {
            key: key.to_owned(),
            custom_title: title.to_owned(),
            enabled,
            hero_source_enabled: false,
            order,
        }
    }

    fn layout(items: Vec<HomeCatalogPreference>) -> HomeCatalogSettings {
        HomeCatalogSettings {
            items,
            ..HomeCatalogSettings::default()
        }
    }

    fn remote_json(settings: &HomeCatalogSettings) -> Value {
        serde_json::to_value(settings.to_sync_payload(&[])).unwrap()
    }

    #[test]
    fn layout_keys_cover_every_profile_and_nothing_else() {
        assert!(is_layout_key("home_catalog_settings"));
        assert!(is_layout_key("home_catalog_settings_2"));
        assert!(is_layout_key("home_catalog_settings_12"));
        assert!(!is_layout_key("home_catalog_settings_"));
        assert!(!is_layout_key("home_catalog_settings_x"));
        assert!(!is_layout_key("home_catalog_settingsx"));
        assert!(!is_layout_key("collections_json"));
    }

    /// LAY-01: a copy read before the cloud pull stored the account's layout can no longer
    /// replace it (the pre-fix `home_catalog_settings_set` wrote any copy it was given).
    #[test]
    fn a_write_built_from_an_older_copy_is_refused_and_returns_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let log = pushes(&api);
        let before = read(&api).unwrap();
        assert!(before.settings.items.is_empty());

        let account = layout(vec![
            preference("a:movie:one", 0, false, "Mine"),
            preference("collection_c", 1, true, ""),
        ]);
        assert!(apply_remote(&api, 1, &remote_json(&account), &[]).unwrap());

        let default = layout(vec![
            preference("collection_c", 0, true, ""),
            preference("a:movie:one", 1, true, ""),
        ]);
        let refused = write(&api, &before.revision, default.clone(), Writer::Normalize).unwrap();
        assert_eq!(refused.status, HomeLayoutStatus::Conflict);
        assert_eq!(refused.snapshot.settings.items[0].custom_title, "Mine");
        let refused = write(&api, &before.revision, default, Writer::User { push: true }).unwrap();
        assert_eq!(refused.status, HomeLayoutStatus::Conflict);
        let kept = read(&api).unwrap();
        assert_eq!(kept.revision, refused.snapshot.revision);
        assert!(!kept.settings.items[0].enabled);
        assert!(log.lock().unwrap().is_empty(), "nothing may be pushed");
    }

    /// LAY-02: `syncCatalogs` / `syncCollections` only `persist()`; only the user's setters call
    /// `triggerPush()` (the pre-fix command announced a push after every write).
    #[test]
    fn only_a_user_change_that_asks_for_it_is_pushed() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let log = pushes(&api);

        let base = read(&api).unwrap();
        let normalized = layout(vec![preference("a:movie:one", 0, true, "")]);
        let outcome = write(&api, &base.revision, normalized.clone(), Writer::Normalize).unwrap();
        assert_eq!(outcome.status, HomeLayoutStatus::Written);
        assert!(log.lock().unwrap().is_empty());

        // The same layout again: unchanged, nothing pushed (`persist` skips an equal payload).
        let again = write(
            &api,
            &outcome.snapshot.revision,
            normalized,
            Writer::User { push: true },
        )
        .unwrap();
        assert_eq!(again.status, HomeLayoutStatus::Unchanged);
        assert!(log.lock().unwrap().is_empty());

        // A hero source or the hero switch: stored, not pushed (`pushRemote = false`).
        let hero = HomeCatalogSettings {
            hero_enabled: false,
            ..layout(vec![preference("a:movie:one", 0, true, "")])
        };
        let outcome = write(&api, &again.snapshot.revision, hero, Writer::User { push: false }).unwrap();
        assert_eq!(outcome.status, HomeLayoutStatus::Written);
        assert!(log.lock().unwrap().is_empty());

        // Hiding a catalog: stored and pushed once.
        let hidden = HomeCatalogSettings {
            hero_enabled: false,
            ..layout(vec![preference("a:movie:one", 0, false, "")])
        };
        let outcome = write(
            &api,
            &outcome.snapshot.revision,
            hidden,
            Writer::User { push: true },
        )
        .unwrap();
        assert_eq!(outcome.status, HomeLayoutStatus::Written);
        assert_eq!(*log.lock().unwrap(), vec![Change::HomeCatalog]);
    }

    /// LAY-03: a write or a pull started for one profile never lands in another one.
    #[test]
    fn a_profile_switch_refuses_the_previous_profiles_copy() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let log = pushes(&api);
        let first = read(&api).unwrap();
        assert_eq!(first.profile, 1);

        api.set_profile(2, 2);
        // Both profiles have no layout yet, so only the profile in the revision tells them apart.
        let second = read(&api).unwrap();
        assert_ne!(first.revision, second.revision);
        let outcome = write(
            &api,
            &first.revision,
            layout(vec![preference("a:movie:one", 0, true, "")]),
            Writer::User { push: true },
        )
        .unwrap();
        assert_eq!(outcome.status, HomeLayoutStatus::Conflict);
        assert_eq!(outcome.snapshot.profile, 2);
        assert!(stored(&api, 2).unwrap().items.is_empty());
        assert!(stored(&api, 1).unwrap().items.is_empty());

        // The pull of profile 1 that finishes after the switch writes nothing.
        let remote = remote_json(&layout(vec![preference("a:movie:one", 0, false, "")]));
        assert!(apply_remote(&api, 1, &remote, &[]).is_err());
        assert!(stored(&api, 1).unwrap().items.is_empty());
        assert!(stored(&api, 2).unwrap().items.is_empty());
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn the_pull_keeps_local_hero_choices_and_known_catalogs() {
        let dir = tempfile::tempdir().unwrap();
        let api = state(dir.path());
        let base = read(&api).unwrap();
        let mut local = layout(vec![
            preference("a:movie:one", 0, true, ""),
            preference("b:movie:new", 1, true, ""),
        ]);
        local.items[0].hero_source_enabled = true;
        write(&api, &base.revision, local, Writer::Normalize).unwrap();

        let remote = serde_json::to_value(SyncHomeCatalogPayload {
            items: vec![SyncCatalogItem {
                key: "a:movie:one".into(),
                enabled: false,
                order: 3,
                custom_title: "Picked".into(),
                ..SyncCatalogItem::default()
            }],
            ..SyncHomeCatalogPayload::default()
        })
        .unwrap();
        assert!(apply_remote(&api, 1, &remote, &["b:movie:new".to_owned()]).unwrap());
        let applied = stored(&api, 1).unwrap();
        let one = applied
            .items
            .iter()
            .find(|item| item.key == "a:movie:one")
            .unwrap();
        assert!(!one.enabled && one.hero_source_enabled && one.custom_title == "Picked");
        assert!(applied.items.iter().any(|item| item.key == "b:movie:new"));
        // The same remote again changes nothing.
        assert!(!apply_remote(&api, 1, &remote, &["b:movie:new".to_owned()]).unwrap());
    }
}
