//! Trakt, Simkl and MDBList for the native app.
//!
//! The modules marked `#[path]` are the fallback desktop app's own files, compiled here as they
//! are. Both apps follow the same rules that way, and a fix there reaches the native app with the
//! next core sync. `host.rs` and the small modules below stand in for the rest of that app: the open
//! profile, its shared state, events and background tasks.
#![allow(dead_code, unused_imports, clippy::all)]
// The included files say `tauri::` for what `host.rs` provides.
extern crate self as tauri;

mod host;
pub use host::{AppHandle, Emitter, Event, Host, Listener, Manager, State, async_runtime};
mod library;
pub use library::{LISTS_CHANGED, Library, Lists, Saved, Section};
mod schedule;
pub use schedule::Schedule;
mod title;
pub use title::{EpisodeScope, EpisodeWatched, TitleWatched};
pub use nuvio_gpui_tracking_macros::command;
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
    library_membership "../../../desktop/src-tauri/src/library_membership.rs",
    library_status "../../../desktop/src-tauri/src/library_status.rs",
    mdblist "../../../desktop/src-tauri/src/mdblist.rs",
    mdblist_library "../../../desktop/src-tauri/src/mdblist_library.rs",
    mdblist_ratings "../../../desktop/src-tauri/src/mdblist_ratings.rs",
    mdblist_tracking "../../../desktop/src-tauri/src/mdblist_tracking.rs",
    related "../../../desktop/src-tauri/src/related.rs",
    shuffle "../../../desktop/src-tauri/src/shuffle.rs",
    simkl "../../../desktop/src-tauri/src/simkl.rs",
    simkl_library "../../../desktop/src-tauri/src/simkl_library.rs",
    simkl_tracking "../../../desktop/src-tauri/src/simkl_tracking.rs",
    source_coordinator "../../../desktop/src-tauri/src/source_coordinator.rs",
    tracking "../../../desktop/src-tauri/src/tracking.rs",
    tracking_ratings "../../../desktop/src-tauri/src/tracking_ratings.rs",
    tracking_scrobble "../../../desktop/src-tauri/src/tracking_scrobble.rs",
    trakt "../../../desktop/src-tauri/src/trakt.rs",
    trakt_episode_mapping "../../../desktop/src-tauri/src/trakt_episode_mapping.rs",
    trakt_library "../../../desktop/src-tauri/src/trakt_library.rs",
    trakt_progress "../../../desktop/src-tauri/src/trakt_progress.rs",
    trakt_watched "../../../desktop/src-tauri/src/trakt_watched.rs",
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

    pub async fn fetch_meta(state: &ApiState, kind: &str, id: &str) -> Result<MetaDetails, String> {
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

pub(crate) mod servers {
    pub(crate) fn api_http() -> nuvio_net::HttpClient {
        static CLIENT: std::sync::OnceLock<nuvio_net::HttpClient> = std::sync::OnceLock::new();
        CLIENT
            .get_or_init(|| nuvio_net::HttpClient::api(nuvio_net::NetConfig::default()).expect("API HTTP client"))
            .clone()
    }
}

/// Addons that ask for playback and library events are served by the native app
/// (`services/library_events.rs`).
pub(crate) mod addon_events {
    use nuvio_addons::events::AddonLibraryAction;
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

/// Marks on media servers are not carried over yet.
pub(crate) mod servers_watched {
    use crate::api::ApiState;
    use nuvio_trackers::watched::WatchedItem;
    use std::sync::Arc;

    pub(crate) fn is_server_item(item: &WatchedItem) -> bool {
        nuvio_core::library::is_server_item_id(Some(&item.id))
    }
    pub(crate) async fn apply(
        _: &Arc<ApiState>,
        _: Option<&crate::AppHandle>,
        _: i32,
        _: &[WatchedItem],
        _: bool,
    ) {
    }
    pub(crate) fn mirror(
        _: &Arc<ApiState>,
        _: Option<&crate::AppHandle>,
        _: &tokio::runtime::Handle,
        _: i32,
        _: &[WatchedItem],
        _: bool,
    ) -> Result<Option<tokio::task::JoinHandle<()>>, String> {
        Ok(None)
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
