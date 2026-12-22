//! Other services' ratings of a title through MDBList (`MdbListMetadataService`), and the details
//! that complete the featured titles (`HomeHeroMetaRepository`).
use super::{Data, MetaDetails, MetaPreview};
use nuvio_core::meta::MetaExternalRating;
use nuvio_net::{HttpClient, NetConfig};
use nuvio_trackers::mdblist::{
    api::MdbListApiClient,
    auth::{MdbListAuthPersistence, MdbListAuthRepository, MdbListAuthStore},
    http::{MdbListConfiguration, MdbListHttpClient, MdbListNetworkEngine},
    ratings::{
        ENRICH_TIMEOUT, MdbListRatingsClient, MdbListRatingsRepository, MdbListSettings, external_ratings,
        should_fetch_for_meta,
    },
};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

type Repository = Arc<MdbListRatingsRepository<MdbListNetworkEngine>>;

/// Ratings are asked for with the profile's own key. A connected account needs the tracker that
/// keeps its session alive, so it is neither read nor written here.
struct NoAccount;
impl MdbListAuthPersistence for NoAccount {
    fn read(&self, _: i32) -> Option<String> {
        None
    }
    fn write(&self, _: i32, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn clear(&self) {}
}

/// Answers are kept for the session, each under the key it was asked with.
fn repository() -> Option<Repository> {
    static REPOSITORY: OnceLock<Option<Repository>> = OnceLock::new();
    REPOSITORY
        .get_or_init(|| {
            let configuration = MdbListConfiguration::new("", env!("CARGO_PKG_VERSION"));
            let network = HttpClient::api(NetConfig::default()).ok()?;
            let engine = MdbListNetworkEngine::new(configuration.clone(), network);
            let now = || Arc::new(super::now) as Arc<dyn Fn() -> i64 + Send + Sync>;
            let http = Arc::new(MdbListHttpClient::new(
                engine,
                now(),
                Arc::new(|ms| Box::pin(tokio::time::sleep(Duration::from_millis(ms.max(0) as u64)))),
            ));
            let store = Arc::new(MdbListAuthStore::new(Arc::new(NoAccount), 0));
            let auth = MdbListAuthRepository::new(http.clone(), configuration, store.clone(), now());
            let api = MdbListApiClient::new(http.clone(), Arc::new(auth), store.clone());
            Some(Arc::new(MdbListRatingsRepository::new(
                MdbListRatingsClient::new(http, Arc::new(api), store),
            )))
        })
        .clone()
}

/// What the profile's settings say about the ratings on Home's banner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BannerRatings {
    services: MdbListSettings,
    /// The IMDb rating shows where no service's ratings do.
    pub(crate) overall: bool,
}
impl BannerRatings {
    fn shown(&self) -> bool {
        self.services.is_active() && self.services.show_on_hero
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BannerMeta {
    pub(crate) details: Option<Arc<MetaDetails>>,
    pub(crate) ratings: Vec<MetaExternalRating>,
}

/// The ratings of an open title. While they are on, they stand in for its IMDb rating.
#[derive(Clone, Debug, Default)]
pub(crate) struct TitleRatings {
    pub(crate) active: bool,
    pub(crate) ratings: Vec<MetaExternalRating>,
}

impl Data {
    pub(crate) async fn title_ratings(&self, m: &MetaDetails) -> TitleRatings {
        let settings = MdbListSettings::load(|key| self.preference(key).ok().flatten());
        if !settings.is_active() {
            return TitleRatings::default();
        }
        TitleRatings {
            active: true,
            ratings: ratings(&m.id, &m.kind, &m.id, m.imdb_id.as_deref(), &settings).await,
        }
    }

    pub(crate) fn banner_ratings(&self) -> super::Result<BannerRatings> {
        let screen = self.preference(nuvio_core::meta_screen::STORAGE_KEY)?;
        Ok(BannerRatings {
            services: MdbListSettings::load(|key| self.preference(key).ok().flatten()),
            overall: nuvio_core::meta_screen::MetaScreenSettings::decode(screen.as_deref())
                .show_overall_ratings,
        })
    }

    /// `loadItem`: the details of one featured title and its ratings, if the banner shows them.
    pub(crate) async fn banner_meta(&self, item: &MetaPreview, settings: &BannerRatings) -> BannerMeta {
        let wanted = settings.shown();
        let services = &settings.services;
        if wanted && should_fetch_for_meta(&item.id, &item.id, None, services) {
            let (details, ratings) = tokio::join!(
                self.meta(&item.kind, &item.id),
                ratings(&item.id, &item.kind, &item.id, None, services)
            );
            return BannerMeta {
                details: details.ok().map(Arc::new),
                ratings,
            };
        }
        let details = self.meta(&item.kind, &item.id).await.ok();
        let ratings = match &details {
            Some(m) if wanted => ratings(&m.id, &m.kind, &item.id, m.imdb_id.as_deref(), services).await,
            _ => Vec::new(),
        };
        BannerMeta {
            details: details.map(Arc::new),
            ratings,
        }
    }
}

async fn ratings(
    id: &str,
    kind: &str,
    asked: &str,
    imdb: Option<&str>,
    settings: &MdbListSettings,
) -> Vec<MetaExternalRating> {
    let Some(repository) = repository() else {
        return Vec::new();
    };
    let answer = external_ratings(&repository, id, kind, asked, imdb, settings);
    match tokio::time::timeout(ENRICH_TIMEOUT, answer).await {
        Ok(Ok(ratings)) => ratings,
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_banner_shows_ratings_only_with_a_key_and_its_own_switch() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = Data::new(db, 1, 1).unwrap();
        assert!(!data.banner_ratings().unwrap().shown());
        assert!(data.banner_ratings().unwrap().overall);
        for key in ["mdblist_enabled", "mdblist_show_on_hero"] {
            data.put_preference(key, Some("true")).unwrap();
        }
        assert!(!data.banner_ratings().unwrap().shown());
        data.put_preference("mdblist_api_key", Some("made-up")).unwrap();
        assert!(data.banner_ratings().unwrap().shown());
    }
}
