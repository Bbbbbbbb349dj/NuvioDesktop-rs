//! `SearchRepository` server sections backed by `ServerCatalog.searchTargets`/`searchSection`.

use nuvio_core::meta::MetaPreview;
use nuvio_engines::servers::models::{ServerCapability, ServerError, ServerMediaKind};
use serde::Serialize;

use crate::api::ApiState;
use crate::auth::ActiveApi;
use crate::servers::{
    CANCELLED_CODE, call, failure_code, load_connections, provider_for_connection, source_label,
};
use crate::servers_catalog::catalog_preview;

const SERVER_SEARCH_LIMIT: usize = 30;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSearchSection {
    pub key: String,
    pub connection_name: String,
    pub kind: String,
    pub addon_name: String,
    pub items: Vec<MetaPreview>,
    /// `ServerFailure` code when this target's search failed. Upstream each target is a loader of
    /// its own (`SearchRepository.kt:140-150`): an empty or failed one counts as a failure, so it
    /// is returned rather than dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub(crate) async fn search(api: &ApiState, query: &str) -> Result<Vec<ServerSearchSection>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let connections = load_connections(api);
    let manifests = api.repository().active_manifests().unwrap_or_default();
    let mut targets = Vec::new();
    for connection in connections.into_iter().filter(|connection| connection.enabled) {
        let Some(provider) = provider_for_connection(api, &connection) else {
            continue;
        };
        if !provider.supports(ServerCapability::Search) {
            continue;
        }
        for kind in [ServerMediaKind::Movie, ServerMediaKind::Series] {
            let libraries = connection.selected_libraries_for(kind);
            if libraries.is_empty() {
                continue;
            }
            targets.push((connection.clone(), provider.clone(), kind, libraries));
        }
    }
    let searches = targets
        .into_iter()
        .map(|(connection, provider, kind, libraries)| {
            let query_owned = query.to_string();
            let manifests = manifests.clone();
            async move {
                let result = call(api, &connection.id, |_provider, session| {
                    let provider = provider.clone();
                    let libraries = libraries.clone();
                    let query_owned = query_owned.clone();
                    async move {
                        provider
                            .search(&session, kind, &libraries, &query_owned, SERVER_SEARCH_LIMIT)
                            .await
                    }
                })
                .await;
                let section = |items: Vec<MetaPreview>, error: Option<String>| ServerSearchSection {
                    key: format!(
                        "server:{}:search.{}:{}",
                        connection.id,
                        kind.content_type(),
                        query.to_lowercase()
                    ),
                    connection_name: connection.name.clone(),
                    kind: kind.content_type().to_string(),
                    addon_name: source_label(api, &connection),
                    items,
                    error,
                };
                let titles = match result {
                    Ok(titles) => titles,
                    Err(ServerError::Cancelled) => return None,
                    Err(error) => {
                        return Some(section(
                            Vec::new(),
                            Some(failure_code(error.failure()).to_string()),
                        ));
                    }
                };
                let items: Vec<MetaPreview> = titles
                    .into_iter()
                    .map(|title| {
                        if connection.use_catalog_metadata {
                            catalog_preview(title, &manifests)
                        } else {
                            title.preview
                        }
                    })
                    .collect();
                Some(section(items, None))
            }
        });
    // One entry per target, in target order (`ServerCatalog.searchTargets`); a cancelled search
    // has no entry.
    Ok(futures::future::join_all(searches)
        .await
        .into_iter()
        .flatten()
        .collect())
}

#[tauri::command]
pub async fn servers_search(api: ActiveApi, query: String) -> Result<Vec<ServerSearchSection>, String> {
    match search(&api, &query).await {
        Ok(sections) => Ok(sections),
        Err(error) if error == CANCELLED_CODE => Err(CANCELLED_CODE.to_string()),
        Err(error) => Err(error),
    }
}
