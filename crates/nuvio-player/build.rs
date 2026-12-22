use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = "v1.13.8";
const ARCHIVE: &str = "sherpa-onnx-v1.13.8-win-x64-shared-MT-Release-no-tts-lib.tar.bz2";
const URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MT-Release-no-tts-lib.tar.bz2";
const SHA256: &str = "a1253e665c4f236119c443c8932a8acfca32a546c78c05962d483c9a0eae21b7";
const DLLS: &[&str] = &[
    "sherpa-onnx-c-api.dll",
    "onnxruntime.dll",
    "onnxruntime_providers_shared.dll",
];

fn find_target_dir() -> PathBuf {
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    for ancestor in out.ancestors() {
        if ancestor.file_name().is_some_and(|name| name == "target") {
            return ancestor.to_path_buf();
        }
    }
    out.join("audiosync-runtime")
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = std::io::Read::read(&mut file, &mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn run(command: &mut Command) -> Result<(), String> {
    let status = command.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("command failed with {status}"))
    }
}

fn prepare_windows() -> Result<PathBuf, String> {
    let cache = find_target_dir()
        .join("audiosync")
        .join("sherpa-onnx")
        .join(VERSION)
        .join("win-x64");
    let lib_dir = cache.join("lib");
    let marker = lib_dir.join(".ready");
    if marker.is_file() {
        return Ok(lib_dir);
    }
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let archive = cache.join(ARCHIVE);
    if !archive.is_file() {
        let local = std::env::var_os("NUVIO_SHERPA_LOCAL_ARCHIVE").map(PathBuf::from);
        if let Some(local) = local.filter(|path| path.is_file()) {
            std::fs::copy(&local, &archive).map_err(|e| e.to_string())?;
        } else {
            run(Command::new("curl").args([
                "-L",
                "--fail",
                "--silent",
                "--show-error",
                "-o",
                archive.to_string_lossy().as_ref(),
                URL,
            ]))?;
        }
    }
    let actual = sha256_file(&archive)?;
    if actual != SHA256 {
        let _ = std::fs::remove_file(&archive);
        return Err(format!(
            "sherpa-onnx runtime archive checksum mismatch: expected {SHA256}, got {actual}"
        ));
    }
    let extracted = cache.join("extracted");
    let _ = std::fs::remove_dir_all(&extracted);
    std::fs::create_dir_all(&extracted).map_err(|e| e.to_string())?;
    run(Command::new("tar").args([
        "-xjf",
        archive.to_string_lossy().as_ref(),
        "-C",
        extracted.to_string_lossy().as_ref(),
    ]))?;
    let root = extracted.join("sherpa-onnx-v1.13.8-win-x64-shared-MT-Release-no-tts-lib");
    let source_lib = root.join("lib");
    std::fs::create_dir_all(&lib_dir).map_err(|e| e.to_string())?;
    for dll in DLLS {
        let source = source_lib.join(dll);
        if !source.is_file() {
            return Err(format!("missing {dll} in sherpa-onnx runtime archive"));
        }
        std::fs::copy(&source, lib_dir.join(dll)).map_err(|e| e.to_string())?;
    }
    std::fs::write(&marker, SHA256).map_err(|e| e.to_string())?;
    Ok(lib_dir)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=NUVIO_SHERPA_LOCAL_ARCHIVE");
    let dir = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") if !cfg!(feature = "native-host") => PathBuf::new(),
        Ok("windows") => match prepare_windows() {
            Ok(dir) => dir,
            Err(error) => panic!("failed to prepare sherpa-onnx runtime: {error}"),
        },
        // Optional Linux assets are resolved at runtime. Do not fetch a binary at build
        // time or override the process environment when run through cargo run/test.
        Ok("linux") => return,
        _ => {
            println!("cargo:warning=sherpa-onnx runtime assets for this OS are not wired yet");
            PathBuf::new()
        }
    };
    println!("cargo:rustc-env=NUVIO_SHERPA_RUNTIME_DIR={}", dir.display());
}
