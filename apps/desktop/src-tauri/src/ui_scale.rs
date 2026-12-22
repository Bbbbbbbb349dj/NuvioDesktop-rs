//! The desktop UI scale (`desktopUiScaleForWindow`, `Theme.kt:200-214` at NuvioDesktop
//! `9419c682c`). Upstream multiplies the Compose density by it (`Theme.kt:232-243`), so every
//! dp of the app (sizes, spacing, radii, breakpoints) and every sp grow together. The port's
//! CSS px are those dp, so the main WebView's zoom factor is the same multiplier: it shrinks
//! the CSS viewport and enlarges every px exactly like the scaled density.
//!
//! Only the main WebView is zoomed. Upstream leaves out the player HUD (its own WebView inside
//! the native player container) and the PiP window, which the port hosts the same way.

use std::sync::atomic::{AtomicU64, Ordering};

use nuvio_core::desktop_window::desktop_ui_scale_for_physical;
use tauri::Manager;

/// Changes below this are invisible; skipping them avoids a relayout per resize pixel.
const MIN_ZOOM_CHANGE: f64 = 0.0005;

/// The zoom factor last applied to the main WebView (`f64` bits; 0 = none yet).
#[derive(Default)]
pub struct UiScaleState {
    applied: AtomicU64,
}

/// Re-measures the main window and applies `desktopUiScale` to the main WebView when it
/// changed. The window is measured in DIPs (inner size / scale factor), like the dp
/// `BoxWithConstraints` reads before `NuvioTheme` scales the density (`App.kt:136-141`),
/// never through the zoomed CSS viewport, so applying the zoom cannot feed back.
pub fn refresh(app: &tauri::AppHandle) {
    let Some(webview) = app.get_webview_window("main") else {
        return;
    };
    if webview.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(size), Ok(scale_factor)) = (webview.inner_size(), webview.scale_factor()) else {
        return;
    };
    if size.width == 0 || size.height == 0 {
        return;
    }
    let zoom = desktop_ui_scale_for_physical(size.width, size.height, scale_factor);
    let state = app.state::<UiScaleState>();
    let previous = f64::from_bits(state.applied.load(Ordering::SeqCst));
    if previous != 0.0 && (zoom - previous).abs() < MIN_ZOOM_CHANGE {
        return;
    }
    match webview.set_zoom(zoom) {
        Ok(()) => {
            state.applied.store(zoom.to_bits(), Ordering::SeqCst);
            log::debug!(
                "desktop UI scale {zoom:.3} for {}x{} px at {scale_factor}",
                size.width,
                size.height
            );
        }
        Err(error) => log::warn!("desktop UI scale not applied: {error}"),
    }
}
