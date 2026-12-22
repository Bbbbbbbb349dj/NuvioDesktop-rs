//! `AppUrlBridge.kt` + desktop URL entry points (`Main.kt` launch args / open-uri events).

use std::sync::Mutex;

use nuvio_core::deep_link::{AppDeepLink, parse_app_deep_link};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

/// The UI event raised when a valid app URL arrives (startup, second instance or OS open-url).
pub const EVENT_APP_DEEP_LINK: &str = "app-deep-link";

/// `AppDeepLinkRepository`: one pending deep link, replaced by the next valid URL.
#[derive(Default)]
pub struct AppDeepLinks {
    pending: Mutex<Option<AppDeepLink>>,
}

/// `handleAppUrl` for the app deep link repository.
pub fn handle_url(app: &AppHandle, url: &str) {
    let url = url.trim();
    if url.is_empty() {
        return;
    }
    let Some(deep_link) = parse_app_deep_link(url) else {
        return;
    };
    {
        let state = app.state::<AppDeepLinks>();
        let mut pending = state.pending.lock().unwrap_or_else(|error| error.into_inner());
        *pending = Some(deep_link.clone());
    }
    let _ = app.emit(EVENT_APP_DEEP_LINK, deep_link);
}

fn is_desktop_app_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("nuvio://") || lower.starts_with("stremio://")
}

/// `handleDesktopLaunchArgs`: every launch/second-instance argument that looks like an app URL.
pub fn handle_args<'a>(app: &AppHandle, args: impl IntoIterator<Item = &'a str>) {
    for arg in args {
        if is_desktop_app_url(arg) {
            handle_url(app, arg);
        }
    }
}

pub fn handle_launch_args(app: &AppHandle) {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    handle_args(app, args.iter().filter_map(|arg| arg.to_str()));
}

/// Registers the deep-link plugin event listener and consumes a URL that launched the app.
pub fn listen(app: &AppHandle) {
    let event_app = app.clone();
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            handle_url(&event_app, url.as_str());
        }
    });
    // On Linux the plugin's "current" URL is a copy of the sole CLI argument.
    // Read argv once in handle_launch_args instead, including multi-URL launches.
    // The single-instance D-Bus callback also passes its argv to handle_args
    // directly (without the optional plugin-to-plugin deep-link forwarding).
    #[cfg(not(target_os = "linux"))]
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        for url in urls {
            handle_url(app, url.as_str());
        }
    }
}

/// Brings the existing window to the foreground when a second instance is launched.
pub fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn app_deep_link_take_pending(state: State<'_, AppDeepLinks>) -> Option<AppDeepLink> {
    state
        .pending
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take()
}
