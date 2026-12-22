//! Viewport-driven artwork. Only visible rectangles request data; fetch and decode never run
//! on the GPUI thread. A profile owns the resulting atlas entries; failures are cached too.
use super::rt;
use gpui::{App, Canvas, ObjectFit, RenderImage, Window, canvas, px};
use nuvio_net::ImageCache;
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    io::Cursor,
    rc::Rc,
    sync::Arc,
};
const MAX_ITEMS: usize = 160;
const MAX_RGBA: usize = 48 * 1024 * 1024;
type Key = (String, u32, bool);
struct Entry {
    key: Key,
    image: Option<Arc<RenderImage>>,
    bytes: usize,
    dominant_rgb: Option<u32>,
}
#[derive(Default)]
struct State {
    ready: VecDeque<Entry>,
    pending: HashSet<Key>,
    bytes: usize,
}
#[derive(Clone, Default)]
pub(super) struct Artwork(Rc<RefCell<State>>);
impl Artwork {
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn has_image(&self) -> bool {
        self.0.borrow().ready.iter().any(|e| e.image.is_some())
    }
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn has_variant(&self, url: &str, edge: u32) -> bool {
        self.0
            .borrow()
            .ready
            .iter()
            .any(|entry| entry.key.0 == url && entry.key.1 == edge && !entry.key.2 && entry.image.is_some())
    }

    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn has_blurred_variant(&self, url: &str, edge: u32) -> bool {
        self.0
            .borrow()
            .ready
            .iter()
            .any(|entry| entry.key.0 == url && entry.key.1 == edge && entry.key.2 && entry.image.is_some())
    }
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn resource_counts(&self) -> (usize, usize, usize) {
        let state = self.0.borrow();
        (state.ready.len(), state.pending.len(), state.bytes)
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        // Old in-flight fetches can never populate a replacement profile's atlas, even if it
        // opens the same URL immediately. A visible old canvas may briefly retain the old Rc.
        let previous = std::mem::take(&mut self.0);
        let old = std::mem::take(&mut *previous.borrow_mut());
        for e in old.ready {
            if let Some(i) = e.image {
                cx.drop_image(i, None)
            }
        }
    }
    /// Observe this profile's existing decoded variant without starting I/O or changing LRU order.
    /// None denotes an unattempted/queued/in-flight variant, Some(false) a cached failure.
    pub(super) fn variant_outcome(&self, url: &str, edge: u32) -> Option<bool> {
        self.0
            .borrow()
            .ready
            .iter()
            .find(|e| !e.key.2 && e.key.1 == edge && e.key.0 == url)
            .map(|e| e.image.is_some())
    }
    /// Details uses an artwork swatch computed by the same guarded image
    /// decode that paints its backdrop. Reading it cannot start a second request.
    pub(super) fn detail_swatch(&self, url: &str) -> Option<u32> {
        self.0
            .borrow()
            .ready
            .iter()
            .find(|e| e.key.1 == 1920 && !e.key.2 && e.key.0 == url)
            .and_then(|e| e.dominant_rgb)
    }
    /// The best image of this artwork already decoded for the profile. Starts no request.
    pub(super) fn decoded(&self, url: &str) -> Option<Arc<RenderImage>> {
        let state = self.0.borrow();
        let images = state.ready.iter().filter(|e| !e.key.2 && e.key.0 == url);
        images
            .filter_map(|e| Some((e.key.1, e.image.clone()?)))
            .max_by_key(|(edge, _)| *edge)
            .map(|(_, image)| image)
    }
    /// Width over height of an image already decoded for this profile.
    pub(super) fn aspect(&self, url: &str, edge: u32) -> Option<f32> {
        let state = self.0.borrow();
        let image = state
            .ready
            .iter()
            .find(|e| !e.key.2 && e.key.1 == edge && e.key.0 == url)?
            .image
            .as_ref()?;
        let size = image.size(0);
        Some(i32::from(size.width) as f32 / i32::from(size.height).max(1) as f32)
    }
    fn lookup(&self, key: Key, cache: &ImageCache, cx: &mut App) -> Option<Arc<RenderImage>> {
        let mut state = self.0.borrow_mut();
        if let Some(i) = state.ready.iter().position(|e| e.key == key) {
            let entry = state.ready.remove(i)?;
            let image = entry.image.clone();
            state.ready.push_back(entry);
            return image;
        }
        if state.pending.len() >= 4 || !state.pending.insert(key.clone()) {
            return None;
        }
        let cache = cache.clone();
        let weak = Rc::downgrade(&self.0);
        let jobkey = key.clone();
        let job = rt().spawn(async move {
            let file = cache.get(&jobkey.0).await.ok()?;
            tokio::task::spawn_blocking(move || decode(file.bytes, jobkey.1, jobkey.2))
                .await
                .ok()
                .flatten()
        });
        cx.spawn(async move |cx| {
            let decoded = job.await.ok().flatten();
            let Some(cache) = weak.upgrade() else { return };
            cx.update(|cx| {
                let mut s = cache.borrow_mut();
                if !s.pending.remove(&key) {
                    return;
                }
                let bytes = decoded.as_ref().map_or(0, |d| d.bytes);
                let dominant_rgb = decoded.as_ref().and_then(|d| d.dominant_rgb);
                while s.ready.len() >= MAX_ITEMS || s.bytes + bytes > MAX_RGBA {
                    let Some(old) = s.ready.pop_front() else { break };
                    s.bytes = s.bytes.saturating_sub(old.bytes);
                    if let Some(i) = old.image {
                        cx.drop_image(i, None)
                    }
                }
                s.bytes += bytes;
                s.ready.push_back(Entry {
                    key,
                    image: decoded.map(|d| d.image),
                    bytes,
                    dominant_rgb,
                });
                cx.refresh_windows();
            });
        })
        .detach();
        None
    }
    /// Paint only the current profile's already decoded artwork. No new request or LRU mutation.
    pub(super) fn cached_panel(&self, url: String, radius: f32) -> Canvas<()> {
        let state = self.clone();
        let corners = px(radius).into();
        canvas(
            |_, _, _| (),
            move |bounds, _, window: &mut Window, _| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                let image = state
                    .0
                    .borrow()
                    .ready
                    .iter()
                    .filter(|entry| entry.key.0 == url && !entry.key.2 && entry.image.is_some())
                    .max_by_key(|entry| entry.key.1)
                    .and_then(|entry| entry.image.clone());
                if let Some(image) = image {
                    let placement = ObjectFit::Cover.get_bounds(bounds, image.size(0));
                    let _ = window.paint_image(bounds, placement, corners, image, 0, false);
                }
            },
        )
    }

    pub(super) fn panel(&self, cache: ImageCache, url: String, edge: u32, radius: f32) -> Canvas<()> {
        self.fitted(cache, url, edge, radius, ObjectFit::Cover)
    }
    pub(super) fn fitted(
        &self,
        cache: ImageCache,
        url: String,
        edge: u32,
        radius: f32,
        fit: ObjectFit,
    ) -> Canvas<()> {
        self.fitted_corners(cache, url, edge, px(radius).into(), fit)
    }
    pub(super) fn fitted_corners(
        &self,
        cache: ImageCache,
        url: String,
        edge: u32,
        corners: gpui::Corners<gpui::Pixels>,
        fit: ObjectFit,
    ) -> Canvas<()> {
        self.fitted_variant(cache, url, edge, corners, fit, false)
    }

    pub(super) fn spoiler_panel(&self, cache: ImageCache, url: String, edge: u32, radius: f32) -> Canvas<()> {
        self.fitted_variant(cache, url, edge, px(radius).into(), ObjectFit::Cover, true)
    }

    fn fitted_variant(
        &self,
        cache: ImageCache,
        url: String,
        edge: u32,
        corners: gpui::Corners<gpui::Pixels>,
        fit: ObjectFit,
        blur: bool,
    ) -> Canvas<()> {
        let state = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window: &mut Window, cx| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                if let Some(data) = state.lookup((url.clone(), edge, blur), &cache, cx) {
                    let placement = fit.get_bounds(bounds, data.size(0));
                    let _ = window.paint_image(bounds, placement, corners, data, 0, false);
                }
            },
        )
    }
}
struct Decoded {
    bytes: usize,
    image: Arc<RenderImage>,
    dominant_rgb: Option<u32>,
}
fn detail_swatch(image: &image::RgbaImage) -> Option<u32> {
    // At most a 32x32 sample, using Android Palette's RGB555 bucket colors.
    // Quantization avoids choosing arbitrary individual pixels in noisy artwork.
    let mut frequency = std::collections::BTreeMap::<u32, usize>::new();
    let (width, height) = image.dimensions();
    let (sx, sy) = (width.div_ceil(32).max(1), height.div_ceil(32).max(1));
    for y in (0..height).step_by(sy as usize) {
        for x in (0..width).step_by(sx as usize) {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            if a < 160 {
                continue;
            }
            // Suppress black bars and white title overlays when there is a usable swatch.
            let (low, high) = (r.min(g).min(b), r.max(g).max(b));
            if high < 14 || low > 244 {
                continue;
            }
            let rgb = (u32::from(r & 248) << 16) | (u32::from(g & 248) << 8) | u32::from(b & 248);
            *frequency.entry(rgb).or_default() += 1;
        }
    }
    frequency.into_iter().max_by_key(|(_, n)| *n).map(|(rgb, _)| rgb)
}
fn decode(bytes: Vec<u8>, edge: u32, blur: bool) -> Option<Decoded> {
    if bytes.len() > 24 * 1024 * 1024 {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let original = reader.decode().ok()?;
    let mut image = original.thumbnail(edge, edge).to_rgba8();
    let dominant_rgb = (edge == 1920 && !blur).then(|| detail_swatch(&image)).flatten();
    if blur {
        let scale = image.width().max(image.height()) as f32 / 384.;
        image = image::imageops::blur(&image, (18. * scale).clamp(5., 36.));
    }
    for p in image.pixels_mut() {
        p.0.swap(0, 2)
    }
    let bytes = image.as_raw().len();
    Some(Decoded {
        bytes,
        image: Arc::new(RenderImage::new([image::Frame::new(image)])),
        dominant_rgb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn episode_spoiler_decode_blurs_without_mutating_the_original() {
        let image = image::RgbaImage::from_fn(64, 24, |x, _| {
            let value = if x < 32 { 0 } else { 255 };
            image::Rgba([value, value, value, 255])
        });
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let original = decode(bytes.get_ref().clone(), 64, false).unwrap();
        let obscured = decode(bytes.into_inner(), 64, true).unwrap();
        let index = (12 * 64 + 31) * 4;
        assert_eq!(original.image.as_bytes(0).unwrap()[index], 0);
        let obscured = obscured.image.as_bytes(0).unwrap();
        assert!(obscured[index] > 80 && obscured[index + 4] < 180);
        assert_eq!(obscured[index + 3], 255);
    }
}
