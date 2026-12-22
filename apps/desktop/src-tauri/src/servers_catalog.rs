//! `ServerCatalog.kt`: home rows and paged catalogs backed by media servers.

use nuvio_addons::CatalogPage;
use nuvio_core::addons::{AddonCatalog, AddonExtraProperty, AddonManifest};
use nuvio_core::meta::{MetaDetails, MetaPreview};
use nuvio_engines::servers::matcher::catalog_ids;
use nuvio_engines::servers::models::{
    ServerCapability, ServerError, ServerFailure, ServerItemRef, ServerLibrary, ServerMediaKind, ServerTitle,
};
use serde::Serialize;

use crate::api::ApiState;
use crate::auth::ActiveApi;
use crate::servers::{call, connection, provider_for_connection, repository_revision, source_label};

pub(crate) const SERVER_CATALOG_PAGE_SIZE: usize = 50;
pub(crate) const SERVER_SHELF_LIMIT: usize = 18;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLibraryRef {
    pub connection_id: String,
    pub connection_name: String,
    pub addon_name: String,
    pub title: String,
    pub library: ServerLibrary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLibrarySection {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub addon_name: String,
    pub connection_id: String,
    pub library_id: String,
    pub kind: String,
    pub manifest_url: String,
    pub items: Vec<MetaPreview>,
    pub raw_item_count: usize,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLibraryShelf {
    #[serde(rename = "ref")]
    pub reference: ServerLibraryRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<ServerLibrarySection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCollectionTarget {
    pub connection_id: String,
    pub collection_id: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerHomeDefinition {
    pub key: String,
    pub default_title: String,
    pub addon_name: String,
    pub manifest_url: String,
    pub owner: String,
    pub catalog: AddonCatalog,
    pub resume: bool,
    pub connection_name: String,
}

fn key(connection_id: &str, library_id: &str) -> String {
    format!("server:{connection_id}:{library_id}")
}

fn catalog(kind: &str, id: &str, name: &str, paginated: bool) -> AddonCatalog {
    AddonCatalog {
        kind: kind.to_string(),
        id: id.to_string(),
        name: name.to_string(),
        extra: if paginated {
            vec![AddonExtraProperty {
                name: "skip".into(),
                is_required: false,
                options: Vec::new(),
                options_limit: None,
                default_value: None,
            }]
        } else {
            Vec::new()
        },
        extra_required: Vec::new(),
        show_in_home: None,
    }
}

pub(crate) fn home_definitions(api: &ApiState) -> Vec<ServerHomeDefinition> {
    let connections = crate::servers::load_connections(api);
    let mut library_rows = Vec::new();
    let mut resume_rows = Vec::new();
    let resume_label = "Continue watching";
    for connection in connections.iter().filter(|connection| connection.enabled) {
        let selected = connection.selected_libraries();
        let label = source_label(api, connection);
        for library in &selected {
            let title = format!("{} \u{00b7} {}", connection.name, library.name);
            library_rows.push(ServerHomeDefinition {
                key: key(&connection.id, &library.id),
                default_title: title.clone(),
                addon_name: label.clone(),
                manifest_url: format!("server:{}", connection.id),
                owner: format!("server:{}", connection.id),
                catalog: catalog(library.kind.content_type(), &library.id, &title, true),
                resume: false,
                connection_name: connection.name.clone(),
            });
        }
        let supports_resume = provider_for_connection(api, connection)
            .is_some_and(|provider| provider.supports(ServerCapability::UserStateRead));
        if !selected.is_empty() && supports_resume {
            let title = format!("{} \u{00b7} {resume_label}", connection.name);
            resume_rows.push(ServerHomeDefinition {
                key: key(&connection.id, "resume"),
                default_title: title.clone(),
                addon_name: label,
                manifest_url: format!("server:{}", connection.id),
                owner: format!("server:{}", connection.id),
                catalog: catalog(ServerMediaKind::Movie.content_type(), "resume", &title, false),
                resume: true,
                connection_name: connection.name.clone(),
            });
        }
    }
    resume_rows.extend(library_rows);
    resume_rows
}

pub(crate) fn catalog_preview(title: ServerTitle, manifests: &[AddonManifest]) -> MetaPreview {
    let mut preview = title.preview;
    if preview.kind == ServerMediaKind::Collection.content_type() {
        return preview;
    }
    let ids = catalog_ids(&title.external_ids);
    let chosen = manifests
        .iter()
        .find_map(|manifest| {
            ids.iter()
                .find(|id| manifest.supports_resource("meta", &preview.kind, id))
                .cloned()
        })
        .or_else(|| ids.iter().find(|id| id.starts_with("tmdb:")).cloned());
    if let Some(id) = chosen {
        preview.id = id;
    }
    preview
}

pub(crate) async fn catalog_page(
    api: &ApiState,
    connection_id: &str,
    catalog_id: &str,
    skip: usize,
    limit: usize,
) -> Result<CatalogPage, ServerError> {
    let connection = connection(api, connection_id).ok_or(ServerError::Failure(ServerFailure::NotFound))?;
    if !connection.enabled {
        return Err(ServerError::Failure(ServerFailure::Unreachable));
    }
    let collection_id = catalog_id.strip_prefix("collection:").map(str::to_string);
    let library = if catalog_id == "resume" || collection_id.is_some() {
        None
    } else {
        let library = connection
            .libraries
            .iter()
            .find(|library| library.id == catalog_id)
            .cloned();
        Some(library.ok_or(ServerError::Failure(ServerFailure::NotFound))?)
    };
    let connection_id = connection_id.to_string();
    let catalog_id = catalog_id.to_string();
    let is_resume_page = catalog_id == "resume";
    let page = call(api, &connection_id, |provider, session| {
        let library = library.clone();
        let collection_id = collection_id.clone();
        let catalog_id = catalog_id.clone();
        async move {
            if catalog_id == "resume" {
                let items = if skip > 0 {
                    Vec::new()
                } else {
                    provider.resume_items(&session, limit).await?
                };
                return Ok(nuvio_engines::servers::models::ServerPage {
                    items,
                    total_count: None,
                });
            }
            if let Some(collection_id) = collection_id {
                return provider
                    .collection_page(&session, &collection_id, skip, limit)
                    .await;
            }
            match library {
                Some(library) => provider.library_page(&session, &library, skip, limit).await,
                None => Err(ServerError::Failure(ServerFailure::NotFound)),
            }
        }
    })
    .await?;
    let manifests = if connection.use_catalog_metadata {
        api.repository().active_manifests().unwrap_or_default()
    } else {
        Vec::new()
    };
    let raw_item_count = page.items.len();
    let loaded = skip + raw_item_count;
    let total_count = page.total_count;
    let has_more = if is_resume_page {
        false
    } else {
        raw_item_count > 0
            && match total_count {
                Some(total) => loaded < total as usize,
                None => raw_item_count >= limit,
            }
    };
    let items = page
        .items
        .into_iter()
        .map(|title| catalog_preview(title, &manifests))
        .collect();
    Ok(CatalogPage {
        items,
        raw_item_count,
        next_skip: has_more.then_some(loaded),
        has_more: Some(has_more),
    })
}

pub(crate) async fn meta_details(api: &ApiState, item_id: &str) -> Result<MetaDetails, ServerError> {
    Ok(server_details(api, item_id).await?.meta)
}

pub(crate) async fn server_details(
    api: &ApiState,
    item_id: &str,
) -> Result<nuvio_engines::servers::models::ServerItemDetails, ServerError> {
    let reference =
        ServerItemRef::parse(Some(item_id)).ok_or(ServerError::Failure(ServerFailure::NotFound))?;
    let connection =
        connection(api, &reference.connection_id).ok_or(ServerError::Failure(ServerFailure::NotFound))?;
    if !connection.enabled {
        return Err(ServerError::Failure(ServerFailure::Unreachable));
    }
    let item_id = reference.item_id.clone();
    let details = call(api, &reference.connection_id, |provider, session| {
        let item_id = item_id.clone();
        async move { provider.details(&session, &item_id).await }
    })
    .await?;
    let mut details = details;
    if details.meta.imdb_id.is_none() {
        details.meta.imdb_id = details.external_ids.imdb.clone();
    }
    Ok(details)
}

/// `ServerCatalog.libraries()`: selected libraries of enabled connections in repository order.
/// `ServerCatalog.titleLibraries()`: non-collection libraries, used by Discover sources.
pub(crate) fn title_libraries(api: &ApiState) -> Vec<ServerLibraryRef> {
    libraries(api)
        .into_iter()
        .filter(|reference| reference.library.kind != ServerMediaKind::Collection)
        .collect()
}

pub(crate) fn libraries(api: &ApiState) -> Vec<ServerLibraryRef> {
    let mut out = Vec::new();
    for connection in crate::servers::load_connections(api)
        .into_iter()
        .filter(|connection| connection.enabled)
    {
        let label = source_label(api, &connection);
        for library in connection.selected_libraries() {
            out.push(ServerLibraryRef {
                connection_id: connection.id.clone(),
                connection_name: connection.name.clone(),
                addon_name: label.clone(),
                title: format!("{} \u{00b7} {}", connection.name, library.name),
                library,
            });
        }
    }
    out
}

pub(crate) async fn library_section(
    api: &ApiState,
    reference: &ServerLibraryRef,
    limit: usize,
) -> Result<ServerLibrarySection, ServerError> {
    let page = catalog_page(api, &reference.connection_id, &reference.library.id, 0, limit).await?;
    Ok(ServerLibrarySection {
        key: key(&reference.connection_id, &reference.library.id),
        title: reference.title.clone(),
        subtitle: reference.addon_name.clone(),
        addon_name: reference.addon_name.clone(),
        connection_id: reference.connection_id.clone(),
        library_id: reference.library.id.clone(),
        kind: reference.library.kind.content_type().to_string(),
        manifest_url: format!("server:{}", reference.connection_id),
        items: page.items,
        raw_item_count: page.raw_item_count,
        has_more: page.next_skip.is_some(),
    })
}

/// `loadServerShelves()`: one concurrent request per selected library, preserving order.
/// Cancellation propagates like upstream's `CancellationException` instead of becoming a card.
pub(crate) async fn library_shelves(
    api: &ApiState,
    limit: usize,
) -> Result<Vec<ServerLibraryShelf>, ServerError> {
    let references = libraries(api);
    let loads = references.into_iter().map(|reference| async move {
        match library_section(api, &reference, limit).await {
            Ok(section) => Ok(ServerLibraryShelf {
                reference,
                section: Some(section),
                failure: None,
            }),
            Err(ServerError::Cancelled) => Err(ServerError::Cancelled),
            Err(error) => Ok(ServerLibraryShelf {
                reference,
                section: None,
                failure: Some(crate::servers::failure_code(error.failure()).to_string()),
            }),
        }
    });
    let results: Vec<Result<ServerLibraryShelf, ServerError>> = futures::future::join_all(loads).await;
    let mut shelves = Vec::new();
    for result in results {
        match result {
            Ok(shelf) => shelves.push(shelf),
            Err(ServerError::Cancelled) => return Err(ServerError::Cancelled),
            Err(_) => {}
        }
    }
    Ok(shelves)
}

/// `ServerCatalog.collectionTarget(meta)`: a collection card opens its contents as a catalog.
pub(crate) fn collection_target(api: &ApiState, meta_id: &str, kind: &str) -> Option<ServerCollectionTarget> {
    if kind != ServerMediaKind::Collection.content_type() {
        return None;
    }
    let reference = ServerItemRef::parse(Some(meta_id))?;
    let subtitle = crate::servers::connection(api, &reference.connection_id)
        .map(|connection| source_label(api, &connection))
        .unwrap_or_default();
    Some(ServerCollectionTarget {
        connection_id: reference.connection_id,
        collection_id: format!("collection:{}", reference.item_id),
        subtitle,
    })
}

#[tauri::command]
pub async fn servers_library_shelves(
    api: ActiveApi,
    limit: Option<usize>,
) -> Result<Vec<ServerLibraryShelf>, String> {
    let _ = repository_revision(&api);
    let limit = limit.unwrap_or(SERVER_SHELF_LIMIT).max(1);
    match library_shelves(&api, limit).await {
        Ok(shelves) => Ok(shelves),
        Err(ServerError::Cancelled) => Err(crate::servers::CANCELLED_CODE.to_string()),
        Err(error) => Err(crate::servers::failure_code(error.failure()).to_string()),
    }
}

#[tauri::command]
pub async fn servers_title_libraries(api: ActiveApi) -> Vec<ServerLibraryRef> {
    let _ = repository_revision(&api);
    title_libraries(&api)
}

#[tauri::command]
pub async fn servers_collection_target(
    api: ActiveApi,
    id: String,
    kind: String,
) -> Option<ServerCollectionTarget> {
    collection_target(&api, &id, &kind)
}

#[tauri::command]
pub async fn servers_home_definitions(api: ActiveApi) -> Result<Vec<ServerHomeDefinition>, String> {
    let _ = repository_revision(&api);
    Ok(home_definitions(&api))
}
