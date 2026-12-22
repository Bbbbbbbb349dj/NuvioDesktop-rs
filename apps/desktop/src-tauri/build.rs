fn main() {
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let bundle_build = std::env::var("PROFILE").as_deref() == Ok("release")
        || std::env::var_os("NUVIO_REQUIRE_WINDOWS_BUNDLE_NATIVES").is_some();
    // Before `tauri_build`, which refuses a bundle resource that does not exist yet: the Windows
    // release bundle and every Linux build name the downloaded engine (RUS-02).
    prepare_usenet_engine(bundle_build);
    check_baked_service_keys();
    record_build_commit();
    tauri_build::build();

    // Windows release/bundle builds must ship the pinned native runtime DLLs. Debug
    // checks/tests stay runnable while natives are still being staged.
    if target_windows && bundle_build {
        verify_windows_bundle_natives();
    }
}

/// The commit this build was made from, for the first line of the log (`logging::init`), so a
/// tester's log names its build: `NUVIO_BUILD_COMMIT` when the builder sets it (a source tarball
/// has no Git data), else Git's short id of `HEAD`, else nothing. Rebuilt when `HEAD` moves.
fn record_build_commit() {
    println!("cargo:rerun-if-env-changed=NUVIO_BUILD_COMMIT");
    let git = |args: &[&str]| -> Option<String> {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|text| !text.is_empty())
    };
    let commit = std::env::var("NUVIO_BUILD_COMMIT")
        .ok()
        .filter(|commit| !commit.trim().is_empty())
        .or_else(|| git(&["rev-parse", "--short=8", "HEAD"]))
        .unwrap_or_default();
    // A worktree keeps `HEAD` in its own Git folder and the branch refs in the shared one. Only
    // files that exist are watched: a missing one would rerun this script on every build.
    let watch = |path: Option<String>| {
        if let Some(path) = path.filter(|path| std::path::Path::new(path).is_file()) {
            println!("cargo:rerun-if-changed={path}");
        }
    };
    let git_path = |name: &str| git(&["rev-parse", "--path-format=absolute", "--git-path", name]);
    watch(git_path("HEAD"));
    watch(git(&["symbolic-ref", "-q", "HEAD"]).and_then(|reference| git_path(&reference)));
    watch(git_path("packed-refs"));
    let commit: String = commit
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '.'))
        .take(40)
        .collect();
    println!("cargo:rustc-env=NUVIO_BUILD_COMMIT={commit}");
}

/// The service endpoints and client credentials compiled in with `option_env!` (`build_env.rs`).
const BAKED_SERVICE_KEYS: [&str; 13] = [
    "SUPABASE_URL",
    "SUPABASE_ANON_KEY",
    "SUPABASE_FALLBACK_URL",
    "TRAKT_CLIENT_ID",
    "TRAKT_CLIENT_SECRET",
    "TMDB_API_KEY",
    "SIMKL_CLIENT_ID",
    "MDBLIST_CLIENT_ID",
    "INTRODB_API_URL",
    "INTRODB_BASE_URL",
    "IMDB_RATINGS_API_BASE_URL",
    "IMDB_RATINGS_BASE_URL",
    "PREMIUMIZE_CLIENT_ID",
];

/// Refuse to bake a value with surrounding whitespace or a control character. Sourcing a CRLF
/// `.env.local` in a shell leaves a carriage return at the end of every value; the anon key then
/// makes an invalid HTTP header and every account request fails with "Invalid account
/// configuration" (LXV-13). Only the variable name is reported, never the value.
fn check_baked_service_keys() {
    for name in BAKED_SERVICE_KEYS {
        println!("cargo:rerun-if-env-changed={name}");
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        if value.trim() != value || value.chars().any(char::is_control) {
            panic!(
                "{name} has surrounding whitespace or a control character (a CRLF env file \
                 sourced in a shell?); load it with tools/linux-build-deb.sh or strip it"
            );
        }
    }
}

/// `downloadUsenetEngine` of upstream's `composeApp/build.gradle.kts`: built-in Usenet starts the
/// engine executable that NuvioMedia/nuvio-usenet-engine built, tested and published for its
/// source. It is downloaded during a build and verified against the pinned checksum before it is
/// used or packaged. The path reaches the app as `NUVIO_USENET_ENGINE_BUILD_PATH` (empty when this
/// target has no engine or, outside a bundle build, the download failed). Linux builds always need
/// it: `tauri.linux.conf.json` bundles it in the `.deb`, and Tauri checks that resource in every
/// build (`NUVIO_USENET_ENGINE_LOCAL` supplies a copy offline).
fn prepare_usenet_engine(bundle_build: bool) {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pin_path = manifest_dir.join("../../../tools/usenet-engine-pin.json");
    println!("cargo:rerun-if-changed={}", pin_path.display());
    println!("cargo:rerun-if-env-changed=NUVIO_USENET_ENGINE_LOCAL");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    // The engine exists for Windows and Linux on x64 and for both macOS architectures; other
    // builds go without it.
    let target = match (os.as_str(), arch.as_str()) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        _ => None,
    };
    let path = target.map(|target| download_usenet_engine(&pin_path, target, os == "windows"));
    let path = match path {
        None => String::new(),
        Some(Ok(path)) => {
            println!("cargo:rerun-if-changed={}", path.display());
            path.to_string_lossy().into_owned()
        }
        Some(Err(error)) if bundle_build => panic!("Usenet engine: {error}"),
        Some(Err(error)) if os == "linux" => panic!(
            "Usenet engine: {error}. Linux builds bundle it (tauri.linux.conf.json); \
             set NUVIO_USENET_ENGINE_LOCAL to a downloaded copy to build offline"
        ),
        Some(Err(error)) => {
            println!("cargo:warning=Usenet engine unavailable in this build: {error}");
            String::new()
        }
    };
    println!("cargo:rustc-env=NUVIO_USENET_ENGINE_BUILD_PATH={path}");
}

fn download_usenet_engine(
    pin_path: &std::path::Path,
    target: &str,
    windows: bool,
) -> Result<std::path::PathBuf, String> {
    use sha2::{Digest, Sha256};

    let pin: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(pin_path)
            .map_err(|error| format!("missing {}: {error}", pin_path.display()))?,
    )
    .map_err(|error| format!("invalid {}: {error}", pin_path.display()))?;
    let release = pin["release"].as_str().ok_or("pin release missing")?;
    let base = pin["downloadBaseUrl"]
        .as_str()
        .ok_or("pin downloadBaseUrl missing")?;
    let expected = pin["sha256"][target].as_str().ok_or("pin sha256 missing")?;
    let file_name = if windows {
        "nuvio-usenet.exe"
    } else {
        "nuvio-usenet"
    };
    let asset = format!("nuvio-usenet-{target}{}", if windows { ".exe" } else { "" });
    let dir = cargo_target_dir()
        .join("usenet-engine")
        .join(release)
        .join(target);
    let binary = dir.join(file_name);
    let sha256 = |path: &std::path::Path| -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        Ok(format!("{:x}", Sha256::digest(&bytes)))
    };
    if binary.is_file() && sha256(&binary)? == expected {
        return Ok(binary);
    }
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let partial = dir.join(format!("{file_name}.part"));
    let result = (|| {
        match std::env::var_os("NUVIO_USENET_ENGINE_LOCAL").map(std::path::PathBuf::from) {
            // A copy fetched earlier (offline builds); it is verified like a download.
            Some(local) if local.is_file() => {
                std::fs::copy(&local, &partial).map_err(|error| error.to_string())?;
            }
            _ => {
                let url = format!("{base}/{asset}");
                let status = std::process::Command::new("curl")
                    .args([
                        "-L",
                        "--fail",
                        "--silent",
                        "--show-error",
                        "--connect-timeout",
                        "30",
                        "-o",
                    ])
                    .arg(&partial)
                    .arg(&url)
                    .status()
                    .map_err(|error| format!("curl: {error}"))?;
                if !status.success() {
                    return Err(format!("download of {url} failed with {status}"));
                }
            }
        }
        let actual = sha256(&partial)?;
        if actual != expected {
            return Err(format!(
                "checksum mismatch for {asset}: expected {expected}, got {actual}"
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
                .map_err(|error| error.to_string())?;
        }
        std::fs::rename(&partial, &binary).map_err(|error| error.to_string())
    })();
    let _ = std::fs::remove_file(&partial);
    result.map(|()| binary)
}

/// The workspace's `target` directory, as the AudioSync runtime of `nuvio-player` finds it.
fn cargo_target_dir() -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    out.ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "target"))
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| out.join("usenet-engine"))
}

fn verify_windows_bundle_natives() {
    use sha2::{Digest, Sha256};

    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tools_dir = manifest_dir.join("../../../tools");
    let binaries = manifest_dir.join("binaries");

    let libmpv_pin: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tools_dir.join("nuvio-libmpv-pin.json"))
            .expect("missing tools/nuvio-libmpv-pin.json"),
    )
    .expect("invalid tools/nuvio-libmpv-pin.json");
    let engine_pin: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(tools_dir.join("nuvio-engine-pin.json"))
            .expect("missing tools/nuvio-engine-pin.json"),
    )
    .expect("invalid tools/nuvio-engine-pin.json");

    let checks = [
        (
            "libmpv-2.dll",
            libmpv_pin["files"]["windows"]["sha256"]
                .as_str()
                .expect("windows libmpv pin sha256 missing"),
            libmpv_pin["files"]["windows"]["size"]
                .as_u64()
                .expect("windows libmpv pin size missing"),
        ),
        (
            "nuvio_engine.dll",
            engine_pin["files"]["windows"]["sha256"]
                .as_str()
                .expect("windows engine pin sha256 missing"),
            engine_pin["files"]["windows"]["size"]
                .as_u64()
                .expect("windows engine pin size missing"),
        ),
    ];

    for (name, expected_sha, expected_size) in checks {
        let path = binaries.join(name);
        if !path.is_file() {
            panic!(
                "Windows bundle requires {name} at {} (pinned sha256 {expected_sha}); run `python tools/dev-stage-natives.py` before building the installer",
                path.display()
            );
        }
        let data =
            std::fs::read(&path).unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        if data.len() as u64 != expected_size {
            panic!(
                "Windows bundle native {name} size mismatch: got {} bytes, expected {expected_size} ({})",
                data.len(),
                path.display()
            );
        }
        let digest = format!("{:x}", Sha256::digest(&data));
        if digest != expected_sha {
            panic!(
                "Windows bundle native {name} SHA-256 mismatch: got {digest}, expected {expected_sha} ({})",
                path.display()
            );
        }
    }
}
