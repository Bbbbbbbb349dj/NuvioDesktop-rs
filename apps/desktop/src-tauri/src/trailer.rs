//! In-app trailer sources for the UI (`TrailerPlaybackResolver`): YouTube trailers resolve to
//! playable video (and separate audio) URLs, cached for 10 minutes per URL.

use nuvio_metadata::trailer::{TrailerPlaybackResolver, TrailerPlaybackSource};

/// The app-wide resolver (upstream's `TrailerPlaybackResolver` object).
pub struct TrailerState(pub TrailerPlaybackResolver);

impl TrailerState {
    pub fn new() -> Result<Self, String> {
        TrailerPlaybackResolver::new().map(Self)
    }
}

/// `TrailerPlaybackResolver.resolveFromYouTubeUrl`: `null` when nothing playable was found.
#[tauri::command]
pub async fn trailer_resolve(
    state: tauri::State<'_, TrailerState>,
    youtube_url: String,
) -> Result<Option<TrailerPlaybackSource>, String> {
    if !nuvio_core::app_feature_policy::DESKTOP.you_tube_trailer_playback_enabled {
        return Ok(None);
    }
    Ok(state.0.resolve_from_youtube_url(&youtube_url).await)
}

/// The details hero trailer (`MetaDetailsScreen`): `selectHeroTrailer` over the meta's trailers,
/// then its direct URL as is or its YouTube source. `null` when there is no candidate or nothing
/// playable was found.
#[tauri::command]
pub async fn trailer_resolve_hero(
    state: tauri::State<'_, TrailerState>,
    trailers: Vec<nuvio_core::meta::MetaTrailer>,
) -> Result<Option<TrailerPlaybackSource>, String> {
    let policy = nuvio_core::app_feature_policy::DESKTOP;
    if !policy.hero_trailer_playback_supported
        || policy.trailer_playback_mode != nuvio_core::app_feature_policy::TrailerPlaybackMode::InApp
    {
        return Ok(None);
    }
    let Some(trailer) = nuvio_core::hero_trailer::select_hero_trailer(&trailers) else {
        return Ok(None);
    };
    if let Some(url) = &trailer.url {
        return Ok(Some(TrailerPlaybackSource {
            video_url: url.clone(),
            audio_url: None,
        }));
    }
    if !policy.you_tube_trailer_playback_enabled {
        return Ok(None);
    }
    let url = nuvio_core::hero_trailer::youtube_playback_url(trailer);
    Ok(state.0.resolve_from_youtube_url(&url).await)
}

/// `EnterImmersivePlayerMode(keepScreenAwake)` → `DesktopKeepAwakeController`: inhibits display
/// sleep while a trailer plays. The main player owns the flag while it is open.
#[tauri::command]
pub fn trailer_keep_awake(host: tauri::State<'_, crate::player_host::PlayerHost>, enabled: bool) {
    if host.is_active() {
        return;
    }
    if nuvio_platform::is_display_sleep_inhibited() != enabled {
        nuvio_platform::set_display_sleep_inhibited(enabled);
    }
}

/// `resolveHomePosterHoverTrailerPlaybackSource`: the title's metadata, its hero trailer
/// (`selectHeroTrailer`) and that trailer's YouTube source. Any failure is `null`.
#[tauri::command]
pub async fn trailer_resolve_for_meta(
    api: crate::auth::ActiveApi,
    state: tauri::State<'_, TrailerState>,
    kind: String,
    id: String,
) -> Result<Option<TrailerPlaybackSource>, String> {
    let policy = nuvio_core::app_feature_policy::DESKTOP;
    if policy.trailer_playback_mode != nuvio_core::app_feature_policy::TrailerPlaybackMode::InApp
        || !policy.you_tube_trailer_playback_enabled
    {
        return Ok(None);
    }
    let Ok(meta) = crate::api::fetch_meta(&api, &kind, &id).await else {
        return Ok(None);
    };
    let Some(trailer) = nuvio_core::hero_trailer::select_hero_trailer(&meta.trailers) else {
        return Ok(None);
    };
    let url = nuvio_core::hero_trailer::youtube_playback_url(trailer);
    Ok(state.0.resolve_from_youtube_url(&url).await)
}
