//! TMDB people, company/network browsing and credit-id resolution share the same metadata
//! client as the shipping application. Every request is scoped to the current profile.
use super::{Data, Result, err};
use nuvio_core::meta::MetaDetails;
use nuvio_metadata::tmdb::{
    TmdbService, TmdbSettings, TmdbSettingsPatch,
    metadata::{
        PersonDetail, TmdbEntityBrowseData, TmdbEntityKind, TmdbEntityMediaType, TmdbEntityRailPageResult,
        TmdbEntityRailType, TmdbMetadataService,
    },
    settings::API_KEY_KEY,
    tmdb_numeric_id,
};
use nuvio_net::{HttpClient, NetConfig};
use nuvio_storage::profile_setting_key;
use std::{sync::Arc, time::Duration};

const REQUEST_TIME: Duration = Duration::from_secs(8);
const ENRICH_TIME: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) struct MetadataClient(Arc<TmdbMetadataService>);
impl MetadataClient {
    pub(super) fn new() -> Result<Self> {
        let http = HttpClient::new(NetConfig::default()).map_err(err)?;
        Ok(Self(Arc::new(TmdbMetadataService::new(TmdbService::new(http)))))
    }

    /// TMDB itself, for its lists.
    pub(super) fn tmdb(&self) -> &TmdbService {
        self.0.ids()
    }

    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(crate) fn fixture(base: &str) -> Self {
        let url = url::Url::parse(base).unwrap();
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(url.scheme(), "http");
        assert!(url.path().ends_with('/'));
        let http = HttpClient::new(NetConfig::default()).unwrap();
        Self(Arc::new(TmdbMetadataService::new(TmdbService::with_base(
            http, base,
        ))))
    }
}

/// Display-safe settings. Never hand a stored key to the renderer or include it in Debug output.
#[derive(Clone, Debug)]
pub(crate) struct MetadataPreferences {
    pub enabled: bool,
    pub has_personal_key: bool,
    pub has_bundled_key: bool,
    pub language: String,
}

fn bundled_key() -> &'static str {
    option_env!("TMDB_API_KEY").unwrap_or_default().trim()
}

fn valid_api_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 256
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

fn supports_metadata(kind: &str) -> bool {
    matches!(kind, "movie" | "series" | "tv")
}

impl Data {
    fn tmdb_settings(&self) -> Result<TmdbSettings> {
        // Check the scoped profile handle before metadata can be returned from memory caches.
        self.db
            .get_setting(&profile_setting_key("tmdb_enabled", self.profile))
            .map_err(err)?;
        Ok(TmdbSettings::load(|k| {
            self.db
                .get_setting(&profile_setting_key(k, self.profile))
                .ok()
                .flatten()
        }))
    }

    fn authorized_metadata(&self) -> Result<TmdbSettings> {
        let settings = self.tmdb_settings()?;
        if !settings.enabled {
            return Err("Turn on TMDB Enrichment in Settings to use this feature.".into());
        }
        let key = settings.effective_api_key(bundled_key());
        if key.is_empty() {
            return Err("Add a TMDB API key in Settings to use this feature.".into());
        }
        if !valid_api_key(key) {
            return Err("Replace the invalid TMDB API key in Settings.".into());
        }
        Ok(settings)
    }

    /// A `tmdb:` title is found by its id with the key alone, also while details come from elsewhere
    /// (`meta_open_id`, `tryFetchTmdbFallbackMeta`).
    fn title_metadata(&self) -> Option<TmdbSettings> {
        let settings = self.tmdb_settings().ok()?;
        valid_api_key(settings.effective_api_key(bundled_key())).then_some(settings)
    }

    /// The key and the language TMDB's lists are read with. They need the key only: the release
    /// shows them also while its details come from elsewhere.
    pub(super) fn tmdb_lists(&self) -> Result<(String, String)> {
        let settings = self.tmdb_settings()?;
        let key = settings.effective_api_key(bundled_key());
        if !valid_api_key(key) {
            return Err("Add a TMDB API key in Settings to use this feature.".into());
        }
        let language = nuvio_metadata::tmdb::settings::normalize_tmdb_language(Some(&settings.language));
        Ok((key.to_owned(), language))
    }

    pub(crate) fn metadata_preferences(&self) -> Result<MetadataPreferences> {
        let current = self.tmdb_settings()?;
        Ok(MetadataPreferences {
            enabled: current.enabled,
            has_personal_key: !current.api_key.is_empty(),
            has_bundled_key: !bundled_key().is_empty(),
            language: current.language,
        })
    }

    pub(crate) fn change_metadata_preferences(
        &self,
        patch: TmdbSettingsPatch,
    ) -> Result<MetadataPreferences> {
        let current = self.tmdb_settings()?;
        if patch
            .api_key
            .as_ref()
            .is_some_and(|k| !k.is_empty() && !valid_api_key(k))
        {
            return Err("Enter a TMDB API key using letters, numbers, dots, underscores or dashes.".into());
        }
        let writes = patch.writes(&current);
        for (key, value) in writes.writes {
            let scoped = profile_setting_key(key, self.profile);
            if key == API_KEY_KEY && value.is_empty() {
                // Storage's secret removal already scrubs SQLite and the WAL.
                self.db.remove_setting(&scoped).map_err(err)?;
            } else {
                self.db.set_setting(&scoped, &value).map_err(err)?;
            }
        }
        self.metadata_preferences()
    }

    pub(crate) async fn person_metadata(&self, id: i64, prefer_crew: bool) -> Result<PersonDetail> {
        if id <= 0 {
            return Err("No TMDB person identifier was provided.".into());
        }
        let settings = self.authorized_metadata()?;
        tokio::time::timeout(
            REQUEST_TIME,
            self.metadata.0.fetch_person_detail(
                &settings,
                settings.effective_api_key(bundled_key()),
                id,
                Some(prefer_crew),
            ),
        )
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "TMDB did not provide credits for this person.".into())
    }

    pub(crate) async fn entity_metadata(
        &self,
        kind: TmdbEntityKind,
        id: i64,
        source: &str,
        name: &str,
    ) -> Result<TmdbEntityBrowseData> {
        if id <= 0 {
            return Err("No TMDB company or network identifier was provided.".into());
        }
        let settings = self.authorized_metadata()?;
        tokio::time::timeout(
            REQUEST_TIME,
            self.metadata.0.fetch_entity_browse(
                &settings,
                settings.effective_api_key(bundled_key()),
                kind,
                id,
                source,
                Some(name),
            ),
        )
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "TMDB did not provide titles for this company or network.".into())
    }

    pub(crate) async fn entity_rail_page(
        &self,
        kind: TmdbEntityKind,
        id: i64,
        media: TmdbEntityMediaType,
        rail: TmdbEntityRailType,
        page: u32,
    ) -> Result<TmdbEntityRailPageResult> {
        if id <= 0 || !(2..=10).contains(&page) {
            return Err("No more titles.".into());
        }
        let settings = self.authorized_metadata()?;
        let language = nuvio_metadata::tmdb::settings::normalize_tmdb_language(Some(&settings.language));
        tokio::time::timeout(
            REQUEST_TIME,
            self.metadata.0.fetch_entity_rail_page(
                settings.effective_api_key(bundled_key()),
                kind,
                id,
                media,
                rail,
                &language,
                page,
            ),
        )
        .await
        .map_err(|_| "TMDB did not respond in time.".into())
    }

    /// Keep a typed TMDB id if there is no verified cross-provider mapping.
    pub(super) async fn metadata_lookup_id(&self, kind: &str, id: &str) -> String {
        if !supports_metadata(kind) {
            return id.into();
        }
        let Some(id_number) = tmdb_numeric_id(id).filter(|n| *n > 0) else {
            return id.into();
        };
        let Some(settings) = self.title_metadata() else {
            return id.into();
        };
        tokio::time::timeout(
            ENRICH_TIME,
            self.metadata
                .0
                .ids()
                .tmdb_to_imdb(settings.effective_api_key(bundled_key()), id_number, kind),
        )
        .await
        .ok()
        .flatten()
        .filter(|v| v.len() > 2 && v.starts_with("tt") && v[2..].chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| id.into())
    }

    /// The TMDB id a plugin provider is asked for, and the key it may use (`ensureTmdbId`).
    pub(super) async fn plugin_title_id(&self, content: &str, kind: &str) -> (String, String) {
        let content = content.trim();
        let key = self
            .tmdb_settings()
            .map(|settings| settings.effective_api_key(bundled_key()).to_owned())
            .unwrap_or_default();
        let found = if content.is_empty() {
            None
        } else {
            self.metadata.0.ids().ensure_tmdb_id(&key, content, kind, None).await
        };
        (found.unwrap_or_else(|| content.to_owned()), key)
    }

    pub(super) async fn enrich_metadata(&self, meta: MetaDetails, id: &str) -> MetaDetails {
        if !supports_metadata(&meta.kind) {
            return meta;
        }
        let Ok(settings) = self.authorized_metadata() else {
            return meta;
        };
        tokio::time::timeout(
            ENRICH_TIME,
            self.metadata.0.enrich_meta(
                meta.clone(),
                id,
                &settings,
                settings.effective_api_key(bundled_key()),
                false,
            ),
        )
        .await
        .unwrap_or(meta)
    }

    pub(super) async fn standalone_metadata(&self, kind: &str, id: &str) -> Option<MetaDetails> {
        if !supports_metadata(kind) {
            return None;
        }
        tmdb_numeric_id(id).filter(|n| *n > 0)?;
        let settings = self.title_metadata()?;
        tokio::time::timeout(
            ENRICH_TIME,
            self.metadata.0.fetch_standalone_meta(
                kind,
                id,
                &settings,
                settings.effective_api_key(bundled_key()),
            ),
        )
        .await
        .ok()
        .flatten()
    }
}
