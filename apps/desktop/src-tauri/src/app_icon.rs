//! App icon selection (`AppIconRepository`, `AppIconPlatform.desktop.kt`,
//! `WindowsAppShortcutIconUpdater.kt`, `MacAppIconUpdater.kt`). Desktop only: writes the chosen
//! `.ico` into the Nuvio-rs icons folder, updates the Nuvio-rs Windows shortcuts, swaps the macOS
//! bundle icon, changes the window icon and restarts the app.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IcoFrame {
    width: u32,
    height: u32,
    bit_count: u16,
    size: u32,
    offset: u32,
    is_png: bool,
}

/// Parses the ICO directory (all frames, including PNG-compressed 256 px entries).
fn ico_frames(bytes: &[u8]) -> Result<Vec<IcoFrame>, String> {
    if bytes.len() < 6 {
        return Err("icon is too short".into());
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut frames = Vec::with_capacity(count);
    for index in 0..count {
        let entry = 6 + index * 16;
        if entry + 16 > bytes.len() {
            return Err("icon directory is truncated".into());
        }
        let width = if bytes[entry] == 0 {
            256
        } else {
            bytes[entry] as u32
        };
        let height = if bytes[entry + 1] == 0 {
            256
        } else {
            bytes[entry + 1] as u32
        };
        let bit_count = u16::from_le_bytes([bytes[entry + 6], bytes[entry + 7]]);
        let size = u32::from_le_bytes([
            bytes[entry + 8],
            bytes[entry + 9],
            bytes[entry + 10],
            bytes[entry + 11],
        ]);
        let offset = u32::from_le_bytes([
            bytes[entry + 12],
            bytes[entry + 13],
            bytes[entry + 14],
            bytes[entry + 15],
        ]);
        let is_png = bytes
            .get(offset as usize..offset as usize + 8)
            .is_some_and(|header| header == b"\x89PNG\r\n\x1a\n");
        frames.push(IcoFrame {
            width,
            height,
            bit_count,
            size,
            offset,
            is_png,
        });
    }
    frames.sort_by_key(|frame| frame.width);
    Ok(frames)
}

fn largest_ico_frame(icon: &AppIconDef) -> Option<(&'static [u8], IcoFrame)> {
    let bytes = icon.ico?;
    let frame = ico_frames(bytes)
        .ok()?
        .into_iter()
        .max_by_key(|frame| frame.width)?;
    let data = bytes.get(frame.offset as usize..frame.offset as usize + frame.size as usize)?;
    Some((data, frame))
}

fn windows_icon_preview_data_url(icon: &AppIconDef) -> Option<String> {
    let (data, frame) = largest_ico_frame(icon)?;
    if frame.is_png {
        return Some(format!(
            "data:image/png;base64,{}",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, data)
        ));
    }
    let bytes = icon.ico?;
    Some(format!(
        "data:image/x-icon;base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
    ))
}

pub(crate) struct AppIconDef {
    key: &'static str,
    platform_name: Option<&'static str>,
    ico: Option<&'static [u8]>,
    icns: Option<&'static [u8]>,
    png: &'static [u8],
}

const ICONS: &[AppIconDef] = &[
    AppIconDef {
        key: "original",
        platform_name: None,
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-original-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-original-transparent.icns"
        )),
        png: include_bytes!("../icons/128x128.png"),
    },
    AppIconDef {
        key: "gold",
        platform_name: Some("AppIconGold"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-gold-transparent.ico"
        )),
        icns: None,
        png: include_bytes!("../icons/128x128.png"),
    },
    AppIconDef {
        key: "arctic_blue",
        platform_name: Some("AppIconArcticBlue"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-arctic_blue-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-arctic_blue-transparent.icns"
        )),
        png: include_bytes!("../../ui/public/images/app_icons/app_icon_arctic_blue_transparent.png"),
    },
    AppIconDef {
        key: "emerald",
        platform_name: Some("AppIconEmerald"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-emerald-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-emerald-transparent.icns"
        )),
        png: include_bytes!("../icons/128x128.png"),
    },
    AppIconDef {
        key: "rose_gold",
        platform_name: Some("AppIconRoseGold"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-rose_gold-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-rose_gold-transparent.icns"
        )),
        png: include_bytes!("../icons/128x128.png"),
    },
    AppIconDef {
        key: "copper",
        platform_name: Some("AppIconCopper"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-copper-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-copper-transparent.icns"
        )),
        png: include_bytes!("../../ui/public/images/app_icons/app_icon_copper.png"),
    },
    AppIconDef {
        key: "graphite",
        platform_name: Some("AppIconGraphite"),
        ico: Some(include_bytes!(
            "../resources/app-icons/app-icon-graphite-transparent.ico"
        )),
        icns: Some(include_bytes!(
            "../resources/app-icons/app-icon-graphite-transparent.icns"
        )),
        png: include_bytes!("../icons/128x128.png"),
    },
];

const WINDOWS_ICON_DIR_NAME: &str = "Nuvio-rs";
const SHORTCUT_FILE_NAME: &str = "Nuvio-rs.lnk";

fn is_supported() -> bool {
    cfg!(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "linux"
    ))
}

fn requires_close_confirmation() -> bool {
    true
}

fn find_by_key(key: &str) -> Option<&'static AppIconDef> {
    ICONS.iter().find(|icon| icon.key == key.trim())
}

fn find_by_platform_name(name: Option<&str>) -> Option<&'static AppIconDef> {
    let name = name?.trim();
    ICONS.iter().find(|icon| icon.platform_name == Some(name))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredAppIcon {
    selected_icon_key: Option<String>,
    selected_icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconState {
    pub selected: String,
    pub pending: Option<String>,
    pub change_failed: bool,
    pub supported: bool,
    pub requires_close_confirmation: bool,
}

fn store_path(app: &AppHandle) -> Option<PathBuf> {
    crate::app_data_dir(app).map(|dir| dir.join("app_icon.json"))
}

fn load_stored(app: &AppHandle) -> StoredAppIcon {
    store_path(app)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_stored(app: &AppHandle, stored: &StoredAppIcon) {
    let Some(path) = store_path(app) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(stored) {
        let _ = std::fs::write(path, bytes);
    }
}

fn selected_def(stored: &StoredAppIcon) -> &'static AppIconDef {
    stored
        .selected_icon_key
        .as_deref()
        .and_then(find_by_key)
        .or_else(|| find_by_platform_name(stored.selected_icon.as_deref()))
        .unwrap_or(&ICONS[0])
}

fn state_from_stored(stored: &StoredAppIcon) -> AppIconState {
    let selected = selected_def(stored);
    AppIconState {
        selected: selected.key.to_string(),
        pending: None,
        change_failed: false,
        supported: is_supported(),
        requires_close_confirmation: requires_close_confirmation(),
    }
}

/// `Main.kt`: the desktop window icon comes from the `desktopMain` classpath PNG
/// (`icons/app-icon-{key}-transparent.png`); Gold has no such desktop PNG and leaves it unchanged.
pub fn apply_saved_window_icon(app: &AppHandle) {
    let stored = load_stored(app);
    apply_window_icon(app, selected_def(&stored));
}

fn apply_window_icon(app: &AppHandle, icon: &AppIconDef) {
    // Upstream's desktop classpath has no `icons/app-icon-gold-transparent.png`, so choosing Gold
    // leaves the window icon unchanged.
    if icon.key == "gold" {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(window) = app.get_webview_window("main")
            && let Ok(hwnd) = window.hwnd()
        {
            apply_windows_icon_to_hwnd(hwnd.0 as isize, icon);
            return;
        }
    }
    let Ok(image) = tauri::image::Image::from_bytes(icon.png) else {
        return;
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(image);
    }
}

/// `loadDesktopTrayImage` (`Main.kt:327-347`): `icons/app-icon-{key}-transparent.png` at the
/// notification area's size (`TrayIcon.isImageAutoSize`). Gold has no such file upstream, so it
/// has no tray icon.
#[cfg(target_os = "windows")]
pub(crate) fn tray_image(app: &AppHandle) -> Option<tauri::image::Image<'static>> {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
    tray_image_for(selected_def(&load_stored(app)), size)
}

#[cfg(target_os = "windows")]
fn tray_image_for(icon: &AppIconDef, size: u32) -> Option<tauri::image::Image<'static>> {
    if icon.key == "gold" {
        return None;
    }
    let source = tauri::image::Image::from_bytes(icon.png).ok()?;
    let rgba = shrink_rgba(source.rgba(), source.width(), source.height(), size)?;
    Some(tauri::image::Image::new_owned(rgba, size, size))
}

/// Averages the source pixels under each target pixel, weighted by alpha so the colour of
/// transparent pixels does not bleed into the edges.
#[cfg(target_os = "windows")]
fn shrink_rgba(source: &[u8], width: u32, height: u32, size: u32) -> Option<Vec<u8>> {
    if width < size || height < size || source.len() != (width * height * 4) as usize {
        return None;
    }
    let mut target = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let rows = (y * height / size)..((y + 1) * height / size);
        for x in 0..size {
            let columns = (x * width / size)..((x + 1) * width / size);
            let (mut color, mut alpha, mut count) = ([0u64; 3], 0u64, 0u64);
            for row in rows.clone() {
                for column in columns.clone() {
                    let at = ((row * width + column) * 4) as usize;
                    let a = u64::from(source[at + 3]);
                    for (sum, value) in color.iter_mut().zip(&source[at..at + 3]) {
                        *sum += u64::from(*value) * a;
                    }
                    alpha += a;
                    count += 1;
                }
            }
            for sum in color {
                target.push(sum.checked_div(alpha).unwrap_or(0) as u8);
            }
            target.push((alpha / count.max(1)) as u8);
        }
    }
    Some(target)
}

#[cfg(target_os = "windows")]
fn windows_icon_for_metric(
    icon: &AppIconDef,
    metric: windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX,
) -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, GetSystemMetrics, LR_DEFAULTCOLOR,
    };
    let bytes = icon.ico?;
    let frames = ico_frames(bytes).ok()?;
    let target = unsafe { GetSystemMetrics(metric) }.max(1) as u32;
    let frame = frames
        .iter()
        .filter(|frame| !frame.is_png)
        .min_by_key(|frame| frame.width.abs_diff(target))?;
    let data = bytes.get(frame.offset as usize..frame.offset as usize + frame.size as usize)?;
    let handle = unsafe {
        CreateIconFromResourceEx(
            data,
            true,
            0x0003_0000,
            frame.width as i32,
            frame.height as i32,
            LR_DEFAULTCOLOR,
        )
    }
    .ok()?;
    Some(handle.0 as isize)
}

#[cfg(target_os = "windows")]
pub(crate) fn apply_windows_icon_to_hwnd(hwnd: isize, icon: &AppIconDef) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, HICON, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
    };
    if hwnd == 0 {
        return;
    }
    #[allow(clippy::type_complexity)]
    static PREVIOUS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<isize, (Option<isize>, Option<isize>)>>,
    > = std::sync::OnceLock::new();
    let previous = PREVIOUS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let small = windows_icon_for_metric(icon, SM_CXSMICON);
    let big = windows_icon_for_metric(icon, SM_CXICON);
    let mut store = previous.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((old_small, old_big)) = store.insert(hwnd, (small, big)) {
        for old in [old_small, old_big].into_iter().flatten() {
            if Some(old) != small && Some(old) != big {
                unsafe {
                    let _ = DestroyIcon(HICON(old as *mut core::ffi::c_void));
                }
            }
        }
    }
    if let Some(hicon) = small {
        unsafe {
            SendMessageW(
                HWND(hwnd as *mut core::ffi::c_void),
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(hicon)),
            );
        }
    }
    if let Some(hicon) = big {
        unsafe {
            SendMessageW(
                HWND(hwnd as *mut core::ffi::c_void),
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(hicon)),
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn apply_saved_icon_to_hwnd(_app: &AppHandle, _hwnd: isize) {}

#[cfg(target_os = "windows")]
pub(crate) fn apply_saved_icon_to_hwnd(app: &AppHandle, hwnd: isize) {
    let stored = load_stored(app);
    apply_windows_icon_to_hwnd(hwnd, selected_def(&stored));
}

#[tauri::command]
pub fn app_icon_previews(app: AppHandle) -> std::collections::HashMap<String, String> {
    let mut previews = std::collections::HashMap::new();
    if cfg!(target_os = "windows") {
        for icon in ICONS {
            if let Some(url) = windows_icon_preview_data_url(icon) {
                previews.insert(icon.key.to_string(), url);
            }
        }
    }
    let _ = app;
    previews
}

#[tauri::command]
pub fn app_icon_state(app: AppHandle) -> AppIconState {
    state_from_stored(&load_stored(&app))
}

/// `AppIconRepository.select`: persists the key, updates the Windows shortcut icon or macOS
/// bundle icon, changes the window icon and restarts after 900 ms.
#[tauri::command]
pub fn app_icon_select(app: AppHandle, key: String) -> Result<AppIconState, String> {
    let Some(icon) = find_by_key(&key) else {
        return Err(format!("unknown app icon: {key}"));
    };
    let mut stored = load_stored(&app);
    let current = state_from_stored(&stored);
    if current.selected == icon.key {
        return Ok(current);
    }
    stored.selected_icon_key = Some(icon.key.to_string());
    stored.selected_icon = icon.platform_name.map(str::to_string);
    save_stored(&app, &stored);
    apply_window_icon(&app, icon);
    crate::tray::refresh(&app);
    #[cfg(target_os = "windows")]
    if let Some(host) = app.try_state::<crate::player_host::PlayerHost>()
        && let Some(hwnd) = host.pip_hwnd()
    {
        apply_windows_icon_to_hwnd(hwnd, icon);
    }

    if cfg!(target_os = "windows") {
        // Gold has no `.ico` resource upstream, so it only persists the key and restarts.
        if let Some(ico) = icon.ico {
            let _ = update_windows_shortcuts(icon.key, ico);
        }
        schedule_windows_restart(&app);
    } else if cfg!(target_os = "macos") {
        if let Some(icns) = icon.icns {
            let _ = update_macos_bundle_icon(icns);
        }
        schedule_macos_restart();
    }
    Ok(state_from_stored(&stored))
}

#[tauri::command]
pub fn app_icon_clear_failure(app: AppHandle) -> AppIconState {
    state_from_stored(&load_stored(&app))
}

fn known_folder(name: &str) -> Option<PathBuf> {
    let command = format!("[Environment]::GetFolderPath([Environment+SpecialFolder]::{name})");
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-WindowStyle",
            "Hidden",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &command,
        ])
        .output()
        .ok()?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then(|| PathBuf::from(value))
}

fn shortcut_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(desktop) = known_folder("Desktop") {
        paths.push(desktop.join(SHORTCUT_FILE_NAME));
    }
    if let Some(programs) = known_folder("Programs") {
        paths.push(programs.join(SHORTCUT_FILE_NAME));
        paths.push(programs.join(WINDOWS_ICON_DIR_NAME).join(SHORTCUT_FILE_NAME));
    }
    if let Some(application_data) = known_folder("ApplicationData") {
        paths.push(
            application_data
                .join("Microsoft")
                .join("Internet Explorer")
                .join("Quick Launch")
                .join("User Pinned")
                .join("TaskBar")
                .join(SHORTCUT_FILE_NAME),
        );
    }
    if let Some(common_desktop) = known_folder("CommonDesktopDirectory") {
        paths.push(common_desktop.join(SHORTCUT_FILE_NAME));
    }
    if let Some(common_programs) = known_folder("CommonPrograms") {
        paths.push(
            common_programs
                .join(WINDOWS_ICON_DIR_NAME)
                .join(SHORTCUT_FILE_NAME),
        );
        paths.push(common_programs.join(SHORTCUT_FILE_NAME));
    }
    paths
}

fn normalized(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn update_windows_shortcuts(key: &str, ico: &[u8]) -> Result<(), String> {
    let local = known_folder("LocalApplicationData")
        .or_else(|| std::env::var("LOCALAPPDATA").ok().map(PathBuf::from))
        .ok_or_else(|| "LocalApplicationData not available".to_string())?;
    let icon_dir = local.join(WINDOWS_ICON_DIR_NAME).join("icons");
    std::fs::create_dir_all(&icon_dir).map_err(|e| e.to_string())?;
    let icon_file = icon_dir.join(format!("app-icon-{key}-transparent.ico"));
    std::fs::write(&icon_file, ico).map_err(|e| e.to_string())?;

    let shortcuts = shortcut_paths()
        .into_iter()
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    let elevated_roots = ["CommonDesktopDirectory", "CommonPrograms"]
        .into_iter()
        .filter_map(known_folder)
        .map(|root| normalized(&root))
        .collect::<Vec<_>>();
    let (elevated, user): (Vec<PathBuf>, Vec<PathBuf>) = shortcuts.into_iter().partition(|shortcut| {
        let target = normalized(shortcut);
        elevated_roots.iter().any(|root| target.starts_with(root))
    });
    for shortcut in user {
        set_shortcut_icon(&shortcut, &icon_file);
    }
    if !elevated.is_empty() {
        set_shortcut_icons_elevated(&elevated, &icon_file);
    }
    Ok(())
}

/// Quotes `value` as a PowerShell single-quoted string literal.
///
/// PowerShell ends such a string at `'` and also at the typographic quotes U+2018, U+2019,
/// U+201A and U+201B, and reads any two of them in a row as one literal character, so every one
/// of the five is doubled. Doubling only `'` let a path with a typographic quote run code (R11-03).
fn powershell_single_quoted(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for ch in value.chars() {
        if matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(ch);
        }
        quoted.push(ch);
    }
    quoted.push('\'');
    quoted
}

/// Script that sets the icon of one shortcut the user can write.
fn shortcut_icon_script(shortcut: &Path, icon_file: &Path) -> String {
    let shortcut = powershell_single_quoted(&shortcut.to_string_lossy());
    let icon = powershell_single_quoted(&format!("{},0", icon_file.to_string_lossy()));
    format!(
        "$shell = New-Object -ComObject WScript.Shell; $shortcut = $shell.CreateShortcut({shortcut}); $shortcut.IconLocation = {icon}; $shortcut.Save()"
    )
}

fn set_shortcut_icon(shortcut: &Path, icon_file: &Path) {
    let script = shortcut_icon_script(shortcut, icon_file);
    let mut child = match std::process::Command::new("powershell.exe")
        .args([
            "-WindowStyle",
            "Hidden",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return,
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
}

/// Script run elevated to set the icon of the shortcuts in common (all-users) folders.
fn elevated_icon_script(shortcuts: &[PathBuf], icon_file: &Path) -> String {
    let icon = powershell_single_quoted(&icon_file.to_string_lossy());
    let paths = shortcuts
        .iter()
        .map(|path| powershell_single_quoted(&path.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "$icon = {icon}; $shell = New-Object -ComObject WScript.Shell; $shortcuts = @({paths}); $shortcuts | ForEach-Object {{ $shortcut = $shell.CreateShortcut($_); $shortcut.IconLocation = $icon + ',0'; $shortcut.Save() }}"
    )
}

/// Value for PowerShell's `-EncodedCommand`: base64 of the UTF-16LE script.
fn powershell_encoded_command(script: &str) -> String {
    use base64::Engine as _;
    let bytes = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<u8>>();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Non-elevated launcher that asks UAC to run the icon script.
///
/// SEC-08 (deviation from upstream, which writes a temp `.ps1` and runs it with `-File`): the
/// elevated script travels inline as `-EncodedCommand`, so no file exists that another process
/// could swap between the write and the UAC prompt. Base64 has no quotes, so it needs no escaping.
/// The elevated process is Windows PowerShell from the system directory
/// (`[Environment]::SystemDirectory`, the `GetSystemDirectory` API, not an environment variable),
/// never a `powershell.exe` found through the search path.
fn elevated_icon_launcher(shortcuts: &[PathBuf], icon_file: &Path) -> String {
    let encoded = powershell_encoded_command(&elevated_icon_script(shortcuts, icon_file));
    format!(
        "Start-Process -FilePath {ELEVATED_POWERSHELL} -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList @('-WindowStyle','Hidden','-NoProfile','-NonInteractive','-EncodedCommand','{encoded}')"
    )
}

/// Full path of the system's Windows PowerShell, as a PowerShell expression.
const ELEVATED_POWERSHELL: &str =
    "(Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\\v1.0\\powershell.exe')";

fn set_shortcut_icons_elevated(shortcuts: &[PathBuf], icon_file: &Path) {
    let launcher = elevated_icon_launcher(shortcuts, icon_file);
    let mut child = match std::process::Command::new("powershell.exe")
        .args([
            "-WindowStyle",
            "Hidden",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &launcher,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return,
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while std::time::Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
    }
}

fn schedule_windows_restart(app: &AppHandle) {
    let current = std::env::current_exe().ok();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        if let Some(executable) = current {
            let _ = std::process::Command::new(executable).spawn();
        }
        crate::tray::remove_before_process_exit(&app);
        std::process::exit(0);
    });
}

/// `MacAppIconUpdater.update`: replaces the Tauri bundle's `Contents/Resources/icon.icns`.
fn update_macos_bundle_icon(icns: &[u8]) -> Result<(), String> {
    let bundle = application_bundle()?;
    let destination = bundle.join("Contents").join("Resources").join("icon.icns");
    std::fs::write(destination, icns).map_err(|e| e.to_string())
}

fn application_bundle() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())?
        .ancestors()
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        })
        .map(|path| path.to_path_buf())
        .ok_or_else(|| "application bundle not found".to_string())
}

fn schedule_macos_restart() {
    let bundle = application_bundle().ok();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        if let Some(bundle) = bundle {
            let _ = std::process::Command::new("open").arg(bundle).spawn();
        }
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_names_round_trip() {
        for icon in ICONS {
            assert_eq!(find_by_key(icon.key).map(|found| found.key), Some(icon.key));
            if let Some(name) = icon.platform_name {
                assert_eq!(
                    find_by_platform_name(Some(name)).map(|found| found.key),
                    Some(icon.key)
                );
            }
        }
        assert!(find_by_platform_name(None).is_none());
        assert!(find_by_platform_name(Some("AppIconUnknown")).is_none());
    }

    #[test]
    fn gold_has_packaged_windows_ico_without_macos_resource_like_upstream() {
        let gold = find_by_key("gold").unwrap();
        assert!(gold.ico.is_some());
        assert!(gold.icns.is_none());
    }
}

#[cfg(test)]
mod windows_icon_tests {
    use super::*;

    #[test]
    fn windows_icons_have_packaged_frames() {
        let expected = vec![16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
        for icon in ICONS {
            let bytes = icon.ico.expect("ico bytes");
            let frames = ico_frames(bytes).expect("valid ico directory");
            assert_eq!(
                frames.iter().map(|frame| frame.width).collect::<Vec<_>>(),
                expected,
                "{}",
                icon.key
            );
            for frame in &frames {
                assert_eq!(frame.width, frame.height, "{} {}", icon.key, frame.width);
                assert!(frame.size > 0 && frame.offset as usize + frame.size as usize <= bytes.len());
                if frame.is_png {
                    let data = &bytes[frame.offset as usize..frame.offset as usize + frame.size as usize];
                    assert_eq!(data[25], 6, "{} png must be RGBA", icon.key);
                } else {
                    assert_eq!(frame.bit_count, 32, "{} {} bpp", icon.key, frame.width);
                }
            }
        }
        assert!(ICONS.iter().any(|icon| icon.key == "gold" && icon.ico.is_some()));
        let legacy =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/app-icons/nuvio-app-icon-transparent.ico");
        assert!(!legacy.exists());
    }

    #[test]
    fn largest_frame_is_used_for_windows_preview() {
        let icon = ICONS.iter().find(|icon| icon.key == "original").unwrap();
        let (data, frame) = largest_ico_frame(icon).unwrap();
        assert_eq!(frame.width, 256);
        assert!(!data.is_empty());
    }

    /// `loadDesktopTrayImage`: the transparent PNG of the chosen icon; Gold has none upstream.
    #[cfg(target_os = "windows")]
    #[test]
    fn every_icon_but_gold_has_a_tray_image_at_the_notification_area_size() {
        for icon in ICONS {
            for size in [16, 20, 24, 32, 48] {
                let image = tray_image_for(icon, size);
                if icon.key == "gold" {
                    assert!(image.is_none());
                    continue;
                }
                let image = image.unwrap_or_else(|| panic!("{} at {size}", icon.key));
                assert_eq!((image.width(), image.height()), (size, size));
                let alpha = image.rgba().iter().skip(3).step_by(4).copied();
                assert!(alpha.clone().any(|value| value > 200), "{}", icon.key);
                assert!(alpha.clone().any(|value| value < 50), "{}", icon.key);
            }
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn transparent_pixels_do_not_tint_the_tray_image() {
        // One opaque red pixel among three transparent green ones.
        let source = [255, 0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0];
        assert_eq!(shrink_rgba(&source, 2, 2, 1), Some(vec![255, 0, 0, 63]));
    }
    #[test]
    fn elevated_icon_update_runs_inline_without_a_script_file() {
        use base64::Engine as _;
        let shortcuts = vec![
            PathBuf::from(r"C:\Users\Public\Desktop\Nuvio-rs.lnk"),
            PathBuf::from(r"C:\ProgramData\Start Menu\O'Brien\Nuvio-rs.lnk"),
        ];
        let icon = PathBuf::from(r"C:\Users\me\AppData\Local\Nuvio-rs\icons\app-icon-gold-transparent.ico");
        let temp_before = std::fs::read_dir(std::env::temp_dir())
            .map(|dir| {
                dir.filter_map(Result::ok)
                    .filter(|e| e.file_name().to_string_lossy().contains("icon-update"))
                    .count()
            })
            .unwrap_or(0);

        let launcher = elevated_icon_launcher(&shortcuts, &icon);

        // No script file: nothing passed by path, nothing written to %TEMP%.
        assert!(
            !launcher.contains("'-File'") && !launcher.contains("-File "),
            "{launcher}"
        );
        assert!(!launcher.contains(".ps1"), "{launcher}");
        assert!(!launcher.contains("-ExecutionPolicy"), "{launcher}");
        let temp_after = std::fs::read_dir(std::env::temp_dir())
            .map(|dir| {
                dir.filter_map(Result::ok)
                    .filter(|e| e.file_name().to_string_lossy().contains("icon-update"))
                    .count()
            })
            .unwrap_or(0);
        assert_eq!(temp_before, temp_after);

        // The elevated child receives exactly the icon script, UTF-16LE base64 encoded.
        let marker = "'-EncodedCommand','";
        let start = launcher.find(marker).expect("encoded command") + marker.len();
        let end = start + launcher[start..].find('\'').expect("closing quote");
        let encoded = &launcher[start..end];
        assert!(
            encoded
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
        );
        let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
        let units = bytes
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect::<Vec<_>>();
        let script = String::from_utf16(&units).unwrap();
        assert_eq!(script, elevated_icon_script(&shortcuts, &icon));
        assert!(
            script.contains(r"'C:\ProgramData\Start Menu\O''Brien\Nuvio-rs.lnk'"),
            "{script}"
        );
        assert!(
            launcher.starts_with(
                r"Start-Process -FilePath (Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe') -Verb RunAs "
            ),
            "{launcher}"
        );
    }

    #[test]
    fn powershell_quoting_doubles_every_single_quote_character() {
        assert_eq!(powershell_single_quoted(r"C:\Users\me"), r"'C:\Users\me'");
        assert_eq!(
            powershell_single_quoted("a'b\u{2018}c\u{2019}d\u{201A}e\u{201B}f\"g$h`i"),
            "'a''b\u{2018}\u{2018}c\u{2019}\u{2019}d\u{201A}\u{201A}e\u{201B}\u{201B}f\"g$h`i'"
        );
        let script = elevated_icon_script(
            &[PathBuf::from("C:\\x\u{2019};calc;\u{2018}\\Nuvio-rs.lnk")],
            Path::new("C:\\a\u{201B}b\\icon.ico"),
        );
        assert!(
            script.contains("'C:\\x\u{2019}\u{2019};calc;\u{2018}\u{2018}\\Nuvio-rs.lnk'"),
            "{script}"
        );
        assert!(
            script.contains("$icon = 'C:\\a\u{201B}\u{201B}b\\icon.ico';"),
            "{script}"
        );
        let script = shortcut_icon_script(Path::new("C:\\x\u{201A}\\Nuvio-rs.lnk"), Path::new("C:\\i'.ico"));
        assert!(
            script.contains("CreateShortcut('C:\\x\u{201A}\u{201A}\\Nuvio-rs.lnk')"),
            "{script}"
        );
        assert!(script.contains("IconLocation = 'C:\\i''.ico,0'"), "{script}");
    }

    // The tests below run the real scripts in a non-elevated PowerShell (the launcher without
    // `-Verb RunAs`, so UAC is never involved) against a shortcut in a temporary folder.

    #[cfg(windows)]
    fn run_powershell(command: &str, cwd: &Path) -> String {
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-WindowStyle",
                "Hidden",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                command,
            ])
            .current_dir(cwd)
            .output()
            .expect("powershell");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    #[cfg(windows)]
    fn make_shortcut(path: &Path, cwd: &Path) {
        let quoted = powershell_single_quoted(&path.to_string_lossy());
        run_powershell(
            &format!(
                "$s = (New-Object -ComObject WScript.Shell).CreateShortcut({quoted}); $s.TargetPath = 'C:\\Windows\\System32\\notepad.exe'; $s.Save()"
            ),
            cwd,
        );
        assert!(path.is_file(), "shortcut fixture was not created");
    }

    #[cfg(windows)]
    fn shortcut_icon_location(path: &Path, cwd: &Path) -> String {
        use base64::Engine as _;
        let quoted = powershell_single_quoted(&path.to_string_lossy());
        // Base64 of the UTF-8 bytes: the console code page would mangle non-ASCII letters.
        let encoded = run_powershell(
            &format!(
                "[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((New-Object -ComObject WScript.Shell).CreateShortcut({quoted}).IconLocation))"
            ),
            cwd,
        );
        let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    /// The whole elevated chain (outer `-Command`, `Start-Process -ArgumentList`,
    /// `-EncodedCommand`, the script and its quoting) sets the icon of a shortcut whose path has
    /// spaces, an apostrophe, `$`, a backtick, `&`, parentheses and non-ASCII letters.
    #[cfg(windows)]
    #[test]
    fn elevated_icon_script_sets_the_icon_end_to_end() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("O'Brien $env`x \u{e9} \u{e7}\u{e3}o & (1)");
        std::fs::create_dir_all(&folder).unwrap();
        let shortcut = folder.join("Nuvio-rs.lnk");
        make_shortcut(&shortcut, root.path());
        let icon = folder.join("app-icon-gold-transparent.ico");
        std::fs::write(&icon, b"x").unwrap();

        let launcher =
            elevated_icon_launcher(std::slice::from_ref(&shortcut), &icon).replace("-Verb RunAs ", "");
        run_powershell(&launcher, root.path());

        assert_eq!(
            shortcut_icon_location(&shortcut, root.path()),
            format!("{},0", icon.to_string_lossy())
        );
    }

    /// R11-03: PowerShell also ends a single-quoted string at U+2018, U+2019, U+201A and U+201B.
    /// An icon folder named like a redirected Local AppData (HKCU "User Shell Folders") with
    /// typographic quotes must not run its text as code, in the elevated script or in the
    /// per-user one, and each script must still run to the end and set the icon. The quoted path
    /// itself must read back unchanged in PowerShell. (The shortcut's own `IconLocation` is not
    /// compared: `WScript.Shell` maps U+201B, which has no ANSI code, to `'`.)
    #[cfg(windows)]
    #[test]
    fn a_typographic_quote_in_a_path_runs_no_code() {
        use base64::Engine as _;
        let root = tempfile::tempdir().unwrap();
        let plain = root.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let evil = root
            .path()
            .join("a\u{2019};Set-Content injected_marker.txt injected;\u{2018}b\u{201A}c\u{201B}d'e");
        std::fs::create_dir_all(&evil).unwrap();
        let icon = evil.join("app-icon-gold-transparent.ico");
        std::fs::write(&icon, b"x").unwrap();
        let marker = root.path().join("injected_marker.txt");

        let read_back = run_powershell(
            &format!(
                "[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes({}))",
                powershell_single_quoted(&icon.to_string_lossy())
            ),
            root.path(),
        );
        let read_back = base64::engine::general_purpose::STANDARD
            .decode(read_back)
            .unwrap();
        assert_eq!(String::from_utf8(read_back).unwrap(), icon.to_string_lossy());

        let elevated = plain.join("Elevated.lnk");
        make_shortcut(&elevated, root.path());
        let launcher =
            elevated_icon_launcher(std::slice::from_ref(&elevated), &icon).replace("-Verb RunAs ", "");
        run_powershell(&launcher, root.path());
        assert!(
            !marker.exists(),
            "code from the icon path ran inside the elevated script"
        );
        assert!(
            shortcut_icon_location(&elevated, root.path()).ends_with("d'e\\app-icon-gold-transparent.ico,0"),
            "the elevated script did not set the icon"
        );

        let user = plain.join("User.lnk");
        make_shortcut(&user, root.path());
        run_powershell(&shortcut_icon_script(&user, &icon), root.path());
        assert!(
            !marker.exists(),
            "code from the icon path ran inside the per-user script"
        );
        assert!(
            shortcut_icon_location(&user, root.path()).ends_with("d'e\\app-icon-gold-transparent.ico,0"),
            "the per-user script did not set the icon"
        );
    }
}
