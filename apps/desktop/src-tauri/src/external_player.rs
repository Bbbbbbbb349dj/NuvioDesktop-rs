//! Desktop external players: detection, command construction, launch and progress monitoring.
//!
//! Mirrors `ExternalPlayerPlatform.desktop.kt`, `VideoHandler.kt`, `WindowsVideoPlayers.kt`,
//! `LinuxVideoPlayers.kt`, `MpvPlaybackMonitor.kt`, `VlcPlaybackMonitor.kt`,
//! `ExternalPlaybackTracker.kt` and `ExternalPlaybackProgress.kt` at upstream `9419c682c`.

#[cfg(any(windows, test))]
use regex::Regex;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use url::Url;

use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_trackers::WatchProgressPlaybackSession;
use nuvio_trackers::trakt::TraktScrobbleAction;

const MPV_HEADERS: &[&str] = &["user-agent", "referer", "referrer", "origin"];
const VLC_HEADERS: &[&str] = &["user-agent", "referer", "referrer"];
const SUBTITLE_FETCH_TIMEOUT_SECS: u64 = 5;
const SUBTITLE_MAX_BYTES: usize = 4 * 1024 * 1024;
const SUBTITLE_MAX_FILES: usize = 3;
const PROGRESS_SAVE_INTERVAL_MS: i64 = 10_000;
const SEEK_DEBOUNCE_MS: i64 = 700;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPlayerApp {
    pub id: String,
    pub name: String,
    pub supported_headers: Vec<String>,
    pub supports_playback_options: bool,
}

impl ExternalPlayerApp {
    pub fn accepts_headers(&self, headers: &HashMap<String, String>) -> bool {
        let sanitized = sanitize_playback_headers(headers);
        if sanitized.is_empty() {
            return true;
        }
        sanitized.iter().all(|(key, value)| {
            self.supported_headers
                .iter()
                .any(|supported| supported.eq_ignore_ascii_case(key))
                && !value.chars().any(char::is_control)
                && !(key.eq_ignore_ascii_case("Origin") && value.contains(','))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleInput {
    pub url: String,
    pub name: String,
    pub lang: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPlaybackRequest {
    pub source_url: String,
    #[serde(default)]
    pub title: String,
    pub stream_title: Option<String>,
    #[serde(default)]
    pub source_headers: HashMap<String, String>,
    #[serde(default)]
    pub resume_position_ms: i64,
    pub subtitles: Option<Vec<SubtitleInput>>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub episode_title: Option<String>,
    pub skip_segments_json: Option<String>,
    pub duration_ms: Option<i64>,
    pub playback_session: Option<WatchProgressPlaybackSession>,
    #[serde(default)]
    pub behavior_hints: Option<nuvio_core::streams::StreamBehaviorHints>,
    /// The stream context menu's "Open in external player" (`StreamsScreen.kt:1198-1213`):
    /// `forceExternal` opens the external player whatever the Player Preference is
    /// (`StreamDestination.kt:947-950`).
    #[serde(default)]
    pub force_external: bool,
}

impl ExternalPlaybackRequest {
    pub fn build_player_title(&self, include_episode_title: bool) -> String {
        match (self.season, self.episode) {
            (Some(season), Some(episode)) => {
                let season_ep = format!("S{season:02}E{episode:02}");
                if include_episode_title
                    && self
                        .episode_title
                        .as_deref()
                        .is_some_and(|title| !title.trim().is_empty())
                {
                    format!(
                        "{} - {season_ep} - {}",
                        self.title,
                        self.episode_title.as_deref().unwrap_or_default()
                    )
                } else {
                    format!("{} - {season_ep}", self.title)
                }
            }
            _ => self.title.clone(),
        }
    }

    fn local_subtitles(&self) -> Vec<String> {
        self.subtitles
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter_map(|subtitle| local_path(&subtitle.url))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExternalPlayerOpenResult {
    Opened,
    NotConfigured,
    NoPlayerAvailable,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DesktopOs {
    Windows,
    MacOs,
    Linux,
    Unknown,
}

fn host_os() -> DesktopOs {
    if cfg!(windows) {
        DesktopOs::Windows
    } else if cfg!(target_os = "macos") {
        DesktopOs::MacOs
    } else if cfg!(target_os = "linux") {
        DesktopOs::Linux
    } else {
        DesktopOs::Unknown
    }
}

/// `sanitizePlaybackHeaders` from `PlayerEngine.kt`.
pub(crate) fn sanitize_playback_headers(headers: &HashMap<String, String>) -> HashMap<String, String> {
    nuvio_core::streams::sanitize_playback_headers(headers)
        .into_iter()
        .collect()
}

#[derive(Debug, Clone)]
struct VideoHandler {
    executable: PathBuf,
    name: String,
    arguments: Vec<String>,
}

#[derive(Debug, Clone)]
struct InstalledPlayer {
    app: ExternalPlayerApp,
    executable: PathBuf,
    arguments: Vec<String>,
    protocol: Option<String>,
    os: DesktopOs,
}

impl InstalledPlayer {
    fn command(&self, request: &ExternalPlaybackRequest) -> Option<Vec<String>> {
        let source = request.source_url.trim();
        let uri = Url::parse(source).ok()?;
        if source.starts_with("http:///") || source.starts_with("https:///") {
            return None;
        }
        let media = match uri.scheme().to_ascii_lowercase().as_str() {
            "http" | "https" => uri.host().map(|_| source.to_string())?,
            "file" => local_path(source)?,
            _ => return None,
        };
        if !self.app.accepts_headers(&request.source_headers) {
            return None;
        }
        if !self.app.supports_playback_options {
            return Some(if self.os == DesktopOs::MacOs && self.executable.is_dir() {
                vec![
                    "/usr/bin/open".to_string(),
                    "-W".to_string(),
                    "-a".to_string(),
                    self.executable.display().to_string(),
                    media,
                ]
            } else {
                let mut command = vec![self.executable.display().to_string()];
                command.extend(self.arguments.iter().cloned());
                command.push(media);
                command
            });
        }
        let headers: HashMap<String, String> = sanitize_playback_headers(&request.source_headers)
            .into_iter()
            .map(|(key, value)| (key.to_lowercase(), value))
            .collect();
        let user_agent = headers.get("user-agent").cloned();
        let referrer = headers
            .get("referer")
            .or_else(|| headers.get("referrer"))
            .cloned();
        let is_iina = self.protocol.as_deref() == Some("iina");
        let is_mpv = self.protocol.as_deref() == Some("mpv") || is_iina;
        let start = (request.resume_position_ms > 0).then(|| request.resume_position_ms as f64 / 1000.0);
        let title: String = request
            .build_player_title(true)
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        let mut subtitles = request.local_subtitles();
        subtitles.dedup();
        let mut command = vec![self.executable.display().to_string()];
        if is_mpv {
            let prefix = if is_iina { "--mpv-" } else { "--" };
            if is_iina {
                command.push("--no-stdin".into());
                command.push("--keep-running".into());
                if start.is_some() {
                    command.push("--mpv-resume-playback=no".into());
                }
            } else {
                command.push("--no-terminal".into());
            }
            if !title.trim().is_empty() {
                command.push(format!("{prefix}force-media-title={title}"));
            }
            if let Some(start) = start {
                command.push(format!("{prefix}start={start}"));
            }
            if let Some(user_agent) = user_agent {
                command.push(format!("{prefix}user-agent={user_agent}"));
            }
            if let Some(referrer) = referrer {
                command.push(format!("{prefix}referrer={referrer}"));
            }
            if is_iina {
                if let Some(origin) = headers.get("origin") {
                    command.push(format!("--mpv-http-header-fields=Origin: {origin}"));
                }
                if !subtitles.is_empty() {
                    let paths = subtitles
                        .iter()
                        .map(|path| path.replace(':', "\\:"))
                        .collect::<Vec<_>>()
                        .join(":");
                    command.push(format!("--mpv-sub-files={paths}"));
                }
            } else {
                if let Some(origin) = headers.get("origin") {
                    command.push(format!("--http-header-fields-append=Origin: {origin}"));
                }
                for subtitle in &subtitles {
                    command.push(format!("--sub-file={subtitle}"));
                }
            }
        } else {
            if self.os != DesktopOs::MacOs {
                command.push("--no-one-instance".into());
            }
            command.push("--play-and-exit".into());
            if !title.trim().is_empty() {
                command.push(format!("--meta-title={title}"));
            }
            if let Some(start) = start {
                command.push(format!("--start-time={start}"));
            }
            if let Some(referrer) = referrer {
                command.push(format!("--http-referrer={referrer}"));
            }
            if let Some(subtitle) = subtitles.first() {
                command.push(format!("--sub-file={subtitle}"));
            }
            if !is_iina {
                command.push("--".into());
            }
            command.push(media);
            if !is_mpv && let Some(user_agent) = user_agent {
                command.push(format!(":http-user-agent={user_agent}"));
            }
            return Some(command);
        }
        if !is_iina {
            command.push("--".into());
        }
        command.push(media);
        Some(command)
    }
}

#[cfg(any(windows, test))]
const VIDEO_EXTENSIONS: [&str; 7] = [".mp4", ".mkv", ".avi", ".mov", ".webm", ".m4v", ".m3u8"];

#[cfg(any(windows, test))]
trait RegistryReader {
    fn read(&self, path: &str, name: &str) -> Option<String>;
    fn names(&self, path: &str, subkeys: bool) -> Vec<String>;
}

#[cfg(any(windows, test))]
fn windows_video_handler(command: &str, name: Option<&str>) -> Option<VideoHandler> {
    static OPEN_COMMAND: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static UNRELATED_APP: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let open_command = OPEN_COMMAND.get_or_init(|| {
        Regex::new(r#"(?i)^(?:"([^"]+\.exe)"|([^\s"]+\.exe))\s+((?:[-/][\w.=:/-]+\s+)*)(?:"%[1l*]"|%[1l*])$"#)
            .expect("windows open command regex")
    });
    let unrelated_app = UNRELATED_APP.get_or_init(|| {
        Regex::new(r"(?i)browser|editor|chrome|msedge|firefox|brave|opera|vivaldi|iexplore|notepad|photos|premiere|resolve|avidemux|handbrake|ffmpeg")
            .expect("unrelated app regex")
    });
    let captures = open_command.captures(command.trim())?;
    let quoted = captures.get(1).map(|value| value.as_str()).unwrap_or_default();
    let bare = captures.get(2).map(|value| value.as_str()).unwrap_or_default();
    let path = if !quoted.is_empty() { quoted } else { bare };
    if path.starts_with("\\\\") || path.starts_with("//") {
        return None;
    }
    let executable = PathBuf::from(path);
    if !executable.is_absolute() || !is_executable_file(&executable) {
        return None;
    }
    let stem = executable
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_lowercase();
    const SHELL_COMMANDS: [&str; 8] = [
        "cmd",
        "explorer",
        "rundll32",
        "powershell",
        "pwsh",
        "mshta",
        "cscript",
        "wscript",
    ];
    if SHELL_COMMANDS.contains(&stem.as_str()) {
        return None;
    }
    let file_name = executable
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let label = name
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.starts_with('@'))
        .map(str::to_string)
        .unwrap_or(stem);
    if unrelated_app.is_match(&label) || unrelated_app.is_match(&file_name) {
        return None;
    }
    let options = captures
        .get(3)
        .map(|value| value.as_str())
        .unwrap_or_default()
        .split_whitespace()
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect();
    Some(VideoHandler {
        executable,
        name: label,
        arguments: options,
    })
}

#[cfg(any(windows, test))]
fn put_if_absent(handlers: &mut Vec<(String, Option<String>)>, id: String, name: Option<String>) {
    if let Some((_, existing)) = handlers.iter_mut().find(|(existing, _)| *existing == id) {
        if existing.is_none() {
            *existing = name;
        }
        return;
    }
    handlers.push((id, name));
}

#[cfg(any(windows, test))]
fn windows_video_players_from(
    classes: &dyn RegistryReader,
    user: &dyn RegistryReader,
    machine: &dyn RegistryReader,
) -> Vec<VideoHandler> {
    let mut handlers: Vec<(String, Option<String>)> = Vec::new();
    let apps = "Software\\RegisteredApplications";
    let clients = "Software\\Clients\\Media";
    for root in [user, machine] {
        let mut paths: Vec<(String, Option<String>)> = root
            .names(apps, false)
            .into_iter()
            .map(|name| {
                let path = root.read(apps, &name);
                (name, path)
            })
            .collect();
        let mut client_paths: Vec<(String, Option<String>)> = root
            .names(clients, true)
            .into_iter()
            .map(|subkey| {
                let path = format!("{clients}\\{subkey}\\Capabilities");
                (subkey, Some(path))
            })
            .collect();
        paths.append(&mut client_paths);
        for (app, path) in paths {
            let Some(path) = path else { continue };
            for ext in VIDEO_EXTENSIONS {
                if let Some(id) = root.read(&format!("{path}\\FileAssociations"), ext) {
                    put_if_absent(&mut handlers, id, Some(app.clone()));
                }
            }
        }
    }
    for ext in VIDEO_EXTENSIONS {
        let choice =
            format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\{ext}\\UserChoice");
        if let Some(id) = user.read(&choice, "ProgId") {
            put_if_absent(&mut handlers, id, None);
        }
        if let Some(id) = classes.read(ext, "") {
            put_if_absent(&mut handlers, id, None);
        }
        for id in classes.names(&format!("{ext}\\OpenWithProgids"), false) {
            put_if_absent(&mut handlers, id, None);
        }
    }
    for exe in classes.names("Applications", true) {
        let app = format!("Applications\\{exe}");
        let supported = classes
            .names(&format!("{app}\\SupportedTypes"), false)
            .iter()
            .any(|ext| VIDEO_EXTENSIONS.contains(&ext.to_lowercase().as_str()));
        if supported {
            let friendly = classes.read(&app, "FriendlyAppName");
            put_if_absent(&mut handlers, app, friendly);
        }
    }
    let mut result: Vec<VideoHandler> = Vec::new();
    let mut seen_paths: Vec<String> = Vec::new();
    for (id, name) in handlers {
        let Some(command) = classes.read(&format!("{id}\\shell\\open\\command"), "") else {
            continue;
        };
        let Some(handler) = windows_video_handler(&command, name.as_deref()) else {
            continue;
        };
        let key = handler.executable.display().to_string().to_lowercase();
        if seen_paths.contains(&key) {
            continue;
        }
        seen_paths.push(key);
        result.push(handler);
    }
    result
}

#[cfg(windows)]
mod win_registry {
    use super::RegistryReader;
    use std::ffi::c_void;

    type Hkey = *mut c_void;
    const HKEY_CLASSES_ROOT: i32 = -2147483648;
    const HKEY_CURRENT_USER: i32 = -2147483647;
    const HKEY_LOCAL_MACHINE: i32 = -2147483646;
    const KEY_READ: u32 = 0x20019;
    const RRF_RT_REG_SZ: u32 = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: Hkey,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            value_type: *mut u32,
            data: *mut c_void,
            data_size: *mut u32,
        ) -> i32;
        fn RegOpenKeyExW(hkey: Hkey, subkey: *const u16, options: u32, sam: u32, result: *mut Hkey) -> i32;
        fn RegEnumValueW(
            hkey: Hkey,
            index: u32,
            value_name: *mut u16,
            value_name_len: *mut u32,
            reserved: *mut u32,
            value_type: *mut u32,
            data: *mut u8,
            data_size: *mut u32,
        ) -> i32;
        fn RegEnumKeyExW(
            hkey: Hkey,
            index: u32,
            subkey_name: *mut u16,
            subkey_name_len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            last_write_time: *mut c_void,
        ) -> i32;
        fn RegCloseKey(hkey: Hkey) -> i32;
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn hive(root: i32) -> Hkey {
        (root as isize) as Hkey
    }

    pub(super) struct Registry {
        root: Hkey,
    }

    impl Registry {
        pub(super) fn new(root: i32) -> Self {
            Self { root: hive(root) }
        }
    }

    impl RegistryReader for Registry {
        fn read(&self, path: &str, name: &str) -> Option<String> {
            let path = wide(path);
            let name = wide(name);
            let mut buffer = vec![0u16; 2048];
            let mut size = (buffer.len() * std::mem::size_of::<u16>()) as u32;
            let rc = unsafe {
                RegGetValueW(
                    self.root,
                    path.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buffer.as_mut_ptr().cast(),
                    &mut size,
                )
            };
            if rc != 0 {
                return None;
            }
            let len = (size as usize / 2).saturating_sub(1);
            let value = String::from_utf16_lossy(&buffer[..len.min(buffer.len())]);
            (!value.is_empty()).then_some(value)
        }

        fn names(&self, path: &str, subkeys: bool) -> Vec<String> {
            let path = wide(path);
            let mut key: Hkey = std::ptr::null_mut();
            let opened = unsafe { RegOpenKeyExW(self.root, path.as_ptr(), 0, KEY_READ, &mut key) };
            if opened != 0 {
                return Vec::new();
            }
            let mut names = Vec::new();
            let mut index = 0u32;
            loop {
                let mut buffer = vec![0u16; 512];
                let mut len = buffer.len() as u32;
                let rc = unsafe {
                    if subkeys {
                        RegEnumKeyExW(
                            key,
                            index,
                            buffer.as_mut_ptr(),
                            &mut len,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        )
                    } else {
                        RegEnumValueW(
                            key,
                            index,
                            buffer.as_mut_ptr(),
                            &mut len,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        )
                    }
                };
                if rc != 0 {
                    break;
                }
                names.push(String::from_utf16_lossy(&buffer[..len as usize]));
                index += 1;
            }
            unsafe {
                RegCloseKey(key);
            }
            names
        }
    }

    pub(super) fn classes() -> Registry {
        Registry::new(HKEY_CLASSES_ROOT)
    }
    pub(super) fn user() -> Registry {
        Registry::new(HKEY_CURRENT_USER)
    }
    pub(super) fn machine() -> Registry {
        Registry::new(HKEY_LOCAL_MACHINE)
    }
}

#[cfg(windows)]
fn windows_video_players() -> Vec<VideoHandler> {
    let classes = win_registry::classes();
    let user = win_registry::user();
    let machine = win_registry::machine();
    windows_video_players_from(&classes, &user, &machine)
}

#[cfg(not(windows))]
fn windows_video_players() -> Vec<VideoHandler> {
    Vec::new()
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_video_handler(
    name: &str,
    executable: &str,
    categories: Option<&str>,
    mime_types: &[String],
    desktop_file: Option<&str>,
    path_env: &str,
) -> Option<VideoHandler> {
    let categories = categories.unwrap_or_default();
    if !categories.split(';').any(|category| category == "Player")
        || !mime_types.iter().any(|mime| mime.starts_with("video/"))
    {
        return None;
    }
    let program = |command: &str| -> Option<PathBuf> {
        let path = PathBuf::from(command);
        if path.is_absolute() {
            return is_executable_file(&path).then_some(path);
        }
        if command.contains('/') {
            return None;
        }
        std::env::split_paths(path_env)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(command))
            .find(|candidate| is_executable_file(candidate))
    };
    let binary = program(executable)?;
    let binary_name = binary
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    if !matches!(binary_name.as_str(), "flatpak" | "snap" | "env") {
        return Some(VideoHandler {
            executable: binary,
            name: name.to_string(),
            arguments: Vec::new(),
        });
    }
    let entry = desktop_file.map(PathBuf::from)?;
    if !entry.is_absolute() || !entry.is_file() {
        return None;
    }
    let label = if binary_name == "flatpak" {
        format!("{name} (Flatpak)")
    } else {
        name.to_string()
    };
    Some(VideoHandler {
        executable: program("gio")?,
        name: label,
        arguments: vec!["launch".into(), entry.display().to_string()],
    })
}

#[cfg(target_os = "linux")]
fn linux_desktop_handler(app: &gio_unix::DesktopAppInfo, path_env: &str) -> Option<VideoHandler> {
    use gtk::gio::prelude::*;

    if !app.should_show() {
        return None;
    }
    // g_app_info_get_executable can split a quoted path at the first space. Parse
    // the desktop Exec line for its program only; never run it through a shell.
    let argv = gtk::glib::shell_parse_argv(app.commandline()?).ok()?;
    let types: Vec<String> = app.supported_types().iter().map(ToString::to_string).collect();
    linux_video_handler(
        &app.name(),
        argv.first()?.to_str()?,
        app.categories().as_deref(),
        &types,
        app.filename().as_deref().and_then(Path::to_str),
        path_env,
    )
}

#[cfg(target_os = "linux")]
fn linux_video_players() -> Vec<VideoHandler> {
    use gtk::gio::{AppInfo, prelude::*};

    let path_env = std::env::var("PATH").unwrap_or_default();
    // GIO may return other AppInfo implementations. Only desktop entries expose
    // Categories and a filename suitable for `gio launch` (Flatpak/Snap wrappers).
    AppInfo::all()
        .into_iter()
        .filter_map(|app| app.downcast::<gio_unix::DesktopAppInfo>().ok())
        .filter_map(|app| linux_desktop_handler(&app, &path_env))
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn linux_video_players() -> Vec<VideoHandler> {
    Vec::new()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_string(xml: &str, key: &str) -> Option<String> {
    let marker = format!("<key>{key}</key>");
    let start = xml.find(&marker)? + marker.len();
    let rest = &xml[start..];
    let open = rest.find("<string>")?;
    if rest[..open].contains('<') && !rest[..open].trim().is_empty() {
        // Another value type (array/dict/bool) appears before the string.
        if rest[..open].contains('<') {
            return None;
        }
    }
    let after = &rest[open + "<string>".len()..];
    let end = after.find("</string>")?;
    Some(after[..end].trim().to_string())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_has_viewer_document_type(xml: &str) -> bool {
    let marker = "<key>CFBundleDocumentTypes</key>";
    let Some(start) = xml.find(marker) else {
        return false;
    };
    let rest = &xml[start + marker.len()..];
    let Some(array_start) = rest.find("<array>") else {
        return false;
    };
    let after_array = &rest[array_start + "<array>".len()..];
    let Some(array_end) = after_array.find("</array>") else {
        return false;
    };
    let array = &after_array[..array_end];
    let mut position = 0;
    while let Some(open) = array[position..].find("<dict>") {
        let dict_start = position + open + "<dict>".len();
        let Some(close) = array[dict_start..].find("</dict>") else {
            break;
        };
        let dict = &array[dict_start..dict_start + close];
        if plist_string(dict, "CFBundleTypeRole").as_deref() == Some("Viewer") {
            return true;
        }
        position = dict_start + close + "</dict>".len();
    }
    false
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_video_applications_in(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut seen = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut bundles: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir() && path.extension().is_some_and(|ext| ext == "app"))
            .collect();
        bundles.sort();
        for bundle in bundles {
            let contents = bundle.join("Contents");
            let Ok(info) = std::fs::read_to_string(contents.join("Info.plist")) else {
                continue;
            };
            if let Some(category) = plist_string(&info, "LSApplicationCategoryType")
                && !category.is_empty()
                && category != "public.app-category.video"
            {
                continue;
            }
            let executable_name = plist_string(&info, "CFBundleExecutable").or_else(|| {
                bundle
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_string)
            });
            let Some(executable_name) = executable_name else {
                continue;
            };
            if !is_executable_file(&contents.join("MacOS").join(executable_name)) {
                continue;
            }
            if !plist_has_viewer_document_type(&info) {
                continue;
            }
            if seen.contains(&bundle) {
                continue;
            }
            seen.push(bundle.clone());
            result.push(bundle);
        }
    }
    result
}

#[cfg(target_os = "macos")]
fn macos_video_players() -> Vec<VideoHandler> {
    let home = std::env::var("HOME").map(PathBuf::from).ok();
    let mut dirs = vec![PathBuf::from("/Applications")];
    if let Some(home) = home {
        dirs.push(home.join("Applications"));
    }
    dirs.push(PathBuf::from("/System/Applications"));
    macos_video_applications_in(&dirs)
        .into_iter()
        .filter_map(|bundle| {
            let name = bundle.file_stem()?.to_str()?.to_string();
            Some(VideoHandler {
                executable: bundle,
                name,
                arguments: Vec::new(),
            })
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn macos_video_players() -> Vec<VideoHandler> {
    Vec::new()
}

fn platform_registered_video_players() -> Vec<VideoHandler> {
    match host_os() {
        DesktopOs::Windows => windows_video_players(),
        DesktopOs::Linux => linux_video_players(),
        DesktopOs::MacOs => macos_video_players(),
        DesktopOs::Unknown => Vec::new(),
    }
}

fn local_path(url: &str) -> Option<String> {
    local_path_in(url, &crate::media_roots::trusted(), |path| path.is_file())
}

/// [`local_path`] with the trusted UNC roots and the file check passed in.
fn local_path_in(url: &str, trusted_unc_roots: &[String], is_file: impl Fn(&Path) -> bool) -> Option<String> {
    // SEC-05: refuse `file://host/…` before `to_file_path` + `is_file`, which would open an SMB
    // connection to that host (and send the user's NTLM hash on Windows). Fix review RSEC-01: a
    // file inside the app's data directory on a file server (folder redirection) is allowed.
    if !nuvio_core::media_source::is_allowed_player_source_in(url, trusted_unc_roots) {
        return None;
    }
    let parsed = Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "file" {
        return None;
    }
    let path = parsed.to_file_path().ok()?;
    is_file(&path).then(|| path.display().to_string())
}

fn supported_headers(protocol: Option<&str>) -> Vec<String> {
    match protocol {
        Some("mpv") | Some("iina") => MPV_HEADERS.iter().map(|s| s.to_string()).collect(),
        Some("vlc") => VLC_HEADERS.iter().map(|s| s.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn stable_id(prefix: &str, executable: &Path, arguments: &[String]) -> String {
    let key = format!("{}\0{}", executable.display(), arguments.join("\0"));
    let digest = Sha256::digest(key.as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{prefix}-{hex}")
}

fn player_from_handler(handler: &VideoHandler, os: DesktopOs, custom: bool) -> Option<InstalledPlayer> {
    if !handler.executable.is_absolute() {
        return None;
    }
    let executable = if os == DesktopOs::MacOs
        && handler.executable.is_dir()
        && handler
            .executable
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    {
        let contents = handler.executable.join("Contents");
        if !contents.join("Info.plist").is_file() {
            return None;
        }
        let binaries = contents.join("MacOS");
        ["iina-cli", "VLC", "mpv"]
            .iter()
            .map(|name| binaries.join(name))
            .find(|path| is_executable_file(path))
            .unwrap_or_else(|| handler.executable.clone())
    } else if is_executable_file(&handler.executable) {
        handler.executable.clone()
    } else {
        return None;
    };
    if os == DesktopOs::Windows
        && !executable
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return None;
    }
    let file_name = executable
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let stem = file_name.strip_suffix(".exe").unwrap_or(&file_name);
    let protocol = match stem {
        "mpv" => Some("mpv".to_string()),
        "vlc" => Some("vlc".to_string()),
        "iina-cli" if os == DesktopOs::MacOs => Some("iina".to_string()),
        _ => None,
    };
    let id = if custom {
        stable_id("custom", &executable, &handler.arguments)
    } else {
        protocol
            .clone()
            .unwrap_or_else(|| stable_id("app", &executable, &handler.arguments))
    };
    let label = match protocol.as_deref() {
        Some("mpv") => "mpv".to_string(),
        Some("vlc") => "VLC".to_string(),
        Some("iina") => "IINA".to_string(),
        _ => handler.name.clone(),
    };
    let display_name = if custom && protocol.is_some() {
        let parent = executable
            .parent()
            .and_then(|p| p.parent().or(Some(p)))
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !parent.is_empty() {
            format!("{label} ({parent})")
        } else {
            label
        }
    } else {
        label
    };
    let headers = supported_headers(protocol.as_deref());
    let app = ExternalPlayerApp {
        id,
        name: display_name,
        supports_playback_options: !headers.is_empty(),
        supported_headers: headers,
    };
    Some(InstalledPlayer {
        app,
        executable,
        arguments: handler.arguments.clone(),
        protocol,
        os,
    })
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return metadata.permissions().mode() & 0o111 != 0;
    }
    #[allow(unreachable_code)]
    true
}

fn path_search(env: &HashMap<String, String>) -> Vec<PathBuf> {
    env.get("PATH")
        .map(|value| {
            std::env::split_paths(value)
                .filter(|path| path.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

fn detect_installed_players_in(
    os: DesktopOs,
    env: &HashMap<String, String>,
    home: &Path,
    handlers: &[VideoHandler],
) -> Vec<InstalledPlayer> {
    let known = [("mpv", "mpv"), ("vlc", "VLC"), ("iina", "IINA")];
    let mut players: Vec<InstalledPlayer> = Vec::new();
    for (id, name) in known {
        if id == "iina" && os != DesktopOs::MacOs {
            continue;
        }
        let binary = if id == "iina" { "iina-cli" } else { id };
        let mut candidates: Vec<PathBuf> = Vec::new();
        match os {
            DesktopOs::MacOs => {
                let executable = if id == "vlc" { "VLC" } else { binary };
                let bundle = format!("{name}.app/Contents/MacOS/{executable}");
                candidates.push(PathBuf::from("/Applications").join(&bundle));
                candidates.push(home.join("Applications").join(&bundle));
                candidates.push(PathBuf::from("/opt/homebrew/bin").join(binary));
                candidates.push(PathBuf::from("/usr/local/bin").join(binary));
            }
            DesktopOs::Windows => {
                let relative = if id == "vlc" {
                    "VideoLAN/VLC/vlc.exe"
                } else {
                    "mpv/mpv.exe"
                };
                for key in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
                    if let Some(base) = env.get(key) {
                        candidates.push(Path::new(base).join(relative));
                    }
                }
                if let Some(base) = env.get("LOCALAPPDATA") {
                    candidates.push(Path::new(base).join("Programs").join(relative));
                }
                candidates.push(home.join(format!("scoop/apps/{id}/current/{id}.exe")));
            }
            DesktopOs::Linux => {
                candidates.push(PathBuf::from("/usr/bin").join(binary));
                candidates.push(PathBuf::from("/usr/local/bin").join(binary));
                candidates.push(PathBuf::from("/snap/bin").join(binary));
            }
            DesktopOs::Unknown => {}
        }
        let file_name = if os == DesktopOs::Windows {
            format!("{binary}.exe")
        } else {
            binary.to_string()
        };
        for dir in path_search(env) {
            candidates.push(dir.join(&file_name));
        }
        if let Some(executable) = candidates.into_iter().find(|path| is_executable_file(path)) {
            let handler = VideoHandler {
                executable,
                name: name.to_string(),
                arguments: Vec::new(),
            };
            if let Some(player) = player_from_handler(&handler, os, false)
                && player.app.id == id
            {
                players.push(player);
            }
        }
    }
    let mut discovered: Vec<InstalledPlayer> = handlers
        .iter()
        .filter_map(|handler| player_from_handler(handler, os, false))
        .collect();
    discovered.sort_by_key(|player| player.app.name.to_lowercase());
    for player in discovered {
        if !players.iter().any(|existing| existing.app.id == player.app.id) {
            players.push(player);
        }
    }
    players
}

fn installed_players(api: &crate::api::ApiState) -> Vec<InstalledPlayer> {
    let os = host_os();
    // A non-UTF-8 value in an unrelated environment variable must not abort playback.
    let env: HashMap<String, String> = [
        "PATH",
        "HOME",
        "USERPROFILE",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "LOCALAPPDATA",
    ]
    .into_iter()
    .filter_map(|key| std::env::var(key).ok().map(|value| (key.to_owned(), value)))
    .collect();
    let home = env
        .get("USERPROFILE")
        .or_else(|| env.get("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let handlers = platform_registered_video_players();
    let mut players = detect_installed_players_in(os, &env, &home, &handlers);
    if let Some(custom_path) = api
        .get_setting("desktop_custom_player_path")
        .ok()
        .flatten()
        .filter(|path| !path.trim().is_empty())
    {
        let path = PathBuf::from(custom_path);
        let name = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app") || ext.eq_ignore_ascii_case("exe"))
        {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Custom player")
                .to_string()
        } else {
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Custom player")
                .to_string()
        };
        let handler = VideoHandler {
            executable: path.clone(),
            name,
            arguments: Vec::new(),
        };
        if let Some(custom) = player_from_handler(&handler, os, true) {
            let executable = custom.executable.clone();
            players.retain(|player| player.executable != executable);
            players.push(custom);
        }
    }
    players
}

fn available_players(api: &crate::api::ApiState) -> Vec<InstalledPlayer> {
    installed_players(api)
}

/// `PlayerScreenRuntimeUi.kt:1644-1651` (`canOpenExternalPlayer`, desktop half):
/// party sync, torrent, server source, ClearKey, separate audio, server target.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ExternalPlayerEligibility {
    pub feature_supported: bool,
    pub party_synced: bool,
    pub torrent: bool,
    pub server_source: bool,
    pub clear_keys: bool,
    pub audio_url: bool,
    pub server_target: bool,
}

impl ExternalPlayerEligibility {
    fn allows(
        &self,
        players: &[InstalledPlayer],
        selected_id: Option<&str>,
        headers: &HashMap<String, String>,
    ) -> bool {
        if !self.feature_supported
            || self.party_synced
            || self.torrent
            || self.server_source
            || self.clear_keys
            || self.audio_url
            || self.server_target
        {
            return false;
        }
        let player = selected_id
            .and_then(|id| players.iter().find(|player| player.app.id == id))
            .or_else(|| players.first());
        player.is_some_and(|player| player.app.accepts_headers(headers))
    }
}

/// `PlayerSettingsRepository.kt:135-136`: `externalPlayerApp?.acceptsHeaders(headers)`, where
/// `externalPlayerApp` is the selected installed player, else the first installed
/// (`:396-403`). `desktop_external_player_enabled` only selects the always-open path.
pub(crate) fn request_eligibility(
    request: &crate::player_host::PlayerOpenRequest,
    party_synced: bool,
) -> ExternalPlayerEligibility {
    let server_source = request
        .stream
        .as_ref()
        .is_some_and(|stream| stream.addon_id.starts_with("server:"))
        || request
            .progress
            .as_ref()
            .and_then(|progress| progress.provider_addon_id.as_deref())
            .is_some_and(|id| id.starts_with("server:"));
    let clear_keys = request
        .stream
        .as_ref()
        .is_some_and(|stream| stream.behavior_hints.clear_keys.is_some())
        || request.behavior_hints.clear_keys.is_some();
    let audio_url = request
        .source_audio_url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty());
    ExternalPlayerEligibility {
        feature_supported: nuvio_core::app_feature_policy::DESKTOP.external_player_supported,
        party_synced,
        torrent: request.torrent.is_some() || request.source.starts_with("torrent://"),
        server_source,
        clear_keys,
        audio_url,
        server_target: request
            .stream
            .as_ref()
            .is_some_and(|stream| stream.server_target.is_some()),
    }
}

pub(crate) fn can_open_external(
    app: &AppHandle,
    request: &crate::player_host::PlayerOpenRequest,
    party_synced: bool,
) -> bool {
    if !nuvio_core::app_feature_policy::DESKTOP.external_player_supported {
        return false;
    }
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return false;
    };
    let players = available_players(&api);
    let selected_id = api.get_setting("desktop_external_player_id").ok().flatten();
    let headers: HashMap<String, String> = request.headers.iter().cloned().collect();
    request_eligibility(request, party_synced).allows(&players, selected_id.as_deref(), &headers)
}

#[tauri::command]
pub fn external_players_list(
    api: tauri::State<'_, crate::auth::ActiveApi>,
    refresh: Option<bool>,
) -> Result<Vec<ExternalPlayerApp>, String> {
    let _ = refresh;
    let list = available_players(&api);
    Ok(list.into_iter().map(|player| player.app).collect())
}

fn pick_custom_player_file() -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new();
    if host_os() == DesktopOs::Windows {
        dialog.add_filter("Executable", &["exe"]).pick_file()
    } else if host_os() == DesktopOs::MacOs {
        dialog.clone().pick_file().or_else(|| dialog.pick_folder())
    } else {
        dialog.pick_file()
    }
}

/// `ExternalPlayerPlatform.chooseCustomPlayer`. The native file dialog is modal and blocking, so it
/// runs on a blocking worker like the other pickers (`subtitle_font_import`): a non-async Tauri
/// command runs on the main thread, where the dialog could not open from the IPC handler (TST-06).
#[tauri::command]
pub async fn external_player_select_custom(
    api: tauri::State<'_, crate::auth::ActiveApi>,
) -> Result<Option<ExternalPlayerApp>, String> {
    let picked = tauri::async_runtime::spawn_blocking(pick_custom_player_file)
        .await
        .map_err(|error| error.to_string())?;
    let Some(path) = picked else {
        return Ok(None);
    };
    let os = host_os();
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Custom player")
        .to_string();
    let handler = VideoHandler {
        executable: path.clone(),
        name,
        arguments: Vec::new(),
    };
    let Some(player) = player_from_handler(&handler, os, true) else {
        return Err("invalid_external_player".to_string());
    };
    api.set_setting("desktop_custom_player_path", &path.display().to_string())
        .map_err(|error| error.to_string())?;
    Ok(Some(player.app))
}

fn filter_local_subtitles_by_targets(
    local: Vec<nuvio_core::streams::StreamSubtitle>,
    targets: &[String],
) -> Vec<SubtitleInput> {
    local
        .into_iter()
        .filter(|subtitle| {
            targets.iter().any(|target| {
                nuvio_player::subtitle_matching::matches_language_code(Some(&subtitle.language), target)
            })
        })
        .map(|subtitle| {
            let language = subtitle.language.clone();
            SubtitleInput {
                url: subtitle.url,
                name: subtitle.name.unwrap_or_else(|| language.clone()),
                lang: language,
            }
        })
        .collect()
}

async fn fetch_preferred_external_subtitles(
    api: &crate::api::ApiState,
    request: &ExternalPlaybackRequest,
) -> Option<Vec<SubtitleInput>> {
    let settings = crate::api::load_subtitle_settings(api).ok()?;
    if settings
        .preferred_language
        .trim()
        .eq_ignore_ascii_case(nuvio_player::languages::subtitle_option::NONE)
    {
        return None;
    }
    let targets = nuvio_player::languages::preferred_subtitle_targets(
        &settings.preferred_language,
        settings.secondary_language.as_deref(),
        &nuvio_platform::device_language_tags(),
    );
    if targets.is_empty() {
        return None;
    }
    let matches = |language: &str| {
        targets
            .iter()
            .any(|target| nuvio_player::subtitle_matching::matches_language_code(Some(language), target))
    };
    let local = crate::downloads::local_subtitles_for_uri(&request.source_url);
    if !local.is_empty() {
        return Some(filter_local_subtitles_by_targets(local, &targets));
    }
    let session = request.playback_session.as_ref();
    let kind = session
        .map(|session| session.content_type.clone())
        .filter(|kind| !kind.trim().is_empty())
        .or_else(|| {
            session
                .map(|session| session.parent_meta_type.clone())
                .filter(|kind| !kind.trim().is_empty())
        })?;
    let video_id = session
        .map(|session| session.video_id.clone())
        .filter(|id| !id.trim().is_empty())?;
    let addons = api.repository().load().ok()?;
    let hints = request.behavior_hints.clone().unwrap_or_default();
    let requests = nuvio_addons::subtitles::requests(&addons, &kind, &video_id, &hints, &request.source_url);
    if requests.is_empty() {
        return Some(Vec::new());
    }
    let client = api.addon_client();
    let fetched = tokio::time::timeout(Duration::from_secs(10), async {
        let mut fetched = Vec::new();
        for request in requests {
            fetched.extend(request.fetch(client).await);
        }
        fetched
    })
    .await
    .unwrap_or_default();
    let list: Vec<SubtitleInput> = fetched
        .into_iter()
        .filter(|subtitle| matches(&subtitle.language))
        .map(|subtitle| SubtitleInput {
            url: subtitle.url,
            name: subtitle.display,
            lang: subtitle.language,
        })
        .collect();
    Some(list)
}

async fn prepare_subtitles(request: &mut ExternalPlaybackRequest, cache_dir: &Path) -> Result<(), String> {
    let Some(subtitles) = request.subtitles.as_mut() else {
        return Ok(());
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(SUBTITLE_FETCH_TIMEOUT_SECS))
        .build()
        .map_err(|error| error.to_string())?;
    let mut seen: Vec<String> = Vec::new();
    let mut prepared: Vec<SubtitleInput> = Vec::new();
    for subtitle in subtitles.iter() {
        let url = subtitle.url.trim().to_string();
        if url.is_empty() || seen.contains(&url) {
            continue;
        }
        if seen.len() >= SUBTITLE_MAX_FILES {
            break;
        }
        seen.push(url.clone());
        if let Some(local) = local_path(&url) {
            let mut item = subtitle.clone();
            item.url = Url::from_file_path(local)
                .map(|path| path.to_string())
                .unwrap_or(url);
            prepared.push(item);
            continue;
        }
        let parsed = match Url::parse(&url) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => parsed,
            _ => continue,
        };
        let Ok(response) = client.get(parsed.clone()).send().await else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(bytes) = response.bytes().await else {
            continue;
        };
        if bytes.is_empty() || bytes.len() > SUBTITLE_MAX_BYTES {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if nuvio_player::autosync::parse_subtitle_cues(&text, Some(&url)).is_empty() {
            continue;
        }
        let extension = parsed
            .path()
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .filter(|ext| matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa"))
            .unwrap_or_else(|| "srt".to_string());
        let digest = Sha256::digest(url.as_bytes());
        let name = format!(
            "{}.{}",
            digest
                .iter()
                .take(8)
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            extension
        );
        if std::fs::create_dir_all(cache_dir).is_err() {
            continue;
        }
        let path = cache_dir.join(name);
        if std::fs::write(&path, &bytes).is_err() {
            continue;
        }
        let Some(local_url) = Url::from_file_path(&path).ok() else {
            continue;
        };
        let mut item = subtitle.clone();
        item.url = local_url.to_string();
        prepared.push(item);
    }
    *subtitles = prepared;
    Ok(())
}

fn subtitle_cache_dir(app: &AppHandle) -> PathBuf {
    crate::local_data_subdir(app, "Cache")
        .unwrap_or_else(std::env::temp_dir)
        .join("external-subtitles")
}

/// `openExternalPlayback`: `BingeGroupCacheRepository.save(parentMetaId, bingeGroup)`, with no
/// file name or info hash (`MainAppContent.kt:853-856`).
pub(crate) fn remember_binge_group(api: &crate::api::ApiState, request: &ExternalPlaybackRequest) {
    let parent_meta_id = request
        .playback_session
        .as_ref()
        .map(|session| session.parent_meta_id.as_str())
        .filter(|id| !id.trim().is_empty());
    let binge_group = request
        .behavior_hints
        .as_ref()
        .and_then(|hints| hints.binge_group.as_deref());
    if let (Some(parent_meta_id), Some(binge_group)) = (parent_meta_id, binge_group) {
        crate::stream_auto_play::save_binge_group(api, parent_meta_id, binge_group, None, None);
    }
}

/// Launches the selected external player. Shared by the streams UI and the in-player
/// `external` controls command.
async fn open_external_inner(
    app: &AppHandle,
    api: &crate::api::ApiState,
    mut request: ExternalPlaybackRequest,
    require_enabled: bool,
) -> ExternalPlayerOpenResult {
    if !nuvio_core::app_feature_policy::DESKTOP.external_player_supported {
        return ExternalPlayerOpenResult::NotConfigured;
    }
    if require_enabled {
        let enabled = api
            .get_setting("desktop_external_player_enabled")
            .ok()
            .flatten()
            .is_some_and(|value| value == "true" || value == "1");
        if !enabled {
            return ExternalPlayerOpenResult::NotConfigured;
        }
    }
    remember_binge_group(api, &request);
    let players = available_players(api);
    if players.is_empty() {
        return ExternalPlayerOpenResult::NoPlayerAvailable;
    }
    let selected_id = api.get_setting("desktop_external_player_id").ok().flatten();
    let player = selected_id
        .as_deref()
        .and_then(|id| players.iter().find(|player| player.app.id == id))
        .cloned()
        .unwrap_or_else(|| players[0].clone());
    if player.app.id.is_empty() {
        return ExternalPlayerOpenResult::NotConfigured;
    }
    let forward_subtitles = api
        .get_setting("external_player_forward_subtitles")
        .ok()
        .flatten()
        .is_some_and(|value| value == "true" || value == "1");
    if forward_subtitles {
        if request.subtitles.as_ref().is_none_or(|list| list.is_empty())
            && let Some(list) = fetch_preferred_external_subtitles(api, &request).await
        {
            request.subtitles = (!list.is_empty()).then_some(list);
        }
    } else {
        request.subtitles = None;
    }
    let cache_dir = subtitle_cache_dir(app);
    let _ = prepare_subtitles(&mut request, &cache_dir).await;
    let Some(command) = player.command(&request) else {
        return ExternalPlayerOpenResult::Failed;
    };
    match launch_process(app, &player, &request, command) {
        Ok(()) => ExternalPlayerOpenResult::Opened,
        Err(_) => ExternalPlayerOpenResult::Failed,
    }
}

/// Streams UI / `external_player_open` path: keeps the "always open externally" gate.
pub(crate) async fn open_external(
    app: &AppHandle,
    api: &crate::api::ApiState,
    request: ExternalPlaybackRequest,
) -> ExternalPlayerOpenResult {
    open_external_inner(app, api, request, true).await
}

/// In-player HUD `openInExternalPlayer` (`PlayerScreenRuntimeUi.kt:1653-1697`): the button is
/// available whenever any supported installed player can open the stream, regardless of
/// `desktop_external_player_enabled`.
pub(crate) async fn open_external_for_player(
    app: &AppHandle,
    api: &crate::api::ApiState,
    request: ExternalPlaybackRequest,
) -> ExternalPlayerOpenResult {
    open_external_inner(app, api, request, false).await
}

#[tauri::command]
pub async fn external_player_open(
    app: AppHandle,
    api: tauri::State<'_, crate::auth::ActiveApi>,
    mut request: ExternalPlaybackRequest,
) -> Result<ExternalPlayerOpenResult, String> {
    if let Some(session) = request.playback_session.as_mut() {
        let entries = app
            .state::<crate::auth::Shell>()
            .active()
            .map(|active| crate::watch_progress::current_entries(&app, &active))
            .unwrap_or_default();
        complete_external_request(&mut request.duration_ms, session, api.profile(), &entries);
    }
    if request.force_external {
        return Ok(open_external_for_player(&app, &api, request).await);
    }
    Ok(open_external(&app, &api, request).await)
}

/// `PlayerLaunch.toExternalPlayerPlaybackRequest` (`AppNavigationSupport.kt:93-111`) and
/// `externalPlaybackSession` (`ExternalPlaybackProgress.kt:15-35`): the session belongs to the
/// active playback profile (`profileId = launch.profileId`, as `player_open` sets it), so the
/// monitored progress reaches that profile's Continue Watching (TST-07); `durationMs` falls back to
/// the duration saved for the video.
fn complete_external_request(
    duration_ms: &mut Option<i64>,
    session: &mut WatchProgressPlaybackSession,
    active_profile: i32,
    entries: &[nuvio_trackers::WatchProgressEntry],
) {
    session.profile_id = active_profile;
    if duration_ms.is_none() {
        let video_id = if session.video_id.trim().is_empty() {
            session.parent_meta_id.as_str()
        } else {
            session.video_id.as_str()
        };
        *duration_ms = nuvio_trackers::progress::progress_for_video(
            entries,
            video_id,
            Some(&session.parent_meta_id),
            session.season_number,
            session.episode_number,
        )
        .map(|entry| entry.duration_ms)
        .filter(|duration| *duration > 0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackerEvent {
    Start,
    Pause,
    Stop,
    SeekStop,
    SeekStart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalPlaybackSample {
    pub position_ms: i64,
    pub duration_ms: i64,
    pub playing: bool,
    pub ended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalPlaybackResult {
    pub position_ms: i64,
    pub duration_ms: i64,
    pub ended_by_user: bool,
}

/// Port of `ExternalPlaybackTracker`; pure so the update/finish rules are unit tested.
pub struct ExternalPlaybackTracker {
    last: Option<ExternalPlaybackSample>,
    sampled_at: i64,
    saved_at: Option<i64>,
    seek_pending: Option<ExternalPlaybackSample>,
    seek_due_at: Option<i64>,
}

impl ExternalPlaybackTracker {
    pub fn new(now_ms: i64) -> Self {
        Self {
            last: None,
            sampled_at: now_ms,
            saved_at: None,
            seek_pending: None,
            seek_due_at: None,
        }
    }

    pub fn update(
        &mut self,
        sample: ExternalPlaybackSample,
        now_ms: i64,
        on_save: &mut dyn FnMut(ExternalPlaybackSample, bool),
        on_event: &mut dyn FnMut(TrackerEvent, ExternalPlaybackSample, bool),
    ) {
        if self.seek_due_at.is_some_and(|due| now_ms >= due)
            && let Some(pending) = self.seek_pending.take()
        {
            self.seek_due_at = None;
            on_save(pending, true);
            let percent = if pending.duration_ms > 0 {
                pending.position_ms as f32 / pending.duration_ms as f32 * 100.0
            } else {
                0.0
            };
            if (pending.playing && percent < 80.0) || percent < 4.0 || percent > 95.0 {
                on_event(TrackerEvent::SeekStop, pending, true);
                on_event(TrackerEvent::SeekStart, pending, true);
            }
        }
        if sample.duration_ms <= 0
            || nuvio_trackers::progress::is_short_placeholder_duration(sample.duration_ms)
        {
            return;
        }
        let previous = self.last;
        if previous.is_some_and(|prev| prev.ended) || sample.position_ms < 0 {
            return;
        }
        if previous.is_none() && !sample.ended && (!sample.playing || sample.position_ms == 0) {
            return;
        }
        let elapsed = (now_ms - self.sampled_at).max(0);
        let position = if sample.ended {
            sample.duration_ms
        } else {
            sample.position_ms.min(sample.duration_ms)
        };
        let current = ExternalPlaybackSample {
            position_ms: position,
            ..sample
        };
        self.last = Some(current);
        self.sampled_at = now_ms;
        if current.ended {
            self.seek_pending = None;
            self.seek_due_at = None;
            return;
        }
        let transition = previous.is_some_and(|prev| prev.playing != current.playing);
        let jump = current.position_ms
            - previous
                .map(|prev| prev.position_ms)
                .unwrap_or(current.position_ms);
        let sought = if current.playing {
            jump < -2_000 || jump > elapsed * 2 + 2_000
        } else {
            jump != 0
        };
        if transition {
            self.seek_pending = None;
            self.seek_due_at = None;
            on_event(
                if current.playing {
                    TrackerEvent::Start
                } else {
                    TrackerEvent::Pause
                },
                current,
                false,
            );
        } else if sought {
            self.seek_pending = Some(current);
            self.seek_due_at = Some(now_ms + SEEK_DEBOUNCE_MS);
        }
        let due = self
            .saved_at
            .map(|saved| now_ms - saved >= PROGRESS_SAVE_INTERVAL_MS)
            .unwrap_or(true);
        if transition || (current.playing && due && self.seek_due_at.is_none()) {
            self.saved_at = Some(now_ms);
            if should_store_progress(current.position_ms, current.duration_ms) {
                on_save(current, !current.playing);
            }
        }
    }

    pub fn finish(&mut self) -> Option<ExternalPlaybackResult> {
        self.seek_pending = None;
        self.seek_due_at = None;
        let sample = self.last.take()?;
        Some(ExternalPlaybackResult {
            position_ms: sample.position_ms,
            duration_ms: sample.duration_ms,
            ended_by_user: !sample.ended,
        })
    }
}

fn should_store_progress(position_ms: i64, duration_ms: i64) -> bool {
    duration_ms > 0
        && position_ms >= 0
        && !nuvio_trackers::progress::is_short_placeholder_duration(duration_ms)
}

struct LiveSink {
    app: AppHandle,
    session: WatchProgressPlaybackSession,
    addon_state: nuvio_addons::events::AddonPlayerEventState,
}

impl LiveSink {
    fn save(&mut self, sample: ExternalPlaybackSample, sync_remote: bool) {
        let snapshot = PlayerPlaybackSnapshot {
            duration_ms: sample.duration_ms,
            position_ms: sample.position_ms,
            paused: !sample.playing,
            loading: false,
            ended: sample.ended,
            ..Default::default()
        };
        crate::watch_progress::record_playback(&self.app, &self.session, &snapshot, sync_remote);
    }

    fn finalize(&mut self, result: ExternalPlaybackResult) {
        if result.position_ms <= 0 && result.ended_by_user {
            if result.duration_ms > 0 {
                self.event(
                    TrackerEvent::Stop,
                    ExternalPlaybackSample {
                        position_ms: 0,
                        duration_ms: result.duration_ms,
                        playing: false,
                        ended: false,
                    },
                    false,
                );
            }
            return;
        }
        if result.duration_ms <= 0
            || nuvio_trackers::progress::is_short_placeholder_duration(result.duration_ms)
        {
            return;
        }
        let snapshot = PlayerPlaybackSnapshot {
            duration_ms: result.duration_ms,
            position_ms: result.position_ms,
            paused: true,
            loading: false,
            ended: !result.ended_by_user,
            ..Default::default()
        };
        crate::watch_progress::record_playback(&self.app, &self.session, &snapshot, true);
        if result.duration_ms > 0 {
            let position = if result.ended_by_user {
                result.position_ms
            } else {
                result.duration_ms
            };
            let sample = ExternalPlaybackSample {
                position_ms: position,
                duration_ms: result.duration_ms,
                playing: false,
                ended: !result.ended_by_user,
            };
            self.event(TrackerEvent::Stop, sample, false);
        }
    }

    fn event(&mut self, event: TrackerEvent, sample: ExternalPlaybackSample, seek: bool) {
        if sample.duration_ms <= 0
            || nuvio_trackers::progress::is_short_placeholder_duration(sample.duration_ms)
        {
            return;
        }
        let snapshot = PlayerPlaybackSnapshot {
            duration_ms: sample.duration_ms,
            position_ms: sample.position_ms,
            paused: !sample.playing,
            loading: false,
            ended: sample.ended,
            ..Default::default()
        };
        let action = match event {
            TrackerEvent::Start | TrackerEvent::SeekStart => TraktScrobbleAction::Start,
            TrackerEvent::Pause => TraktScrobbleAction::Pause,
            TrackerEvent::Stop | TrackerEvent::SeekStop => TraktScrobbleAction::Stop,
        };
        if seek {
            crate::player_host::external_scrobble_seek(&self.app, &self.session, &snapshot, action);
        } else {
            crate::player_host::external_scrobble(&self.app, &self.session, &snapshot, action);
        }
        let addon_action = match event {
            TrackerEvent::Start | TrackerEvent::SeekStart => nuvio_addons::events::AddonPlayerAction::Start,
            TrackerEvent::Pause => nuvio_addons::events::AddonPlayerAction::Pause,
            TrackerEvent::Stop | TrackerEvent::SeekStop => nuvio_addons::events::AddonPlayerAction::Stop,
        };
        if event == TrackerEvent::Stop {
            let events =
                self.addon_state
                    .apply(addon_action, &self.session.content_type, &self.session.video_id);
            for addon_event in events {
                crate::addon_events::dispatch_player(
                    &self.app,
                    &addon_event.content_type,
                    &addon_event.video_id,
                    addon_event.action,
                    snapshot.position_ms,
                    snapshot.duration_ms,
                );
            }
        }
    }
}

struct MonitorConfig {
    endpoint: Option<String>,
    // Keep the private IPC directory alive until monitoring ends, including early exits.
    _socket_dir: Option<tempfile::TempDir>,
    vlc_port: Option<u16>,
    vlc_password: Option<String>,
}

fn prepare_monitor(protocol: Option<&str>, track_progress: bool) -> (MonitorConfig, Vec<String>) {
    let mut extra_args = Vec::new();
    let mut config = MonitorConfig {
        endpoint: None,
        _socket_dir: None,
        vlc_port: None,
        vlc_password: None,
    };
    if !track_progress {
        return (config, extra_args);
    }
    match protocol {
        Some("mpv") | Some("iina") => {
            let (endpoint, socket_dir) = if host_os() == DesktopOs::Windows {
                let id = uuid::Uuid::new_v4().simple().to_string();
                (format!(r"\\.\pipe\mpv-{id}"), None)
            } else {
                // A short path fits sockaddr_un, even with a long TMPDIR. Never expose
                // mpv's unauthenticated control socket in a pre-existing directory.
                let mut builder = tempfile::Builder::new();
                builder.prefix("nuvio-mpv-");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    builder.permissions(std::fs::Permissions::from_mode(0o700));
                }
                let Ok(dir) = builder.tempdir_in("/tmp") else {
                    log::warn!("cannot create private mpv IPC directory; progress tracking disabled");
                    return (config, extra_args);
                };
                (dir.path().join("ipc").display().to_string(), Some(dir))
            };
            let flag = if protocol == Some("iina") {
                "--mpv-input-ipc-server"
            } else {
                "--input-ipc-server"
            };
            extra_args.push(format!("{flag}={endpoint}"));
            config.endpoint = Some(endpoint);
            config._socket_dir = socket_dir;
        }
        Some("vlc") => {
            if host_os() == DesktopOs::Windows {
                if let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0")
                    && let Ok(address) = listener.local_addr()
                {
                    let port = address.port();
                    let password = uuid::Uuid::new_v4().to_string();
                    extra_args.push("--extraintf=luacli".into());
                    extra_args.push(format!(
                        "--lua-config=cli={{host='telnet://127.0.0.1:{port}',password='{password}'}}"
                    ));
                    config.vlc_port = Some(port);
                    config.vlc_password = Some(password);
                }
            } else {
                extra_args.push("--extraintf=luacli".into());
                extra_args.push("--lua-config=cli={host='*console'}".into());
            }
        }
        _ => {}
    }
    (config, extra_args)
}

fn launch_process(
    app: &AppHandle,
    player: &InstalledPlayer,
    request: &ExternalPlaybackRequest,
    command: Vec<String>,
) -> Result<(), String> {
    let Some((program, args)) = command.split_first() else {
        return Err("empty command".into());
    };
    let session = request.playback_session.clone();
    let (monitor, extra_args) = prepare_monitor(player.protocol.as_deref(), session.is_some());
    let mut full_args = args.to_vec();
    if !extra_args.is_empty() {
        full_args.splice(0..0, extra_args);
    }
    let mut cmd = Command::new(program);
    cmd.args(&full_args);
    match player.protocol.as_deref() {
        Some("vlc") if session.is_some() => {
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::piped());
        }
        _ => {
            cmd.stdout(Stdio::null())
                .stderr(Stdio::null())
                .stdin(Stdio::null());
        }
    }
    let mut child = cmd.spawn().map_err(|error| error.to_string())?;
    if let Some(session) = session {
        let protocol = player.protocol.clone();
        let app = app.clone();
        let request = request.clone();
        std::thread::spawn(move || {
            run_monitor(app, protocol, monitor, request, session, &mut child);
            // A monitor can detach before the player exits, e.g. after playlist changes.
            #[cfg(unix)]
            let _ = child.wait();
        });
    } else {
        // Dropping Child alone leaves a zombie on Linux. Never block the UI waiting.
        #[cfg(unix)]
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

fn run_monitor(
    app: AppHandle,
    protocol: Option<String>,
    monitor: MonitorConfig,
    request: ExternalPlaybackRequest,
    session: WatchProgressPlaybackSession,
    child: &mut Child,
) {
    let sink = RefCell::new(LiveSink {
        app,
        session,
        addon_state: Default::default(),
    });
    let mut tracker = ExternalPlaybackTracker::new(now_ms());
    let handle_sample = |sample: ExternalPlaybackSample, tracker: &mut ExternalPlaybackTracker| {
        let now = now_ms();
        tracker.update(
            sample,
            now,
            &mut |value, sync_remote| sink.borrow_mut().save(value, sync_remote),
            &mut |event, value, seek| sink.borrow_mut().event(event, value, seek),
        );
    };
    match protocol.as_deref() {
        Some("mpv") | Some("iina") => {
            if let Some(endpoint) = monitor.endpoint.as_deref() {
                monitor_mpv(&request, endpoint, child, &mut |sample| {
                    handle_sample(sample, &mut tracker);
                });
            }
        }
        Some("vlc") => {
            monitor_vlc(&request, &monitor, child, &mut |sample| {
                handle_sample(sample, &mut tracker);
            });
        }
        _ => {}
    }
    if let Some(result) = tracker.finish() {
        sink.borrow_mut().finalize(result);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(windows)]
fn connect_mpv(endpoint: &str) -> Option<Box<dyn ReadWrite>> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(endpoint)
        .ok()?;
    Some(Box::new(file))
}

#[cfg(unix)]
fn connect_mpv(endpoint: &str) -> Option<Box<dyn ReadWrite>> {
    use std::os::unix::net::UnixStream;
    let stream = UnixStream::connect(endpoint).ok()?;
    Some(Box::new(stream))
}

#[cfg(not(any(windows, unix)))]
fn connect_mpv(_endpoint: &str) -> Option<Box<dyn ReadWrite>> {
    None
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

fn parse_ms(value: &str) -> Option<i64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| (value * 1000.0).round() as i64)
}

fn file_uri_path(uri: &str) -> Option<PathBuf> {
    let parsed = Url::parse(uri).ok()?;
    if parsed.scheme().eq_ignore_ascii_case("file") {
        parsed.to_file_path().ok()
    } else {
        None
    }
}

/// MpvEvents from MpvPlaybackMonitor.kt: matches the requested source, follows
/// playlist start/end/shutdown events and rejects another file after detach.
struct MpvEvents {
    source: String,
    matched: bool,
    duration_ms: i64,
    position_ms: Option<i64>,
    paused: bool,
    last_update_ms: i64,
    previous: Option<ExternalPlaybackSample>,
}

impl MpvEvents {
    fn new(request: &ExternalPlaybackRequest) -> Self {
        Self {
            source: request.source_url.trim().to_string(),
            matched: false,
            duration_ms: request.duration_ms.unwrap_or(0),
            position_ms: None,
            paused: false,
            last_update_ms: 0,
            previous: None,
        }
    }

    fn matches_source(&self, path: &str) -> bool {
        if path == self.source {
            return true;
        }
        let Ok(uri) = Url::parse(&self.source) else {
            return false;
        };
        if uri.scheme().eq_ignore_ascii_case("file") {
            let requested = uri.to_file_path().ok();
            let candidate = if path.to_ascii_lowercase().starts_with("file:") {
                file_uri_path(path)
            } else {
                Some(PathBuf::from(path))
            };
            requested.is_some() && requested == candidate
        } else {
            path == uri.as_str()
        }
    }

    fn accept(&mut self, line: &str, now_ms: i64, on_sample: &mut dyn FnMut(ExternalPlaybackSample)) -> bool {
        let Ok(serde_json::Value::Object(event)) = serde_json::from_str(line) else {
            return false;
        };
        let string_value = |key: &str| -> Option<String> {
            match event.get(key)? {
                serde_json::Value::String(value) => Some(value.clone()),
                serde_json::Value::Number(value) => Some(value.to_string()),
                serde_json::Value::Bool(value) => Some(value.to_string()),
                _ => None,
            }
        };
        match string_value("event").as_deref() {
            Some("shutdown") => return self.finish(false, now_ms, on_sample),
            Some("start-file") => {
                if self.matched {
                    return self.finish(false, now_ms, on_sample);
                }
            }
            Some("end-file") => {
                if self.matched {
                    return self.finish(
                        string_value("reason").as_deref() == Some("eof"),
                        now_ms,
                        on_sample,
                    );
                }
            }
            Some("property-change") => {
                let Some(data) = string_value("data") else {
                    return false;
                };
                match string_value("name").as_deref() {
                    Some("path") => {
                        if !self.matches_source(&data) {
                            return self.finish(false, now_ms, on_sample);
                        }
                        self.matched = true;
                    }
                    Some("duration") => {
                        let Some(duration) = parse_ms(&data).filter(|duration| *duration > 0) else {
                            return false;
                        };
                        self.duration_ms = duration;
                    }
                    Some("time-pos") => {
                        let Some(position) = parse_ms(&data) else {
                            return false;
                        };
                        self.position_ms = Some(position);
                    }
                    Some("pause") => {
                        self.paused = match data.as_str() {
                            "true" => true,
                            "false" => false,
                            _ => return false,
                        };
                    }
                    Some("eof-reached") => {
                        if self.matched && data == "true" {
                            return self.finish(true, now_ms, on_sample);
                        }
                        return false;
                    }
                    _ => return false,
                }
            }
            _ => {}
        }
        false
    }

    fn finish(
        &mut self,
        ended: bool,
        now_ms: i64,
        on_sample: &mut dyn FnMut(ExternalPlaybackSample),
    ) -> bool {
        self.flush(true, ended, now_ms, on_sample);
        true
    }

    fn flush(
        &mut self,
        finishing: bool,
        ended: bool,
        now_ms: i64,
        on_sample: &mut dyn FnMut(ExternalPlaybackSample),
    ) {
        let Some(current) = self.position_ms else {
            return;
        };
        if !self.matched || self.duration_ms <= 0 {
            return;
        }
        if !finishing
            && !self.paused
            && self.previous.is_some_and(|previous| previous.playing)
            && now_ms - self.last_update_ms < 500
        {
            return;
        }
        let playing = if ended {
            self.previous
                .map(|previous| previous.playing)
                .unwrap_or(!self.paused)
        } else {
            !self.paused
        };
        let sample = ExternalPlaybackSample {
            position_ms: if ended {
                self.duration_ms
            } else {
                current.min(self.duration_ms)
            },
            duration_ms: self.duration_ms,
            playing,
            ended,
        };
        if self.previous == Some(sample) {
            return;
        }
        on_sample(sample);
        self.previous = Some(sample);
        self.last_update_ms = now_ms;
    }
}

fn monitor_mpv(
    request: &ExternalPlaybackRequest,
    endpoint: &str,
    child: &mut Child,
    on_sample: &mut dyn FnMut(ExternalPlaybackSample),
) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let stream = loop {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        if let Some(stream) = connect_mpv(endpoint) {
            break stream;
        }
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    collect_mpv_events(request, stream, on_sample);
}

fn collect_mpv_events(
    request: &ExternalPlaybackRequest,
    mut stream: impl Read + Write,
    on_sample: &mut dyn FnMut(ExternalPlaybackSample),
) {
    let queries = concat!(
        "{\"command\":[\"observe_property\",0,\"path\"]}\n",
        "{\"command\":[\"observe_property\",1,\"duration\"]}\n",
        "{\"command\":[\"observe_property\",2,\"pause\"]}\n",
        "{\"command\":[\"observe_property\",3,\"time-pos\"]}\n",
        "{\"command\":[\"observe_property\",4,\"eof-reached\"]}\n"
    );
    if stream.write_all(queries.as_bytes()).is_err() {
        return;
    }
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut events = MpvEvents::new(request);
    loop {
        let read = reader.read_line(&mut line).unwrap_or(0);
        if read == 0 {
            events.finish(false, now_ms(), on_sample);
            break;
        }
        let trimmed = line.trim();
        let now = now_ms();
        if !trimmed.is_empty() && events.accept(trimmed, now, on_sample) {
            break;
        }
        // Otherwise sessions only receive a single final sample when mpv exits.
        events.flush(false, false, now, on_sample);
        // Drain the socket through EOF even if the child has already exited: mpv
        // can queue end-file after the final time-pos notification.
        line.clear();
    }
}

struct VlcEvents {
    source: String,
    fallback_duration_ms: i64,
    matched: bool,
    playing: Option<bool>,
    position_ms: Option<i64>,
    last: Option<ExternalPlaybackSample>,
    playlist_ended: bool,
    interrupted: bool,
    detached: bool,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                output.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

impl VlcEvents {
    fn new(request: &ExternalPlaybackRequest) -> Self {
        let raw = request.source_url.trim();
        let normalized = if let Ok(url) = Url::parse(raw)
            && url.scheme().eq_ignore_ascii_case("file")
            && let Ok(path) = url.to_file_path()
        {
            Url::from_file_path(&path)
                .map(|url| url.to_string())
                .unwrap_or_else(|_| raw.to_string())
        } else {
            raw.to_string()
        };
        let decoded = percent_decode(&normalized.replace('+', "%2B"));
        Self {
            source: decoded,
            fallback_duration_ms: request.duration_ms.unwrap_or(0),
            matched: false,
            playing: None,
            position_ms: None,
            last: None,
            playlist_ended: false,
            interrupted: false,
            detached: false,
        }
    }

    fn log(&mut self, line: &str) {
        if line.ends_with("] main playlist: end of playlist, exiting") {
            self.playlist_ended = true;
        }
        if line.ends_with("] lua interface: Requested shutdown.") || line.contains("] main input error:") {
            self.interrupted = true;
        }
    }

    fn accept(&mut self, raw: &str, on_sample: &mut dyn FnMut(ExternalPlaybackSample)) -> bool {
        if self.detached {
            return false;
        }
        let line = raw.trim_start_matches(['>', ' ']);
        if line.starts_with("( new input: ") {
            self.matched = line == format!("( new input: {} )", self.source);
            if !self.matched {
                self.detached = true;
            }
            self.playing = None;
        } else if line.starts_with("( state ") {
            if line == "( state stopped )" && self.last.is_some() {
                self.detached = true;
            }
            self.playing = if !self.matched {
                None
            } else if line == "( state playing )" {
                Some(true)
            } else if line == "( state paused )" {
                Some(false)
            } else {
                None
            };
            self.matched = false;
            self.position_ms = None;
            return true;
        } else {
            let Some(active) = self.playing else {
                return false;
            };
            let Some(seconds) = line.parse::<i64>().ok() else {
                return false;
            };
            let ms = seconds * 1000;
            let current = match self.position_ms {
                None => {
                    self.position_ms = Some(ms);
                    return false;
                }
                Some(current) => current,
            };
            self.playing = None;
            let duration = if ms > 0 { ms } else { self.fallback_duration_ms };
            if duration > 0 && current >= 0 && (current > 0 || self.last.is_some()) {
                let sample = ExternalPlaybackSample {
                    position_ms: current.min(duration),
                    duration_ms: duration,
                    playing: active,
                    ended: false,
                };
                self.last = Some(sample);
                on_sample(sample);
            }
        }
        false
    }

    fn finish(&mut self, on_sample: &mut dyn FnMut(ExternalPlaybackSample)) {
        let Some(sample) = self.last else {
            return;
        };
        if !self.detached
            && self.playlist_ended
            && !self.interrupted
            && sample.playing
            && sample.duration_ms - sample.position_ms <= 1_000
        {
            on_sample(ExternalPlaybackSample {
                position_ms: sample.duration_ms,
                ended: true,
                ..sample
            });
        }
    }
}

/// `VlcLines`: lines of a player's output or of the VLC telnet console, decoded leniently. A read
/// timeout (the telnet socket polls every 200 ms) keeps the partial line and reads on, and bytes that
/// are not UTF-8 (the telnet `IAC WILL/WONT ECHO` after `Password:`) are replaced instead of ending
/// the reader; before TST-07 either one stopped it, so VLC never reported any progress.
fn spawn_line_reader<R: Read + Send + 'static>(reader: R) -> std::sync::mpsc::Receiver<String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut line = Vec::new();
        loop {
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) if line.ends_with(b"\n") => {
                    let value = String::from_utf8_lossy(&line)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    if sender.send(value).is_err() {
                        break;
                    }
                    line.clear();
                }
                // End of the stream without a final newline.
                Ok(_) => {
                    let _ = sender.send(String::from_utf8_lossy(&line).trim_end_matches('\r').to_string());
                    break;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(_) => break,
            }
            if line.len() > 65_536 {
                line.clear();
            }
        }
    });
    receiver
}

fn monitor_vlc(
    request: &ExternalPlaybackRequest,
    monitor: &MonitorConfig,
    child: &mut Child,
    on_sample: &mut dyn FnMut(ExternalPlaybackSample),
) {
    let mut events = VlcEvents::new(request);
    let logs = child.stderr.take().map(spawn_line_reader);
    let mut socket_writer: Option<std::net::TcpStream> = None;
    let replies: Option<std::sync::mpsc::Receiver<String>>;
    let mut console_writer: Option<std::process::ChildStdin> = None;
    if let Some(port) = monitor.vlc_port {
        let deadline = Instant::now() + Duration::from_secs(15);
        let stream = loop {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            if let Ok(stream) = std::net::TcpStream::connect_timeout(&address, Duration::from_millis(250)) {
                break stream;
            }
            if Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        if let Some(password) = monitor.vlc_password.as_deref()
            && let Ok(mut auth) = stream.try_clone()
        {
            let _ = writeln!(auth, "{password}");
            let _ = auth.flush();
        }
        let reader = stream.try_clone().ok().map(spawn_line_reader);
        replies = reader;
        socket_writer = Some(stream);
    } else {
        let stdout = child.stdout.take();
        replies = stdout.map(spawn_line_reader);
        console_writer = child.stdin.take();
    }
    let query = b"status\nget_time\nget_length\n";
    let mut pending = false;
    loop {
        let alive = matches!(child.try_wait(), Ok(None));
        if let Some(logs) = logs.as_ref() {
            while let Ok(line) = logs.try_recv() {
                events.log(&line);
            }
        }
        if let Some(replies) = replies.as_ref() {
            while let Ok(line) = replies.try_recv() {
                if events.accept(&line, on_sample) {
                    pending = false;
                }
            }
        }
        if events.detached {
            return;
        }
        if !alive {
            if let Ok(Some(status)) = child.try_wait()
                && status.success()
            {
                events.finish(on_sample);
            }
            return;
        }
        if !pending {
            let wrote = if let Some(writer) = socket_writer.as_mut() {
                writer.write_all(query).and_then(|()| writer.flush())
            } else if let Some(writer) = console_writer.as_mut() {
                writer.write_all(query).and_then(|()| writer.flush())
            } else {
                Ok(())
            };
            if wrote.is_err() && matches!(child.try_wait(), Ok(None)) {
                return;
            }
            pending = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TST-07: the Streams screen sends no profile id; the session takes the active profile (a
    /// profile 0 row was stored and pushed as another profile's and never reached the active
    /// Continue Watching), and the saved duration fills `durationMs`.
    #[test]
    fn external_request_takes_the_active_profile_and_the_saved_duration() {
        let mut session = WatchProgressPlaybackSession {
            parent_meta_id: "tt1".into(),
            parent_meta_type: "series".into(),
            content_type: "series".into(),
            video_id: "tt1:1:2".into(),
            season_number: Some(1),
            episode_number: Some(2),
            ..Default::default()
        };
        assert_eq!(session.profile_id, 0);
        let mut saved = nuvio_trackers::WatchProgressEntry::new("series", "tt1", "series", "tt1:1:2", "Show");
        saved.season_number = Some(1);
        saved.episode_number = Some(2);
        saved.last_position_ms = 60_000;
        saved.duration_ms = 2_400_000;
        saved.last_updated_epoch_ms = 1;
        let mut duration = None;
        complete_external_request(&mut duration, &mut session, 3, &[saved]);
        assert_eq!(session.profile_id, 3);
        assert_eq!(duration, Some(2_400_000));
        let mut given = Some(5_000);
        complete_external_request(&mut given, &mut session, 2, &[]);
        assert_eq!((session.profile_id, given), (2, Some(5_000)));
    }

    /// TST-07 live check with the real VLC (Windows luacli over telnet): the port's command and
    /// monitor on a local 3-minute clip resumed 10 s before its end, through the tracker, land in
    /// the active profile. Run with `NUVIO_TEST_VLC=<vlc.exe> NUVIO_TEST_CLIP=<clip > 121 s>
    /// cargo test -p nuvio-desktop live_vlc -- --ignored --nocapture`; dummy outputs keep VLC
    /// windowless and silent.
    #[test]
    #[ignore]
    fn live_vlc_monitor_reports_progress_for_the_active_profile() {
        let (Ok(vlc), Ok(clip)) = (std::env::var("NUVIO_TEST_VLC"), std::env::var("NUVIO_TEST_CLIP")) else {
            eprintln!("NUVIO_TEST_VLC / NUVIO_TEST_CLIP not set");
            return;
        };
        let handler = VideoHandler {
            executable: PathBuf::from(vlc),
            name: "VLC".into(),
            arguments: Vec::new(),
        };
        let player = player_from_handler(&handler, host_os(), false).expect("VLC");
        let mut request = request(Url::from_file_path(&clip).unwrap().as_str());
        request.source_headers.clear();
        request.resume_position_ms = 170_000;
        let mut session = WatchProgressPlaybackSession {
            parent_meta_id: "tt1".into(),
            video_id: "tt1".into(),
            content_type: "movie".into(),
            parent_meta_type: "movie".into(),
            ..Default::default()
        };
        complete_external_request(&mut request.duration_ms, &mut session, 4, &[]);
        request.playback_session = Some(session.clone());
        let command = player.command(&request).expect("command");
        let (monitor, extra) = prepare_monitor(player.protocol.as_deref(), true);
        let mut args = extra;
        args.extend([
            "--intf=dummy".to_string(),
            "--vout=dummy".into(),
            "--aout=dummy".into(),
        ]);
        args.extend(command[1..].iter().cloned());
        let mut child = Command::new(&command[0])
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()
            .expect("VLC starts");
        let samples = RefCell::new(Vec::new());
        monitor_vlc(&request, &monitor, &mut child, &mut |sample| {
            samples.borrow_mut().push(sample)
        });
        let samples = samples.into_inner();
        eprintln!("samples: {samples:?}");
        let mut tracker = ExternalPlaybackTracker::new(now_ms());
        let saves = RefCell::new(Vec::new());
        for sample in &samples {
            tracker.update(
                *sample,
                now_ms(),
                &mut |value, _| saves.borrow_mut().push((session.profile_id, value.position_ms)),
                &mut |_, _, _| {},
            );
        }
        eprintln!("saves (profile, position): {:?}", saves.borrow());
        assert!(samples.len() >= 3, "VLC reported progress");
        assert!(
            samples
                .windows(2)
                .all(|pair| pair[1].position_ms >= pair[0].position_ms)
        );
        assert_eq!(samples[0].duration_ms, 180_000);
        assert!(
            samples.last().unwrap().ended,
            "the end of the playlist completes the item"
        );
        assert!(saves.borrow().iter().all(|(profile, _)| *profile == 4));
        assert!(!saves.borrow().is_empty());
    }

    /// SEC-05: a `file://host/…` URL never reaches `to_file_path` / `is_file`.
    #[test]
    fn local_path_refuses_network_shares() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let local = Url::from_file_path(&manifest).unwrap().to_string();
        assert_eq!(local_path(&local), Some(manifest.display().to_string()));
        for url in [
            "file://attacker.example/share/movie.mkv",
            "file:////attacker.example/share/movie.mkv",
            "file:///%5C%5Cattacker.example/share/movie.mkv",
            "file://192.168.1.5/share/movie.mkv",
        ] {
            assert_eq!(local_path(url), None, "{url}");
        }
    }

    /// Fix review RSEC-01: a download in a redirected app data directory reaches the external
    /// player as its UNC path; another share does not reach the file check. Fake file check only.
    #[cfg(windows)]
    #[test]
    fn local_path_opens_downloads_in_a_redirected_app_data_directory() {
        let roots = vec![r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs".to_owned()];
        assert_eq!(
            local_path_in(
                "file://fileserver/profiles$/someone/AppData/Roaming/Nuvio-rs/downloads/Movie%20(2024).mkv",
                &roots,
                |_| true,
            )
            .as_deref(),
            Some(r"\\fileserver\profiles$\someone\AppData\Roaming\Nuvio-rs\downloads\Movie (2024).mkv")
        );
        assert_eq!(
            local_path_in("file://fileserver/other$/x.mkv", &roots, |_| panic!(
                "file check reached"
            )),
            None
        );
    }

    fn request(source_url: &str) -> ExternalPlaybackRequest {
        ExternalPlaybackRequest {
            source_url: source_url.to_string(),
            title: "Episode & credits".into(),
            stream_title: None,
            source_headers: HashMap::from([
                ("user-agent".to_string(), "Playback test".to_string()),
                ("Referer".to_string(), "https://example.invalid/".to_string()),
            ]),
            resume_position_ms: 12_500,
            subtitles: None,
            season: Some(1),
            episode: Some(2),
            episode_title: None,
            skip_segments_json: None,
            duration_ms: None,
            playback_session: None,
            force_external: false,
            behavior_hints: None,
        }
    }

    fn player(id: &str) -> InstalledPlayer {
        let headers = supported_headers(Some(id));
        InstalledPlayer {
            app: ExternalPlayerApp {
                id: id.to_string(),
                name: id.to_string(),
                supports_playback_options: !headers.is_empty(),
                supported_headers: headers,
            },
            executable: PathBuf::from(id),
            arguments: Vec::new(),
            protocol: Some(id.to_string()),
            os: DesktopOs::Linux,
        }
    }

    #[test]
    fn mpv_receives_resume_title_headers_and_trailing_separator() {
        let command = player("mpv")
            .command(&request("https://example.invalid/video.mp4"))
            .unwrap();
        assert!(command.contains(&"--start=12.5".to_string()));
        assert!(command.contains(&"--force-media-title=Episode & credits - S01E02".to_string()));
        assert!(command.contains(&"--user-agent=Playback test".to_string()));
        assert!(command.contains(&"--referrer=https://example.invalid/".to_string()));
        assert_eq!(command[command.len() - 2], "--");
        assert_eq!(command.last().unwrap(), "https://example.invalid/video.mp4");
    }

    /// Upstream passes only the stream's own `User-Agent` to an external player
    /// (`ExternalPlayerPlatform.desktop.kt:119`, `DesktopPlaybackUserAgent.userAgent(headers)`);
    /// the default browser user agent (`withDefaultUserAgent`) is for the built-in player only
    /// (`NativePlayerController.kt:184`). No player gets a user agent the stream did not send.
    #[test]
    fn external_players_get_only_the_stream_user_agent_as_upstream() {
        let mut bare = request("https://example.invalid/video.mp4");
        bare.source_headers.clear();
        for id in ["mpv", "iina", "vlc"] {
            let command = player(id).command(&bare).unwrap();
            assert!(
                !command.iter().any(|argument| argument.contains("user-agent")),
                "{id}: {command:?}"
            );
        }
        let command = player("mpc-hc").command(&bare).unwrap();
        assert_eq!(
            command,
            vec![
                "mpc-hc".to_string(),
                "https://example.invalid/video.mp4".to_string()
            ]
        );

        let mut with_agent = bare.clone();
        with_agent
            .source_headers
            .insert("User-Agent".into(), "  Stream agent/2  ".into());
        let mpv = player("mpv").command(&with_agent).unwrap();
        assert!(
            mpv.contains(&"--user-agent=Stream agent/2".to_string()),
            "{mpv:?}"
        );
        let iina = player("iina").command(&with_agent).unwrap();
        assert!(
            iina.contains(&"--mpv-user-agent=Stream agent/2".to_string()),
            "{iina:?}"
        );
        let vlc = player("vlc").command(&with_agent).unwrap();
        assert_eq!(vlc.last().unwrap(), ":http-user-agent=Stream agent/2");
        // A player without playback options refuses a stream that needs headers, as upstream.
        assert_eq!(player("mpc-hc").command(&with_agent), None);
    }

    #[test]
    fn vlc_uses_per_item_user_agent_and_mac_instance_flags() {
        let mut player = player("vlc");
        player.os = DesktopOs::Windows;
        let command = player
            .command(&request("https://example.invalid/video.mp4"))
            .unwrap();
        assert!(command.contains(&"--no-one-instance".to_string()));
        assert!(command.contains(&"--play-and-exit".to_string()));
        assert!(command.contains(&"--meta-title=Episode & credits - S01E02".to_string()));
        assert!(command.contains(&"--start-time=12.5".to_string()));
        assert!(command.contains(&"--http-referrer=https://example.invalid/".to_string()));
        assert_eq!(command.last().unwrap(), ":http-user-agent=Playback test");
        player.os = DesktopOs::MacOs;
        let command = player
            .command(&request("https://example.invalid/video.mp4"))
            .unwrap();
        assert!(!command.contains(&"--no-one-instance".to_string()));
    }

    #[test]
    fn iina_uses_its_cli_prefix_and_escaped_subtitle_paths() {
        let dir = std::env::temp_dir().join(format!("nuvio-ext-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let subtitle = dir.join("a b.srt");
        std::fs::write(&subtitle, "1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        let mut req = request("https://example.invalid/video.mp4");
        req.subtitles = Some(vec![SubtitleInput {
            url: Url::from_file_path(&subtitle).unwrap().to_string(),
            name: "a".into(),
            lang: "en".into(),
        }]);
        let command = player("iina").command(&req).unwrap();
        assert!(command.contains(&"--no-stdin".to_string()));
        assert!(command.contains(&"--keep-running".to_string()));
        assert!(command.contains(&"--mpv-resume-playback=no".to_string()));
        assert!(command.contains(&"--mpv-start=12.5".to_string()));
        assert!(command.iter().any(|arg| arg.starts_with("--mpv-sub-files=")));
        assert!(!command.contains(&"--".to_string()));
        assert_eq!(command.last().unwrap(), "https://example.invalid/video.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unplayable_schemes_and_unsafe_headers_do_not_launch() {
        for id in ["mpv", "vlc", "iina"] {
            let player = player(id);
            for source in [
                "",
                "--version",
                "javascript:void(0)",
                "http:///missing-host",
                "magnet:?xt=abc",
            ] {
                assert!(player.command(&request(source)).is_none(), "{id} {source}");
            }
            let mut bad = request("https://example.invalid/video.mp4");
            bad.source_headers = HashMap::from([("User-Agent".into(), "invalid\r\nvalue".into())]);
            assert!(player.command(&bad).is_none());
            bad.source_headers =
                HashMap::from([("Origin".into(), "https://example.invalid,Extra: x".into())]);
            assert!(player.command(&bad).is_none());
            bad.source_headers = HashMap::from([("Authorization".into(), "private".into())]);
            assert!(player.command(&bad).is_none());
        }
    }

    fn write_silent_wav(path: &Path, samples: u32) {
        let mut bytes = Vec::new();
        let sample_rate: u32 = 8000;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + samples * 2).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(samples * 2).to_le_bytes());
        bytes.resize(bytes.len() + (samples * 2) as usize, 0);
        std::fs::write(path, bytes).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_detects_video_desktop_entries_but_not_hidden_handlers() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("test player");
        make_executable(&binary);
        let entry = dir.path().join("player.desktop");
        for hidden in [false, true] {
            std::fs::write(
                &entry,
                format!(
                    "[Desktop Entry]\nType=Application\nName=Test Player\nExec=\"{}\" %U\nCategories=AudioVideo;Player;\nMimeType=video/mp4;\nNoDisplay={hidden}\n",
                    binary.display()
                ),
            ).unwrap();
            let app = gio_unix::DesktopAppInfo::from_filename(&entry).unwrap();
            let handler = linux_desktop_handler(&app, "");
            if hidden {
                assert!(handler.is_none());
            } else {
                let handler = handler.expect("visible video player");
                assert_eq!(handler.name, "Test Player");
                assert_eq!(handler.executable, binary);
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_mpv_socket_is_private_and_cleaned_even_before_spawn() {
        use std::os::unix::fs::PermissionsExt;

        let (monitor, args) = prepare_monitor(Some("mpv"), true);
        let endpoint = PathBuf::from(monitor.endpoint.as_ref().unwrap());
        let dir = endpoint.parent().unwrap();
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        assert!(args.contains(&format!("--input-ipc-server={}", endpoint.display())));
        std::fs::write(&endpoint, b"placeholder").unwrap();
        drop(monitor);
        assert!(!dir.exists());
        let (monitor, args) = prepare_monitor(Some("mpv"), false);
        assert!(monitor.endpoint.is_none());
        assert!(args.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires mpv on PATH; plays a generated clip with null outputs"]
    fn linux_live_mpv_reports_playback_and_eof_over_unix_ipc() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("local + silence.wav");
        write_silent_wav(&wav, 16_000);
        let mut req = request(Url::from_file_path(&wav).unwrap().as_str());
        req.source_headers.clear();
        req.resume_position_ms = 0;
        let command = player("mpv").command(&req).expect("mpv command");
        assert_eq!(command.last().unwrap(), wav.to_str().unwrap());
        let (monitor, extra_args) = prepare_monitor(Some("mpv"), true);
        let mut child = Command::new(&command[0])
            .args(["--no-config", "--ao=null", "--vo=null"])
            .args(extra_args)
            .args(&command[1..])
            .stdin(Stdio::null())
            .spawn()
            .expect("spawn mpv");
        let mut samples = Vec::new();
        monitor_mpv(
            &req,
            monitor.endpoint.as_deref().unwrap(),
            &mut child,
            &mut |sample| samples.push(sample),
        );
        assert!(child.wait().unwrap().success());
        assert!(
            samples
                .iter()
                .any(|sample| sample.playing && !sample.ended && sample.position_ms > 0)
        );
        assert!(
            samples
                .last()
                .is_some_and(|sample| sample.ended && sample.duration_ms == 2_000)
        );
    }

    #[test]
    #[ignore = "launches the locally installed VLC with a temporary local WAV file"]
    fn live_vlc_opens_local_file_and_exits() {
        let os = host_os();
        let env: HashMap<String, String> = std::env::vars().collect();
        let home = env
            .get("USERPROFILE")
            .or_else(|| env.get("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let players = detect_installed_players_in(os, &env, &home, &[]);
        let Some(vlc) = players.iter().find(|player| player.app.id == "vlc").cloned() else {
            eprintln!("VLC not installed; skipping live local-file launch test");
            return;
        };
        let dir = std::env::temp_dir().join(format!("nuvio-vlc-live-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("local-silence.wav");
        write_silent_wav(&wav, 4_000);
        let source = Url::from_file_path(&wav).unwrap().to_string();
        let mut req = request(&source);
        req.title = "Local test clip".into();
        req.source_headers.clear();
        req.resume_position_ms = 0;
        req.season = None;
        req.episode = None;
        let command = vlc.command(&req).expect("VLC command");
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn VLC");
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            if let Ok(Some(status)) = child.try_wait() {
                break Some(status);
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let _ = std::fs::remove_dir_all(&dir);
        let status = status.expect("VLC should exit after playing the local clip");
        eprintln!("VLC local-file launch exited with {status}");
        assert!(status.success(), "VLC exited with {status}");
    }

    #[test]
    fn only_executable_players_are_offered_from_known_locations() {
        let home = std::env::temp_dir().join(format!("nuvio-ext-detect-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&home).unwrap();
        let env = HashMap::from([
            ("ProgramFiles".to_string(), home.display().to_string()),
            ("PATH".to_string(), home.join("Tools").display().to_string()),
        ]);
        assert!(detect_installed_players_in(DesktopOs::Windows, &env, &home, &[]).is_empty());
        let vlc = home.join("VideoLAN/VLC/vlc.exe");
        let mpv = home.join("Tools/mpv.exe");
        for file in [&vlc, &mpv] {
            make_executable(file);
        }
        let players = detect_installed_players_in(DesktopOs::Windows, &env, &home, &[]);
        assert_eq!(
            players.iter().map(|p| p.app.name.as_str()).collect::<Vec<_>>(),
            vec!["mpv", "VLC"]
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn app_accepts_only_supported_sanitized_headers() {
        let mpv = player("mpv").app;
        assert!(mpv.accepts_headers(&HashMap::new()));
        assert!(mpv.accepts_headers(&HashMap::from([("user-agent".into(), "ok".into())])));
        assert!(!mpv.accepts_headers(&HashMap::from([("Authorization".into(), "secret".into())])));
        let vlc = player("vlc").app;
        assert!(!vlc.accepts_headers(&HashMap::from([("origin".into(), "https://a".into())])));
        assert!(vlc.accepts_headers(&HashMap::from([("referer".into(), "https://a".into())])));
    }

    // `PlayerScreenRuntimeUi.kt:481,1644-1651`: `showExternalPlayer` requires an installed
    // external player whose supported headers accept the stream, not the
    // `desktop_external_player_enabled` always-open setting.
    #[test]
    fn external_button_shows_with_installed_player_and_ignores_enabled_setting() {
        let players = vec![player("mpv")];
        let headers = HashMap::new();
        let eligible = ExternalPlayerEligibility {
            feature_supported: true,
            ..ExternalPlayerEligibility::default()
        };
        assert!(eligible.allows(&players, None, &headers));
        // Selected id missing from installed players falls back to the first installed.
        assert!(eligible.allows(&players, Some("vlc"), &headers));
        assert!(!eligible.allows(&[], None, &headers));
        assert!(!eligible.allows(
            &players,
            None,
            &HashMap::from([("Authorization".into(), "secret".into())]),
        ));
        assert!(
            !ExternalPlayerEligibility {
                feature_supported: false,
                ..eligible
            }
            .allows(&players, None, &headers)
        );
    }

    #[test]
    fn external_button_hides_for_torrent_server_clear_keys_audio_party_and_target() {
        let players = vec![player("mpv")];
        let headers = HashMap::new();
        let base = ExternalPlayerEligibility {
            feature_supported: true,
            ..ExternalPlayerEligibility::default()
        };
        for (name, eligible) in [
            (
                "party synced",
                ExternalPlayerEligibility {
                    party_synced: true,
                    ..base
                },
            ),
            (
                "torrent",
                ExternalPlayerEligibility {
                    torrent: true,
                    ..base
                },
            ),
            (
                "server source",
                ExternalPlayerEligibility {
                    server_source: true,
                    ..base
                },
            ),
            (
                "clearKeys",
                ExternalPlayerEligibility {
                    clear_keys: true,
                    ..base
                },
            ),
            (
                "separate audio",
                ExternalPlayerEligibility {
                    audio_url: true,
                    ..base
                },
            ),
            (
                "server target",
                ExternalPlayerEligibility {
                    server_target: true,
                    ..base
                },
            ),
        ] {
            assert!(
                !eligible.allows(&players, None, &headers),
                "{name} must hide the external-player button"
            );
        }
    }

    #[test]
    fn request_eligibility_matches_can_open_external_player_guards() {
        let players = vec![player("mpv")];
        let headers = HashMap::new();
        let parse = |json: &str| serde_json::from_str::<crate::player_host::PlayerOpenRequest>(json).unwrap();
        let normal = parse(r#"{"source":"https://example.invalid/video.mp4"}"#);
        assert!(request_eligibility(&normal, false).allows(&players, None, &headers));
        assert!(!request_eligibility(&normal, true).allows(&players, None, &headers));

        let torrent = parse(
            r#"{"source":"torrent://0123456789abcdef0123456789abcdef01234567","torrent":{"infoHash":"0123456789abcdef0123456789abcdef01234567","fileIdx":0,"filename":"x.mkv","trackers":[]}}"#,
        );
        assert!(!request_eligibility(&torrent, false).allows(&players, None, &headers));

        let server_stream =
            parse(r#"{"source":"https://example.invalid/video.mp4","stream":{"addonId":"server:c1"}}"#);
        assert!(!request_eligibility(&server_stream, false).allows(&players, None, &headers));

        let server_progress = parse(
            r#"{"source":"https://example.invalid/video.mp4","progress":{"profileId":0,"contentType":"movie","parentMetaId":"srv1:c1:i1","parentMetaType":"movie","videoId":"v1","title":"Movie","providerAddonId":"server:c1"}}"#,
        );
        assert!(!request_eligibility(&server_progress, false).allows(&players, None, &headers));

        let clear_keys = parse(
            r#"{"source":"https://example.invalid/video.mp4","stream":{"behaviorHints":{"notWebReady":false,"clearKeys":"kid:key"}}}"#,
        );
        assert!(!request_eligibility(&clear_keys, false).allows(&players, None, &headers));

        let audio = parse(
            r#"{"source":"https://example.invalid/video.mp4","sourceAudioUrl":"https://example.invalid/audio.m4a"}"#,
        );
        assert!(!request_eligibility(&audio, false).allows(&players, None, &headers));
        let blank_audio = parse(r#"{"source":"https://example.invalid/video.mp4","sourceAudioUrl":"   "}"#);
        assert!(request_eligibility(&blank_audio, false).allows(&players, None, &headers));

        let server_target = parse(
            r#"{"source":"https://example.invalid/video.mp4","stream":{"serverTarget":{"item":{"connectionId":"c1","itemId":"i1"}}}}"#,
        );
        assert!(!request_eligibility(&server_target, false).allows(&players, None, &headers));
    }

    #[test]
    fn tracker_ignores_placeholder_duration_and_saves_progress() {
        let mut tracker = ExternalPlaybackTracker::new(0);
        let mut saves = Vec::new();
        let mut events = Vec::new();
        tracker.update(
            ExternalPlaybackSample {
                position_ms: 500,
                duration_ms: 60_000,
                playing: true,
                ended: false,
            },
            100,
            &mut |s, sync| saves.push((s, sync)),
            &mut |e, _, _| events.push(e),
        );
        assert!(saves.is_empty());
        assert!(events.is_empty());
        tracker.update(
            ExternalPlaybackSample {
                position_ms: 600,
                duration_ms: 3_600_000,
                playing: true,
                ended: false,
            },
            1000,
            &mut |s, sync| saves.push((s, sync)),
            &mut |e, _, _| events.push(e),
        );
        tracker.update(
            ExternalPlaybackSample {
                position_ms: 1_000,
                duration_ms: 3_600_000,
                playing: true,
                ended: false,
            },
            2000,
            &mut |s, sync| saves.push((s, sync)),
            &mut |e, _, _| events.push(e),
        );
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].0.position_ms, 600);
        assert!(!saves[0].1);
        tracker.update(
            ExternalPlaybackSample {
                position_ms: 1_100,
                duration_ms: 3_600_000,
                playing: false,
                ended: false,
            },
            3000,
            &mut |s, sync| saves.push((s, sync)),
            &mut |e, _, _| events.push(e),
        );
        assert!(events.contains(&TrackerEvent::Pause));
        assert!(saves.iter().any(|(_, sync)| *sync));
        tracker.update(
            ExternalPlaybackSample {
                position_ms: 3_600_000,
                duration_ms: 3_600_000,
                playing: true,
                ended: true,
            },
            4000,
            &mut |s, sync| saves.push((s, sync)),
            &mut |e, _, _| events.push(e),
        );
        let result = tracker.finish().unwrap();
        assert_eq!(result.position_ms, 3_600_000);
        assert_eq!(result.duration_ms, 3_600_000);
        assert!(!result.ended_by_user);
        let mut early = ExternalPlaybackTracker::new(0);
        early.update(
            ExternalPlaybackSample {
                position_ms: 30_000,
                duration_ms: 3_600_000,
                playing: true,
                ended: false,
            },
            1000,
            &mut |_, _| {},
            &mut |_, _, _| {},
        );
        let early_result = early.finish().unwrap();
        assert_eq!(early_result.position_ms, 30_000);
        assert!(early_result.ended_by_user);
    }

    #[derive(Default)]
    struct FakeRegistry {
        values: HashMap<(String, String), String>,
        value_names: HashMap<String, Vec<String>>,
        subkeys: HashMap<String, Vec<String>>,
    }

    impl RegistryReader for FakeRegistry {
        fn read(&self, path: &str, name: &str) -> Option<String> {
            self.values.get(&(path.to_string(), name.to_string())).cloned()
        }

        fn names(&self, path: &str, subkeys: bool) -> Vec<String> {
            if subkeys {
                self.subkeys.get(path).cloned().unwrap_or_default()
            } else {
                self.value_names.get(path).cloned().unwrap_or_default()
            }
        }
    }

    fn make_executable(path: &Path) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, b"stub").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(path, permissions).unwrap();
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nuvio-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn windows_registry_detection_matches_upstream_selection_and_filters() {
        let dir = temp_dir("winreg");
        let player_exe = dir.join("GoodPlayer.exe");
        let second_exe = dir.join("SecondPlayer.exe");
        let browser_exe = dir.join("browser.exe");
        let shell_exe = dir.join("cmd.exe");
        for exe in [&player_exe, &second_exe, &browser_exe, &shell_exe] {
            make_executable(exe);
        }
        let command = |exe: &Path, extra: &str| format!("\"{}\" {} \"%1\"", exe.display(), extra);
        let mut classes = FakeRegistry::default();
        let mut user = FakeRegistry::default();
        let mut machine = FakeRegistry::default();
        let put = |registry: &mut FakeRegistry, path: &str, name: &str, value: &str| {
            registry
                .values
                .insert((path.to_string(), name.to_string()), value.to_string());
        };
        // RegisteredApplications under HKCU.
        user.value_names.insert(
            "Software\\RegisteredApplications".into(),
            vec!["GoodPlayer".into()],
        );
        put(
            &mut user,
            "Software\\RegisteredApplications",
            "GoodPlayer",
            "Software\\Clients\\Media\\GoodPlayer\\Capabilities",
        );
        put(
            &mut user,
            "Software\\Clients\\Media\\GoodPlayer\\Capabilities\\FileAssociations",
            ".mp4",
            "GoodPlayer.mp4",
        );
        put(
            &mut classes,
            "GoodPlayer.mp4\\shell\\open\\command",
            "",
            &command(&player_exe, "--flag"),
        );
        // Clients\Media subkey under HKLM, duplicate exe with an unrelated label.
        machine
            .subkeys
            .insert("Software\\Clients\\Media".into(), vec!["Second".into()]);
        put(
            &mut machine,
            "Software\\Clients\\Media\\Second\\Capabilities\\FileAssociations",
            ".mkv",
            "Second.mkv",
        );
        put(
            &mut classes,
            "Second.mkv\\shell\\open\\command",
            "",
            &command(&player_exe, ""),
        );
        // UserChoice and extension default/open-with ProgIds.
        put(
            &mut user,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.avi\\UserChoice",
            "ProgId",
            "Second.mkv",
        );
        put(&mut classes, ".mov", "", "Ext.mov");
        put(
            &mut classes,
            "Ext.mov\\shell\\open\\command",
            "",
            &command(&second_exe, ""),
        );
        classes.value_names.insert(
            ".webm\\OpenWithProgids".into(),
            vec!["Browser.webm".into(), "Shell.webm".into()],
        );
        put(
            &mut classes,
            "Browser.webm\\shell\\open\\command",
            "",
            &command(&browser_exe, ""),
        );
        put(
            &mut classes,
            "Shell.webm\\shell\\open\\command",
            "",
            &command(&shell_exe, ""),
        );
        // Applications\<exe> SupportedTypes + FriendlyAppName.
        classes
            .subkeys
            .insert("Applications".into(), vec!["GoodPlayer.exe".into()]);
        classes.value_names.insert(
            "Applications\\GoodPlayer.exe\\SupportedTypes".into(),
            vec![".m3u8".into()],
        );
        put(
            &mut classes,
            "Applications\\GoodPlayer.exe",
            "FriendlyAppName",
            "Good Player",
        );
        put(
            &mut classes,
            "Applications\\GoodPlayer.exe\\shell\\open\\command",
            "",
            &command(&player_exe, ""),
        );
        let handlers = windows_video_players_from(&classes, &user, &machine);
        assert_eq!(handlers.len(), 2);
        assert_eq!(handlers[0].executable, player_exe);
        assert_eq!(handlers[0].name, "GoodPlayer");
        assert_eq!(handlers[0].arguments, vec!["--flag"]);
        assert_eq!(handlers[1].executable, second_exe);
    }

    #[test]
    fn windows_video_handler_validates_command_lines() {
        let dir = temp_dir("winhandler");
        let exe = dir.join("Video.exe");
        make_executable(&exe);
        let handler = windows_video_handler(
            &format!("\"{}\" --fullscreen \"%1\"", exe.display()),
            Some("My Video"),
        )
        .unwrap();
        assert_eq!(handler.name, "My Video");
        assert_eq!(handler.arguments, vec!["--fullscreen"]);
        assert!(windows_video_handler(&format!("{} %1", exe.display()), None).is_some());
        assert!(windows_video_handler("cmd.exe \"%1\"", None).is_none());
        assert!(windows_video_handler("\\\\server\\share\\player.exe \"%1\"", None).is_none());
        let browser = dir.join("msedge.exe");
        make_executable(&browser);
        assert!(windows_video_handler(&format!("\"{}\" \"%1\"", browser.display()), None).is_none());
        assert!(windows_video_handler("not a command", None).is_none());
    }

    #[test]
    fn linux_video_handler_filters_and_launches_flatpak_through_gio() {
        let dir = temp_dir("linuxhandler");
        let bin = dir.join("bin");
        let desktop = dir.join("flatpak-player.desktop");
        std::fs::create_dir_all(&bin).unwrap();
        make_executable(&bin.join("myplayer"));
        make_executable(&bin.join("flatpak"));
        make_executable(&bin.join("gio"));
        make_executable(&bin.join("env"));
        std::fs::write(&desktop, "[Desktop Entry]\nName=Flatpak Player\n").unwrap();
        let path_env = bin.display().to_string();
        let handler = linux_video_handler(
            "My Player",
            "myplayer",
            Some("AudioVideo;Player;"),
            &["video/mp4".into()],
            None,
            &path_env,
        )
        .unwrap();
        assert_eq!(handler.name, "My Player");
        assert_eq!(handler.executable, bin.join("myplayer"));
        assert!(
            linux_video_handler(
                "Editor",
                "myplayer",
                Some("AudioVideo;Editor;"),
                &["video/mp4".into()],
                None,
                &path_env,
            )
            .is_none()
        );
        assert!(
            linux_video_handler(
                "Music",
                "myplayer",
                Some("Player;"),
                &["audio/mpeg".into()],
                None,
                &path_env,
            )
            .is_none()
        );
        assert!(
            linux_video_handler(
                "Missing",
                "does-not-exist",
                Some("Player;"),
                &["video/mp4".into()],
                None,
                &path_env,
            )
            .is_none()
        );
        let flatpak = linux_video_handler(
            "Flatpak Player",
            "flatpak",
            Some("Player;"),
            &["video/mkv".into()],
            Some(&desktop.display().to_string()),
            &path_env,
        )
        .unwrap();
        assert_eq!(flatpak.name, "Flatpak Player (Flatpak)");
        assert_eq!(flatpak.executable, bin.join("gio"));
        assert_eq!(flatpak.arguments[0], "launch");
        assert_eq!(flatpak.arguments[1], desktop.display().to_string());
        assert!(
            linux_video_handler(
                "Flatpak Player",
                "flatpak",
                Some("Player;"),
                &["video/mkv".into()],
                None,
                &path_env,
            )
            .is_none()
        );
        let env_handler = linux_video_handler(
            "Env Player",
            "env",
            Some("Player;"),
            &["video/mkv".into()],
            Some(&desktop.display().to_string()),
            &path_env,
        )
        .unwrap();
        assert_eq!(env_handler.name, "Env Player");
    }

    #[test]
    fn mac_app_list_applies_category_executable_and_viewer_filters() {
        let dir = temp_dir("macapps");
        let apps = dir.join("Applications");
        let write_bundle = |name: &str, plist: &str, executable: bool| {
            let bundle = apps.join(format!("{name}.app"));
            let contents = bundle.join("Contents");
            std::fs::create_dir_all(contents.join("MacOS")).unwrap();
            std::fs::write(contents.join("Info.plist"), plist).unwrap();
            if executable {
                make_executable(&contents.join("MacOS").join(name));
            }
            bundle
        };
        let viewer = write_bundle(
            "VideoPlayer",
            r#"<plist><dict>
<key>CFBundleExecutable</key><string>VideoPlayer</string>
<key>LSApplicationCategoryType</key><string>public.app-category.video</string>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeRole</key><string>Viewer</string>
</dict></array>
</dict></plist>"#,
            true,
        );
        write_bundle(
            "Productivity",
            r#"<plist><dict>
<key>CFBundleExecutable</key><string>Productivity</string>
<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeRole</key><string>Viewer</string>
</dict></array>
</dict></plist>"#,
            true,
        );
        write_bundle(
            "Editor",
            r#"<plist><dict>
<key>CFBundleExecutable</key><string>Editor</string>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeRole</key><string>Editor</string>
</dict></array>
</dict></plist>"#,
            true,
        );
        write_bundle(
            "NoExec",
            r#"<plist><dict>
<key>CFBundleExecutable</key><string>NoExec</string>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeRole</key><string>Viewer</string>
</dict></array>
</dict></plist>"#,
            false,
        );
        let found = macos_video_applications_in(&[apps]);
        assert_eq!(found, vec![viewer]);
    }

    #[test]
    fn mpv_events_handle_match_detach_playlist_end_and_eof() {
        let mut request = request("https://example.invalid/video.mp4");
        request.duration_ms = Some(100_000);
        let mut events = MpvEvents::new(&request);
        let samples = std::cell::RefCell::new(Vec::new());
        let mut on_sample = |sample: ExternalPlaybackSample| samples.borrow_mut().push(sample);
        assert!(!events.accept(
            r#"{"event":"property-change","name":"path","data":"https://example.invalid/video.mp4"}"#,
            0,
            &mut on_sample
        ));
        assert!(!events.accept(
            r#"{"event":"property-change","name":"time-pos","data":12.5}"#,
            1000,
            &mut on_sample
        ));
        assert!(!events.accept(
            r#"{"event":"property-change","name":"pause","data":false}"#,
            1000,
            &mut on_sample
        ));
        events.flush(false, false, 1000, &mut on_sample);
        assert_eq!(samples.borrow().len(), 1);
        assert_eq!(samples.borrow()[0].position_ms, 12_500);
        assert_eq!(samples.borrow()[0].duration_ms, 100_000);
        assert!(samples.borrow()[0].playing);
        assert!(!samples.borrow()[0].ended);
        // A different path detaches and finishes the current monitor.
        let mut detached = MpvEvents::new(&request);
        let mut no_samples = |_: ExternalPlaybackSample| panic!("should not emit before path match");
        assert!(detached.accept(
            r#"{"event":"property-change","name":"path","data":"https://example.invalid/other.mp4"}"#,
            0,
            &mut no_samples
        ));
        let mut ended_samples = Vec::new();
        let mut on_ended = |sample: ExternalPlaybackSample| ended_samples.push(sample);
        let mut eof_events = MpvEvents::new(&request);
        assert!(!eof_events.accept(
            r#"{"event":"property-change","name":"path","data":"https://example.invalid/video.mp4"}"#,
            0,
            &mut on_ended
        ));
        assert!(!eof_events.accept(
            r#"{"event":"property-change","name":"time-pos","data":99}"#,
            1000,
            &mut on_ended
        ));
        assert!(eof_events.accept(
            r#"{"event":"property-change","name":"eof-reached","data":true}"#,
            2000,
            &mut on_ended
        ));
        assert_eq!(ended_samples.len(), 1);
        assert!(ended_samples[0].ended);
        assert_eq!(ended_samples[0].position_ms, 100_000);
        // start-file after matching also finishes the previous file.
        let mut playlist = MpvEvents::new(&request);
        let mut playlist_samples = Vec::new();
        let mut on_playlist = |sample: ExternalPlaybackSample| playlist_samples.push(sample);
        assert!(!playlist.accept(
            r#"{"event":"property-change","name":"path","data":"https://example.invalid/video.mp4"}"#,
            0,
            &mut on_playlist
        ));
        assert!(!playlist.accept(
            r#"{"event":"property-change","name":"time-pos","data":10}"#,
            1000,
            &mut on_playlist
        ));
        assert!(playlist.accept(r#"{"event":"start-file"}"#, 2000, &mut on_playlist));
        assert_eq!(playlist_samples.len(), 1);
        assert!(!playlist_samples[0].ended);
        assert_eq!(playlist_samples[0].position_ms, 10_000);
    }

    #[test]
    fn vlc_events_handle_state_detach_and_playlist_end() {
        let mut request = request("https://example.invalid/video%20one.mp4");
        let mut events = VlcEvents::new(&request);
        assert_eq!(events.source, "https://example.invalid/video one.mp4");
        let samples = std::cell::RefCell::new(Vec::new());
        let mut on_sample = |sample: ExternalPlaybackSample| samples.borrow_mut().push(sample);
        assert!(!events.accept(
            "( new input: https://example.invalid/video one.mp4 )",
            &mut on_sample
        ));
        assert!(events.accept("( state playing )", &mut on_sample));
        assert!(!events.accept("10", &mut on_sample));
        assert!(!events.accept("120", &mut on_sample));
        assert_eq!(samples.borrow().len(), 1);
        assert_eq!(samples.borrow()[0].position_ms, 10_000);
        assert_eq!(samples.borrow()[0].duration_ms, 120_000);
        assert!(samples.borrow()[0].playing);
        // End of playlist within 1 s of the duration marks the final sample ended.
        assert!(!events.accept(
            "( new input: https://example.invalid/video one.mp4 )",
            &mut on_sample
        ));
        assert!(events.accept("( state playing )", &mut on_sample));
        assert!(!events.accept("119", &mut on_sample));
        assert!(!events.accept("120", &mut on_sample));
        events.log("[00000001] main playlist: end of playlist, exiting");
        events.finish(&mut on_sample);
        assert_eq!(samples.borrow().last().unwrap().position_ms, 120_000);
        assert!(samples.borrow().last().unwrap().ended);
        // Opening a different input detaches without emitting more samples.
        let mut detached = VlcEvents::new(&request);
        assert!(!detached.accept("( new input: https://example.invalid/other.mp4 )", &mut on_sample));
        assert!(detached.detached);
        let before = samples.borrow().len();
        assert!(!detached.accept("( state playing )", &mut on_sample));
        assert!(!detached.accept("10", &mut on_sample));
        assert_eq!(samples.borrow().len(), before);
        // Stopped state after a sample also detaches.
        let mut stopped = VlcEvents::new(&request);
        assert!(!stopped.accept(
            "( new input: https://example.invalid/video one.mp4 )",
            &mut on_sample
        ));
        assert!(stopped.accept("( state playing )", &mut on_sample));
        assert!(!stopped.accept("10", &mut on_sample));
        assert!(!stopped.accept("120", &mut on_sample));
        assert!(!stopped.detached);
        assert!(stopped.accept("( state stopped )", &mut on_sample));
        assert!(stopped.detached);
        let _ = request.behavior_hints.take();
    }
    #[test]
    fn filter_local_subtitles_matches_target_languages() {
        let local = vec![
            nuvio_core::streams::StreamSubtitle {
                url: "file:///tmp/pt.srt".into(),
                language: "pt-BR".into(),
                name: Some("Portuguese".into()),
                headers: None,
            },
            nuvio_core::streams::StreamSubtitle {
                url: "file:///tmp/en.srt".into(),
                language: "en".into(),
                name: None,
                headers: None,
            },
        ];
        let targets = nuvio_player::languages::preferred_subtitle_targets("pt-BR", None, &[]);
        let filtered = filter_local_subtitles_by_targets(local, &targets);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].url, "file:///tmp/pt.srt");
        assert_eq!(filtered[0].lang, "pt-BR");
        assert_eq!(filtered[0].name, "Portuguese");
    }
}
