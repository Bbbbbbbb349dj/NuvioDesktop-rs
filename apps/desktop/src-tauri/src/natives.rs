//! Runtime discovery of native libraries and player UI assets.
//!
//! Order (first hit wins): explicit environment override, the executable's folder and its
//! `binaries/` sub-folder, the bundle resource folder, then — in debug builds only — the dev
//! staging folder (`tools/dev-stage-natives.py`) and a sibling NuvioDesktop checkout, which is
//! only ever read (libraries are loaded in place, never copied or modified at runtime).

use std::path::{Path, PathBuf};

use nuvio_player::mpv_ffi;

/// Environment variable overriding the P2P engine location.
pub const ENGINE_PATH_ENV: &str = "NUVIO_ENGINE_PATH";
/// Environment variable overriding the Usenet engine executable (upstream: `nuvio.usenet.engine`).
pub const USENET_ENGINE_ENV: &str = "NUVIO_USENET_ENGINE";
/// Environment variable pointing at a NuvioDesktop checkout (dev fallback, read-only).
pub const DESKTOP_REPO_ENV: &str = "NUVIO_DESKTOP_REPO";

/// Where a native file was found.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocatedFile {
    pub path: String,
    pub source: &'static str,
}

#[derive(Debug, Clone)]
pub struct NativeLocator {
    search_dirs: Vec<(PathBuf, &'static str)>,
    desktop_native_dir: Option<PathBuf>,
    pub player_ui_dir: Option<PathBuf>,
    pub fonts_dir: Option<PathBuf>,
}

fn platform_dir() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn engine_file_name() -> &'static str {
    if cfg!(windows) {
        "nuvio_engine.dll"
    } else if cfg!(target_os = "macos") {
        "libnuvio_engine.dylib"
    } else {
        "libnuvio_engine.so"
    }
}

fn dev_app_dir() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        // apps/desktop/src-tauri -> apps/desktop
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(Path::to_path_buf)
    } else {
        None
    }
}

fn dev_desktop_native_dir() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let repo = std::env::var_os(DESKTOP_REPO_ENV)
        .map(PathBuf::from)
        .or_else(|| {
            // apps/desktop/src-tauri -> <repos>/NuvioDesktop
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(4)
                .map(|repos| repos.join("NuvioDesktop"))
        })?;
    let dir = repo
        .join("composeApp")
        .join("src")
        .join("desktopMain")
        .join("native")
        .join(platform_dir());
    dir.is_dir().then_some(dir)
}

impl NativeLocator {
    pub fn discover(resource_dir: Option<PathBuf>) -> Self {
        let mut search_dirs = Vec::new();
        // A packaged install prefers the bundled resource directory over copies next to
        // the executable or staged in a dev checkout.
        if let Some(resources) = resource_dir.as_ref() {
            search_dirs.push((resources.join("binaries"), "bundle"));
            search_dirs.push((resources.clone(), "bundle"));
        }
        if let Some(exe_dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
        {
            search_dirs.push((exe_dir.join("binaries"), "app"));
            search_dirs.push((exe_dir, "app"));
        }
        if let Some(app_dir) = dev_app_dir() {
            search_dirs.push((app_dir.join("src-tauri").join("binaries"), "dev-staged"));
        }

        // Debug builds serve the source tree first so a re-sync of the
        // mirrored player UI is picked up without rebuilding; release builds
        // only use the bundled resources.
        let player_ui_dir = dev_app_dir()
            .map(|dir| dir.join("player-ui"))
            .filter(|dir| dir.join("controls.html").is_file())
            .or_else(|| resource_dir.as_ref().map(|dir| dir.join("player-ui")))
            .filter(|dir| dir.join("controls.html").is_file());
        let fonts_dir = dev_app_dir()
            .map(|dir| dir.join("ui").join("public").join("fonts"))
            .filter(|dir| dir.is_dir())
            .or_else(|| resource_dir.as_ref().map(|dir| dir.join("player-ui-fonts")))
            .filter(|dir| dir.is_dir());

        Self {
            search_dirs,
            desktop_native_dir: dev_desktop_native_dir(),
            player_ui_dir,
            fonts_dir,
        }
    }

    fn libmpv_dirs(&self) -> Vec<(PathBuf, &'static str)> {
        let mut dirs = self.search_dirs.clone();
        if let Some(desktop) = &self.desktop_native_dir {
            dirs.push((desktop.join("runtime"), "NuvioDesktop (read-only)"));
            dirs.push((desktop.clone(), "NuvioDesktop (read-only)"));
        }
        dirs
    }

    /// Ordered libmpv candidates for [`mpv_ffi::load_global`].
    pub fn libmpv_candidates(&self) -> Vec<PathBuf> {
        let override_path = mpv_ffi::libmpv_path_override();
        let dirs: Vec<PathBuf> = self.libmpv_dirs().into_iter().map(|(dir, _)| dir).collect();
        mpv_ffi::library_candidates(override_path.as_deref(), &dirs)
    }

    pub fn locate_libmpv(&self) -> Option<LocatedFile> {
        if let Some(path) = mpv_ffi::libmpv_path_override()
            && path.is_file()
        {
            return Some(LocatedFile {
                path: path.display().to_string(),
                source: "NUVIO_LIBMPV_PATH",
            });
        }
        self.libmpv_dirs().into_iter().find_map(|(dir, source)| {
            mpv_ffi::library_file_names()
                .iter()
                .map(|name| dir.join(name))
                .find(|path| path.is_file())
                .map(|path| LocatedFile {
                    path: path.display().to_string(),
                    source,
                })
        })
    }

    /// The P2P engine library: `NUVIO_ENGINE_PATH` (debug builds only, RSEC-03), then the bundled
    /// and app folders. An explicitly configured Linux engine must not silently fall back to
    /// another binary.
    pub fn locate_engine(&self) -> Option<LocatedFile> {
        if let Some(path) = mpv_ffi::path_override(mpv_ffi::READS_PATH_OVERRIDES, ENGINE_PATH_ENV) {
            if cfg!(target_os = "linux")
                && (!path.is_absolute() || path.to_str().is_none() || !path.is_file())
            {
                return None;
            }
            if path.is_file() {
                return Some(LocatedFile {
                    path: path.display().to_string(),
                    source: ENGINE_PATH_ENV,
                });
            }
        }
        let mut dirs = self.search_dirs.clone();
        if let Some(desktop) = &self.desktop_native_dir {
            dirs.push((desktop.join("engine"), "NuvioDesktop (read-only)"));
            dirs.push((desktop.clone(), "NuvioDesktop (read-only)"));
        }
        dirs.into_iter().find_map(|(dir, source)| {
            let path = dir.join(engine_file_name());
            // The engine API consumes a UTF-8 path. Never substitute U+FFFD
            // and then accidentally execute a different shared library.
            if cfg!(target_os = "linux") && path.to_str().is_none() {
                return None;
            }
            path.is_file().then(|| LocatedFile {
                path: path.display().to_string(),
                source,
            })
        })
    }

    /// `DesktopUsenetEngineBinary`: the Usenet engine executable to start, or `None` when this build
    /// has none. `NUVIO_USENET_ENGINE` (upstream's `-Dnuvio.usenet.engine=/path`, debug builds only
    /// as the other native paths, RSEC-03 / RUS-03) runs an engine built from source instead;
    /// otherwise the bundled copy (`binaries/`), a copy next to the app, and in debug builds the one
    /// this build downloaded (`NUVIO_USENET_ENGINE_BUILD_PATH`).
    pub fn usenet_engine(&self) -> Option<PathBuf> {
        let override_path = mpv_ffi::path_override(mpv_ffi::READS_PATH_OVERRIDES, USENET_ENGINE_ENV);
        nuvio_engines::usenet::engine_host::resolve_engine_binary(
            override_path.as_deref(),
            &self.usenet_engine_candidates(),
        )
    }

    fn usenet_engine_candidates(&self) -> Vec<PathBuf> {
        let name = nuvio_engines::usenet::engine_host::engine_file_name();
        let mut candidates: Vec<PathBuf> = self.search_dirs.iter().map(|(dir, _)| dir.join(name)).collect();
        // Only debug builds know the build machine's download, so a release exe never embeds it.
        #[cfg(debug_assertions)]
        if let Some(built) = option_env!("NUVIO_USENET_ENGINE_BUILD_PATH").filter(|built| !built.is_empty()) {
            candidates.push(PathBuf::from(built));
        }
        candidates
    }

    /// The NuvioDesktop commit the player UI was mirrored from.
    pub fn player_ui_upstream_sha(&self) -> Option<String> {
        let dir = self.player_ui_dir.as_ref()?;
        std::fs::read_to_string(dir.join(".upstream-sha"))
            .ok()
            .map(|sha| sha.trim().to_string())
            .filter(|sha| !sha.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_resource_directory_precedes_app_and_dev_locations() {
        let resources = PathBuf::from("/tmp/nuvio-bundle-resources");
        let locator = NativeLocator::discover(Some(resources.clone()));
        assert_eq!(locator.search_dirs[0], (resources.join("binaries"), "bundle"));
        assert_eq!(locator.search_dirs[1], (resources, "bundle"));
    }

    #[test]
    fn the_bundled_usenet_engine_comes_first_and_the_build_download_last() {
        let resources = PathBuf::from("/tmp/nuvio-bundle-resources");
        let locator = NativeLocator::discover(Some(resources.clone()));
        let candidates = locator.usenet_engine_candidates();
        let name = nuvio_engines::usenet::engine_host::engine_file_name();
        assert_eq!(candidates[0], resources.join("binaries").join(name));
        #[cfg(debug_assertions)]
        if let Some(built) = option_env!("NUVIO_USENET_ENGINE_BUILD_PATH").filter(|built| !built.is_empty()) {
            assert_eq!(candidates.last(), Some(&PathBuf::from(built)));
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(
            candidates.len(),
            locator.search_dirs.len(),
            "release builds add no build path"
        );
    }
}
