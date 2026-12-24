//! Viewport-driven artwork. Only visible rectangles request data; fetch and decode never run
//! on the GPUI thread. A profile owns the resulting atlas entries. A failure is kept too, and asked for
//! again after a while.
use super::{backdrop::Piece, exact, rt};
use gpui::{
    App, Bounds, Canvas, DevicePixels, ObjectFit, Pixels, Point, RenderImage, Size, Window, canvas, point,
    prelude::*, px, size,
};
use nuvio_net::ImageCache;
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    io::Cursor,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

mod moving;
mod scale;
mod vector;

/// How much stays of what is out of sight. What is on screen always does: a page with more pictures
/// than this would otherwise load them again and again.
const MAX_ITEMS: usize = 320;
/// Room for a few pages of posters next to the pictures as wide as the window.
const MAX_RGBA: usize = 80 * 1024 * 1024;
/// How many pictures as wide as the window stay once they are out of sight: the featured title before,
/// and the page that was open. One takes 8 MB here and more on the graphics card, and the next featured
/// title gets its picture ready while the one before it shows.
const WIDE: usize = 2;
/// How large the blurred picture behind a panel of glass is, and how much it is blurred: 33 dp of a
/// picture about 1,400 dp wide, which is `blurRadius = 56.dp` as Skia counts it.
const GLASS_EDGE: u32 = 256;
const GLASS_BLUR: f32 = 6.;
/// How large a picture as wide as the window is, in a window that is not wider than that. In a wider
/// one it is as large as the window needs it, up to `WIDEST`, but not larger than it came.
const WIDE_EDGE: u32 = 1920;
const WIDEST: u32 = 3840;
/// How large the picture of a card is where the usual ones are too small for it
/// (`NuvioImageSize.Card`).
const CARD_EDGE: u32 = 640;
/// How many pictures are on their way at a time, which is mostly waiting for servers.
const PENDING: usize = 16;
/// How many are decoded at a time, which takes a processor core and the whole picture's memory.
static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
/// The logos of titles do not stand behind the posters: there are few, and the page is empty where
/// they go.
static LOGOS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
/// An address, the edge of the square its picture fits in, and whether it is blurred.
type Key = (String, u32, bool);
/// Instead of an edge: the picture is made for one place on screen, as wide and as tall as the rest of
/// it says, so that it is drawn pixel by pixel.
const PLACE: u32 = 1 << 31;
/// The place these bounds are on a screen of this scale.
fn place_of(bounds: Bounds<Pixels>, scale: f32) -> u32 {
    let side = |length: Pixels, most: f32| (f32::from(length) * scale).floor().clamp(1., most) as u32;
    PLACE | side(bounds.size.width, 32_767.) << 16 | side(bounds.size.height, 65_535.)
}
fn room_of(edge: u32) -> (u32, u32) {
    if edge & PLACE == 0 {
        return (edge, edge);
    }
    ((edge ^ PLACE) >> 16, edge & 0xffff)
}
/// A picture that was made for its place, moved by less than a pixel so that it is on whole ones.
fn on_pixels(placed: Bounds<Pixels>, picture: Size<DevicePixels>, scale: f32) -> Bounds<Pixels> {
    let whole = |at: Pixels| px((f32::from(at) * scale).round() / scale);
    let side = |side: DevicePixels| px(i32::from(side) as f32 / scale);
    Bounds::new(
        point(whole(placed.origin.x), whole(placed.origin.y)),
        size(side(picture.width), side(picture.height)),
    )
}
struct Entry {
    key: Key,
    /// The last frame it was drawn in, or missed in.
    frame: u64,
    image: Option<Arc<RenderImage>>,
    bytes: usize,
    dominant_rgb: Option<u32>,
    /// The file of a picture that moves.
    moving: Option<Arc<[u8]>>,
    /// When one that failed is asked for again if it is still drawn, and how often it failed. One with a
    /// picture failed to come larger.
    again: Option<(Instant, u32)>,
    /// The room it was made for, when it came larger than that.
    room: Option<u32>,
}
/// A server that was away may be back soon. An address without a picture is seldom asked again.
fn after_failure(times: u32) -> (Instant, u32) {
    let wait = Duration::from_secs(15) * 4_u32.pow(times.min(4));
    (Instant::now() + wait, times + 1)
}
#[derive(Default)]
struct State {
    ready: VecDeque<Entry>,
    pending: HashSet<Key>,
    bytes: usize,
    frame: u64,
    /// The window, and the longest sides of a poster and of a card of Continue Watching, in pixels of
    /// the screen.
    window: u32,
    cards: [u32; 2],
    players: Vec<(Key, moving::Player)>,
    /// When the next frame of one of them is due.
    alarm: Option<Instant>,
}
/// `NuvioDesktopAnimation`: when a picture that moves does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Plays {
    #[default]
    Never,
    /// While the pointer is over it.
    Under,
    Always,
}
#[derive(Clone, Default)]
pub(super) struct Artwork(Rc<RefCell<State>>, Plays);

/// How a banner's picture moves with its page and its pager.
#[derive(Clone, Copy)]
pub(super) struct Pan {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    /// It grows from its top edge, and otherwise from its middle.
    pub from_top: bool,
}
impl Pan {
    /// Where a picture of this size covers `frame`: centered, and at a fifth of the height it has
    /// too much (`object-position: center 20%`), then moved.
    pub(super) fn cover(self, frame: Bounds<Pixels>, picture: Size<DevicePixels>) -> Bounds<Pixels> {
        let (w, h) = (f32::from(frame.size.width), f32::from(frame.size.height));
        let (pw, ph) = (
            i32::from(picture.width).max(1) as f32,
            i32::from(picture.height).max(1) as f32,
        );
        let scale = (w / pw).max(h / ph);
        let (sw, sh) = (pw * scale, ph * scale);
        let middle = if self.from_top { 0. } else { h / 2. };
        let x = w / 2. - sw * self.zoom / 2. + self.x;
        let y = middle + ((h - sh) * 0.2 - middle) * self.zoom + self.y;
        Bounds::new(
            frame.origin + point(px(x), px(y)),
            size(px(sw * self.zoom), px(sh * self.zoom)),
        )
    }
}

/// `object-fit: contain` with `object-position: 47.5% 20%`.
fn contain_high(frame: Bounds<Pixels>, picture: Size<DevicePixels>) -> Bounds<Pixels> {
    let mut placed = ObjectFit::Contain.get_bounds(frame, picture);
    placed.origin.x = frame.origin.x + (frame.size.width - placed.size.width) * 0.475;
    placed.origin.y = frame.origin.y + (frame.size.height - placed.size.height) * 0.2;
    placed
}
/// `object-fit: contain` at the left edge.
fn contain_left(frame: Bounds<Pixels>, picture: Size<DevicePixels>) -> Bounds<Pixels> {
    let mut placed = ObjectFit::Contain.get_bounds(frame, picture);
    placed.origin.x = frame.origin.x;
    placed
}
impl State {
    /// Makes room for a picture, but not of one that is on screen: the least used goes first.
    fn make_room(&mut self, bytes: usize) -> Vec<Arc<RenderImage>> {
        let mut gone = Vec::new();
        let frame = self.frame;
        let unseen = |old: &Entry| old.frame + 1 < frame;
        let wide = |old: &Entry| old.key.1 == WIDE_EDGE && old.image.is_some() && unseen(old);
        let mut extra = self
            .ready
            .iter()
            .filter(|old| wide(old))
            .count()
            .saturating_sub(WIDE);
        while extra > 0
            && let Some(old) = self.ready.iter().position(wide)
        {
            gone.extend(self.ready.remove(old));
            extra -= 1;
        }
        let mut left = self.bytes.saturating_sub(gone.iter().map(|old| old.bytes).sum());
        while self.ready.len() >= MAX_ITEMS || left + bytes > MAX_RGBA {
            let Some(old) = self.ready.pop_front_if(|old| unseen(old)) else {
                break;
            };
            left = left.saturating_sub(old.bytes);
            gone.push(old);
        }
        self.bytes = left;
        gone.into_iter().filter_map(|old| old.image).collect()
    }
}
impl State {
    /// What the last frame would have shown, had it not failed, and is asked for again now.
    fn missed(&self, now: Instant) -> Vec<Key> {
        let late = |entry: &&Entry| entry.again.is_some_and(|(again, _)| again <= now);
        let missed = self.ready.iter().filter(late);
        let missed = missed.filter(|entry| entry.image.is_none() && entry.frame + 1 >= self.frame);
        missed.map(|entry| entry.key.clone()).collect()
    }
    /// The edge of the square that such a picture is made for now.
    fn room(&self, edge: u32) -> u32 {
        match edge {
            WIDE_EDGE => match self.window {
                0..=WIDE_EDGE => WIDE_EDGE,
                1921..=2560 => 2560,
                _ => WIDEST,
            },
            384 if self.cards[0] > edge => CARD_EDGE,
            512 if self.cards[1] > edge => CARD_EDGE,
            _ => edge,
        }
    }
}
impl Artwork {
    /// A frame begins, which draws all that is on screen again. `cards` are the longest sides of a
    /// poster and of a card of Continue Watching.
    pub(super) fn begin(&self, cards: [f32; 2], window: &Window) {
        let scale = window.scale_factor();
        let mut state = self.0.borrow_mut();
        state.frame += 1;
        state.window = (f32::from(window.viewport_size().width) * scale).round() as u32;
        state.cards = cards.map(|side| (side * scale).round() as u32);
    }
    /// Asks again for what failed and has something else in its place, which nothing else does. What the
    /// pages before left goes if it is too much.
    pub(super) fn look_again(&self, cache: &ImageCache, cx: &mut App) {
        let mut state = self.0.borrow_mut();
        let due = state.missed(Instant::now());
        let gone = if state.bytes > MAX_RGBA {
            state.make_room(0)
        } else {
            Vec::new()
        };
        drop(state);
        for image in gone {
            cx.drop_image(image, None);
        }
        for key in due {
            self.lookup(key, cache, cx);
        }
    }
    /// The connection is back: what failed is asked for as soon as it is drawn.
    pub(super) fn try_again(&self) {
        let now = Instant::now();
        for entry in &mut self.0.borrow_mut().ready {
            if let Some((again, _)) = &mut entry.again {
                *again = now;
            }
        }
    }
    /// The same pictures, of which the ones that can move do.
    pub(super) fn playing(&self, plays: Plays) -> Self {
        Self(self.0.clone(), plays)
    }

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
        for (_, player) in old.players {
            player.drop_frame(cx);
        }
    }
    /// The frame that is due of a picture that moves, or `still`.
    fn frame(&self, key: &Key, still: Arc<RenderImage>, plays: bool, cx: &mut App) -> Arc<RenderImage> {
        let now = Instant::now();
        let mut state = self.0.borrow_mut();
        let entry = state.ready.iter().find(|entry| entry.key == *key);
        let Some(file) = entry.and_then(|entry| entry.moving.clone()).filter(|_| plays) else {
            return still;
        };
        let known = state.players.iter().position(|(playing, _)| playing == key);
        let at = known.unwrap_or_else(|| {
            // Those that are over only keep their last frame.
            let over = state.players.iter().position(|(_, player)| player.over());
            if state.players.len() >= moving::PLAYERS
                && let Some(over) = over
            {
                let (_, player) = state.players.remove(over);
                cx.defer(move |cx| player.drop_frame(cx));
            }
            state.players.len()
        });
        if known.is_none() {
            let started = (at < moving::PLAYERS).then(|| moving::Player::start(file, key.1, now));
            let Some(player) = started.flatten() else {
                return still;
            };
            state.players.push((key.clone(), player));
            self.watch(key.clone(), cx);
        }
        let player = &mut state.players[at].1;
        player.advance(now, cx);
        let (shown, next) = (player.shown().unwrap_or(still), player.next(now));
        drop(state);
        if let Some(next) = next {
            self.wake(next, now, cx);
        }
        shown
    }
    /// Draws the windows again when the next frame is due.
    fn wake(&self, at: Instant, now: Instant, cx: &mut App) {
        let mut state = self.0.borrow_mut();
        let near = Duration::from_millis(2);
        if state.alarm.is_some_and(|alarm| alarm <= at + near) {
            return;
        }
        state.alarm = Some(at);
        let weak = Rc::downgrade(&self.0);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(at - now).await;
            let Some(state) = weak.upgrade() else { return };
            let mine = state.borrow().alarm == Some(at);
            if mine {
                state.borrow_mut().alarm = None;
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    /// Stops the picture once it is out of sight.
    fn watch(&self, key: Key, cx: &mut App) {
        let weak = Rc::downgrade(&self.0);
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(moving::AWAY).await;
                let Some(state) = weak.upgrade() else { return };
                let mut state = state.borrow_mut();
                let known = state.players.iter().position(|(playing, _)| *playing == key);
                let Some(at) = known else { return };
                if state.players[at].1.over() {
                    return;
                }
                if state.players[at].1.away(Instant::now()) {
                    let (_, player) = state.players.remove(at);
                    drop(state);
                    return cx.update(|cx| player.drop_frame(cx));
                }
            }
        })
        .detach();
    }
    /// Observe this profile's existing decoded variant without starting I/O or changing LRU order.
    /// None denotes an unattempted/queued/in-flight variant, Some(false) a cached failure, which is
    /// asked for again as if it was drawn.
    pub(super) fn variant_outcome(&self, url: &str, edge: u32) -> Option<bool> {
        let mut state = self.0.borrow_mut();
        let frame = state.frame;
        let mut entries = state.ready.iter_mut();
        let entry = entries.find(|e| !e.key.2 && e.key.1 == edge && e.key.0 == url)?;
        if entry.image.is_none() {
            entry.frame = frame;
        }
        Some(entry.image.is_some())
    }
    /// The address of a logo, unless it is known that it cannot be shown: the name stands there then.
    pub(super) fn logo_url<'a>(&self, url: Option<&'a String>, edge: u32) -> Option<&'a String> {
        url.filter(|url| !url.trim().is_empty() && self.variant_outcome(url, edge) != Some(false))
    }
    /// Details uses an artwork swatch computed by the same guarded image
    /// decode that paints its backdrop. Reading it cannot start a second request.
    pub(super) fn detail_swatch(&self, url: &str) -> Option<u32> {
        self.0
            .borrow()
            .ready
            .iter()
            .find(|e| e.key.1 == WIDE_EDGE && !e.key.2 && e.key.0 == url)
            .and_then(|e| e.dominant_rgb)
    }
    /// The best image of this artwork already decoded for the profile. Starts no request.
    pub(super) fn decoded(&self, url: &str) -> Option<Arc<RenderImage>> {
        let state = self.0.borrow();
        let images = state.ready.iter();
        let images = images.filter(|e| !e.key.2 && e.key.1 & PLACE == 0 && e.key.0 == url);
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
        self.look_for(key, false, cache, cx)
    }
    fn look_for(&self, key: Key, logo: bool, cache: &ImageCache, cx: &mut App) -> Option<Arc<RenderImage>> {
        let mut state = self.0.borrow_mut();
        let mut still = None;
        if let Some(i) = state.ready.iter().position(|e| e.key == key) {
            let mut entry = state.ready.remove(i)?;
            entry.frame = state.frame;
            let image = entry.image.clone();
            let due = entry.again.is_none_or(|(again, _)| again <= Instant::now());
            // The window is wider than it was, or on a finer screen.
            let small = !key.2 && entry.room.is_some_and(|room| room < state.room(key.1));
            state.ready.push_back(entry);
            if !due || image.is_some() && !small {
                return image;
            }
            still = image;
        }
        if state.pending.len() >= PENDING && !logo || !state.pending.insert(key.clone()) {
            return still;
        }
        let room = if key.2 { key.1 } else { state.room(key.1) };
        let cache = cache.clone();
        let weak = Rc::downgrade(&self.0);
        let jobkey = key.clone();
        let job = rt().spawn(async move {
            let file = cache.get(&jobkey.0).await.ok()?;
            let turns = if logo { &LOGOS } else { &DECODERS };
            let _turn = turns.acquire().await.ok()?;
            tokio::task::spawn_blocking(move || decode(file.bytes, jobkey.1, room, jobkey.2))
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
                let known = s.ready.iter().position(|entry| entry.key == key);
                if decoded.is_none()
                    && let Some(old) = known.and_then(|at| s.ready.get_mut(at))
                    && old.image.is_some()
                {
                    // It stays as it was.
                    old.again = Some(after_failure(old.again.map_or(0, |(_, times)| times)));
                    return;
                }
                let before = known.and_then(|at| s.ready.remove(at));
                s.bytes = s.bytes.saturating_sub(before.as_ref().map_or(0, |old| old.bytes));
                let failures = before.as_ref().and_then(|old| old.again);
                let failures = failures.map_or(0, |(_, times)| times);
                if decoded.is_none() && failures > 0 {
                    // Nothing on screen is different.
                    let frame = s.frame;
                    return s.ready.push_back(Entry {
                        key,
                        frame,
                        image: None,
                        bytes: 0,
                        dominant_rgb: None,
                        moving: None,
                        again: Some(after_failure(failures)),
                        room: None,
                    });
                }
                if let Some(old) = before.and_then(|old| old.image) {
                    cx.drop_image(old, None);
                }
                let larger = decoded.as_ref().is_some_and(|d| d.larger);
                let again = decoded.is_none().then(|| after_failure(0));
                let bytes = decoded.as_ref().map_or(0, |d| d.bytes);
                let dominant_rgb = decoded.as_ref().and_then(|d| d.dominant_rgb);
                let moving = decoded.as_ref().and_then(|d| d.moving.clone());
                for old in s.make_room(bytes) {
                    cx.drop_image(old, None);
                }
                s.bytes += bytes;
                let frame = s.frame;
                s.ready.push_back(Entry {
                    key,
                    frame,
                    image: decoded.map(|d| d.image),
                    bytes,
                    dominant_rgb,
                    moving,
                    again,
                    room: larger.then_some(room),
                });
                cx.refresh_windows();
            });
        })
        .detach();
        still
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
                    .filter(|entry| entry.key.1 & PLACE == 0)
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
        self.spoiler_corners(cache, url, edge, px(radius).into())
    }
    pub(super) fn spoiler_corners(
        &self,
        cache: ImageCache,
        url: String,
        edge: u32,
        corners: gpui::Corners<gpui::Pixels>,
    ) -> Canvas<()> {
        self.fitted_variant(cache, url, edge, corners, ObjectFit::Cover, true)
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
        self.placed(cache, (url, edge, blur), corners, move |bounds, picture| {
            fit.get_bounds(bounds, picture)
        })
    }

    /// The piece of a banner's picture that this canvas shows.
    pub(super) fn banner(&self, cache: ImageCache, url: String, pan: Pan, piece: Piece) -> Canvas<()> {
        let state = self.clone();
        let key: Key = (url, WIDE_EDGE, false);
        canvas(
            |_, _, _| (),
            move |bounds, _, window: &mut Window, cx| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                if let Some(picture) = state.lookup(key.clone(), &cache, cx) {
                    let top = bounds.top() - px(piece.above);
                    let frame = Bounds::new(
                        point(bounds.left(), top),
                        size(bounds.size.width, px(piece.height)),
                    );
                    let place = pan.cover(frame, picture.size(0));
                    let fade = piece.fade.map(|(from, to)| (top + px(from), top + px(to)));
                    exact::paint(picture, place, bounds, fade, window);
                }
            },
        )
    }

    /// All of a backdrop.
    pub(super) fn whole(&self, cache: ImageCache, url: String) -> Canvas<()> {
        self.placed(cache, (url, WIDE_EDGE, false), px(0.).into(), contain_high)
    }

    /// The part of a backdrop behind a panel of glass, blurred: `whole` or covering a frame of this
    /// `size`, of which the panel begins at `from`.
    pub(super) fn glass(
        &self,
        cache: ImageCache,
        url: String,
        (from, frame): (Point<f32>, Size<f32>),
        whole: bool,
        radius: f32,
    ) -> Canvas<()> {
        self.placed(
            cache,
            (url, GLASS_EDGE, true),
            px(radius).into(),
            move |panel, picture| {
                let frame = Bounds::new(
                    panel.origin - point(px(from.x), px(from.y)),
                    size(px(frame.width), px(frame.height)),
                );
                if whole {
                    return contain_high(frame, picture);
                }
                let still = Pan {
                    x: 0.,
                    y: 0.,
                    zoom: 1.,
                    from_top: false,
                };
                still.cover(frame, picture)
            },
        )
    }
    /// Whether that picture is there.
    pub(super) fn has_glass(&self, url: &str) -> bool {
        let state = self.0.borrow();
        let mut ready = state.ready.iter();
        ready.any(|e| e.key.2 && e.key.1 == GLASS_EDGE && e.key.0 == url && e.image.is_some())
    }

    /// A title's logo, against the left edge.
    pub(super) fn logo(&self, cache: ImageCache, url: String, edge: u32) -> Canvas<()> {
        self.sharp(cache, url, edge, contain_left)
    }

    /// A title's logo, in the middle of its place.
    pub(super) fn middle_logo(&self, cache: ImageCache, url: String, edge: u32) -> Canvas<()> {
        self.sharp(cache, url, edge, |bounds, picture| {
            ObjectFit::Contain.get_bounds(bounds, picture)
        })
    }

    /// A picture with fine lines: made for exactly the place it has. Until it is, and while that
    /// changes, the one that fits in `edge` stands for it.
    fn sharp(
        &self,
        cache: ImageCache,
        url: String,
        edge: u32,
        place: impl Fn(Bounds<Pixels>, Size<DevicePixels>) -> Bounds<Pixels> + 'static,
    ) -> Canvas<()> {
        let state = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window: &mut Window, cx| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                let key = (url.clone(), edge, false);
                let Some(still) = state.look_for(key.clone(), true, &cache, cx) else {
                    return;
                };
                let scale = window.scale_factor();
                let own = state.made_for(&url, place_of(bounds, scale), &cache, cx);
                let (data, exact) = match own.filter(|_| !state.moves(&key)) {
                    Some((data, exact)) => (data, exact),
                    None => (still, false),
                };
                let mut placement = place(bounds, data.size(0));
                if exact {
                    placement = on_pixels(placement, data.size(0), scale);
                }
                let _ = window.paint_image(bounds, placement, px(0.).into(), data, 0, false);
            },
        )
    }

    fn moves(&self, key: &Key) -> bool {
        let state = self.0.borrow();
        state.ready.iter().any(|e| e.key == *key && e.moving.is_some())
    }

    /// The picture made for this place and whether it is that one, not one for a place of another
    /// size. One is made at a time: a window that is made larger asks for many.
    fn made_for(
        &self,
        url: &str,
        place: u32,
        cache: &ImageCache,
        cx: &mut App,
    ) -> Option<(Arc<RenderImage>, bool)> {
        let key = (url.to_owned(), place, false);
        let ask = {
            let state = self.0.borrow();
            let busy = || state.pending.iter().any(|key| key.0 == url && key.1 & PLACE != 0);
            state.ready.iter().any(|e| e.key == key) || !busy()
        };
        if ask && let Some(image) = self.look_for(key, true, cache, cx) {
            return Some((image, true));
        }
        let mut state = self.0.borrow_mut();
        let frame = state.frame;
        let mut others = state.ready.iter_mut().rev();
        let other = others.find(|e| e.key.0 == url && e.key.1 & PLACE != 0 && e.image.is_some())?;
        other.frame = frame;
        Some((other.image.clone()?, false))
    }

    /// Gets a picture ready that is not on screen yet.
    pub(super) fn prepare(&self, cache: ImageCache, url: String, edge: u32) -> Canvas<()> {
        let state = self.clone();
        canvas(
            |_, _, _| (),
            move |_, (), _, cx| {
                state.lookup((url, edge, false), &cache, cx);
            },
        )
        .absolute()
        .size_0()
    }
    /// The same for the logo of a title.
    pub(super) fn prepare_logo(&self, cache: ImageCache, url: String, edge: u32) -> Canvas<()> {
        let state = self.clone();
        canvas(
            |_, _, _| (),
            move |_, (), _, cx| {
                state.look_for((url, edge, false), true, &cache, cx);
            },
        )
        .absolute()
        .size_0()
    }

    fn placed(
        &self,
        cache: ImageCache,
        key: Key,
        corners: gpui::Corners<gpui::Pixels>,
        place: impl Fn(Bounds<Pixels>, Size<DevicePixels>) -> Bounds<Pixels> + 'static,
    ) -> Canvas<()> {
        let state = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window: &mut Window, cx| {
                if !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                if let Some(still) = state.lookup(key.clone(), &cache, cx) {
                    let plays = match state.1 {
                        Plays::Never => false,
                        Plays::Under => bounds.contains(&window.mouse_position()),
                        Plays::Always => true,
                    };
                    let data = state.frame(&key, still, plays && window.is_window_active(), cx);
                    let placement = place(bounds, data.size(0));
                    let _ = window.paint_image(bounds, placement, corners, data, 0, false);
                }
            },
        )
    }
}
thread_local! {
    /// What `bundled` made: each for a place of its own size.
    static BUNDLED: RefCell<std::collections::HashMap<(&'static str, u32), Arc<RenderImage>>> = RefCell::default();
}
/// A picture that comes with the app, in the middle of its place and made for its size.
pub(super) fn bundled(path: &'static str) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window: &mut Window, cx| {
            let scale = window.scale_factor();
            let place = place_of(bounds, scale);
            let known = BUNDLED.with_borrow(|made| made.get(&(path, place)).cloned());
            let made = || {
                let file = cx.asset_source().load(path).ok()??;
                let picture = image::load_from_memory(&file).ok()?;
                let to = scale::fit((picture.width(), picture.height()), room_of(place));
                let made = drawable(scale::scaled(picture, to));
                BUNDLED.with_borrow_mut(|all| all.insert((path, place), made.clone()));
                Some(made)
            };
            if let Some(data) = known.or_else(made) {
                let placement = ObjectFit::Contain.get_bounds(bounds, data.size(0));
                let placement = on_pixels(placement, data.size(0), scale);
                let _ = window.paint_image(placement, placement, px(0.).into(), data, 0, false);
            }
        },
    )
}
/// GPUI takes blue first.
fn drawable(mut picture: image::RgbaImage) -> Arc<RenderImage> {
    for p in picture.pixels_mut() {
        p.0.swap(0, 2)
    }
    Arc::new(RenderImage::new([image::Frame::new(picture)]))
}
struct Decoded {
    bytes: usize,
    /// It came larger than it was made.
    larger: bool,
    moving: Option<Arc<[u8]>>,
    image: Arc<RenderImage>,
    dominant_rgb: Option<u32>,
}
/// `rememberPainterDominantColorState`: the color most of the picture has, as the release counts it.
fn detail_swatch(image: &impl image::GenericImageView<Pixel = image::Rgba<u8>>) -> Option<u32> {
    let color = |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0;
        u32::from_be_bytes([a, r, g, b])
    };
    let dominant = nuvio_core::palette::dominant_color_of(color, image.width(), image.height());
    dominant.map(|color| color & 0x00ff_ffff)
}
/// The picture as it is meant to be seen: a camera writes its pictures lying down, and says so.
fn upright(file: &Arc<[u8]>) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    const MOST: u64 = 96 * 1024 * 1024;
    let mut reader = image::ImageReader::new(Cursor::new(file.clone()))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(MOST);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    if decoder.total_bytes() > MOST {
        return None;
    }
    let turned = decoder.orientation().ok();
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned);
    }
    Some(picture)
}
/// `edge` is what the picture is for, and `room` how large it may be.
fn decode(bytes: Vec<u8>, edge: u32, room: u32, blur: bool) -> Option<Decoded> {
    if bytes.len() > 24 * 1024 * 1024 {
        return None;
    }
    if vector::is_svg(&bytes) {
        let image = vector::draw(&bytes, room_of(room))?;
        let bytes = image.as_raw().len();
        return Some(Decoded {
            bytes,
            larger: true,
            moving: None,
            image: drawable(if blur {
                image::imageops::blur(&image, 18.)
            } else {
                image
            }),
            dominant_rgb: None,
        });
    }
    let file: Arc<[u8]> = bytes.into();
    let original = upright(&file)?;
    let from = (original.width(), original.height());
    let mut to = scale::fit(from, room_of(room));
    if edge == WIDE_EDGE && to.0 > from.0 {
        // More pixels than it came with only help up to the usual size.
        let usual = scale::fit(from, room_of(WIDE_EDGE));
        to = if usual.0 > from.0 { usual } else { from };
    }
    let larger = !blur && from.0 > to.0;
    // The color is that of the picture as it came, unless it is larger than it is needed.
    let counts = edge == WIDE_EDGE && !blur;
    let own = (counts && to.0 >= from.0).then(|| detail_swatch(&original));
    let mut image = if blur {
        original.thumbnail(edge, edge).into_rgba8()
    } else {
        scale::scaled(original, to)
    };
    let dominant_rgb = own.or_else(|| counts.then(|| detail_swatch(&image))).flatten();
    if blur {
        let scale = image.width().max(image.height()) as f32 / 384.;
        let strength = if edge == GLASS_EDGE {
            GLASS_BLUR
        } else {
            (18. * scale).clamp(5., 36.)
        };
        image = image::imageops::blur(&image, strength);
    }
    // A page's backdrop and a hidden picture stay still.
    let moving = (edge < WIDE_EDGE && !blur && moving::moves(&file)).then_some(file);
    let bytes = image.as_raw().len() + moving.as_ref().map_or(0, |file| file.len());
    Some(Decoded {
        bytes,
        larger,
        moving,
        image: drawable(image),
        dominant_rgb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn failed(url: &str, frame: u64, again: Instant) -> Entry {
        Entry {
            key: (url.into(), 640, false),
            frame,
            image: None,
            bytes: 0,
            dominant_rgb: None,
            moving: None,
            again: Some((again, 1)),
            room: None,
        }
    }
    #[test]
    fn only_what_the_page_misses_is_asked_for_again() {
        let art = Artwork::default();
        let now = Instant::now();
        let later = now + Duration::from_secs(60);
        {
            let mut state = art.0.borrow_mut();
            state.frame = 8;
            state.ready.push_back(failed("shown", 7, now));
            state.ready.push_back(failed("elsewhere", 3, now));
            state.ready.push_back(failed("soon", 7, later));
        }
        let missed = |now| -> Vec<_> {
            let missed = art.0.borrow().missed(now);
            missed.into_iter().map(|key| key.0.to_string()).collect()
        };
        assert_eq!(missed(now), ["shown"]);
        // The name in the place of a logo asks whether it is there, and that keeps it wanted.
        let url = "elsewhere".to_owned();
        assert_eq!(art.logo_url(Some(&url), 640), None);
        assert_eq!(missed(now), ["shown", "elsewhere"]);
        assert_eq!(missed(later), ["shown", "elsewhere", "soon"]);
        art.0.borrow_mut().frame = 20;
        assert!(missed(later).is_empty());
    }
    #[test]
    fn a_banner_covers_its_frame_and_moves_with_the_page() {
        let frame = Bounds::new(point(px(10.), px(20.)), size(px(1000.), px(500.)));
        let still = Pan {
            x: 0.,
            y: 0.,
            zoom: 1.,
            from_top: false,
        };
        // 16:9 over 2:1 is 62.5 px too tall, a fifth of which goes above.
        let picture = size(DevicePixels(1600), DevicePixels(900));
        let placed = still.cover(frame, picture);
        assert_eq!(placed.origin, point(px(10.), px(7.5)));
        assert_eq!(placed.size, size(px(1000.), px(562.5)));
        let moved = Pan {
            x: -30.,
            y: 40.,
            zoom: 1.1,
            from_top: false,
        }
        .cover(frame, picture);
        assert!((f32::from(moved.center().x) - 480.).abs() < 0.01);
        // Its middle line stays where it was, but for the way it moved.
        let line = |b: Bounds<Pixels>| (270. - f32::from(b.top())) / f32::from(b.size.height);
        let pushed = |b: Bounds<Pixels>| (310. - f32::from(b.top())) / f32::from(b.size.height);
        assert!((line(placed) - pushed(moved)).abs() < 1e-4);
    }
    #[test]
    fn a_picture_of_a_camera_stands_upright() {
        use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
        // Twice as wide as high, with its left half red.
        let lying = image::RgbImage::from_fn(64, 32, |x, _| {
            image::Rgb(if x < 32 { [250, 0, 0] } else { [0, 0, 250] })
        });
        let written = |turned: u8| {
            let mut file = Vec::new();
            let mut encoder = JpegEncoder::new_with_quality(&mut file, 95);
            let exif = [
                b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".as_slice(),
                &[turned],
                b"\0\0\0\0\0\0",
            ];
            encoder.set_exif_metadata(exif.concat()).unwrap();
            encoder
                .write_image(&lying, 64, 32, ExtendedColorType::Rgb8)
                .unwrap();
            upright(&file.into()).unwrap().into_rgb8()
        };
        assert_eq!(written(1).dimensions(), (64, 32));
        // Turned to the right, what was on the left is on top.
        let turned = written(6);
        assert_eq!(turned.dimensions(), (32, 64));
        assert!(turned.get_pixel(16, 8).0[0] > 200 && turned.get_pixel(16, 56).0[2] > 200);
    }
    #[test]
    fn what_is_on_screen_is_not_loaded_again_and_again() {
        let mut state = State {
            frame: 10,
            ..State::default()
        };
        let add = |state: &mut State, n: usize, frame| {
            state.make_room(1024);
            state.bytes += 1024;
            state.ready.push_back(Entry {
                key: (n.to_string(), 384, false),
                frame,
                image: None,
                bytes: 1024,
                dominant_rgb: None,
                moving: None,
                again: None,
                room: None,
            });
        };
        for n in 0..MAX_ITEMS + 50 {
            add(&mut state, n, 10);
        }
        assert_eq!(state.ready.len(), MAX_ITEMS + 50);
        // Another page takes their place.
        state.frame = 12;
        add(&mut state, 9_999, 12);
        assert_eq!(state.ready.len(), MAX_ITEMS);
        assert_eq!(state.bytes, MAX_ITEMS * 1024);
    }
    #[test]
    fn few_pictures_as_wide_as_the_window_stay_once_they_are_out_of_sight() {
        let picture = |edge: u32| {
            let pixels = image::RgbaImage::new(2, 2);
            Entry {
                key: (String::new(), edge, false),
                frame: 0,
                image: Some(Arc::new(RenderImage::new([image::Frame::new(pixels)]))),
                bytes: 16,
                dominant_rgb: None,
                moving: None,
                again: None,
                room: None,
            }
        };
        let mut state = State::default();
        for n in 0..6_u64 {
            let (mut wide, mut card) = (picture(WIDE_EDGE), picture(384));
            // The last two are on screen.
            (wide.frame, card.frame) = (n, n);
            (wide.key.0, card.key.0) = (n.to_string(), n.to_string());
            state.ready.extend([wide, card]);
            state.bytes += 32;
        }
        state.frame = 5;
        assert_eq!(state.make_room(16).len(), 2);
        assert_eq!(state.bytes, 10 * 16);
        let left = |edge| {
            let kept = state.ready.iter().filter(move |entry| entry.key.1 == edge);
            kept.map(|entry| entry.key.0.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(left(WIDE_EDGE), ["2", "3", "4", "5"]);
        assert_eq!(left(384), ["0", "1", "2", "3", "4", "5"]);
    }
    #[test]
    fn episode_spoiler_decode_blurs_without_mutating_the_original() {
        let image = image::RgbaImage::from_fn(64, 24, |x, _| {
            let value = if x < 32 { 0 } else { 255 };
            image::Rgba([value, value, value, 255])
        });
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let original = decode(bytes.get_ref().clone(), 64, 64, false).unwrap();
        let obscured = decode(bytes.into_inner(), 64, 64, true).unwrap();
        let index = (12 * 64 + 31) * 4;
        assert_eq!(original.image.as_bytes(0).unwrap()[index], 0);
        let obscured = obscured.image.as_bytes(0).unwrap();
        assert!(obscured[index] > 80 && obscured[index + 4] < 180);
        assert_eq!(obscured[index + 3], 255);
    }
}
