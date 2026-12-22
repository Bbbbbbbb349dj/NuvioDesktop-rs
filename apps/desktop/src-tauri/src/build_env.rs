//! Runtime overrides for the service endpoints and client credentials of this build (SEC-03,
//! deliberate deviation).
//!
//! Upstream bakes these values in at build time only (`build.gradle.kts:551-554`). The port
//! compiles them in with `option_env!`; in debug builds `main` also loads `.env.local` into the
//! process environment, and [`runtime_override`] lets that environment win. Release builds
//! ignore the environment, so a stray variable cannot send the Nuvio password, the Trakt secret
//! or user tokens to another host. The native library paths (`NUVIO_LIBMPV_PATH`,
//! `NUVIO_ENGINE_PATH`, the Linux `NUVIO_SHERPA_RUNTIME_DIR` and the Usenet engine's
//! `NUVIO_USENET_ENGINE`) follow the same rule through `nuvio_player::mpv_ffi::path_override`
//! (fix reviews RSEC-03, RUS-03).

/// Whether this build reads overrides from the process environment: debug builds only.
const READS_ENVIRONMENT: bool = cfg!(debug_assertions);

/// The process environment value of `name` in debug builds; always `None` in release builds.
pub(crate) fn runtime_override(name: &str) -> Option<String> {
    read_override(READS_ENVIRONMENT, name)
}

fn read_override(reads_environment: bool, name: &str) -> Option<String> {
    if !reads_environment {
        return None;
    }
    std::env::var(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The release branch of the gate returns nothing for a variable that is set (`PATH` is set
    /// in every test run), the debug branch returns it; and this build uses the branch of its
    /// profile. Run with `CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false` to check the release build.
    #[test]
    fn release_builds_ignore_the_environment() {
        let path = std::env::var("PATH").expect("PATH is set");
        assert_eq!(read_override(false, "PATH"), None);
        assert_eq!(read_override(true, "PATH"), Some(path.clone()));
        assert_eq!(read_override(true, "NUVIO_RS_TEST_UNSET_OVERRIDE"), None);
        assert_eq!(
            nuvio_player::mpv_ffi::path_override(false, "PATH"),
            None,
            "native library paths follow the same gate (RSEC-03)"
        );
        let player_reads_path =
            nuvio_player::mpv_ffi::path_override(nuvio_player::mpv_ffi::READS_PATH_OVERRIDES, "PATH");
        if cfg!(debug_assertions) {
            assert_eq!(runtime_override("PATH"), Some(path.clone()));
            assert_eq!(player_reads_path, Some(std::path::PathBuf::from(path)));
        } else {
            assert_eq!(runtime_override("PATH"), None);
            assert_eq!(player_reads_path, None);
            assert_eq!(nuvio_player::mpv_ffi::libmpv_path_override(), None);
        }
    }

    /// Every runtime read of a service endpoint, a client credential or a native library path goes
    /// through the debug-only gate: no source line of the app or the player crate reads one of
    /// these variables with `std::env::var`/`var_os` directly (fix review RSEC-03).
    #[test]
    fn no_guarded_variable_is_read_outside_the_gate() {
        const GUARDED: &[&str] = &[
            "SUPABASE_URL",
            "SUPABASE_ANON_KEY",
            "SUPABASE_FALLBACK_URL",
            "TRAKT_CLIENT_ID",
            "TRAKT_CLIENT_SECRET",
            "TRAKT_API_BASE",
            "TMDB_API_KEY",
            "SIMKL_CLIENT_ID",
            "MDBLIST_CLIENT_ID",
            "INTRODB_API_URL",
            "INTRODB_BASE_URL",
            "IMDB_RATINGS_API_BASE_URL",
            "IMDB_RATINGS_BASE_URL",
            "PARENTAL_GUIDE_API_BASE",
            "NUVIO_LIBMPV_PATH",
            "NUVIO_ENGINE_PATH",
            "NUVIO_SHERPA_RUNTIME_DIR",
            "NUVIO_USENET_ENGINE",
            "USENET_ENGINE_ENV",
            "LIBMPV_PATH_ENV",
            "ENGINE_PATH_ENV",
            "RUNTIME_DIR_ENV",
        ];
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let roots = [
            manifest.join("src"),
            manifest.join("../../../crates/nuvio-player/src"),
        ];
        let mut offenders = Vec::new();
        let mut scanned = 0;
        let mut pending: Vec<std::path::PathBuf> = roots.to_vec();
        while let Some(path) = pending.pop() {
            if path.is_dir() {
                pending.extend(
                    std::fs::read_dir(&path)
                        .unwrap()
                        .map(|entry| entry.unwrap().path()),
                );
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            scanned += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            // Join `std::env::var(` with its argument when rustfmt split them over two lines.
            let joined = text.replace("(\n", "(");
            for line in joined.lines() {
                let reads_env = line.contains("env::var(") || line.contains("env::var_os(");
                if reads_env
                    && !line.contains("option_env!")
                    && GUARDED.iter().any(|name| line.contains(name))
                {
                    offenders.push(format!("{}: {}", path.display(), line.trim()));
                }
            }
        }
        assert!(scanned > 50, "scanned only {scanned} files");
        assert!(offenders.is_empty(), "direct env reads: {offenders:#?}");
    }
}
