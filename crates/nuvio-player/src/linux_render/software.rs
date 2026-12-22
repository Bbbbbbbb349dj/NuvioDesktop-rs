//! CPU fallback for machines without a usable GL context. Render on a worker rather than
//! doing software conversion/scaling/subtitles in GTK's draw signal. Each direction has
//! one coalesced wakeup and only the newest frame is retained when the UI falls behind.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gtk::cairo::{self, ImageSurface, ImageSurfaceDataOwned};
use gtk::prelude::*;
use nuvio_core::PlayerError;
use tokio::sync::{mpsc, oneshot};

use super::{Ready, complete, extent};
use crate::mpv_ffi::{MpvHandle, render::Context};

#[derive(Default)]
struct State {
    size: [i32; 2],
    latest: Option<ImageSurfaceDataOwned>,
    spare: Option<ImageSurfaceDataOwned>,
    stopped: bool,
}

type Shared = Arc<Mutex<State>>;

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

// Software render is single threaded. Bound both the work per frame and memory, without
// changing aspect ratio on ultrawide or portrait displays. GL uses the full physical size.
fn output_size([width, height]: [i32; 2]) -> [i32; 2] {
    let (w, h) = (f64::from(width), f64::from(height));
    let scale = (1920.0 * 1080.0 / (w * h)).sqrt().min(4096.0 / w.max(h)).min(1.0);
    [w, h].map(|n| ((n * scale).floor() as i32).max(1))
}

fn render(
    context: &Context,
    [w, h]: [i32; 2],
    spare: Option<ImageSurfaceDataOwned>,
) -> Result<ImageSurfaceDataOwned, PlayerError> {
    let surface = match spare.map(ImageSurfaceDataOwned::into_inner) {
        Some(old) if old.width() == w && old.height() == h => old,
        _ => ImageSurface::create(cairo::Format::Rgb24, w, h)
            .map_err(|error| PlayerError::Platform(error.to_string()))?,
    };
    let stride = surface.stride() as usize;
    let mut buffer = surface
        .take_data()
        .map_err(|error| PlayerError::Platform(error.to_string()))?;
    context.draw_rgb([w, h], stride, &mut buffer)?;
    Ok(buffer)
}

fn paint(area: &gtk::DrawingArea, cr: &cairo::Context, frame: &ImageSurface) -> Result<(), cairo::Error> {
    cr.save()?;
    cr.scale(
        f64::from(area.allocated_width()) / f64::from(frame.width()),
        f64::from(area.allocated_height()) / f64::from(frame.height()),
    );
    cr.set_source_surface(frame, 0.0, 0.0)?;
    cr.paint()?;
    cr.restore()
}

pub(super) fn attach(host: &gtk::Box, handle: Arc<MpvHandle>, ready: Ready) -> Result<(), PlayerError> {
    let area = gtk::DrawingArea::new();
    area.set_vexpand(true);
    area.set_hexpand(true);
    let shared = Shared::default();
    let (wake, mut updates) = mpsc::channel(1);
    let (draw, mut frames) = mpsc::channel(1);
    let (signal, initialized) = oneshot::channel();

    let state = shared.clone();
    let changes = wake.clone();
    area.connect_size_allocate(move |area, _| {
        if area.is_mapped() {
            let size = output_size(extent(area));
            let mut state = lock(&state);
            if state.size != size {
                state.size = size;
                let _ = changes.try_send(());
            }
        }
    });
    let state = shared.clone();
    let changes = wake.clone();
    area.connect_map(move |area| {
        lock(&state).size = output_size(extent(area));
        let _ = changes.try_send(());
    });
    let state = shared.clone();
    area.connect_unmap(move |_| lock(&state).size = [0, 0]);
    let state = shared.clone();
    let changes = wake.clone();
    area.connect_destroy(move |_| {
        lock(&state).stopped = true;
        let _ = changes.try_send(());
    });

    let state = shared.clone();
    let front: RefCell<Option<ImageSurface>> = RefCell::new(None);
    area.connect_draw(move |area, cr| {
        let next = lock(&state).latest.take();
        if let Some(next) = next {
            let image = next.into_inner();
            image.mark_dirty();
            if let Some(old) = front.replace(Some(image)) {
                lock(&state).spare = old.take_data().ok();
            }
        }
        if let Some(image) = front.borrow().as_ref() {
            if let Err(error) = paint(area, cr, image) {
                log::warn!("Drawing video: {error}");
            }
        } else {
            cr.set_source_rgb(0.0, 0.0, 0.0);
            let _ = cr.paint();
        }
        glib::Propagation::Stop
    });

    let client = handle.clone();
    std::thread::Builder::new()
        .name("mpv-cairo".into())
        .spawn(move || {
            let context = match Context::software(client, wake) {
                Ok(context) => context,
                Err(error) => {
                    let _ = signal.send(Err(error));
                    return;
                }
            };
            log::info!("Linux video output: libmpv software (Cairo)");
            if signal.send(Ok(())).is_err() {
                return;
            }
            while updates.blocking_recv().is_some() {
                let (size, spare) = {
                    let mut state = lock(&shared);
                    if state.stopped {
                        break;
                    }
                    (state.size, state.spare.take())
                };
                if size == [0, 0] {
                    let _ = context.skip();
                    continue;
                }
                match render(&context, size, spare) {
                    Ok(frame) => {
                        let mut state = lock(&shared);
                        if let Some(dropped) = state.latest.replace(frame) {
                            state.spare = Some(dropped);
                        }
                        let _ = draw.try_send(());
                    }
                    Err(error) => log::error!("Software video frame: {error}"),
                }
            }
        })
        .map_err(|error| PlayerError::Platform(error.to_string()))?;

    let weak = area.downgrade();
    glib::MainContext::default().spawn_local(async move {
        complete(
            &ready,
            initialized.await.unwrap_or(Err(PlayerError::Disposed)),
            &handle,
        );
        drop(handle);
        while frames.recv().await.is_some() {
            let Some(area) = weak.upgrade() else { break };
            area.queue_draw();
        }
    });
    host.add(&area);
    area.show();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn libmpv_renders_video() {
        use std::time::Duration;

        let Some((session, cfg)) = super::super::tests::fixture() else {
            return;
        };
        let (wake, mut updates) = mpsc::channel(1);
        let context = Context::software(session.render_handle().unwrap(), wake).unwrap();
        let client = session.clone();
        let worker = std::thread::spawn(move || super::super::tests::start_test_video(&client, &cfg));
        tokio::time::timeout(Duration::from_secs(8), async {
            let mut last = None;
            for [w, h] in [[160, 90], [320, 180]] {
                loop {
                    updates.recv().await.unwrap();
                    let frame = render(&context, [w, h], last.take()).unwrap();
                    let pixel = |y: i32| {
                        let index = ((y * w + w / 2) * 4) as usize;
                        u32::from_ne_bytes(frame[index..index + 4].try_into().unwrap())
                    };
                    let top = pixel(h / 4);
                    let bottom = pixel(3 * h / 4);
                    last = Some(frame);
                    if top & 255 > 170
                        && (top >> 16) & 255 < 80
                        && bottom & 255 < 80
                        && (bottom >> 16) & 255 > 170
                    {
                        break;
                    }
                }
            }
        })
        .await
        .expect("libmpv did not render the requested blue/red video");
        worker.join().unwrap();
        drop(context);
        assert!(session.terminate(Duration::from_secs(1)));
    }

    #[test]
    fn fallback_bounds_memory_and_keeps_aspect_ratio() {
        assert_eq!(output_size([1280, 720]), [1280, 720]);
        assert_eq!(output_size([3840, 2160]), [1920, 1080]);
        for [w, h] in [[5120, 1440], [2160, 3840], [8192, 1024], [4000, 4000]] {
            let [x, y] = output_size([w, h]);
            assert!(x * y <= 1920 * 1080);
            assert!((x * h - y * w).abs() <= w.max(h));
        }
        assert_eq!(output_size([i32::MAX, 1]), [4096, 1]);
    }
}
