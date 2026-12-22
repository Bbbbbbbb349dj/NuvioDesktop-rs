//! `LibraryStatusAutomation.kt` (upstream PR #3021): watch activity moves the Nuvio library
//! statuses, app-wide. The rules are in `nuvio_trackers::library_status`.

use std::sync::Arc;
use std::time::Duration;

use nuvio_core::library::{LibraryItem, TrackingListStatus};
use nuvio_trackers::library_status;
use tauri::{AppHandle, Listener, Manager};

use crate::api::ApiState;

/// `DEBOUNCE_MS`.
const DEBOUNCE: Duration = Duration::from_millis(1_500);
/// What `combine` observes: the library, the progress entries and the watched history.
const EVENTS: [&str; 4] = ["library-changed", "watch-progress", "watched", "cloud-sync"];

/// `LibraryStatusAutomation.ensureStarted`.
pub(crate) fn start(app: &AppHandle) {
    let wake = Arc::new(tokio::sync::Notify::new());
    for event in EVENTS {
        let wake = Arc::clone(&wake);
        app.listen_any(event, move |_| wake.notify_one());
    }
    wake.notify_one();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            wake.notified().await;
            // `debounce`: waits until nothing changed for the whole window.
            loop {
                tokio::select! {
                    () = tokio::time::sleep(DEBOUNCE) => break,
                    () = wake.notified() => {}
                }
            }
            update(&app);
        }
    });
}

fn update(app: &AppHandle) {
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return;
    };
    let profile = api.profile();
    let items = match api.database().load_library(profile) {
        Ok(items) if !items.is_empty() => items,
        Ok(_) => return,
        Err(error) => {
            log::warn!("library statuses not updated: {error}");
            return;
        }
    };
    let entries = crate::watch_progress::current_entries(app, &api);
    let watched = crate::watched::load(&api, profile);
    let changes = library_status::status_changes(&items, &entries, &watched.items(), |kind, id| {
        watched.is_fully_watched_series(id, kind)
    });
    if changes.is_empty() || api.profile() != profile {
        return;
    }
    match api.database().set_library_statuses(profile, &changes) {
        Ok(0) => {}
        Ok(count) => {
            log::info!("updated {count} library statuses from watch activity");
            api.notify(crate::api::Change::Library);
            crate::api::emit_library_changed(app);
        }
        Err(error) => log::warn!("library statuses not updated: {error}"),
    }
}

/// `LibraryRepository.initialStatus`: what a title saved now starts with.
pub(crate) fn initial_status(app: &AppHandle, api: &Arc<ApiState>, item: &LibraryItem) -> TrackingListStatus {
    let entries = crate::watch_progress::current_entries(app, api);
    let watched = crate::watched::load(api, api.profile());
    library_status::initial_status(item, &entries, &watched.items(), |kind, id| {
        watched.is_fully_watched_series(id, kind)
    })
}
