//! Stream auto-play for the Streams panel: the parts of `StreamsRepository.load` and
//! `StreamDestination` that read settings and stores (`StreamAutoPlaySelector`,
//! `StreamLinkCacheRepository`, `BingeGroupCacheRepository`). The panel drives the flow.

use nuvio_core::stream_auto_play::{
    AutoPlayRequest, StreamAutoPlayEvaluation, StreamAutoPlayMode, StreamAutoPlaySettings,
    cache::{self, CachedStreamLink, PersistedBingeGroup},
    evaluate_auto_play_stream, filename_matcher, is_regex_selection_configured,
};
use nuvio_core::streams::StreamItem;
use serde::{Deserialize, Serialize};

use crate::api::{ApiState, load_stream_auto_play_settings};
use crate::auth::ActiveApi;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// What `StreamsRepository.load` reads before searching.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamAutoPlayContext {
    pub settings: StreamAutoPlaySettings,
    /// `isAutoPlayEnabled` without the manual-selection check (`StreamsRepository.kt:126-129`):
    /// the mode picks streams. Reuse Last Link and the binge-group settings do not count here
    /// (`StreamAutoPlayPolicy.isEffectivelyEnabled` is only for the first frame).
    pub auto_play_enabled: bool,
    /// Set when Prefer and Reuse Binge Group are both on and the title has one.
    pub persisted_binge_group: Option<PersistedBingeGroup>,
}

/// The id of the meta video with this season and episode (`StreamDestination.kt:145-153`).
pub(crate) fn effective_video_id(
    meta: &nuvio_core::meta::MetaDetails,
    season: i32,
    episode: i32,
) -> Option<String> {
    meta.videos
        .iter()
        .find(|video| video.season == Some(season) && video.episode == Some(episode))
        .map(|video| video.id.clone())
        .filter(|id| !id.trim().is_empty())
}

/// `effectiveVideoId` (`StreamDestination.kt:105-156`): a launch with a parent, season and episode
/// searches with the id of that meta video (`MetaDetailsRepository.fetch`: the cached meta, else a
/// fetch). `None` keeps the launch's own id.
#[tauri::command]
pub async fn stream_effective_video_id(
    state: ActiveApi,
    kind: String,
    parent_meta_id: String,
    season: i32,
    episode: i32,
) -> Result<Option<String>, String> {
    if parent_meta_id.trim().is_empty() {
        return Ok(None);
    }
    let meta = match state.shuffle_cached_meta(&kind, &parent_meta_id) {
        Some(meta) => Some(meta),
        None => crate::api::fetch_meta(&state, &kind, &parent_meta_id).await.ok(),
    };
    Ok(meta.and_then(|meta| effective_video_id(&meta, season, episode)))
}

/// `resolveLaunchContentLanguage()` (`StreamDestination.kt:163-172`): the language of the title's
/// cached meta, or its country's.
pub(crate) fn launch_content_language(state: &ApiState, kind: &str, id: &str) -> Option<String> {
    let meta = state.cached_meta(kind, id)?;
    nuvio_core::languages::resolve_content_language(meta.language.as_deref(), meta.country.as_deref())
}

pub(crate) fn load_binge_group(state: &ApiState, content_id: &str) -> Option<PersistedBingeGroup> {
    let [group_key, filename_key, info_hash_key] = cache::binge_group_keys(content_id);
    let binge_group = state.get_setting(&group_key).ok().flatten()?;
    Some(PersistedBingeGroup {
        binge_group,
        filename: state.get_setting(&filename_key).ok().flatten(),
        info_hash: state.get_setting(&info_hash_key).ok().flatten(),
    })
}

/// `BingeGroupCacheRepository.save`.
pub(crate) fn save_binge_group(
    state: &ApiState,
    content_id: &str,
    binge_group: &str,
    filename: Option<&str>,
    info_hash: Option<&str>,
) {
    let [group_key, filename_key, info_hash_key] = cache::binge_group_keys(content_id);
    let _ = state.set_setting(&group_key, binge_group);
    for (key, value) in [(filename_key, filename), (info_hash_key, info_hash)] {
        let _ = match value.filter(|value| !value.trim().is_empty()) {
            Some(value) => state.set_setting(&key, value),
            None => state.remove_setting(&key),
        };
    }
}

#[tauri::command]
pub async fn stream_auto_play_context(
    state: ActiveApi,
    parent_meta_id: Option<String>,
) -> Result<StreamAutoPlayContext, String> {
    let settings = load_stream_auto_play_settings(&state)?;
    let auto_play_enabled = match settings.mode {
        StreamAutoPlayMode::Manual => false,
        StreamAutoPlayMode::FirstStream => true,
        StreamAutoPlayMode::RegexMatch => is_regex_selection_configured(&settings.regex),
    };
    let persisted_binge_group = if settings.prefer_binge_group && settings.reuse_binge_group {
        parent_meta_id
            .as_deref()
            .and_then(|id| load_binge_group(&state, id))
    } else {
        None
    };
    Ok(StreamAutoPlayContext {
        settings,
        auto_play_enabled,
        persisted_binge_group,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateRequest {
    pub streams: Vec<StreamItem>,
    pub installed_addon_names: Vec<String>,
    pub preferred_binge_group: Option<String>,
    pub binge_group_only: bool,
}

/// `evaluateAutoPlay` inside `StreamsRepository.load`.
#[tauri::command]
pub async fn stream_auto_play_evaluate(
    state: ActiveApi,
    request: EvaluateRequest,
) -> Result<StreamAutoPlayEvaluation, String> {
    let settings = load_stream_auto_play_settings(&state)?;
    let debrid = crate::debrid::load_settings(&state);
    Ok(evaluate_auto_play_stream(
        &request.streams,
        &AutoPlayRequest {
            mode: settings.mode,
            regex_pattern: &settings.regex,
            source: settings.source,
            installed_addon_names: &request.installed_addon_names,
            selected_addons: &settings.selected_addons,
            selected_plugins: &settings.selected_plugins,
            preferred_binge_group: request.preferred_binge_group.as_deref(),
            prefer_binge_group_in_selection: request.preferred_binge_group.is_some(),
            binge_group_only: request.binge_group_only,
            debrid_enabled: debrid.can_resolve_playable_links(),
            active_resolver_provider_id: debrid.active_resolver_provider_id(),
        },
    ))
}

/// The binge group + file name match, then the binge group + info hash match, of
/// `updateAutoPlayAfterStreamsChanged`.
#[tauri::command]
pub fn stream_auto_play_binge_match(
    streams: Vec<StreamItem>,
    persisted: PersistedBingeGroup,
    season: Option<i32>,
    episode: Option<i32>,
) -> Option<StreamItem> {
    let in_group = |stream: &&StreamItem| {
        stream.behavior_hints.binge_group.as_deref() == Some(persisted.binge_group.as_str())
    };
    if let Some(filename) = persisted.filename.as_deref() {
        let next = filename_matcher::expected_next_filename(filename, season, episode);
        if let Some(stream) = streams
            .iter()
            .filter(in_group)
            .find(|stream| filename_matcher::matches(stream.behavior_hints.filename.as_deref(), Some(&next)))
        {
            return Some(stream.clone());
        }
    }
    let info_hash = persisted.info_hash.as_deref()?;
    streams
        .iter()
        .filter(in_group)
        .find(|stream| {
            stream
                .info_hash
                .as_deref()
                .is_some_and(|hash| hash.eq_ignore_ascii_case(info_hash))
        })
        .cloned()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCacheTarget {
    pub kind: String,
    pub video_id: String,
    pub parent_meta_id: Option<String>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
}

impl LinkCacheTarget {
    fn key(&self) -> String {
        cache::stream_link_key(&cache::content_key(
            &self.kind,
            &self.video_id,
            self.parent_meta_id.as_deref(),
            self.season,
            self.episode,
        ))
    }
}

/// `StreamLinkCacheRepository.getValid` with the Reuse Last Link duration; `None` when the
/// setting is off. Invalid or expired entries are removed.
#[tauri::command]
pub async fn stream_link_cache_get(
    state: ActiveApi,
    target: LinkCacheTarget,
) -> Result<Option<CachedStreamLink>, String> {
    let settings = load_stream_auto_play_settings(&state)?;
    if !settings.reuse_last_link_enabled {
        return Ok(None);
    }
    let max_age_ms = i64::from(settings.reuse_last_link_cache_hours) * 60 * 60 * 1000;
    if max_age_ms <= 0 {
        return Ok(None);
    }
    let key = target.key();
    let Some(raw) = state.get_setting(&key).map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    match cache::valid_entry(&raw, max_age_ms, now_ms()) {
        Some(entry) => {
            // The player session that follows opens it before any source search (TST-37).
            log::info!(
                "reuse last link: a link kept {} min ago is used",
                (now_ms() - entry.cached_at_ms).max(0) / 60_000
            );
            Ok(Some(entry))
        }
        None => {
            let _ = state.remove_setting(&key);
            Ok(None)
        }
    }
}

/// `StreamLinkCacheRepository.save` when Reuse Last Link is on; `cachedAtMs` is set here.
#[tauri::command]
pub async fn stream_link_cache_save(
    state: ActiveApi,
    target: LinkCacheTarget,
    entry: CachedStreamLink,
) -> Result<(), String> {
    save_link(&state, &target, entry)
}

/// The body of `stream_link_cache_save`, for the built-in Usenet release kept in its place.
pub(crate) fn save_link(
    state: &ApiState,
    target: &LinkCacheTarget,
    mut entry: CachedStreamLink,
) -> Result<(), String> {
    if !load_stream_auto_play_settings(state)?.reuse_last_link_enabled {
        return Ok(());
    }
    entry.cached_at_ms = now_ms();
    let content_id = target
        .parent_meta_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(&target.video_id);
    entry.content_language = launch_content_language(state, &target.kind, content_id);
    let payload = entry.to_storage_json().map_err(|error| error.to_string())?;
    state
        .set_setting(&target.key(), &payload)
        .map_err(|error| error.to_string())
}

/// `StreamLinkCacheRepository.remove`.
#[tauri::command]
pub fn stream_link_cache_remove(state: ActiveApi, target: LinkCacheTarget) -> Result<(), String> {
    state
        .remove_setting(&target.key())
        .map_err(|error| error.to_string())
}
