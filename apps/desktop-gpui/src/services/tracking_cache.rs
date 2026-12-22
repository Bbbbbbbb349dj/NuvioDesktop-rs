//! Offline read projections over records already persisted by the selected profile's desktop client.
use super::{Data, Result, err, now};
use nuvio_core::library::LibraryItem;
use nuvio_trackers::{
    mdblist::{
        auth, library::MdbListLibraryProjection, projection::MdbListProgressProjection,
        sync::MdbListSyncSnapshot,
    },
    progress::{WatchProgressEntry, continue_watching_entries},
    simkl::{auth as simkl_auth, models::SimklSyncSnapshot, sync_repository::SYNC_PAYLOAD_KEY},
    tracking::{TRAKT_SETTINGS_STORAGE_KEY, TrackingProviderId as Provider, TrackingSettings},
    trakt_library::{StoredTraktLibraryPayload, TRAKT_LIBRARY_STORAGE_KEY, rebuild_ui_state},
    trakt_progress::continue_watching_cutoff_epoch_ms,
    watched::WatchedItem,
};
use serde::de::DeserializeOwned;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CacheStatus {
    Disconnected,
    Unavailable,
    Unverified,
    Cached,
}

pub(crate) struct Cached<T> {
    pub provider: Provider,
    pub status: CacheStatus,
    pub rows: Vec<T>,
}

impl<T> Cached<T> {
    fn new(provider: Provider, status: CacheStatus, rows: Vec<T>) -> Self {
        Self {
            provider,
            status,
            rows,
        }
    }
}

pub(crate) struct OfflineTracking {
    pub progress: Option<Cached<WatchProgressEntry>>,
    pub watched: Option<Cached<WatchedItem>>,
    pub library: Option<Cached<LibraryItem>>,
}

fn trakt_snapshot(raw: Option<String>) -> Option<StoredTraktLibraryPayload> {
    let value: serde_json::Value = parsed(raw)?;
    if !value.get("listTabs")?.is_array() || !value.get("entriesByList")?.is_object() {
        return None;
    }
    serde_json::from_value(value).ok()
}

fn parsed<T: DeserializeOwned>(raw: Option<String>) -> Option<T> {
    let raw = raw?;
    // Check bounds before decoding old or corrupt cache payloads.
    (raw.len() <= 16 * 1024 * 1024)
        .then(|| serde_json::from_str(&raw).ok())
        .flatten()
}

impl Data {
    pub(crate) fn offline_tracking(&self) -> Result<OfflineTracking> {
        let read = |key| {
            self.db
                .get_setting(&nuvio_storage::profile_setting_key(key, self.profile))
                .map_err(err)
        };
        let raw_settings = read(TRAKT_SETTINGS_STORAGE_KEY)?;
        let legacy = if raw_settings.is_none() {
            parsed(read("tracking_settings")?)
        } else {
            None
        };
        let settings = legacy.unwrap_or_else(|| {
            if raw_settings.is_none() {
                // A fresh profile has never selected a provider.
                TrackingSettings {
                    watch_progress_source: Default::default(),
                    library_source_mode: Default::default(),
                    ..Default::default()
                }
            } else {
                TrackingSettings::decode(raw_settings.as_deref())
            }
        });
        let progress = settings.watch_progress_source.provider_id();
        let library = settings.library_source_mode.provider_id();
        if progress.is_none() && library.is_none() {
            return Ok(OfflineTracking {
                progress: None,
                watched: None,
                library: None,
            });
        }
        let connected = self.saved_tracking_status()?;
        let enabled = |provider| match provider {
            Provider::Trakt => connected.trakt,
            Provider::Simkl => connected.simkl,
            Provider::MdbList => connected.mdblist,
        };
        let initial = |provider| {
            if enabled(provider) {
                CacheStatus::Unavailable
            } else {
                CacheStatus::Disconnected
            }
        };
        let mut projection = OfflineTracking {
            progress: progress.map(|provider| Cached::new(provider, initial(provider), Vec::new())),
            watched: progress.map(|provider| Cached::new(provider, initial(provider), Vec::new())),
            library: library.map(|provider| Cached::new(provider, initial(provider), Vec::new())),
        };
        let wanted =
            |provider| enabled(provider) && (progress == Some(provider) || library == Some(provider));
        if wanted(Provider::Trakt)
            && library == Some(Provider::Trakt)
            && let Some(cache) = trakt_snapshot(read(TRAKT_LIBRARY_STORAGE_KEY)?)
        {
            projection.library = Some(Cached::new(
                Provider::Trakt,
                CacheStatus::Cached,
                rebuild_ui_state(cache.list_tabs, &cache.entries_by_list).all_items,
            ));
        }
        // Trakt progress itself is session memory in the original app. Its enrichment side-cache
        // does not establish membership/position of the active set and is deliberately not shown.
        if wanted(Provider::Simkl)
            && let Some(cache) = parsed::<SimklSyncSnapshot>(read(SYNC_PAYLOAD_KEY)?)
            && cache.schema_version == 1
            && cache.is_initialized
        {
            let anime_ids = settings.simkl_anime_id_preference;
            let metadata: Option<simkl_auth::SimklStoredAuthState> = parsed(read(simkl_auth::METADATA_KEY)?);
            // The original Simkl cache has no embedded account ID. It is profile-scoped and the
            // original disconnect clears it. Require a saved, identified connection; never try to
            // recover a snapshot after losing the provider metadata or the sealed connection.
            let known_connection = metadata.is_some_and(|meta| {
                meta.account_id.is_some_and(|id| id > 0) && meta.has_fetched_user_settings
            });
            let status = if known_connection {
                CacheStatus::Cached
            } else {
                CacheStatus::Unverified
            };
            if library == Some(Provider::Simkl) {
                let rows = if known_connection {
                    cache.library_projection(anime_ids).items
                } else {
                    Vec::new()
                };
                projection.library = Some(Cached::new(Provider::Simkl, status, rows));
            }
            if progress == Some(Provider::Simkl) {
                let entries = if known_connection {
                    let hidden = cache.hidden_content_index(anime_ids);
                    cache
                        .progress_entries(anime_ids)
                        .into_iter()
                        .filter(|row| !hidden.contains(&row.parent_meta_id))
                        .collect()
                } else {
                    Vec::new()
                };
                let watched = if known_connection {
                    cache.watched_projection(anime_ids).items
                } else {
                    Vec::new()
                };
                projection.progress = Some(Cached::new(Provider::Simkl, status, entries));
                projection.watched = Some(Cached::new(Provider::Simkl, status, watched));
            }
        }
        if wanted(Provider::MdbList)
            && let Some(cache) = parsed::<MdbListSyncSnapshot>(read("mdblist_sync_snapshot")?)
        {
            let owner = read("mdblist_auth_payload")?
                .as_deref()
                .and_then(auth::saved_account_id);
            let owned = owner == Some(cache.account_id);
            if library == Some(Provider::MdbList) && (!owned || cache.library.is_some()) {
                let rows = if owned {
                    cache
                        .library
                        .as_ref()
                        .map(|lists| MdbListLibraryProjection::new(&lists.visible()).entries)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                projection.library = Some(Cached::new(
                    Provider::MdbList,
                    if owned {
                        CacheStatus::Cached
                    } else {
                        CacheStatus::Unverified
                    },
                    rows,
                ));
            }
            if progress == Some(Provider::MdbList) {
                if !owned {
                    projection.progress = Some(Cached::new(
                        Provider::MdbList,
                        CacheStatus::Unverified,
                        Vec::new(),
                    ));
                    projection.watched = Some(Cached::new(
                        Provider::MdbList,
                        CacheStatus::Unverified,
                        Vec::new(),
                    ));
                } else if cache.is_initialized
                    && let Ok(projected) = MdbListProgressProjection::new(&cache)
                {
                    projection.progress = Some(Cached::new(
                        Provider::MdbList,
                        CacheStatus::Cached,
                        projected.progress,
                    ));
                    projection.watched = Some(Cached::new(
                        Provider::MdbList,
                        CacheStatus::Cached,
                        projected.watched_items,
                    ));
                }
            }
        }
        if let Some(selected) = projection.progress.as_mut() {
            if let Some(cutoff) =
                continue_watching_cutoff_epoch_ms(settings.continue_watching_days_cap, now())
            {
                selected.rows.retain(|row| row.last_updated_epoch_ms >= cutoff);
            }
            selected.rows = continue_watching_entries(&selected.rows, 100);
        }
        Ok(projection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_storage::{Database, profile_setting_key};
    use serde_json::json;
    use std::sync::Arc;

    fn set(db: &Database, profile: i32, key: &str, value: serde_json::Value) {
        db.set_setting(&profile_setting_key(key, profile), &value.to_string())
            .unwrap();
    }

    #[tokio::test]
    async fn offline_tracker_projection_is_account_and_profile_scoped() {
        // Disposable databases; provider credentials below are synthetic and there is no listener,
        // HTTP client use, OS credential-store access, or refresh on this read-only path.
        let db = Arc::new(Database::open_in_memory().unwrap());
        let selected = TrackingSettings {
            watch_progress_source: nuvio_trackers::tracking::WatchProgressSource::Simkl,
            library_source_mode: nuvio_trackers::tracking::LibrarySourceMode::Simkl,
            continue_watching_days_cap: 0,
            ..Default::default()
        };
        db.set_setting(
            &profile_setting_key(TRAKT_SETTINGS_STORAGE_KEY, 1),
            &selected.encode(),
        )
        .unwrap();
        db.set_setting(
            &profile_setting_key(simkl_auth::ACCESS_TOKEN_KEY, 1),
            "offline-only-fixture-token",
        )
        .unwrap();
        set(
            &db,
            1,
            simkl_auth::METADATA_KEY,
            json!({"accountId": 18, "hasFetchedUserSettings": true}),
        );
        let snapshot = json!({
            "schemaVersion": 1, "isInitialized": true,
            "entries": [{"mediaType": "movies", "status":"watching", "movie":{"title":"Private Fiction Fixture","ids":{"imdb":"tt1234567","simkl":42}}}],
            "playback": [{"id":101,"type":"movie","progress":42.0,"paused_at":"2026-01-03T11:00:00Z","movie":{"title":"Private Fiction Fixture","runtime":108,"ids":{"imdb":"tt1234567","simkl":42}}}]
        });
        set(&db, 1, SYNC_PAYLOAD_KEY, snapshot.clone());
        let profile = Data::new(db.clone(), 1, 1).unwrap();
        let other_profile = Data::new(db.clone(), 2, 1).unwrap();
        let other_account = Data::new(Arc::new(Database::open_in_memory().unwrap()), 1, 1).unwrap();
        let view = profile.offline_tracking().unwrap();
        let progress = view.progress.unwrap();
        assert_eq!(progress.status, CacheStatus::Cached);
        assert_eq!(progress.rows[0].title, "Private Fiction Fixture");
        assert_eq!(view.library.unwrap().rows[0].name, "Private Fiction Fixture");
        assert!(other_profile.offline_tracking().unwrap().progress.is_none());
        assert!(other_account.offline_tracking().unwrap().library.is_none());
        assert_eq!(
            db.get_setting(&profile_setting_key(SYNC_PAYLOAD_KEY, 1))
                .unwrap()
                .as_deref(),
            Some(snapshot.to_string().as_str())
        );
        db.remove_setting(&profile_setting_key(simkl_auth::ACCESS_TOKEN_KEY, 1))
            .unwrap();
        let disconnected = profile.offline_tracking().unwrap().progress.unwrap();
        assert_eq!(disconnected.status, CacheStatus::Disconnected);
        assert!(disconnected.rows.is_empty());
    }

    #[tokio::test]
    async fn mdblist_checks_saved_tracker_identity_and_distinguishes_empty_from_missing() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let profile = Data::new(db.clone(), 1, 1).unwrap();
        set(
            &db,
            1,
            TRAKT_SETTINGS_STORAGE_KEY,
            json!({"watchProgressSource":"MDBLIST","librarySourceMode":"MDBLIST"}),
        );
        set(
            &db,
            1,
            "mdblist_auth_payload",
            json!({
                "tokens": {"accessToken":"fixture", "refreshToken":"fixture", "expiresAtEpochMs":0},
                "user":{"user_id": 41,"is_supporter":false}
            }),
        );
        let get = || profile.offline_tracking().unwrap().progress.unwrap();
        assert_eq!(get().status, CacheStatus::Unavailable);
        set(
            &db,
            1,
            "mdblist_sync_snapshot",
            json!({"accountId": 42,"isInitialized": true}),
        );
        assert_eq!(get().status, CacheStatus::Unverified);
        assert!(get().rows.is_empty());
        set(
            &db,
            1,
            "mdblist_sync_snapshot",
            json!({"accountId": 41,"isInitialized": true}),
        );
        assert_eq!(get().status, CacheStatus::Cached);
        assert!(get().rows.is_empty());
    }

    #[tokio::test]
    async fn trakt_uses_library_snapshot_but_not_enrichment_as_progress() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let profile = Data::new(db.clone(), 1, 1).unwrap();
        set(
            &db,
            1,
            TRAKT_SETTINGS_STORAGE_KEY,
            json!({"watchProgressSource":"TRAKT","librarySourceMode":"TRAKT"}),
        );
        set(
            &db,
            1,
            "trakt_auth_state",
            json!({"accessToken":"fixture", "refreshToken":"fixture"}),
        );
        let tab = nuvio_trackers::trakt_library::watchlist_tab();
        let item = LibraryItem {
            id: "tt1234567".into(),
            kind: "movie".into(),
            name: "Private Trakt Fixture".into(),
            ..Default::default()
        };
        let bucket = tab.key.clone();
        set(
            &db,
            1,
            TRAKT_LIBRARY_STORAGE_KEY,
            json!({"listTabs":[tab], "entriesByList":{(bucket):[item]}}),
        );
        set(
            &db,
            1,
            "cw_enrichment_cache_trakt",
            json!({"inProgress":[{"name":"not proof of a progress record"}]}),
        );
        let cached = profile.offline_tracking().unwrap();
        assert_eq!(cached.progress.unwrap().status, CacheStatus::Unavailable);
        let library = cached.library.unwrap();
        assert_eq!(library.status, CacheStatus::Cached);
        assert_eq!(library.rows[0].name, "Private Trakt Fixture");
    }
}
