//! Exercises the real libmpv through `mpv_ffi` + `MpvSession` with `vo=null`/`ao=null`.
//!
//! The library is looked up via `NUVIO_LIBMPV_PATH`, the dev staging folder
//! (`apps/desktop/src-tauri/binaries/`) or a sibling NuvioDesktop checkout (loaded read-only).
//! On Linux the system loader can also resolve libmpv.so.2. If not installed, skip with a message.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use nuvio_core::{PlayerEvent, PlayerInitConfig, ResizeMode};
use nuvio_player::mpv_ffi::{self, LIBMPV_PATH_ENV, MpvEvent};
use nuvio_player::mpv_session::{MpvOptionsProfile, MpvSession};

fn search_dirs() -> Vec<PathBuf> {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs = vec![workspace.join("apps/desktop/src-tauri/binaries")];
    let desktop = std::env::var_os("NUVIO_DESKTOP_REPO")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.join("../NuvioDesktop"));
    let platform = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    dirs.push(
        desktop
            .join("composeApp/src/desktopMain/native")
            .join(platform)
            .join("runtime"),
    );
    dirs
}

fn load_api() -> Option<&'static mpv_ffi::MpvApi> {
    let override_path = std::env::var_os(LIBMPV_PATH_ENV).map(PathBuf::from);
    let candidates = mpv_ffi::library_candidates(override_path.as_deref(), &search_dirs());
    #[cfg(target_os = "linux")]
    if mpv_ffi::find_library(&candidates).is_none() {
        return match mpv_ffi::load_global(&candidates) {
            Ok(api) => Some(api),
            Err(nuvio_core::PlayerError::LibraryLoad(_)) if override_path.is_none() => None,
            Err(error) => panic!("libmpv could not be loaded: {error}"),
        };
    }
    let existing = mpv_ffi::find_library(&candidates)?;
    match mpv_ffi::load_global(&[existing]) {
        Ok(api) => Some(api),
        Err(error) => panic!("libmpv was found but failed to load: {error}"),
    }
}

/// Writes a 3-second 8 kHz mono 16-bit PCM WAV of silence plus a one-cue SRT file.
fn write_fixtures() -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("nuvio-rs-libmpv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sample_rate: u32 = 8_000;
    let samples = sample_rate * 3;
    let data_len = samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);
    let wav_path = dir.join("silence.wav");
    std::fs::write(&wav_path, wav).unwrap();
    let srt_path = dir.join("cue.srt");
    std::fs::write(
        &srt_path,
        "1
00:00:00,500 --> 00:00:02,000
Hello from NuvioDesktop-rs
",
    )
    .unwrap();
    (wav_path, srt_path)
}

fn wait_for(session: &MpvSession, timeout: Duration, mut predicate: impl FnMut(&MpvEvent) -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match session.wait_event(0.1) {
            Some(event) => {
                let _ = session.handle_event(&event);
                if predicate(&event) {
                    return true;
                }
            }
            None => return false,
        }
    }
    false
}

#[test]
fn headless_session_loads_plays_and_tears_down() {
    let Some(api) = load_api() else {
        eprintln!("SKIPPED: libmpv not found (set {LIBMPV_PATH_ENV} or run tools/dev-stage-natives.py)");
        return;
    };
    let (major, minor) = api.client_api_version();
    assert!(major >= 2, "libmpv client API 2.x expected, got {major}.{minor}");

    let (wav_path, srt_path) = write_fixtures();
    let cfg = PlayerInitConfig {
        source_url: wav_path.to_string_lossy().into_owned(),
        controls_page_url: "http://127.0.0.1:1/controls.html".into(),
        play_when_ready: false,
        initial_position_ms: 1_000,
        ..PlayerInitConfig::default()
    };
    let profile = MpvOptionsProfile {
        extra_options: vec![
            ("vo".into(), "null".into()),
            ("ao".into(), "null".into()),
            ("hwdec".into(), "no".into()),
        ],
        ..MpvOptionsProfile::default()
    };
    let session = MpvSession::start(api, None, &cfg, &profile).expect("mpv session starts");
    assert!(
        wait_for(&session, Duration::from_secs(10), |event| matches!(
            event,
            MpvEvent::FileLoaded
        )),
        "file never loaded"
    );

    let snapshot = session.snapshot();
    assert!(snapshot.paused, "play_when_ready=false must start paused");
    assert!(
        (2_900..=3_100).contains(&snapshot.duration_ms),
        "duration {}",
        snapshot.duration_ms
    );
    assert_eq!(snapshot.audio_tracks.len(), 1);
    let audio = &snapshot.audio_tracks[0];
    assert_eq!(audio.label, "Track 1 (Mono, WAV)");
    assert_eq!(audio.mpv_id(), Some(1));
    assert!(audio.selected);
    assert!(snapshot.subtitle_tracks.is_empty());

    session.add_subtitle_url(&srt_path.to_string_lossy());
    assert!(wait_for(&session, Duration::from_secs(5), |_| !session
        .tracks("sub")
        .is_empty()));
    let subtitles = session.tracks("sub");
    assert_eq!(subtitles.len(), 1);
    assert!(subtitles[0].selected);
    assert!(subtitles[0].external);
    assert_eq!(subtitles[0].label, "cue.srt");
    session.clear_external_subtitles(None);
    assert!(wait_for(&session, Duration::from_secs(5), |_| session
        .tracks("sub")
        .is_empty()));

    session.set_volume(1.5);
    assert!((session.volume() - 1.5).abs() < 1e-6);
    session.adjust_volume(80.0);
    assert!((session.volume() - 2.0).abs() < 1e-6, "volume is capped at 200 %");
    session.set_speed(9.0);
    assert!((session.speed() - 4.0).abs() < 1e-6, "speed is clamped to 4x");
    session.set_resize_mode(ResizeMode::Stretch);
    assert_eq!(session.string_or("keepaspect", ""), "no");

    // The initial `start=1.000` restart may still be queued, so wait on the position itself.
    session.seek_to_ms(2_000);
    assert!(
        wait_for(&session, Duration::from_secs(5), |_| (1_900..=2_100)
            .contains(&session.position_ms())),
        "position {}",
        session.position_ms()
    );

    session.set_paused(false);
    assert!(
        wait_for(&session, Duration::from_secs(10), |_| session.is_ended()),
        "playback never reached EOF"
    );
    let ended = session.snapshot();
    assert!(ended.ended);
    assert!(!ended.is_playing());

    // A missing file surfaces as an end-file error event.
    session.command(&["loadfile", "Z:/definitely/missing/nuvio-rs-test.mkv"]);
    let mut error_event = None;
    let _ = wait_for(&session, Duration::from_secs(10), |event| {
        error_event = session.handle_event(event);
        matches!(error_event, Some(PlayerEvent::Control { .. }))
    });
    assert_eq!(
        error_event.as_ref().and_then(PlayerEvent::control_name),
        Some("mpvEndFileError")
    );

    let started = Instant::now();
    assert!(session.terminate(Duration::from_secs(3)));
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(!session.is_alive());
    assert_eq!(session.wait_event(0.0), None);
    assert_eq!(session.snapshot(), nuvio_core::PlayerPlaybackSnapshot::default());
}
