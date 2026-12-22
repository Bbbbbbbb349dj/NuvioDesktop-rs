//! Small Win32 helpers shared by the player host and the WebView2 warmup.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

use nuvio_core::PlayerError;
use nuvio_core::paths::{HostOs, app_subdir};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_FLAG, D3D11_FEATURE_D3D11_OPTIONS2, D3D11_FEATURE_DATA_D3D11_OPTIONS2,
    D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

pub fn raw(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

pub fn is_window(raw: isize) -> bool {
    // SAFETY: IsWindow accepts any value and only reports whether it is a live window.
    raw != 0 && unsafe { IsWindow(Some(hwnd(raw))) }.as_bool()
}

/// `%LOCALAPPDATA%` (created if missing).
pub fn local_app_data() -> Result<PathBuf, PlayerError> {
    // SAFETY: the returned buffer is freed with CoTaskMemFree right after copying it.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_CREATE, None)
            .map_err(|error| PlayerError::Platform(format!("SHGetKnownFolderPath failed: {error}")))?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as *const c_void));
        text.map(PathBuf::from)
            .map_err(|error| PlayerError::Platform(format!("invalid LocalAppData path: {error}")))
    }
}

/// `%LOCALAPPDATA%\Nuvio-rs\<name>` (created if missing). Never the Compose app's folder.
pub fn local_app_dir(name: &str) -> Result<PathBuf, PlayerError> {
    let dir = app_subdir(&local_app_data()?, HostOs::Windows, name);
    std::fs::create_dir_all(&dir)
        .map_err(|error| PlayerError::Platform(format!("cannot create {}: {error}", dir.display())))?;
    Ok(dir)
}

/// User data folder shared by the overlay WebView and its warmup.
pub fn webview_user_data_dir() -> Result<PathBuf, PlayerError> {
    local_app_dir("WebView2")
}

/// `gpu-shader-cache-dir` for libmpv.
pub fn mpv_shader_cache_dir() -> Option<String> {
    local_app_dir("Cache\\mpv-shaders")
        .ok()
        .map(|dir| dir.to_string_lossy().into_owned())
}

/// Whether the default D3D11 adapter is an integrated GPU (unified memory).
pub fn unified_memory_gpu() -> bool {
    static UNIFIED: OnceLock<bool> = OnceLock::new();
    *UNIFIED.get_or_init(|| {
        let mut device: Option<ID3D11Device> = None;
        // SAFETY: standard device creation with out-parameters that live on this stack frame.
        let created = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        let Some(device) = created.ok().and(device) else {
            return false;
        };
        let mut options = D3D11_FEATURE_DATA_D3D11_OPTIONS2::default();
        // SAFETY: `options` matches the requested feature struct and size.
        let supported = unsafe {
            device.CheckFeatureSupport(
                D3D11_FEATURE_D3D11_OPTIONS2,
                (&mut options as *mut D3D11_FEATURE_DATA_D3D11_OPTIONS2).cast(),
                std::mem::size_of::<D3D11_FEATURE_DATA_D3D11_OPTIONS2>() as u32,
            )
        };
        supported.is_ok() && options.UnifiedMemoryArchitecture.as_bool()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_dir_is_isolated() {
        let dir = webview_user_data_dir().unwrap();
        let text = dir.to_string_lossy();
        assert!(text.ends_with("Nuvio-rs\\WebView2"), "{text}");
        assert!(dir.is_dir());
    }

    #[test]
    fn null_window_is_not_a_window() {
        assert!(!is_window(0));
        assert_eq!(raw(hwnd(1234)), 1234);
    }
}
