//! NuvioDesktop-rs desktop shell (Tauri v2).
//!
//! This crate is the only place that depends on Tauri: it composes `nuvio-core`,
//! `nuvio-platform` and `nuvio-player` and exposes them to the Svelte UI.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account_wipe;
mod addon_events;
mod api;
mod app_icon;
mod app_language;
mod audiosync;
mod auth;
mod build_env;
mod calendar;
mod cloud;
mod collection_sources;
mod collections;
#[cfg(test)]
mod command_wiring_tests;
mod commands;
mod controller;
mod controller_sound;
mod debrid;
mod deep_links;
mod discord;
mod downloads;
mod external_player;
mod harness_controls;
mod home_layout;
mod image_protocol;
mod library_membership;
mod library_status;
mod logging;
mod mdblist;
mod mdblist_library;
mod mdblist_ratings;
mod mdblist_tracking;
mod media_roots;
mod membership;
mod memory_diag;
mod meta_resolve;
mod natives;
mod notifications;
mod p2p;
mod party;
mod player_host;
mod plugins;
mod profiles;
mod related;
mod resume_prompt;
mod servers;
mod servers_catalog;
mod servers_matcher;
mod servers_playback;
mod servers_plex;
mod servers_search;
mod servers_silo;
mod servers_streams;
mod servers_watched;
mod shuffle;
mod simkl;
mod simkl_library;
mod simkl_tracking;
mod skip_segments;
mod source_coordinator;
mod stream_auto_play;
mod stream_search;
mod subtitle_style_settings;
mod tmdb;
mod tracking;
mod tracking_ratings;
mod tracking_scrobble;
mod trailer;
mod trakt;
mod trakt_episode_mapping;
mod trakt_library;
mod trakt_progress;
mod trakt_sync;
mod trakt_watched;
mod tray;
mod ui_scale;
mod usenet;
mod usenet_platform;
mod usenet_storage;
mod watch_progress;
mod watched;
mod window_state;

use std::path::PathBuf;

use nuvio_core::paths::{HostOs, app_subdir};
use nuvio_platform::{NUVIO_WINDOW_CHROME, SizeMoveEvent};
use nuvio_player::PlayerBackend;
use tauri::window::Color;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::natives::NativeLocator;
use crate::player_host::PlayerHost;

/// `%APPDATA%\Nuvio-rs` (Windows), `~/Library/Application Support/Nuvio-rs` (macOS),
/// `$XDG_CONFIG_HOME/nuvio-rs` (Linux). Never the Compose app's `Nuvio` folder.
pub fn app_data_dir(app: &AppHandle) -> Option<PathBuf> {
    let os = HostOs::current();
    let base = match os {
        HostOs::Linux => app.path().config_dir().ok()?,
        _ => app.path().data_dir().ok()?,
    };
    Some(nuvio_core::paths::app_dir(&base, os))
}

/// `%LOCALAPPDATA%\Nuvio-rs\<name>` and platform equivalents.
pub fn local_data_subdir(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let os = HostOs::current();
    let base = match os {
        HostOs::Windows => app.path().local_data_dir().ok()?,
        _ => app.path().cache_dir().ok()?,
    };
    Some(app_subdir(&base, os, name))
}

fn create_main_window(app: &tauri::App) -> tauri::Result<tauri::WebviewWindow> {
    // `Main.kt:93-114`: maximized unless it was last closed floating with a usable geometry;
    // the floating size is the saved one, else 1280 x 820 dp (applied after build, below).
    let placement = window_state::placement(app.handle());
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Nuvio-rs")
        .inner_size(
            nuvio_core::desktop_window::DEFAULT_WINDOW_WIDTH_DP,
            nuvio_core::desktop_window::DEFAULT_WINDOW_HEIGHT_DP,
        )
        .min_inner_size(960.0, 600.0)
        .background_color(Color(13, 13, 13, 255))
        .visible(false);
    #[cfg(target_os = "macos")]
    {
        // DesktopWindowChrome.kt: fullWindowContent + transparentTitleBar +
        // windowTitleVisible=false, so content draws under the traffic lights.
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }
    // The shell UI gets its own WebView2 profile inside Nuvio-rs; the player overlay uses
    // `Nuvio-rs\WebView2` with different environment options, so the folders must differ.
    let web_data = if cfg!(target_os = "linux") {
        "WebKitGTK"
    } else {
        "WebView2Main"
    };
    if let Some(dir) = local_data_subdir(app.handle(), web_data) {
        builder = builder.data_directory(dir);
    }
    let window = builder.build()?;
    // Size first: resizing a maximized window would un-maximize it. The window is still
    // hidden, so `maximize` only takes effect when it is shown (no flash at 1280 x 820).
    window_state::apply_floating_geometry(&window, &placement);
    if placement.maximized {
        window.maximize()?;
    }
    Ok(window)
}

#[cfg(windows)]
fn window_hwnd(window: &tauri::WebviewWindow) -> isize {
    window.hwnd().map(|hwnd| hwnd.0 as isize).unwrap_or(0)
}

#[cfg(target_os = "linux")]
fn window_hwnd(window: &tauri::WebviewWindow) -> isize {
    use gtk::prelude::*;
    window
        .gtk_window()
        .map(|gtk_window| {
            log::info!("GTK output: {}", gtk_window.display().type_().name());
            nuvio_platform::register_linux_window(gtk_window.upcast_ref())
        })
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
fn window_hwnd(window: &tauri::WebviewWindow) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::AppKit(handle)) => handle.ns_view.as_ptr() as isize,
        _ => 0,
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn window_hwnd(_window: &tauri::WebviewWindow) -> isize {
    0
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Install credential protection before any fallback repository opens a database.
    let cache = local_data_subdir(app.handle(), "Cache");
    let protection = app_data_dir(app.handle())
        .and_then(|root| {
            match nuvio_platform::secret_store::prepare_os_storage(
                &root,
                cache.as_deref().and_then(std::path::Path::parent),
            ) {
                Ok(protection) => Some(protection),
                Err(error) => {
                    log::warn!("Unable to prepare private credential storage: {error}");
                    None
                }
            }
        })
        .unwrap_or_else(|| nuvio_storage::secrets::SecretProtection::required(None));
    nuvio_storage::secrets::install_default_protection(protection);
    if let Ok(resource_dir) = app.path().resource_dir() {
        nuvio_player::audiosync::configure_runtime_dir(resource_dir.join("audiosync-runtime"));
    }
    let locator = NativeLocator::discover(app.path().resource_dir().ok());
    log::info!(
        "player-ui: {:?}, bundled or overridden libmpv (system loader checked on demand): {:?}",
        locator.player_ui_dir,
        locator.locate_libmpv().map(|file| file.path)
    );
    log::info!("usenet engine: {:?}", locator.usenet_engine());
    app.manage(PlayerHost::new(locator.clone()));
    let data_dir =
        app_data_dir(app.handle()).ok_or_else(|| std::io::Error::other("no app data directory"))?;
    media_roots::init(&data_dir);
    app.manage(downloads::DownloadsShell::new(data_dir.clone()));
    let local_cache_root = local_data_subdir(app.handle(), "Cache")
        .ok_or_else(|| std::io::Error::other("no cache directory"))?;
    let cache_dir = local_cache_root.join("images");
    app.manage(p2p::P2pShell::new(
        locator,
        data_dir.clone(),
        local_cache_root.clone(),
    ));
    app.manage(party::PartyShell::default());
    app.manage(plugins::PluginsShell::default());
    party::start_player_sync(app.handle().clone());
    app.manage(audiosync::AudioSyncShell::new(
        data_dir.clone(),
        local_cache_root.clone(),
    ));
    app.manage(membership::MembershipShell::new(local_cache_root));
    app.manage(auth::Shell::open(data_dir.clone(), cache_dir).map_err(std::io::Error::other)?);
    audiosync::sync_shell_from_api(app.handle());
    membership::ensure_started(app.handle());
    app.manage(cloud::CloudSync::default());
    app.manage(controller::ControllerShell::default());
    app.manage(controller_sound::ControllerSoundShell::new(data_dir.clone()));
    app.manage(tray::DesktopTray::new(data_dir.clone()));
    #[cfg(windows)]
    tray::install_menu_handler(app.handle());
    app.manage(discord::DiscordShell::new(data_dir.clone()));
    app.manage(app_language::AppLanguageStore::new(data_dir.clone()));
    app.manage(watch_progress::ProgressSync::default());
    app.manage(watched::WatchedSync::default());
    app.manage(trailer::TrailerState::new().map_err(std::io::Error::other)?);
    app.manage(trakt::TraktShell::default());
    trakt::install(app.handle());
    app.manage(trakt_sync::TraktSyncShell::default());
    app.manage(trakt_progress::TraktProgress::default());
    app.manage(trakt_episode_mapping::TraktEpisodeMapping::default());
    app.manage(trakt_library::TraktLibrary::default());
    trakt_sync::start_periodic(app.handle());
    calendar::start_release_alert_refresh(app.handle());
    app.manage(simkl::SimklShell::default());
    app.manage(simkl_tracking::SimklTracking::default());
    app.manage(source_coordinator::SourceCoordinator::default());
    {
        let locator = NativeLocator::discover(app.path().resource_dir().ok());
        let engine_cache = local_data_subdir(app.handle(), "Cache").unwrap_or_else(std::env::temp_dir);
        usenet_platform::install(
            app.handle().clone(),
            std::sync::Arc::new(move || locator.usenet_engine()),
            engine_cache,
        );
    }
    app.manage(tracking_ratings::TrackingRatings::default());
    app.manage(simkl_library::SimklLibrary::default());
    app.manage(skip_segments::SkipSegments::default());
    app.manage(mdblist::MdbListTracker::default());
    app.manage(mdblist_tracking::MdbListTracking::default());
    app.manage(debrid::DebridShell::default());
    app.manage(servers_plex::PlexSignInSession::default());
    app.manage(servers_silo::SiloSignInSession::default());
    // Started by the main content (`library_status_ensure_started`), not here.
    app.manage(library_status::LibraryStatusAutomation::default());

    app.manage(window_state::WindowStateStore::open(app_data_dir(app.handle())));
    app.manage(ui_scale::UiScaleState::default());
    let window = create_main_window(app)?;
    // `desktopUiScale` for the floating size now; showing a maximized window resizes it,
    // and `on_window_event` re-applies the scale then.
    ui_scale::refresh(app.handle());
    app_icon::apply_saved_window_icon(app.handle());
    let hwnd = window_hwnd(&window);
    let host = app.state::<PlayerHost>();
    #[cfg(target_os = "linux")]
    if hwnd == 0 {
        return Err(std::io::Error::other("cannot register GTK player host").into());
    }
    host.set_main_hwnd(hwnd);
    #[cfg(target_os = "linux")]
    {
        // Window-manager transitions and refused requests (RLX-04: checked 500 ms after a request).
        let app = app.handle().clone();
        if let Err(error) = nuvio_platform::connect_fullscreen_changed(hwnd, move |fullscreen| {
            app.state::<PlayerHost>().reconcile_fullscreen(&app, fullscreen);
        }) {
            log::warn!("fullscreen state tracking not installed: {error}");
        }
    }
    if hwnd != 0 {
        if let Err(error) = nuvio_platform::apply_window_chrome(hwnd, &NUVIO_WINDOW_CHROME) {
            log::warn!("dark window chrome not applied: {error}");
        }
        let hook_app = app.handle().clone();
        let hooked = nuvio_platform::install_size_move_hook(hwnd, move |event| {
            let Some(player) = hook_app.state::<PlayerHost>().current() else {
                return;
            };
            match event {
                SizeMoveEvent::Started => player.notify_resize_started(),
                SizeMoveEvent::Resized { width, height } => player.layout_subviews(width, height),
                SizeMoveEvent::Ended => {
                    player.notify_resize_ended();
                    player.request_focus();
                }
            }
        });
        if let Err(error) = hooked {
            log::warn!("size/move hook not installed: {error}");
        }
    }
    window.show()?;
    // `applyRestoredFullscreenState`: the app was closed in fullscreen (`Main.kt:92, 161`).
    host.restore_fullscreen_at_launch(app.handle());

    // Warm up the overlay WebView engine off the main thread (like `preloadAsync`). Linux
    // creates its ephemeral HUD and loopback asset server only on demand.
    #[cfg(not(target_os = "linux"))]
    if let Ok(controls_url) = host.ensure_server() {
        std::thread::Builder::new()
            .name("nuvio-player-preload".into())
            .spawn(move || {
                let ready = nuvio_player::warmup_overlay_webview(&controls_url);
                log::info!("overlay WebView warmup finished (ready: {ready})");
                nuvio_player::shutdown_overlay_warmup();
            })?;
    }
    start_dev_autoplay(app.handle());
    memory_diag::start_periodic(app.handle());
    deep_links::listen(app.handle());
    deep_links::handle_launch_args(app.handle());
    app.state::<controller::ControllerShell>().start(app.handle());
    Ok(())
}

/// Debug builds only: `NUVIO_RS_AUTOPLAY=<path or URL>` opens the player shortly after start,
/// which makes smoke tests of the native player path scriptable.
fn start_dev_autoplay(app: &AppHandle) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(source) = std::env::var("NUVIO_RS_AUTOPLAY")
        .ok()
        .filter(|value| !value.trim().is_empty())
    else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if app.state::<auth::Shell>().active().is_none() {
            return;
        }
        let request = player_host::PlayerOpenRequest {
            behavior_hints: Default::default(),
            external_subtitles: Vec::new(),
            source,
            title: Some("Autoplay smoke test".into()),
            headers: Vec::new(),
            decoder_priority: nuvio_core::DecoderPriority::Auto,
            rtx_super_resolution: false,
            rtx_hdr: false,
            start_position_ms: 0,
            start_progress_fraction: None,
            progress: None,
            is_auto_play: false,
            torrent: None,
            stream: None,
            source_auto_selected: false,
            source_from_link_cache: false,
            source_audio_url: None,
            source_fallback_tried: Vec::new(),
            source_fallback_attempts: 0,
            is_server_restart: false,
            stream_info_labels: None,
            pip_label: None,
            lock_label: None,
            unlock_label: None,
            pip_window_title: None,
            theme: None,
            reopen: None,
        };
        match app.state::<PlayerHost>().open(&app, request) {
            Ok(response) => log::info!(
                "autoplay session {} created in {} ms",
                response.session,
                response.create_ms
            ),
            Err(error) => log::error!("autoplay failed: {error}"),
        }
    });
}

/// `quitApplication` (`Main.kt:135-140`): the player is disposed off the main thread (bounded),
/// then the window goes for real and `RunEvent::Exit` stops the rest.
pub(crate) fn quit_application(app: &AppHandle) {
    app.state::<window_state::WindowStateStore>().flush();
    let app = app.clone();
    std::thread::spawn(move || {
        if app.state::<PlayerHost>().is_active() {
            app.state::<PlayerHost>().close(&app, "window-close");
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.destroy();
        }
    });
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if window.label() == "main"
        && matches!(
            event,
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
        )
    {
        ui_scale::refresh(window.app_handle());
    }
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => window_state::on_moved_or_resized(window),
        WindowEvent::CloseRequested { .. } if window.label() == "main" => {
            window
                .app_handle()
                .state::<window_state::WindowStateStore>()
                .flush();
        }
        _ => {}
    }
    match event {
        WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
            let app = window.app_handle();
            if tray::hides_window_on_close(app) {
                // `window.isVisible = false`: everything keeps running, playback included.
                api.prevent_close();
                if let Err(error) = window.hide() {
                    log::warn!("window not hidden to the tray: {error}");
                }
            } else if app.state::<PlayerHost>().is_active() {
                api.prevent_close();
                quit_application(app);
            }
        }
        // Reactivating the window (alt-tab, taskbar) gives focus back to the shell WebView, so
        // keyboard shortcuts would stop reaching the HUD; re-focus the player overlay instead
        // (same as NuvioDesktop's window focus forwarding).
        WindowEvent::Focused(true) if window.label() == "main" => {
            if let Some(player) = window.app_handle().state::<PlayerHost>().current() {
                player.request_focus();
            }
            // The desktop is in the foreground while one of its windows has focus.
            usenet::on_app_foregrounded(window.app_handle());
        }
        WindowEvent::Focused(false) if window.label() == "main" => {
            usenet::on_app_backgrounded();
        }
        // GTK and Win32 both use the size hook installed above.
        WindowEvent::Resized(size) if !cfg!(any(windows, target_os = "linux")) => {
            if let Some(player) = window.app_handle().state::<PlayerHost>().current() {
                player.layout_subviews(size.width, size.height);
            }
        }
        _ => {}
    }
}

/// WebKitGTK keeps GStreamer's HLS demuxer off unless `WEBKIT_GST_ENABLE_HLS_SUPPORT` is set, so
/// a trailer that YouTube serves only as an HLS playlist failed with "The operation is not
/// supported." (the `hls` mode of `nuvio_metadata::trailer`). A value the user set is kept; the
/// web process inherits the variable from this process.
#[cfg(target_os = "linux")]
fn enable_webkit_hls() {
    const KEY: &str = "WEBKIT_GST_ENABLE_HLS_SUPPORT";
    if std::env::var_os(KEY).is_none() {
        // SAFETY: first thing in `main`, before any other thread exists.
        unsafe { std::env::set_var(KEY, "1") };
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    enable_webkit_hls();
    // GTK chooses X11 or native Wayland; the Linux host renders through the libmpv render API
    // (accepted deviation from upstream's X11 `wid` embedding), so no `GDK_BACKEND` is forced.
    #[cfg(target_os = "linux")]
    nuvio_player::mpv_ffi::init_linux_locale();
    #[cfg(debug_assertions)]
    {
        let dotenv = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.env.local");
        let _ = dotenvy::from_path(dotenv);
    }
    logging::init();
    let app = tauri::Builder::default()
        .manage(deep_links::AppDeepLinks::default())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            deep_links::handle_args(app, _args.iter().map(String::as_str));
            deep_links::focus_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .setup(setup)
        .on_window_event(on_window_event)
        .register_asynchronous_uri_scheme_protocol("nuvio-img", image_protocol::handle)
        .invoke_handler(tauri::generate_handler![
            stream_search::streams_ui_timing,
            trailer::trailer_resolve,
            trailer::trailer_keep_awake,
            trailer::trailer_resolve_for_meta,
            trailer::trailer_resolve_hero,
            trakt::trakt_auth_state,
            trakt::trakt_connect,
            trakt::trakt_cancel_connect,
            trakt::trakt_disconnect,
            trakt_sync::trakt_sync_now,
            trakt::trakt_comments_set,
            trakt::trakt_comments_fetch,
            simkl::simkl_auth_state,
            simkl::simkl_connect,
            simkl::simkl_resume_authorization,
            simkl::simkl_sync_now,
            simkl_tracking::simkl_rewatch_mode_selectable,
            simkl_tracking::episode_mark_rewatched,
            simkl_tracking::episode_unmark_rewatched,
            simkl_tracking::rewatch_question_open,
            simkl_tracking::rewatch_question_shown,
            simkl_tracking::rewatch_question_answer,
            library_status::library_status_ensure_started,
            source_coordinator::watch_source_ensure_started,
            source_coordinator::watch_source_refresh_active,
            tracking_ratings::tracking_rating_state,
            tracking_ratings::tracking_rate,
            simkl::simkl_cancel_connect,
            simkl::simkl_disconnect,
            skip_segments::introdb_api_key_verify,
            skip_segments::introdb_submit_segment,
            mdblist::mdblist_auth_state,
            mdblist::mdblist_connect,
            mdblist::mdblist_resume_authorization,
            mdblist::mdblist_cancel_connect,
            mdblist::mdblist_disconnect,
            mdblist::mdblist_sync_now,
            mdblist_ratings::mdblist_settings_get,
            mdblist_ratings::mdblist_settings_update,
            mdblist_ratings::mdblist_meta_ratings,
            mdblist_ratings::mdblist_hero_ratings,
            mdblist_ratings::home_hero_meta,
            tracking::tracking_settings_get,
            tracking::tracking_settings_set,
            auth::auth_status,
            auth::auth_link,
            auth::auth_cancel_link,
            auth::auth_discover,
            auth::auth_switch,
            auth::auth_submit,
            auth::auth_guest,
            auth::auth_sign_out,
            auth::auth_delete_account,
            watch_progress::watch_progress_resume,
            watch_progress::continue_watching_items,
            watch_progress::continue_watching_preferences_get,
            watch_progress::continue_watching_preferences_set,
            resume_prompt::resume_prompt_consume,
            api::tmdb_localized_backdrop,
            api::tmdb_person_detail,
            api::tmdb_entity_browse,
            api::meta_open_id,
            tmdb::tmdb_settings_get,
            tmdb::tmdb_settings_update,
            watch_progress::watch_progress_remove,
            watch_progress::watch_progress_clear_cache,
            watched::continue_watching_mark_watched,
            watched::details_watched_state,
            watched::details_primary_action,
            calendar::calendar_state_get,
            calendar::calendar_refresh,
            calendar::calendar_month_grid,
            calendar::calendar_view_mode_get,
            calendar::calendar_view_mode_set,
            calendar::calendar_view_mode_toggle,
            calendar::calendar_expire_all,
            calendar::calendar_premieres_get,
            notifications::episode_release_notifications_get,
            notifications::episode_release_notifications_set,
            notifications::episode_release_notifications_refresh,
            shuffle::shuffle_profile_get,
            shuffle::shuffle_set_available,
            shuffle::shuffle_save,
            shuffle::shuffle_sheet_begin,
            shuffle::shuffle_sheet_pick,
            watched::watched_poster_keys,
            watched::poster_toggle_watched,
            watched::details_episode_actions,
            watched::details_season_actions,
            watched::details_toggle_episodes,
            watched::details_toggle_watched,
            watched::details_reconcile_series,
            profiles::profiles_state,
            profiles::profiles_pull,
            profiles::profiles_switch,
            profiles::profiles_remember_last,
            profiles::profiles_save,
            profiles::profiles_create,
            profiles::profiles_delete,
            profiles::profiles_verify_pin,
            profiles::profiles_set_pin,
            profiles::profiles_clear_pin,
            profiles::profiles_clear_pin_with_password,
            profiles::profiles_locks,
            profiles::profiles_avatars,
            cloud::cloud_foreground,
            cloud::library_pull,
            commands::player_open,
            commands::player_close,
            commands::player_command,
            commands::player_push_controls,
            commands::player_toggle_fullscreen,
            commands::player_fullscreen_get,
            commands::player_toggle_pip,
            commands::player_exit_pip,
            commands::player_diagnostics,
            commands::get_platform_info,
            commands::macos_title_bar_double_click_action,
            api::addon_list,
            api::addon_initialize,
            api::addon_install,
            api::addon_refresh,
            api::addon_set_enabled,
            api::addon_rename,
            api::addon_remove,
            api::addon_reorder,
            api::catalog_fetch,
            api::meta_fetch,
            api::meta_related,
            api::streams_sources,
            api::streams_badges_cancel,
            api::app_feature_policy_get,
            api::playback_availability,
            api::artwork_dominant_swatch,
            api::image_dominant_backdrop_color,
            api::network_probe,
            api::streams_search,
            api::cancel_request,
            api::library_list,
            api::library_provider_order,
            library_membership::library_list_tabs,
            library_membership::library_membership_lookup,
            library_membership::library_membership_contains,
            library_membership::library_membership_contains_many,
            library_membership::library_membership_snapshot,
            library_membership::library_apply_membership,
            library_membership::library_remove_from_list,
            api::library_state,
            api::mdblist_library_lists,
            api::mdblist_library_prepare,
            api::mdblist_library_create_list,
            api::mdblist_library_update_list,
            api::mdblist_library_delete_list,
            api::mdblist_library_set_list_visible,
            api::mdblist_library_tabs,
            api::library_add,
            api::library_remove,
            api::library_contains,
            api::search_history,
            api::search_history_add,
            api::search_history_enabled,
            api::search_history_enabled_set,
            api::discover_catalog_key,
            api::discover_catalog_key_set,
            api::search_history_remove,
            api::search_history_clear,
            api::settings_get,
            api::settings_set,
            api::storage_diagnostics,
            api::legacy_import,
            api::home_catalog_settings_get,
            api::home_catalog_settings_read,
            api::home_catalog_settings_normalize,
            api::home_catalog_settings_update,
            api::player_settings_get,
            api::player_settings_set,
            api::stream_badge_settings_get,
            api::stream_badge_settings_set,
            api::stream_badge_rules_import,
            api::stream_badge_rules_set_active,
            api::stream_badge_rules_delete,
            api::open_external_url,
            api::addon_inspect,
            api::appearance_tokens,
            api::appearance_set_theme,
            api::appearance_set_custom,
            api::appearance_set_nav_bar_style,
            api::appearance_set_nav_bar_glow,
            api::appearance_set_navigation_layout,
            api::appearance_set_poster_style,
            api::appearance_reset_poster_style,
            api::community_http_get,
            api::meta_screen_settings_get,
            api::meta_screen_settings_update,
            api::audio_settings_get,
            api::audio_settings_set,
            api::up_next_settings_get,
            api::up_next_settings_set,
            api::stream_auto_play_settings_get,
            api::stream_auto_play_settings_set,
            api::stream_auto_play_regex_valid,
            stream_auto_play::stream_auto_play_context,
            stream_auto_play::stream_auto_play_evaluate,
            stream_auto_play::stream_auto_play_binge_match,
            stream_auto_play::stream_link_cache_get,
            stream_auto_play::stream_effective_video_id,
            stream_auto_play::stream_link_cache_save,
            stream_auto_play::stream_link_cache_remove,
            api::skip_segments_settings_get,
            api::skip_segments_settings_set,
            api::episode_ratings_fetch,
            api::parental_guide_fetch,
            api::subtitle_settings_get,
            subtitle_style_settings::subtitle_rendering_get,
            subtitle_style_settings::subtitle_style_set,
            subtitle_style_settings::subtitle_use_libass_set,
            subtitle_style_settings::subtitle_fonts_list,
            subtitle_style_settings::subtitle_font_import,
            subtitle_style_settings::subtitle_font_remove,
            subtitle_style_settings::subtitle_font_file,
            api::subtitle_settings_set,
            api::autosync_settings_get,
            api::autosync_settings_set,
            debrid::debrid_settings_get,
            debrid::debrid_settings_update,
            debrid::debrid_disconnect,
            debrid::debrid_set_api_key,
            debrid::debrid_device_auth_open,
            debrid::debrid_device_auth_close,
            debrid::debrid_resolve_playable,
            debrid::debrid_prepare_streams,
            debrid::cloud_library_refresh,
            debrid::cloud_library_resolve_playback,
            usenet::usenet_state,
            usenet::usenet_save_sources,
            usenet::usenet_save_engine_settings,
            usenet_platform::usenet_indexer_statuses,
            usenet_platform::usenet_test_provider,
            usenet_platform::usenet_tune_provider,
            usenet_platform::usenet_tune_stop,
            usenet_platform::usenet_test_indexer,
            usenet_platform::usenet_prepare,
            usenet_platform::usenet_release,
            usenet_platform::usenet_startup_report,
            usenet_platform::usenet_stats,
            usenet_platform::usenet_set_stats_period,
            usenet_platform::usenet_set_stats_content,
            usenet_platform::usenet_reset_stats,
            usenet_platform::usenet_ranking_draft,
            usenet_platform::usenet_preview_ranking,
            usenet_platform::usenet_export_ranking,
            usenet_platform::usenet_import_ranking,
            usenet_platform::usenet_remember_for_reuse,
            usenet_platform::usenet_restore_for_reuse,
            usenet_platform::usenet_arrange_outcomes,
            usenet_platform::usenet_prepare_with_fallback,
            usenet_platform::usenet_prefetch_first,
            usenet_platform::usenet_cancel_prefetch,
            p2p::p2p_settings_get,
            p2p::p2p_settings_update,
            p2p::p2p_clear_cache,
            servers::servers_list,
            servers::servers_sign_in,
            servers_plex::servers_plex_pending,
            servers_plex::servers_plex_clear_pending,
            servers_plex::servers_plex_start_pin,
            servers_plex::servers_plex_check_pin,
            servers_plex::servers_plex_account,
            servers_plex::servers_plex_reach,
            servers_plex::servers_plex_finish,
            servers_plex::servers_plex_close,
            servers_silo::servers_silo_pending,
            servers_silo::servers_silo_clear_pending,
            servers_silo::servers_silo_find,
            servers_silo::servers_silo_resume_pending,
            servers_silo::servers_silo_start_code,
            servers_silo::servers_silo_poll_code,
            servers_silo::servers_silo_cancel_code,
            servers_silo::servers_silo_password,
            servers_silo::servers_silo_profiles,
            servers_silo::servers_silo_finish,
            servers_silo::servers_silo_close,
            servers::servers_update,
            servers::servers_set_library_selected,
            servers::servers_refresh_libraries,
            servers::servers_remove,
            servers_catalog::servers_home_definitions,
            servers_catalog::servers_library_shelves,
            servers_catalog::servers_collection_target,
            servers_catalog::servers_title_libraries,
            servers_search::servers_search,
            servers_streams::servers_prepare_stream,
            servers_streams::servers_prepare_download,
            servers_playback::servers_newer_resume_position,
            collections::collections_list,
            collections::collections_available_catalogs,
            collections::collections_save,
            collections::collections_export_json,
            collections::collections_validate_json,
            collections::collections_import_json,
            collections::collections_pull_remote,
            collection_sources::collection_source_page,
            collection_sources::collections_tmdb_import_metadata,
            collection_sources::collections_tmdb_search_companies,
            collection_sources::collections_tmdb_search_collections,
            collection_sources::collections_tmdb_presets,
            collection_sources::collections_trakt_list_import_metadata,
            collection_sources::collections_trakt_search_lists,
            collection_sources::collections_trakt_prominent_lists,
            audiosync::audiosync_state_get,
            audiosync::audiosync_settings_update,
            audiosync::audiosync_model_download,
            downloads::downloads_state,
            downloads::downloads_device_has_downloads,
            downloads::downloads_watch_statuses,
            downloads::downloads_enqueue,
            downloads::downloads_pause,
            downloads::downloads_resume,
            downloads::downloads_retry,
            downloads::downloads_pause_all,
            downloads::downloads_resume_all,
            downloads::downloads_cancel,
            downloads::downloads_playable_uri,
            downloads::downloads_find_playable,
            downloads::downloads_local_subtitles,
            external_player::external_players_list,
            external_player::external_player_select_custom,
            external_player::external_player_open,
            downloads::downloads_prepare_subtitles,
            downloads::downloads_open_directory,
            audiosync::audiosync_model_delete,
            discord::discord_rpc_state,
            discord::discord_rpc_set_enabled,
            discord::discord_presence_publish,
            app_language::app_language_state,
            app_language::app_language_set,
            membership::membership_access_get,
            membership::membership_access_refresh,
            membership::membership_overview_get,
            membership::membership_overview_refresh,
            membership::membership_backgrounds_list,
            membership::membership_background_load,
            app_icon::app_icon_previews,
            app_icon::app_icon_state,
            app_icon::app_icon_select,
            app_icon::app_icon_clear_failure,
            deep_links::app_deep_link_take_pending,
            controller_sound::controller_sound_state,
            controller_sound::controller_sound_set_enabled,
            controller_sound::controller_sound_play,
            tray::desktop_tray_set_close_to_tray,
            tray::desktop_tray_set_labels,
            controller::controller_input_get,
            controller::controller_input_set,
            party::party_state,
            plugins::plugins_state,
            plugins::plugins_add_repository,
            plugins::plugins_remove_repository,
            plugins::plugins_refresh_repository,
            plugins::plugins_refresh_all,
            plugins::plugins_toggle_scraper,
            plugins::plugins_set_enabled,
            plugins::plugins_set_group_streams,
            plugins::plugins_enabled_scrapers,
            plugins::plugins_test_scraper,
            plugins::plugins_execute_scraper,
            plugins::plugins_get_settings_layout,
            plugins::plugins_scraper_settings_get,
            plugins::plugins_scraper_settings_save,
            party::party_set_controls_labels,
            party::party_refresh_enabled,
            party::party_preview,
            party::party_create,
            party::party_join,
            party::party_leave,
            party::party_end,
            party::party_remove_member,
            party::party_set_host_only,
            party::party_set_sharing,
            party::party_publish_playback,
            party::party_publish_media,
            party::party_set_local_status,
            party::party_chat_send,
            party::party_chat_retry,
            party::party_chat_set_open,
            party::party_chat_set_draft,
            party::party_companion_start,
            party::party_companion_leave,
            party::party_invite_link,
            party::party_expected_position,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build the Nuvio-rs application");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<discord::DiscordShell>().shutdown();
            app.state::<controller::ControllerShell>().shutdown();
            app.state::<controller_sound::ControllerSoundShell>().shutdown();
            app.state::<p2p::P2pShell>().shutdown();
            app.state::<party::PartyShell>().shutdown();
            app.state::<PlayerHost>().shutdown(app);
            if let Some(usenet) = usenet_platform::shared() {
                usenet.shutdown();
            }
        }
    });
}
