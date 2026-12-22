//! Main window placement across launches (`DesktopWindowModeStorage.kt`, `Main.kt:93-186` at
//! NuvioDesktop `9419c682c`). The state lives in `window_state.json` inside the port's own
//! app data folder (`%APPDATA%\Nuvio-rs`), never in the Compose app's `Nuvio` folder.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nuvio_core::desktop_window::{
    DEFAULT_WINDOW_HEIGHT_DP, DEFAULT_WINDOW_WIDTH_DP, InitialPlacement, WindowGeometry, WindowModeState,
    initial_placement,
};
use nuvio_core::paths::HostOs;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Monitor};

const FILE_NAME: &str = "window_state.json";
/// Coalesces the burst of move/resize events of a drag into one write.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Managed state: the last known window mode and a debounced writer.
pub struct WindowStateStore {
    path: Option<PathBuf>,
    state: Mutex<WindowModeState>,
    generation: AtomicU64,
}

impl WindowStateStore {
    pub fn open(data_dir: Option<PathBuf>) -> Self {
        let path = data_dir.map(|dir| dir.join(FILE_NAME));
        let state = path.as_deref().map(load).unwrap_or_default();
        Self {
            path,
            state: Mutex::new(state),
            generation: AtomicU64::new(0),
        }
    }

    pub fn snapshot(&self) -> WindowModeState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update(&self, app: &AppHandle, change: impl FnOnce(&mut WindowModeState)) {
        let changed = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let before = state.clone();
            change(&mut state);
            *state != before
        };
        if !changed {
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SAVE_DEBOUNCE);
            let store = app.state::<WindowStateStore>();
            if store.generation.load(Ordering::SeqCst) == generation {
                store.flush();
            }
        });
    }

    /// `saveWasFullscreen`: after every fullscreen toggle of the main window (`Main.kt:153`).
    pub fn save_was_fullscreen(&self, app: &AppHandle, fullscreen: bool) {
        self.update(app, |state| state.was_fullscreen = Some(fullscreen));
    }

    /// `loadWasFullscreen()`.
    pub fn was_fullscreen(&self) -> bool {
        self.snapshot().was_fullscreen.unwrap_or(false)
    }

    /// Writes the current state now (also used on close).
    pub fn flush(&self) {
        let Some(path) = self.path.as_deref() else { return };
        let state = self.snapshot();
        match serde_json::to_vec(&state) {
            Ok(bytes) => {
                if let Err(error) = nuvio_storage::settings_file::write_atomically(path, &bytes) {
                    log::warn!("window state not saved: {error}");
                }
            }
            Err(error) => log::warn!("window state not serialized: {error}"),
        }
    }
}

fn load(path: &Path) -> WindowModeState {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Monitor bounds in logical units, each at its own scale (AWT screen device bounds).
fn logical_monitors(monitors: &[Monitor]) -> Vec<WindowGeometry> {
    monitors
        .iter()
        .map(|monitor| {
            let scale = monitor.scale_factor();
            let position = monitor.position().to_logical::<f64>(scale);
            let size = monitor.size().to_logical::<f64>(scale);
            WindowGeometry {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

/// `Main.kt:93-114`: where the main window opens.
pub fn placement(app: &AppHandle) -> InitialPlacement {
    let monitors = app
        .available_monitors()
        .map(|m| logical_monitors(&m))
        .unwrap_or_default();
    initial_placement(
        &app.state::<WindowStateStore>().snapshot(),
        HostOs::current(),
        &monitors,
    )
}

/// Applies the floating geometry to the (still hidden) window. Compose sizes the whole
/// window (`WindowState.size`), Tauri the client area, so the frame is subtracted.
///
/// LXV-05, Linux: the frame is unknown until the window is mapped (GNOME on Wayland also
/// counts the client-side shadow in it), so subtracting it made the window grow at every
/// launch (52 x 89 px per launch on GNOME 46 Wayland, by the title bar on X11). Linux saves
/// and restores GTK's own window size (`gtk_window_get_size`, which `gtk_window_resize`
/// takes back unchanged) and fits it into the monitor's work area.
pub fn apply_floating_geometry(window: &tauri::WebviewWindow, placement: &InitialPlacement) {
    #[cfg(target_os = "linux")]
    {
        let geometry = placement.geometry.map(|g| linux_fit_to_work_area(window, g));
        let (width, height) = geometry.map_or((DEFAULT_WINDOW_WIDTH_DP, DEFAULT_WINDOW_HEIGHT_DP), |g| {
            (g.width, g.height)
        });
        let _ = window.set_size(LogicalSize::new(width.max(1.0), height.max(1.0)));
        if let Some(geometry) = geometry {
            let _ = window.set_position(LogicalPosition::new(geometry.x, geometry.y));
        }
    }
    #[cfg(not(target_os = "linux"))]
    apply_outer_geometry(window, placement);
}

/// The work area of the monitor nearest the geometry's centre, in GTK's logical pixels.
#[cfg(target_os = "linux")]
fn linux_fit_to_work_area(window: &tauri::WebviewWindow, geometry: WindowGeometry) -> WindowGeometry {
    use gtk::prelude::*;
    let Ok(gtk_window) = window.gtk_window() else {
        return geometry;
    };
    let display = gtk_window.display();
    let center_x = (geometry.x + geometry.width / 2.0) as i32;
    let center_y = (geometry.y + geometry.height / 2.0) as i32;
    let Some(monitor) = display
        .monitor_at_point(center_x, center_y)
        .or_else(|| display.primary_monitor())
    else {
        return geometry;
    };
    let area = monitor.workarea();
    nuvio_core::desktop_window::fit_to_work_area(
        geometry,
        WindowGeometry {
            x: f64::from(area.x()),
            y: f64::from(area.y()),
            width: f64::from(area.width()),
            height: f64::from(area.height()),
        },
    )
}

/// GTK's window size in logical pixels: without the Wayland client-side shadow and title
/// bar or the X11 window manager frame, the unit `gtk_window_resize` takes (LXV-05).
#[cfg(target_os = "linux")]
fn linux_window_size(window: &tauri::Window) -> Option<(f64, f64)> {
    use gtk::prelude::*;
    let (width, height) = window.gtk_window().ok()?.size();
    Some((f64::from(width), f64::from(height)))
}

#[cfg(not(target_os = "linux"))]
fn apply_outer_geometry(window: &tauri::WebviewWindow, placement: &InitialPlacement) {
    let (width, height) = placement
        .geometry
        .map_or((DEFAULT_WINDOW_WIDTH_DP, DEFAULT_WINDOW_HEIGHT_DP), |g| {
            (g.width, g.height)
        });
    let scale = window.scale_factor().unwrap_or(1.0);
    let (frame_w, frame_h) = match (window.outer_size(), window.inner_size()) {
        (Ok(outer), Ok(inner)) => (
            f64::from(outer.width.saturating_sub(inner.width)) / scale,
            f64::from(outer.height.saturating_sub(inner.height)) / scale,
        ),
        _ => (0.0, 0.0),
    };
    let _ = window.set_size(LogicalSize::new(
        (width - frame_w).max(1.0),
        (height - frame_h).max(1.0),
    ));
    if let Some(geometry) = placement.geometry {
        let _ = window.set_position(LogicalPosition::new(geometry.x, geometry.y));
    }
}

fn is_fullscreen(window: &tauri::Window) -> bool {
    if window.is_fullscreen().unwrap_or(false) {
        return true;
    }
    let hwnd = window
        .app_handle()
        .state::<crate::player_host::PlayerHost>()
        .main_hwnd();
    hwnd != 0 && nuvio_platform::is_borderless_fullscreen(hwnd)
}

/// `Main.kt:165-186`: on every move/resize of the main window, remember whether it is
/// maximized (not on macOS) and, while floating, its position and size. Minimized and
/// fullscreen windows are skipped.
pub fn on_moved_or_resized(window: &tauri::Window) {
    // `snapshotFlow { windowState.placement }` off Windows (`Main.kt:149-156`): on macOS the
    // window's own fullscreen button changes the placement too, and resizes the window.
    #[cfg(target_os = "macos")]
    {
        if window.label() == "main" && !window.is_minimized().unwrap_or(false) {
            let app = window.app_handle().clone();
            app.state::<WindowStateStore>()
                .save_was_fullscreen(&app, window.is_fullscreen().unwrap_or(false));
        }
    }
    if window.label() != "main" || window.is_minimized().unwrap_or(false) || is_fullscreen(window) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let scale = window.scale_factor().unwrap_or(1.0);
    let geometry = match (window.outer_position(), window.outer_size()) {
        (Ok(position), Ok(size)) if !maximized => {
            let position = position.to_logical::<f64>(scale);
            let size = size.to_logical::<f64>(scale);
            #[cfg(target_os = "linux")]
            let (width, height) = linux_window_size(window).unwrap_or((size.width, size.height));
            #[cfg(not(target_os = "linux"))]
            let (width, height) = (size.width, size.height);
            Some(WindowGeometry {
                x: position.x,
                y: position.y,
                width,
                height,
            })
        }
        _ => None,
    };
    let app = window.app_handle().clone();
    app.state::<WindowStateStore>().update(&app, |state| {
        if HostOs::current() != HostOs::MacOs {
            state.was_maximized = Some(maximized);
        }
        if let Some(geometry) = geometry {
            state.record_geometry(geometry);
        }
    });
}
