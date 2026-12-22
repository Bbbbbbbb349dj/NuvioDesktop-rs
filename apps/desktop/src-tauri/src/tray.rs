//! Close to the Windows system tray (`DesktopTraySettings.desktop.kt`, `DesktopSystemTrayIcon.kt`
//! and `Main.kt:101-232` at NuvioDesktop `1e3982b6a`, PR #1221).
//!
//! Off by default. While it is on, an icon sits in the notification area and closing the window
//! only hides it: playback, downloads and Watch Party go on. The icon's menu opens the window
//! again or quits. Upstream supports it on Windows alone.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

/// `DesktopStorage.store("nuvio_desktop_tray_settings")`.
const STORE_FILE: &str = "nuvio_desktop_tray_settings.properties";
const CLOSE_TO_TRAY_KEY: &str = "close_to_tray";
/// `DesktopTraySettings.isSupported`.
const SUPPORTED: bool = cfg!(windows);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopTrayState {
    pub supported: bool,
    pub close_to_tray: bool,
}

/// `desktop_tray_open` and `desktop_tray_quit`. The shell has no string resources, so the UI sends
/// them once its dictionary is loaded and again when the language changes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayLabels {
    open: String,
    quit: String,
}

pub struct DesktopTray {
    store_path: PathBuf,
    close_to_tray: AtomicBool,
    icon_installed: AtomicBool,
    labels: Mutex<Option<TrayLabels>>,
}

impl DesktopTray {
    pub fn new(data_dir: PathBuf) -> Self {
        let store_path = data_dir.join(STORE_FILE);
        let close_to_tray = SUPPORTED && load_close_to_tray(&store_path);
        Self {
            store_path,
            close_to_tray: AtomicBool::new(close_to_tray),
            icon_installed: AtomicBool::new(false),
            labels: Mutex::new(None),
        }
    }

    fn state(&self) -> DesktopTrayState {
        DesktopTrayState {
            supported: SUPPORTED,
            close_to_tray: self.close_to_tray.load(Ordering::SeqCst),
        }
    }

    fn set_close_to_tray(&self, enabled: bool) -> Result<(), String> {
        if enabled && !SUPPORTED {
            return Err("The system tray is unavailable on this device.".into());
        }
        save_close_to_tray(&self.store_path, enabled).map_err(|error| error.to_string())?;
        self.close_to_tray.store(enabled, Ordering::SeqCst);
        Ok(())
    }

    /// An icon that cannot be shown turns the setting off (`Main.kt:199-222`), so closing the
    /// window never hides it with no way back.
    #[cfg(windows)]
    fn turn_off(&self) {
        if let Err(error) = self.set_close_to_tray(false) {
            log::warn!("close to tray not saved: {error}");
            self.close_to_tray.store(false, Ordering::SeqCst);
        }
    }
}

fn load_close_to_tray(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|content| {
        content
            .lines()
            .filter_map(|line| line.split_once('='))
            .any(|(key, value)| key.trim() == CLOSE_TO_TRAY_KEY && value.trim() == "true")
    })
}

fn save_close_to_tray(path: &Path, enabled: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, format!("{CLOSE_TO_TRAY_KEY}={enabled}\n"))
}

/// `shouldHideWindowToTray`.
fn should_hide_window_to_tray(close_to_tray_enabled: bool, tray_icon_installed: bool) -> bool {
    close_to_tray_enabled && tray_icon_installed
}

/// `closeApplication` (`Main.kt:141-154`): whether closing the main window hides it.
pub(crate) fn hides_window_on_close(app: &AppHandle) -> bool {
    let tray = app.state::<DesktopTray>();
    should_hide_window_to_tray(
        tray.close_to_tray.load(Ordering::SeqCst),
        tray.icon_installed.load(Ordering::SeqCst),
    )
}

/// The menu handler is one for the whole app, so it is added once and not with every icon.
#[cfg(windows)]
pub(crate) fn install_menu_handler(app: &AppHandle) {
    app.on_menu_event(|app, event| match event.id().as_ref() {
        windows_icon::OPEN_ID => crate::deep_links::focus_main_window(app),
        windows_icon::QUIT_ID => crate::quit_application(app),
        _ => {}
    });
}

/// `DisposableEffect(window, selected icon, closeToTrayEnabled, openLabel, quitLabel)`
/// (`Main.kt:189-232`): the icon is taken away and, while the setting is on, added again.
#[cfg(windows)]
pub(crate) fn refresh(app: &AppHandle) {
    let handle = app.clone();
    // The icon belongs to the main thread. A command already runs there, so this is immediate.
    let result = app.run_on_main_thread(move || {
        let tray = handle.state::<DesktopTray>();
        windows_icon::remove(&handle);
        tray.icon_installed.store(false, Ordering::SeqCst);
        if !tray.close_to_tray.load(Ordering::SeqCst) {
            return;
        }
        let labels = tray.labels.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(labels) = labels else { return };
        let Some(image) = crate::app_icon::tray_image(&handle) else {
            log::error!("the selected app icon has no tray image");
            tray.turn_off();
            return;
        };
        match windows_icon::install(&handle, image, &labels) {
            Ok(()) => tray.icon_installed.store(true, Ordering::SeqCst),
            Err(error) => {
                log::error!("failed to install the system tray icon: {error}");
                tray.turn_off();
            }
        }
    });
    if let Err(error) = result {
        log::warn!("system tray icon not refreshed: {error}");
    }
}

#[cfg(not(windows))]
pub(crate) fn refresh(_app: &AppHandle) {}

/// `std::process::exit` skips Tauri's cleanup, and Windows would keep a dead icon in the
/// notification area until the pointer passes over it.
#[cfg(not(windows))]
pub(crate) fn remove_before_process_exit(_app: &AppHandle) {}

#[cfg(windows)]
pub(crate) fn remove_before_process_exit(app: &AppHandle) {
    let (done, removed) = std::sync::mpsc::channel();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        windows_icon::remove(&handle);
        let _ = done.send(());
    });
    let _ = removed.recv_timeout(std::time::Duration::from_millis(500));
}

/// `DesktopSystemTrayIcon`.
#[cfg(windows)]
mod windows_icon {
    use super::TrayLabels;
    use tauri::AppHandle;
    use tauri::image::Image;
    use tauri::menu::MenuBuilder;
    use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};

    const TRAY_ID: &str = "nuvio-system-tray";
    pub(super) const OPEN_ID: &str = "desktop-tray-open";
    pub(super) const QUIT_ID: &str = "desktop-tray-quit";

    pub(super) fn install(app: &AppHandle, image: Image<'_>, labels: &TrayLabels) -> tauri::Result<()> {
        let menu = MenuBuilder::new(app)
            .text(OPEN_ID, &labels.open)
            .separator()
            .text(QUIT_ID, &labels.quit)
            .build()?;
        TrayIconBuilder::with_id(TRAY_ID)
            .icon(image)
            // The window's title, as upstream; the port's differs so both apps can be told apart.
            .tooltip("Nuvio-rs")
            .menu(&menu)
            .show_menu_on_left_click(false)
            // AWT sends a tray icon's action for a double click with the left button.
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } = event
                {
                    crate::deep_links::focus_main_window(tray.app_handle());
                }
            })
            .build(app)?;
        Ok(())
    }

    pub(super) fn remove(app: &AppHandle) {
        drop(app.remove_tray_by_id(TRAY_ID));
    }
}

/// `setCloseToTray`. The answer is the state after the icon was added: a failure turned it off.
#[tauri::command]
pub fn desktop_tray_set_close_to_tray(
    app: AppHandle,
    tray: State<'_, DesktopTray>,
    enabled: bool,
) -> Result<DesktopTrayState, String> {
    tray.set_close_to_tray(enabled)?;
    refresh(&app);
    Ok(tray.state())
}

#[tauri::command]
pub fn desktop_tray_set_labels(
    app: AppHandle,
    tray: State<'_, DesktopTray>,
    open: String,
    quit: String,
) -> DesktopTrayState {
    let labels = Some(TrayLabels { open, quit });
    let changed = {
        let mut current = tray.labels.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *current != labels;
        *current = labels;
        changed
    };
    if changed {
        refresh(&app);
    }
    tray.state()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `DesktopSystemTrayIconTest`: `window closes to tray only when enabled and icon is installed`.
    #[test]
    fn window_closes_to_tray_only_when_enabled_and_icon_is_installed() {
        assert!(should_hide_window_to_tray(true, true));
        assert!(!should_hide_window_to_tray(false, true));
        assert!(!should_hide_window_to_tray(true, false));
    }

    #[test]
    fn close_to_tray_is_off_until_chosen_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let tray = DesktopTray::new(dir.path().to_path_buf());
        assert!(!tray.state().close_to_tray);
        assert_eq!(tray.state().supported, cfg!(windows));

        let saved = tray.set_close_to_tray(true);
        assert_eq!(saved.is_ok(), SUPPORTED);
        assert_eq!(
            DesktopTray::new(dir.path().to_path_buf()).state().close_to_tray,
            SUPPORTED
        );

        tray.set_close_to_tray(false).unwrap();
        assert!(!DesktopTray::new(dir.path().to_path_buf()).state().close_to_tray);
    }

    /// `store.getBoolean(CloseToTrayKey) == true && isSupported`.
    #[test]
    fn a_stored_choice_is_ignored_where_there_is_no_tray() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(STORE_FILE), "close_to_tray=true\n").unwrap();
        assert_eq!(
            DesktopTray::new(dir.path().to_path_buf()).state().close_to_tray,
            SUPPORTED
        );
    }
}
