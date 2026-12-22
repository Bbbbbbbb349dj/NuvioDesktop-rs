//! TMDB and Trakt collection folder sources: `TmdbCollectionSourceResolver` and
//! `TraktPublicListSourceResolver` for the folder screen, the source catalog, the Home hero
//! fallback and the collection editor's pickers.

use nuvio_core::collections::{
    CollectionSource, CollectionSourceError, CollectionSourcePage, TmdbCollectionSourceType,
};
use nuvio_metadata::tmdb::collection_source::{
    TmdbCollectionSearchResult, TmdbCollectionSourceResolver, TmdbCompanySearchResult,
    TmdbSourceImportMetadata, presets,
};
use nuvio_metadata::tmdb::normalize_tmdb_language;
use nuvio_trackers::trakt_public_list::{
    TraktPublicListImportMetadata, TraktPublicListResolver, TraktPublicListSearchResult,
};

use crate::api::ApiState;
use crate::auth::ActiveApi;

/// The effective TMDB key (personal over built-in) and the normalized TMDB language.
fn tmdb_parameters(api: &ApiState) -> (String, String) {
    let settings = crate::tmdb::load(api);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    (api_key, normalize_tmdb_language(Some(&settings.language)))
}

async fn with_tmdb<T>(api: &ApiState, run: impl AsyncFnOnce(&TmdbCollectionSourceResolver<'_>) -> T) -> T {
    let (api_key, language) = tmdb_parameters(api);
    let resolver = TmdbCollectionSourceResolver {
        service: api.tmdb.ids(),
        api_key: &api_key,
        language: &language,
    };
    run(&resolver).await
}

async fn with_trakt<T>(api: &ApiState, run: impl AsyncFnOnce(&TraktPublicListResolver<'_>) -> T) -> T {
    let base_url = crate::trakt::base_url();
    let client_id = crate::trakt::credentials().client_id;
    let resolver = TraktPublicListResolver {
        http: api.addon_client().http(),
        base_url: &base_url,
        client_id: &client_id,
    };
    run(&resolver).await
}

/// `resolve(source, page)` of the source's provider (`CatalogRepository.fetchCollectionSourcePage`,
/// `FolderDetailRepository.loadTabPage`, `resolveCollectionHeroItems`). An addon source is not
/// resolved here (`catalog_load_failed`).
#[tauri::command]
pub async fn collection_source_page(
    api: ActiveApi,
    source: CollectionSource,
    page: u32,
) -> Result<CollectionSourcePage, CollectionSourceError> {
    let page = page.max(1);
    if source.is_tmdb() {
        with_tmdb(&api, async |resolver| resolver.resolve(&source, page).await).await
    } else if source.is_trakt() {
        with_trakt(&api, async |resolver| resolver.resolve(&source, page).await).await
    } else {
        Err(CollectionSourceError::key("catalog_load_failed"))
    }
}

/// `TmdbCollectionSourceResolver.importMetadata`.
#[tauri::command]
pub async fn collections_tmdb_import_metadata(
    api: ActiveApi,
    source_type: String,
    id: i64,
) -> Result<TmdbSourceImportMetadata, CollectionSourceError> {
    let source_type =
        TmdbCollectionSourceType::parse(&source_type).unwrap_or(TmdbCollectionSourceType::Discover);
    with_tmdb(&api, async |resolver| {
        resolver.import_metadata(source_type, id).await
    })
    .await
}

/// `TmdbCollectionSourceResolver.searchCompanies`.
#[tauri::command]
pub async fn collections_tmdb_search_companies(
    api: ActiveApi,
    query: String,
) -> Vec<TmdbCompanySearchResult> {
    with_tmdb(&api, async |resolver| resolver.search_companies(&query).await).await
}

/// `TmdbCollectionSourceResolver.searchCollections`.
#[tauri::command]
pub async fn collections_tmdb_search_collections(
    api: ActiveApi,
    query: String,
) -> Vec<TmdbCollectionSearchResult> {
    with_tmdb(&api, async |resolver| resolver.search_collections(&query).await).await
}

/// `TmdbCollectionSourceResolver.presets`: the sources of the Presets mode.
#[tauri::command]
pub async fn collections_tmdb_presets() -> Vec<CollectionSource> {
    presets()
}

/// `TraktPublicListSourceResolver.listImportMetadata`.
#[tauri::command]
pub async fn collections_trakt_list_import_metadata(
    api: ActiveApi,
    input: String,
) -> Result<TraktPublicListImportMetadata, CollectionSourceError> {
    with_trakt(&api, async |resolver| resolver.list_import_metadata(&input).await).await
}

/// `TraktPublicListSourceResolver.searchPublicLists`.
#[tauri::command]
pub async fn collections_trakt_search_lists(
    api: ActiveApi,
    query: String,
) -> Result<Vec<TraktPublicListSearchResult>, CollectionSourceError> {
    with_trakt(&api, async |resolver| resolver.search_public_lists(&query).await).await
}

/// `trendingPublicLists` (`trending`) or `popularPublicLists`.
#[tauri::command]
pub async fn collections_trakt_prominent_lists(
    api: ActiveApi,
    trending: bool,
) -> Result<Vec<TraktPublicListSearchResult>, CollectionSourceError> {
    with_trakt(&api, async |resolver| resolver.prominent_lists(trending).await).await
}
