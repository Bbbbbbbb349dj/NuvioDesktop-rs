//! Trakt, Simkl, MDBList and external players for the native app.
//!
//! The modules marked `#[path]` are the fallback desktop app's own files, compiled here as they
//! are. Both apps follow the same rules that way, and a fix there reaches the native app with the
//! next core sync. `host.rs` and the small modules below stand in for the rest of that app: the open
//! profile, its shared state, events and background tasks.
#![allow(dead_code, unused_imports, clippy::all)]
// The included files say `tauri::` for what `host.rs` provides.
#[cfg(target_os = "linux")]
extern crate self as gtk;
extern crate self as nuvio_platform;
extern crate self as rfd;
extern crate self as tauri;
#[cfg(target_os = "linux")]
pub use {gio, glib};

mod host;
pub use host::{ActiveApi, AppHandle, Emitter, Event, Host, Listener, Manager, State, async_runtime};
mod library;
pub use library::{LISTS_CHANGED, Library, Lists, Saved, Section};
mod schedule;
pub use schedule::Schedule;
mod news;
pub use news::{
    FallbackReason, OpenFailure, Opened, TunePhase, TuneProgress, Usenet, end_usenet, install_usenet,
    release_usenet, stop_tuning, tuning, usenet_in_front, usenet_plays,
};
mod plugin;
pub use plugin::{AddPluginRepositoryResult, PluginRuntimeResult, PluginScraper, Plugins, PluginsUiState};
mod server;
pub(crate) use server::marks as servers_watched;
pub use server::{SERVER_REQUEST_CANCELLED, ServerSource};
mod title;
pub use nuvio_gpui_tracking_macros::command;
pub use title::{EpisodeScope, EpisodeWatched, TitleWatched};
mod profile;
pub use profile::{
    ContinueWatching, MdbListLibraryListOption, Profile, REMOVAL_CONFIRMATION_REQUIRED, trakt_api,
    use_runtime,
};

macro_rules! fallback {
    ($($name:ident $file:literal),* $(,)?) => {
        $(#[path = $file] pub mod $name;)*
    };
}
fallback! {
    calendar "../../../desktop/src-tauri/src/calendar.rs",
    debrid "../../../desktop/src-tauri/src/debrid.rs",
    external_player "../../../desktop/src-tauri/src/external_player.rs",
    library_membership "../../../desktop/src-tauri/src/library_membership.rs",
    library_status "../../../desktop/src-tauri/src/library_status.rs",
    mdblist "../../../desktop/src-tauri/src/mdblist.rs",
    mdblist_library "../../../desktop/src-tauri/src/mdblist_library.rs",
    mdblist_ratings "../../../desktop/src-tauri/src/mdblist_ratings.rs",
    mdblist_tracking "../../../desktop/src-tauri/src/mdblist_tracking.rs",
    media_roots "../../../desktop/src-tauri/src/media_roots.rs",
    plugins "../../../desktop/src-tauri/src/plugins.rs",
    related "../../../desktop/src-tauri/src/related.rs",
    server_marks "../../../desktop/src-tauri/src/servers_watched.rs",
    servers "../../../desktop/src-tauri/src/servers.rs",
    servers_matcher "../../../desktop/src-tauri/src/servers_matcher.rs",
    servers_plex "../../../desktop/src-tauri/src/servers_plex.rs",
    servers_silo "../../../desktop/src-tauri/src/servers_silo.rs",
    servers_streams "../../../desktop/src-tauri/src/servers_streams.rs",
    shuffle "../../../desktop/src-tauri/src/shuffle.rs",
    simkl "../../../desktop/src-tauri/src/simkl.rs",
    simkl_library "../../../desktop/src-tauri/src/simkl_library.rs",
    simkl_tracking "../../../desktop/src-tauri/src/simkl_tracking.rs",
    skip_segments "../../../desktop/src-tauri/src/skip_segments.rs",
    source_coordinator "../../../desktop/src-tauri/src/source_coordinator.rs",
    tracking "../../../desktop/src-tauri/src/tracking.rs",
    tracking_ratings "../../../desktop/src-tauri/src/tracking_ratings.rs",
    tracking_scrobble "../../../desktop/src-tauri/src/tracking_scrobble.rs",
    trakt "../../../desktop/src-tauri/src/trakt.rs",
    trakt_episode_mapping "../../../desktop/src-tauri/src/trakt_episode_mapping.rs",
    trakt_library "../../../desktop/src-tauri/src/trakt_library.rs",
    trakt_progress "../../../desktop/src-tauri/src/trakt_progress.rs",
    trakt_watched "../../../desktop/src-tauri/src/trakt_watched.rs",
    usenet "../../../desktop/src-tauri/src/usenet.rs",
    usenet_platform "../../../desktop/src-tauri/src/usenet_platform.rs",
    usenet_storage "../../../desktop/src-tauri/src/usenet_storage.rs",
    watch_progress "../../../desktop/src-tauri/src/watch_progress.rs",
    watched "../../../desktop/src-tauri/src/watched.rs",
}

pub(crate) mod auth {
    pub use crate::host::{ActiveApi, Shell};
    /// The account belongs to the native sync (`Shell::accounts`), so there is no session to end.
    pub(crate) async fn sign_out_if_session_invalid(_: &crate::AppHandle, _: &nuvio_sync::AuthError) {}
}

pub(crate) mod api {
    pub use crate::host::ApiState;
    use nuvio_core::{library::LibraryItem, meta::MetaDetails};

    /// What the fallback app sends to the account after a change.
    pub enum Change {
        Addons,
        Library,
        HomeCatalog,
        ProfileSettings,
        ProviderCredentials,
        MediaServers,
        Collections,
    }

    /// `LibraryRemovalConfirmationRequiredException`, as `api.rs` marks it.
    pub const REMOVAL_CONFIRMATION_REQUIRED: &str = "removal-confirmation-required:";

    /// `api.rs`: whether results carry their size as a badge.
    pub(crate) struct StreamBadgeSettings {
        pub show_file_size_badges: bool,
    }
    pub(crate) fn load_stream_badge_settings(state: &ApiState) -> StreamBadgeSettings {
        let saved = state.get_setting("show_file_size_badges").ok().flatten();
        StreamBadgeSettings {
            show_file_size_badges: saved.and_then(|on| on.trim().parse().ok()).unwrap_or(true),
        }
    }

    /// The languages subtitles are wanted in.
    pub(crate) struct SubtitleSettings {
        pub preferred_language: String,
        pub secondary_language: Option<String>,
    }
    pub(crate) fn load_skip_segments_settings(
        state: &ApiState,
    ) -> Result<nuvio_player::skip_intro::SkipSegmentsSettings, String> {
        Ok(crate::skip_settings(|key| state.get_setting(key).ok().flatten()))
    }
    /// Where IntroDB answers.
    pub(crate) fn introdb_base_url() -> Option<String> {
        if let Some(stand_in) = crate::INTRODB.lock().ok()?.clone() {
            return Some(stand_in);
        }
        crate::build_env::runtime_override("INTRODB_API_URL")
            .or_else(|| option_env!("INTRODB_API_URL").map(ToString::to_string))
            .or_else(|| Some("https://api.introdb.app".to_string()))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
    /// The IMDb id the details of a title name, for one whose own id is another service's.
    pub(crate) async fn playing_meta_imdb_id(
        state: &ApiState,
        kind: &str,
        parent_meta_id: &str,
    ) -> Option<String> {
        let meta = fetch_meta(state, kind, parent_meta_id).await.ok();
        meta.filter(|meta| meta.id == parent_meta_id)
            .and_then(|meta| meta.imdb_id)
            .filter(|imdb_id| imdb_id.starts_with("tt"))
    }

    pub(crate) fn load_subtitle_settings(state: &ApiState) -> Result<SubtitleSettings, String> {
        let read = |key: &str| {
            let saved = state.get_setting(key).map_err(|error| error.to_string())?;
            let normal = nuvio_player::languages::normalize_language_code;
            Ok::<_, String>(saved.as_deref().and_then(normal))
        };
        let none = nuvio_player::languages::subtitle_option::NONE;
        Ok(SubtitleSettings {
            preferred_language: read("preferred_subtitle_language")?.unwrap_or_else(|| none.into()),
            secondary_language: read("secondary_preferred_subtitle_language")?,
        })
    }

    pub async fn fetch_meta(state: &ApiState, kind: &str, id: &str) -> Result<MetaDetails, String> {
        use nuvio_engines::servers::models::ServerItemRef;
        if let Some(item) = ServerItemRef::parse(Some(id)) {
            let asked = crate::servers::call(state, &item.connection_id, |provider, session| {
                let item = item.item_id.clone();
                async move { provider.details(&session, &item).await }
            });
            let details = asked
                .await
                .map_err(|error| crate::servers::server_error_code(&error))?;
            return Ok(details.meta);
        }
        state.host.details(kind.to_owned(), id.to_owned()).await
    }
    /// The dates of a series are read past every cache.
    pub async fn fetch_meta_uncached(state: &ApiState, kind: &str, id: &str) -> Result<MetaDetails, String> {
        fetch_meta(state, kind, id).await
    }
    pub(crate) fn emit_library_changed(app: &crate::AppHandle) {
        use crate::Emitter;
        let _ = app.emit("library-changed", ());
    }
    /// The titles of the library in use, `api.rs::library_items`.
    pub(crate) fn library_items(
        app: &crate::AppHandle,
        state: &crate::auth::ActiveApi,
    ) -> Result<Vec<LibraryItem>, String> {
        if crate::trakt_library::is_active(state) {
            use crate::Manager;
            let trakt = app.state::<crate::trakt_library::TraktLibrary>();
            return Ok(trakt.snapshot(&state.shared()).all_items);
        }
        if crate::mdblist_library::is_active(state) {
            crate::mdblist_library::spawn_refresh(app, false);
            return Ok(crate::mdblist_library::snapshot(app, &state.shared()).items);
        }
        if crate::simkl_library::is_active(state) {
            let simkl = crate::simkl_library::snapshot(app, &state.shared());
            return Ok(simkl.projection.items.clone());
        }
        state
            .database()
            .load_library(state.profile())
            .map_err(|error| error.to_string())
    }
}

pub(crate) mod cloud {
    /// The native account sync finds changes by itself (`services/sync.rs`).
    #[derive(Default)]
    pub(crate) struct CloudSync;
    impl CloudSync {
        pub(crate) fn changed(&self, _: &crate::AppHandle, _: crate::api::Change) {}
    }
}

/// `api.rs::load_skip_segments_settings`, from saved settings.
pub fn skip_settings(
    read: impl Fn(&str) -> Option<String>,
) -> nuvio_player::skip_intro::SkipSegmentsSettings {
    use nuvio_player::skip_intro::{AutoSkipSegmentType, SkipSegmentsSettings};
    let flag = |key: &str| read(key).and_then(|on| on.trim().parse::<bool>().ok());
    let credits = flag("auto_skip_movie_credits").unwrap_or(false);
    SkipSegmentsSettings {
        skip_intro_enabled: flag("skip_intro_enabled")
            .unwrap_or(SkipSegmentsSettings::default().skip_intro_enabled),
        auto_skip_segment_types: match read("auto_skip_segment_types") {
            Some(saved) => SkipSegmentsSettings::decode_auto_skip_csv(Some(&saved)),
            // What was saved before there was more than one to choose from.
            None if credits => vec![AutoSkipSegmentType::MovieCredits],
            None => Vec::new(),
        },
        anime_skip_enabled: flag("animeskip_enabled").unwrap_or(false),
        anime_skip_client_id: read("animeskip_client_id").unwrap_or_default(),
        intro_submit_enabled: flag("intro_submit_enabled").unwrap_or(false),
        intro_db_api_key: read("introdb_api_key").unwrap_or_default(),
    }
}

/// A test's own server in the place of IntroDB.
static INTRODB: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn stand_in_for_introdb(address: Option<String>) {
    *INTRODB.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = address;
}
pub fn introdb_has_stand_in() -> bool {
    INTRODB
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some()
}

/// Only what decides whether an external player can open what is playing.
pub mod player_host {
    pub struct PlayerOpenRequest {
        pub source: String,
        pub source_audio_url: Option<String>,
        pub headers: Vec<(String, String)>,
        pub stream: Option<nuvio_core::streams::StreamItem>,
        pub progress: Option<nuvio_trackers::WatchProgressPlaybackSession>,
        pub behavior_hints: nuvio_core::streams::StreamBehaviorHints,
        pub torrent: Option<()>,
    }

    /// The player's own list of releases follows the search's in the native app.
    #[derive(Default)]
    pub struct PlayerHost;
    impl PlayerHost {
        pub(crate) fn arrange_usenet_outcomes(&self, _: &crate::AppHandle) {}
    }
}

pub(crate) mod stream_auto_play {
    use nuvio_core::stream_auto_play::cache;

    /// The native app keeps the last link itself (`services/last_link.rs`).
    #[derive(serde::Deserialize)]
    pub struct LinkCacheTarget {}
    pub(crate) fn save_link(
        _: &crate::api::ApiState,
        _: &LinkCacheTarget,
        _: cache::CachedStreamLink,
    ) -> Result<(), String> {
        Ok(())
    }

    /// `BingeGroupCacheRepository.save`.
    pub(crate) fn save_binge_group(
        state: &crate::api::ApiState,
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
}

pub(crate) mod downloads {
    /// The native app keeps no subtitles next to its downloads.
    pub(crate) fn local_subtitles_for_uri(_: &str) -> Vec<nuvio_core::streams::StreamSubtitle> {
        Vec::new()
    }
}

/// The languages of the device, `nuvio-platform`'s function of that name.
pub fn device_language_tags() -> Vec<String> {
    sys_locale::get_locales().take(16).collect()
}

/// `local_data_subdir`: what may be deleted at any time.
pub(crate) fn local_data_subdir(app: &AppHandle, name: &str) -> Option<std::path::PathBuf> {
    app.host().cache_dir().map(|dir| dir.join(name))
}

/// The native app asks for the file itself and leaves it here, for the included module that would
/// ask with `rfd`.
#[derive(Clone, Default)]
pub struct FileDialog;
static PICKED: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
pub fn picked(file: std::path::PathBuf) {
    *PICKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(file);
}
impl FileDialog {
    pub fn new() -> Self {
        Self
    }
    pub fn add_filter(self, _: &str, _: &[&str]) -> Self {
        self
    }
    pub fn pick_file(&self) -> Option<std::path::PathBuf> {
        PICKED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
    pub fn pick_folder(&self) -> Option<std::path::PathBuf> {
        None
    }
}

pub(crate) mod build_env {
    /// As in the fallback app: only debug builds listen to the environment.
    pub(crate) fn runtime_override(name: &str) -> Option<String> {
        if cfg!(debug_assertions) {
            std::env::var(name).ok()
        } else {
            None
        }
    }
}

pub(crate) mod tmdb {
    use nuvio_metadata::tmdb::TmdbSettings;

    pub fn bundled_api_key() -> &'static str {
        option_env!("TMDB_API_KEY").unwrap_or_default().trim()
    }
    pub fn load(api: &crate::api::ApiState) -> TmdbSettings {
        TmdbSettings::load(|key| api.get_setting(key).ok().flatten())
    }
}

pub(crate) mod stream_search {
    pub(crate) const LOG: &str = "nuvio::streams";
}

/// Playing from a server and downloading from it are the native app's (`services/media_servers.rs`).
pub(crate) mod servers_playback {
    use nuvio_core::streams::StreamItem;
    use nuvio_engines::servers::{ServerError, ServerFailure};
    use std::sync::Arc;
    pub(crate) async fn prepare(
        _: &Arc<crate::api::ApiState>,
        _: StreamItem,
    ) -> Result<StreamItem, ServerError> {
        Err(ServerError::Failure(ServerFailure::Unsupported))
    }
    pub(crate) use prepare as prepare_download;
}

/// Addons that ask for playback and library events are served by the native app
/// (`services/library_events.rs`).
pub(crate) mod addon_events {
    use nuvio_addons::events::{AddonLibraryAction, AddonPlayerAction};
    pub(crate) fn dispatch_player(
        _: &crate::AppHandle,
        _: &str,
        _: &str,
        _: AddonPlayerAction,
        _: i64,
        _: i64,
    ) {
    }
    pub(crate) fn dispatch_library(_: &crate::AppHandle, _: &str, _: &str, _: AddonLibraryAction) {}
    pub(crate) fn dispatch_library_videos(
        _: &crate::AppHandle,
        _: &str,
        _: &str,
        _: AddonLibraryAction,
        _: &[String],
    ) {
    }
}

/// Whether another device of the account asked for alerts of new episodes. The calendar then keeps
/// its dates fresh although it is closed, as it does in the fallback app.
pub(crate) mod notifications {
    pub(crate) fn alerts_enabled(api: &crate::api::ApiState) -> bool {
        let saved = api.get_setting("episode_release_alerts_enabled").ok().flatten();
        saved.is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
    }
}

pub(crate) mod logging {
    pub(crate) fn uptime_ms() -> u128 {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_millis()
    }
}
