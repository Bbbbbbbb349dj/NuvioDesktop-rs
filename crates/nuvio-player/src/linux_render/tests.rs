//! Only synthetic test video, no accounts, media files, or live streams.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;
use crate::mpv_ffi;
use crate::mpv_session::MpvOptionsProfile;
use nuvio_core::{DecoderPriority, PlayerInitConfig};

/// Synthetic blue-over-red video. SEC-05 refuses `av://` as a playback source, so the tests
/// prepare an idle session and load it with a raw `loadfile` once the renderer is ready.
const TEST_VIDEO: &str =
    "av://lavfi:color=c=red:size=160x90:rate=25,drawbox=x=0:y=0:w=160:h=44:t=fill:color=blue";

pub(super) fn fixture() -> Option<(Arc<MpvSession>, PlayerInitConfig)> {
    let path: Option<PathBuf> = mpv_ffi::libmpv_path_override();
    let api = match mpv_ffi::load_global(&mpv_ffi::library_candidates(path.as_deref(), &[])) {
        Err(PlayerError::LibraryLoad(_)) if path.is_none() => {
            eprintln!("SKIPPED: install libmpv2 or set NUVIO_LIBMPV_PATH");
            return None;
        }
        result => result.unwrap(),
    };
    let cfg = PlayerInitConfig {
        decoder_priority: DecoderPriority::Software,
        play_when_ready: true,
        ..Default::default()
    };
    let profile = MpvOptionsProfile {
        extra_options: vec![("ao".into(), "null".into())],
        ..Default::default()
    };
    let session = MpvSession::prepare_render(api, &cfg, &profile).unwrap();
    Some((Arc::new(session), cfg))
}

/// `start_prepared` for the fixture, then the synthetic video (see [`TEST_VIDEO`]).
pub(super) fn start_test_video(session: &MpvSession, cfg: &PlayerInitConfig) {
    session.start_prepared(cfg).unwrap();
    session.command(&["loadfile", TEST_VIDEO]);
}

// Xvfb smoke test: require actual pixels, not just a successful loadfile or position
// update. Run separately, once normally and once with NUVIO_RS_SOFTWARE_RENDER=1.
#[test]
#[ignore = "requires a working display and libmpv2"]
fn gtk_video_pixels() {
    mpv_ffi::init_linux_locale();
    gtk::init().unwrap();
    let (session, cfg) = fixture().unwrap();
    let top = gtk::Window::new(gtk::WindowType::Toplevel);
    top.set_default_size(320, 180);
    let (signal, initialized) = mpsc::channel();
    let widget = new(session.clone(), move |result| {
        let _ = signal.send(result);
    })
    .unwrap();
    top.add(&widget);
    top.show_all();
    let client = session.clone();
    let worker = std::thread::spawn(move || {
        initialized.recv_timeout(Duration::from_secs(8)).unwrap().unwrap();
        start_test_video(&client, &cfg);
    });
    let main = glib::MainContext::default();
    for (width, height) in [(320, 180), (480, 270)] {
        top.resize(width, height);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(
                Instant::now() < deadline,
                "no correctly oriented video at {width}x{height}"
            );
            main.iteration(false);
            if widget.allocated_width() == width
                && widget.allocated_height() == height
                && let Some(pixbuf) = top.window().and_then(|w| w.pixbuf(0, 0, width, height))
            {
                let pixels = pixbuf.read_pixel_bytes();
                let sample =
                    |y| ((pixbuf.width() / 2) * pixbuf.n_channels() + y * pixbuf.rowstride()) as usize;
                let top = sample(pixbuf.height() / 4);
                let bottom = sample(pixbuf.height() * 3 / 4);
                if pixels[top + 2] > 170
                    && pixels[top] < 80
                    && pixels[bottom] > 170
                    && pixels[bottom + 2] < 80
                {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let gl = widget
        .downcast_ref::<gtk::Box>()
        .unwrap()
        .children()
        .iter()
        .any(|child| child.is::<gtk::GLArea>());
    eprintln!(
        "Correct video pixels at both sizes ({})",
        if gl { "OpenGL" } else { "Cairo" }
    );
    if std::env::var_os("NUVIO_RS_TEST_REQUIRE_GL").is_some() {
        assert!(gl);
    }
    if std::env::var_os("NUVIO_RS_SOFTWARE_RENDER").is_some_and(|v| v == "1") {
        assert!(!gl);
    }
    worker.join().unwrap();
    top.remove(&widget);
    drop(widget);
    top.close();
    assert!(session.terminate(Duration::from_secs(1)));
}
