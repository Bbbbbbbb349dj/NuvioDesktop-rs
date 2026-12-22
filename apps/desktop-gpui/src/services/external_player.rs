//! An explicit local-file handoff only. The caller cannot supply an argv vector, an arbitrary
//! executable, a remote/add-on URL, a protected source, an internal relay, or authorization
//! headers. Detection deliberately trusts fixed installed application locations, not PATH or
//! user/provider-controlled command templates.
use super::{Data, Result, err};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// Do not write Tauri's broader desktop_external_player_enabled: it can route catalog URLs to
// other processes automatically. Opting into this local-only picker must not opt anybody into that.
pub(crate) const ENABLED_KEY: &str = "gpui_external_local_enabled";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Mpv,
    Vlc,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mpv => "mpv",
            Self::Vlc => "VLC",
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Mpv => "open-local-mpv",
            Self::Vlc => "open-local-vlc",
        }
    }
    fn paths(self) -> Vec<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            ["ProgramFiles", "ProgramFiles(x86)"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| {
                    p.join(match self {
                        Self::Mpv => r"mpv\mpv.exe",
                        Self::Vlc => r"VideoLAN\VLC\vlc.exe",
                    })
                })
                .collect()
        }
        #[cfg(target_os = "macos")]
        {
            match self {
                Self::Mpv => [
                    "/Applications/mpv.app/Contents/MacOS/mpv",
                    "/opt/homebrew/bin/mpv",
                    "/usr/local/bin/mpv",
                ]
                .into_iter()
                .map(PathBuf::from)
                .collect(),
                Self::Vlc => vec![PathBuf::from("/Applications/VLC.app/Contents/MacOS/VLC")],
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            ["/usr/bin", "/usr/local/bin"]
                .into_iter()
                .map(|root| {
                    Path::new(root).join(match self {
                        Self::Mpv => "mpv",
                        Self::Vlc => "vlc",
                    })
                })
                .collect()
        }
    }

    fn program(self) -> Option<PathBuf> {
        self.paths()
            .into_iter()
            .filter_map(|p| p.canonicalize().ok())
            .find(|p| installed_executable(p))
    }
}

#[cfg(target_os = "windows")]
fn is_local_absolute(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    p.is_absolute()
        && matches!(p.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
}

#[cfg(not(target_os = "windows"))]
fn is_local_absolute(p: &Path) -> bool {
    p.is_absolute()
}

fn installed_executable(p: &Path) -> bool {
    if !is_local_absolute(p) {
        return false;
    }
    let Ok(meta) = p.metadata() else { return false };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Never start a world-writable/system-path replacement.
        let mode = meta.permissions().mode();
        mode & 0o111 != 0 && mode & 0o002 == 0
    }
    #[cfg(target_os = "windows")]
    {
        p.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        false
    }
}

pub(crate) fn available() -> Vec<Kind> {
    [Kind::Mpv, Kind::Vlc]
        .into_iter()
        .filter(|kind| kind.program().is_some())
        .collect()
}

fn local_media(path: &Path) -> Result<PathBuf> {
    if !is_local_absolute(path) {
        return Err("Choose a local video file.".into());
    }
    let path = path
        .canonicalize()
        .map_err(|_| "Couldn't open the selected local file.")?;
    // A symlink can resolve to a UNC network path on Windows. Do not pass it on.
    if !is_local_absolute(&path) || !path.is_file() {
        return Err("Choose a regular local video file.".into());
    }
    const EXT: &[&str] = &[
        "mkv", "mp4", "m4v", "mov", "webm", "avi", "mpg", "mpeg", "ts", "m2ts", "flv", "wmv", "ogv",
    ];
    let valid = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|suffix| EXT.iter().any(|e| suffix.eq_ignore_ascii_case(e)));
    if !valid {
        return Err("Choose a video file, not a playlist or shortcut.".into());
    }
    Ok(path)
}

fn direct_process(kind: Kind, program: &Path, chosen: &Path) -> Result<Command> {
    if !installed_executable(program) {
        return Err("The selected player is not installed.".into());
    }
    let media = local_media(chosen)?;
    let mut command = Command::new(program);
    // libmpv recognizes --; VLC receives a canonical absolute file path, which cannot begin
    // with an option or be interpreted as a literal network URL.
    if matches!(kind, Kind::Mpv) {
        command.arg("--");
    }
    command
        .arg(media)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    // Desktop integration only. Never inherit provider/auth variables or library injection
    // controls from the application's process environment.
    for key in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XAUTHORITY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
        "HOME",
        "LANG",
        "LANGUAGE",
        "LC_ALL",
        "LC_CTYPE",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "SYSTEMROOT",
        "WINDIR",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    Ok(command)
}

impl Data {
    pub(crate) fn external_players_enabled(&self) -> Result<bool> {
        self.db
            .get_setting(&nuvio_storage::profile_setting_key(ENABLED_KEY, self.profile))
            .map_err(err)
            .map(|v| v.is_some_and(|s| s.trim().eq_ignore_ascii_case("true")))
    }

    pub(crate) fn launch_external_local(&self, kind: Kind, chosen: &Path) -> Result<()> {
        // Recheck the current scoped database immediately before spawning; a stale chooser
        // cannot launch anything after profile revocation or disabling the preference.
        if !self.external_players_enabled()? {
            return Err("Enable external playback for this profile first.".into());
        }
        let program = kind.program().ok_or("The selected player is not installed.")?;
        let mut child = direct_process(kind, &program, chosen)?
            .spawn()
            .map_err(|_| "Couldn't start the installed player.")?;
        // Never block GPUI and do not leave a zombie once the independently owned player exits.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_is_profile_scoped_and_a_revoked_picker_cannot_launch() {
        use super::super::settings::PlaybackSetting;
        use std::sync::Arc;
        let root = nuvio_storage::Database::open_in_memory().unwrap();
        let a = Data::new(Arc::new(root.session_handle()), 1, 1).unwrap();
        let b = Data::new(Arc::new(root.session_handle()), 2, 2).unwrap();
        let fallback = nuvio_storage::profile_setting_key("desktop_external_player_enabled", 2);
        root.set_setting(&fallback, "true").unwrap();
        assert!(!b.external_players_enabled().unwrap());
        assert!(!a.external_players_enabled().unwrap());
        assert!(
            a.launch_external_local(Kind::Mpv, Path::new("not-a-local-video"))
                .is_err()
        );
        assert!(
            a.set_native_playback(PlaybackSetting::ExternalLocal(true))
                .unwrap()
                .external_local_enabled
        );
        assert!(a.external_players_enabled().unwrap());
        assert!(!b.external_players_enabled().unwrap());
        assert_eq!(
            root.get_setting(&nuvio_storage::profile_setting_key(
                "desktop_external_player_enabled",
                1
            ))
            .unwrap(),
            None
        );
        assert_eq!(root.get_setting(&fallback).unwrap().as_deref(), Some("true"));
        root.replace_session("different-fixture-session", true).unwrap();
        assert!(a.external_players_enabled().is_err());
        assert!(
            a.launch_external_local(Kind::Mpv, Path::new("not-a-local-video"))
                .is_err()
        );
    }

    #[test]
    fn rejects_urls_playlists_and_directories_without_spawning() {
        let d = tempfile::tempdir().unwrap();
        let playlist = d.path().join("unauthorized.m3u8");
        std::fs::write(&playlist, b"#EXTM3U").unwrap();
        assert!(local_media(Path::new("https://example.invalid/signed.mp4?token=private")).is_err());
        assert!(local_media(&playlist).is_err());
        assert!(local_media(d.path()).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn only_a_literal_canonical_file_arg_reaches_the_isolated_test_executable() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let program = d.path().join("fixture-mpv");
        let media = d.path().join("name with spaces;$(touch NOT-RUN).mkv");
        let result = d.path().join("args");
        std::fs::write(
            &program,
            b"#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" \"$2\" > args\n",
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(&media, b"synthetic file").unwrap();
        let mut launch = direct_process(Kind::Mpv, &program, &media).unwrap();
        assert!(
            launch
                .get_envs()
                .all(|(key, _)| !key.to_string_lossy().contains("TOKEN"))
        );
        assert!(launch.status().unwrap().success());
        let recorded = std::fs::read_to_string(result).unwrap();
        assert_eq!(
            recorded,
            format!("2\n--\n{}\n", media.canonicalize().unwrap().display())
        );
        assert!(!d.path().join("NOT-RUN").exists());
    }
}
