//! Platform-window-handle conversion shared with the shell (`player_host`).
//! Kept Tauri-free so the macOS path is compile-checked in `target/mac-check`.

#[cfg(target_os = "macos")]
use raw_window_handle::RawWindowHandle;

/// Raw `NSView*` from the main window's AppKit handle (`NativeHostHandle::from_raw`).
#[cfg(target_os = "macos")]
pub fn macos_host_view_from_raw(handle: RawWindowHandle) -> Result<isize, String> {
    match handle {
        RawWindowHandle::AppKit(handle) => Ok(handle.ns_view.as_ptr() as isize),
        _ => Err("unexpected macOS window handle".into()),
    }
}
