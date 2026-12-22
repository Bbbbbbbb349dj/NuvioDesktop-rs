//! `TraktWatchedSyncAdapter`: the Trakt watched history provider. `pull` reads the watched
//! movies and the shared shows snapshot; `push` and `delete` write `/sync/history`, retrying
//! episodes with the Trakt numbering when the addon numbering was not found. The rules live in
//! `nuvio_trackers::trakt_watched`.

use nuvio_net::DEFAULT_RAW_RESPONSE_MAX_BYTES;
use nuvio_trackers::WatchedItem;
use nuvio_trackers::trakt::TraktClient;
use nuvio_trackers::trakt_progress::WATCHED_PAGE_LIMIT;
use nuvio_trackers::trakt_watched::{
    TraktHistoryRequest, TraktSyncIds, TraktWatchedMovie, TraktWatchedProjection, build_history_add,
    build_history_add_remapped, build_history_remove, build_history_remove_remapped, is_history_episode_item,
    parse_history_ids, project_trakt_watched, should_retry_history_add, should_retry_history_remove,
    should_sync_to_trakt_history,
};
use tauri::{AppHandle, Manager};

use crate::api::ApiState;

/// `pull`: the watched movies and shows as items (newest first) plus their alias keys. Without
/// a session the history is empty.
pub async fn pull(api: &ApiState) -> Result<TraktWatchedProjection, String> {
    // Without a session the history and its alias keys are empty.
    let Some((client, token)) = crate::trakt::authorized_client(api).await else {
        return Ok(TraktWatchedProjection::default());
    };
    let movies = crate::trakt_progress::fetch_watched_pages::<TraktWatchedMovie>(
        api,
        &client,
        &token,
        |page| format!("/sync/watched/movies?page={page}&limit={WATCHED_PAGE_LIMIT}"),
        "Trakt watched movies exceeded max pages",
    );
    let shows = crate::trakt_progress::watched_shows_snapshot(api, &client, &token);
    let (movies, shows) = futures::join!(movies, shows);
    // `pullExtraWatchedKeys` reads the keys this pull projected.
    Ok(project_trakt_watched(&movies?, &shows?))
}

/// `resolveHistoryIds`: the parsed ids, with the IMDb id TMDB knows for a `tmdb:` id
/// (`enrichWithImdb`).
async fn resolve_history_ids(api: &ApiState, item: &WatchedItem) -> Option<TraktSyncIds> {
    let mut ids = parse_history_ids(&item.id)?;
    let Some(tmdb) = ids.tmdb else {
        return Some(ids);
    };
    if ids.imdb.as_deref().is_some_and(|imdb| !imdb.trim().is_empty()) {
        return Some(ids);
    }
    let settings = crate::tmdb::load(api);
    let api_key = settings
        .effective_api_key(crate::tmdb::bundled_api_key())
        .to_owned();
    if let Some(imdb) = api.tmdb.ids().tmdb_to_imdb(&api_key, tmdb, &item.kind).await {
        ids.imdb = Some(imdb);
    }
    Some(ids)
}

/// The synced items paired with their ids (`shouldSyncToTraktHistory`, then `resolveHistoryIds`).
async fn resolved(api: &ApiState, items: &[WatchedItem]) -> Vec<(WatchedItem, TraktSyncIds)> {
    let mut out = Vec::new();
    for item in items {
        if !should_sync_to_trakt_history(item) {
            continue;
        }
        if let Some(ids) = resolve_history_ids(api, item).await {
            out.push((item.clone(), ids));
        }
    }
    out
}

/// The episode items whose Trakt numbering differs, with their ids and mapped numbers.
async fn remapped(
    app: &AppHandle,
    api: &ApiState,
    items: &[WatchedItem],
) -> Vec<(WatchedItem, TraktSyncIds, i32, i32)> {
    let mapping = app.state::<crate::trakt_episode_mapping::TraktEpisodeMapping>();
    let mut out = Vec::new();
    for item in items {
        let (Some(season), Some(episode)) = (item.season, item.episode) else {
            continue;
        };
        let Some(mapped) = mapping
            .resolve_episode_mapping(
                api,
                Some(&item.id),
                Some(&item.kind),
                None,
                Some(season),
                Some(episode),
                None,
            )
            .await
        else {
            continue;
        };
        if mapped.season == season && mapped.episode == episode {
            continue;
        }
        if let Some(ids) = resolve_history_ids(api, item).await {
            out.push((item.clone(), ids, mapped.season, mapped.episode));
        }
    }
    out
}

/// `httpRequestRaw` POST of a history body; `None` when the request failed.
async fn post(
    api: &ApiState,
    client: &TraktClient,
    token: &str,
    path: &str,
    request: &TraktHistoryRequest,
) -> Option<(u16, String)> {
    let body = serde_json::to_string(request).ok()?;
    match client
        .send_raw_body(
            api.addon_client().http(),
            token,
            "POST",
            path,
            &body,
            DEFAULT_RAW_RESPONSE_MAX_BYTES,
        )
        .await
    {
        Ok(response) => Some((response.status, response.body)),
        Err(error) => {
            log::warn!("Trakt {path} failed: {error}");
            None
        }
    }
}

/// `push`: adds the marks to the Trakt history.
pub async fn push(app: &AppHandle, api: &ApiState, items: &[WatchedItem]) {
    if items.is_empty() {
        return;
    }
    let Some((client, token)) = crate::trakt::authorized_client_with_app(app, api).await else {
        return;
    };
    let request = build_history_add(&resolved(api, items).await);
    if request.is_empty() {
        return;
    }
    let response = post(api, &client, &token, "/sync/history", &request).await;
    if request.has_shows() {
        let (status, body) = response.map_or((None, None), |(status, body)| (Some(status), Some(body)));
        if should_retry_history_add(status, body.as_deref()) {
            let episodes: Vec<WatchedItem> = items
                .iter()
                .filter(|item| is_history_episode_item(item))
                .cloned()
                .collect();
            if !episodes.is_empty() {
                let retry = build_history_add_remapped(&remapped(app, api, &episodes).await);
                if !retry.is_empty() {
                    post(api, &client, &token, "/sync/history", &retry).await;
                }
            }
        }
        crate::trakt_progress::clear_watched_shows_snapshot();
    }
}

/// `delete`: removes the items from the Trakt history.
pub async fn delete(app: &AppHandle, api: &ApiState, items: &[WatchedItem]) {
    if items.is_empty() {
        return;
    }
    let Some((client, token)) = crate::trakt::authorized_client_with_app(app, api).await else {
        return;
    };
    let request = build_history_remove(&resolved(api, items).await);
    if request.is_empty() {
        return;
    }
    let response = post(api, &client, &token, "/sync/history/remove", &request).await;
    let episodes: Vec<WatchedItem> = items
        .iter()
        .filter(|item| is_history_episode_item(item))
        .cloned()
        .collect();
    let (status, body) = response.map_or((None, None), |(status, body)| (Some(status), Some(body)));
    if !episodes.is_empty() && should_retry_history_remove(status, body.as_deref()) {
        let retry = build_history_remove_remapped(&remapped(app, api, &episodes).await);
        if !retry.is_empty() {
            post(api, &client, &token, "/sync/history/remove", &retry).await;
        }
    }
    if request.has_shows() {
        crate::trakt_progress::clear_watched_shows_snapshot();
    }
}
