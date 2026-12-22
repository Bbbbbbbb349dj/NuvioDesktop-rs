//! Release HomeHeroSection: the underlying catalog is never synthesized in production.
use super::{
    view::{button, col, row},
    *,
};
use gpui::{
    Div, FontWeight, MouseButton, ObjectFit, Role, div, linear_color_stop, linear_gradient, point, px, rgb,
    rgba,
};
use nuvio_core::home_catalog::HomeCatalogSettings;
use std::collections::HashSet;
mod feed;
mod hero;
mod hero_meta;
mod pager;
mod progress;
pub(super) use hero::{hero, persistent_background, round_button, shows_hero_slot};

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) use hero::hero_background_color;

#[derive(Default)]
pub(super) struct Home {
    pub(super) trailer_preview: TrailerPreview,
    pub(super) detail_trailer: Option<super::detail_trailer::Modal>,
    pub(super) continue_rows: services::continue_watching::Rows,
    progress: progress::Progress,
    pub(super) continue_resume: Option<super::continue_watching::Resume>,
    pub(super) settings: HomeCatalogSettings,
    catalog_order: Vec<String>,
    pub(super) shelves: Vec<super::home_index::Shelf>,
    placeholder_since: std::cell::Cell<Option<Instant>>,
    pub(super) skeleton_since: std::cell::Cell<Option<Instant>>,
    metadata_fade: std::cell::RefCell<super::hero_fade::HeroFade>,
    pub(super) slides: Vec<MetaPreview>,
    pager: pager::Pager,
    rotation: u64,
    hero_details: hero_meta::Details,
    /// The last color the featured title gave the page.
    swatch: std::cell::Cell<Option<u32>>,
    /// The window is the one in use, and how tall the banner in it is.
    in_front: std::cell::Cell<bool>,
    tall: std::cell::Cell<f32>,
    pub(super) scroll: gpui::ScrollHandle,
    /// Where the page was last drawn, and when it moved there.
    moved: std::cell::Cell<(f32, Option<Instant>)>,
    pub(super) stretch: super::stretch::Stretch,
    pub(super) shelf_scroll: super::home_scroll::HomeScroll,
    pub(super) feed: feed::Feed,
    hero_rails: Vec<Arc<Rail>>,
    pub(super) trailers: bool,
    /// The sound of the trailers behind the featured titles stays as it was last chosen.
    trailer_sound: bool,
    trailer_pending: Option<String>,
    trailer_link_lookup: Option<tokio::task::AbortHandle>,
    pub(super) complete: bool,
    has_catalog_sources: bool,
    setup_failed: bool,
}
impl Home {
    pub(super) fn leave_hero_slot(&mut self) {
        self.placeholder_since.set(None);
        *self.metadata_fade.get_mut() = Default::default();
    }

    pub(super) fn cancel_trailers(&mut self) {
        self.detail_trailer = None;
        self.trailer_preview.cancel();
        self.cancel_trailer_link();
    }
    fn fail_setup(&mut self) {
        self.setup_failed = true;
        self.feed.loading = false;
    }
    fn featured(&self) -> Option<&MetaPreview> {
        self.slides.get(self.pager.index(self.slides.len()))
    }
    /// How far the page is from its top.
    fn scrolled(&self) -> f32 {
        (-f32::from(self.scroll.offset().y)).max(0.)
    }
    pub(super) fn cancel_trailer_link(&mut self) {
        self.trailer_pending = None;
        if let Some(task) = self.trailer_link_lookup.take() {
            task.abort();
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        self.shelf_scroll.reset();
        self.cancel_trailer_link()
    }
}

// Rebuild only when the feed's structure changes, not on paints, scroll or animation.
fn update_shelves(a: &mut Desktop) {
    a.home.shelves = super::home_index::project(
        &a.home.catalog_order,
        a.rails.iter().map(|r| services::settings::catalog_key(&r.catalog)),
        a.home_collections
            .iter()
            .map(|c| (format!("collection_{}", c.id), c.pin_to_top, !c.folders.is_empty())),
    );
}

const PREVIEW_DELAY: Duration = Duration::from_millis(800);
const PREVIEW_MAX: Duration = Duration::from_secs(90);
/// The player's volume goes from 0 to 2, and 1 is the sound as it was recorded.
const FULL_VOLUME: f64 = 1.;
static PREVIEW_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn preview_epoch() -> u64 {
    PREVIEW_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub(super) struct TrailerPreview {
    key: Option<String>,
    epoch: u64,
    request: Option<tokio::task::AbortHandle>,
    listener: Option<gpui::Task<()>>,
    commands: Option<crate::player::Connection>,
    pub(super) file: Option<tempfile::NamedTempFile>,
    pub(super) frame: Option<Arc<gpui::RenderImage>>,
    pub(super) muted: bool,
    pub(super) paused: bool,
    #[cfg(test)]
    pub(super) playback: Option<Arc<nuvio_core::PlayerPlaybackSnapshot>>,
}
impl Default for TrailerPreview {
    fn default() -> Self {
        Self {
            key: None,
            epoch: 0,
            request: None,
            listener: None,
            commands: None,
            file: None,
            frame: None,
            muted: true,
            paused: true,
            #[cfg(test)]
            playback: None,
        }
    }
}
impl TrailerPreview {
    pub(super) fn cancel(&mut self) {
        self.epoch = preview_epoch();
        self.key = None;
        if let Some(request) = self.request.take() {
            request.abort();
        }
        self.listener = None;
        self.commands = None;
        self.file = None;
        #[cfg(test)]
        {
            self.playback = None;
        }
    }
    fn drop_frame(&mut self, cx: &mut Context<Player>) {
        if let Some(frame) = self.frame.take() {
            cx.drop_image(frame, None);
        }
    }
}
impl Drop for TrailerPreview {
    fn drop(&mut self) {
        if let Some(request) = self.request.take() {
            request.abort();
        }
    }
}

impl Player {
    pub(crate) fn end_home_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = self.desktop.as_mut() {
            a.home.detail_trailer = None;
            if a.home.trailer_preview.key.is_some() {
                a.home.trailer_preview.cancel();
            }
            a.home.trailer_preview.drop_frame(cx);
        }
    }

    pub(super) fn sync_home_preview(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.follow_window(window, cx);
        let Some(a) = self.desktop.as_ref() else { return };
        if let Some(modal) = &a.home.detail_trailer {
            if !window.is_window_active() || self.commands.is_some() || !modal.matches(&a.page) {
                self.end_home_preview(cx);
            }
            return;
        }
        let viewport = window.viewport_size();
        let height = hero::dimensions(viewport.width.into(), viewport.height.into()).0;
        let active = window.is_window_active()
            && self.commands.is_none()
            && matches!(a.page, Page::Section(Section::Home))
            && a.home.trailers
            && a.home.settings.hero_enabled
            && a.home.pager.settled(Instant::now())
            && a.home.scrolled() < height * 0.35;
        let choice = active.then(|| a.home.featured()).flatten();
        let Some((item, data)) = choice.zip(a.data.as_ref()) else {
            self.end_home_preview(cx);
            return;
        };
        let key = item.stable_key();
        if a.home.trailer_preview.key.as_deref() == Some(key.as_str()) {
            return;
        }
        let item = item.clone();
        let data = data.clone();
        self.end_home_preview(cx);
        self.request_trailer(key, item, data, None, cx);
    }

    pub(super) fn request_trailer(
        &mut self,
        key: String,
        item: MetaPreview,
        data: services::Data,
        selected: Option<nuvio_core::meta::MetaTrailer>,
        cx: &mut Context<Self>,
    ) {
        let detail = selected.is_some();
        let home = &mut self.app().home;
        let muted = detail || !home.trailer_sound;
        let preview = &mut home.trailer_preview;
        preview.muted = muted;
        preview.paused = true;
        preview.key = Some(key);
        preview.epoch = preview_epoch();
        let epoch = preview.epoch;
        let request = rt().spawn(async move {
            if !detail {
                tokio::time::sleep(PREVIEW_DELAY).await;
            }
            tokio::time::timeout(Duration::from_secs(9), async {
                match selected.as_ref() {
                    Some(selected) => data.direct_trailer(&item, Some(selected)).await,
                    None => data.home_preview(&item).await,
                }
            })
            .await
            .ok()?
            .ok()?
        });
        preview.request = Some(request.abort_handle());
        cx.spawn(async move |entity, cx| {
            let file = request.await.ok().flatten();
            let _ = entity.update(cx, |v, cx| {
                if v.commands.is_some() {
                    return;
                }
                let Some(a) = v.desktop.as_mut().filter(|a| active_preview(a, epoch)) else {
                    return;
                };
                a.home.trailer_preview.request = None;
                if let Some(file) = file {
                    v.start_home_preview(epoch, file, cx);
                } else if let Some(modal) = a.home.detail_trailer.as_mut() {
                    modal.unavailable = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_home_preview(&mut self, epoch: u64, file: tempfile::NamedTempFile, cx: &mut Context<Self>) {
        use crate::player::{Command, open_config};
        let Some(source) = file.path().to_str() else {
            self.preview_open_failed(cx);
            return;
        };
        let Ok((commands, mut output)) = open_config(nuvio_core::PlayerInitConfig {
            source_url: source.to_owned(),
            play_when_ready: false,
            decoder_priority: nuvio_core::DecoderPriority::Software,
            ..Default::default()
        }) else {
            self.preview_open_failed(cx);
            return;
        };
        // Always start paused. The decoder sees volume before its first resume command.
        let preview = &mut self.app().home.trailer_preview;
        let volume = if preview.muted { 0. } else { FULL_VOLUME };
        if commands.try_send(Command::Volume(volume)).is_err() {
            self.preview_open_failed(cx);
            return;
        }
        if let Some(viewport) = crate::presentation::Viewport::new([640., 360.], 1., false) {
            commands.set_viewport(viewport);
        }
        preview.commands = Some(commands);
        preview.file = Some(file);
        let started = Instant::now();
        preview.listener = Some(cx.spawn(async move |entity, cx| {
            let mut resumed = false;
            while output.changed().await.is_ok() {
                let latest = output.borrow_and_update().clone();
                let more = entity
                    .update(cx, |v, cx| {
                        if v.commands.is_some() {
                            return false;
                        }
                        let Some(a) = v.desktop.as_mut().filter(|a| active_preview(a, epoch)) else {
                            return false;
                        };
                        let preview = &mut a.home.trailer_preview;
                        preview.paused = latest.playback.paused;
                        #[cfg(test)]
                        {
                            preview.playback = Some(latest.playback.clone());
                        }
                        if latest.error.is_some() || latest.playback.ended || started.elapsed() > PREVIEW_MAX
                        {
                            if let Some(modal) = a.home.detail_trailer.as_mut() {
                                modal.unavailable = latest.error.is_some();
                                modal.ended = !modal.unavailable;
                            }
                            preview.commands = None;
                            preview.file = None;
                            preview.drop_frame(cx);
                            cx.notify();
                            return false;
                        }
                        if !resumed && latest.playback.duration_ms > 0 && !latest.playback.loading {
                            resumed = preview
                                .commands
                                .as_ref()
                                .is_some_and(|c| c.try_send(Command::SetPaused(false)).is_ok());
                        }
                        if let Some(frame) = latest.frame
                            && preview.frame.as_ref().is_none_or(|old| old.id != frame.id)
                        {
                            preview.drop_frame(cx);
                            preview.frame = Some(frame);
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        }));
    }

    fn preview_open_failed(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.app().home.detail_trailer.as_mut() {
            modal.unavailable = true;
            cx.notify();
        }
    }

    pub(super) fn pause_detail_trailer(&mut self, paused: bool, cx: &mut Context<Self>) {
        let preview = &mut self.app().home.trailer_preview;
        if let Some(commands) = &preview.commands
            && commands
                .try_send(crate::player::Command::SetPaused(paused))
                .is_ok()
        {
            preview.paused = paused;
            cx.notify();
        }
    }

    pub(super) fn toggle_preview_audio(&mut self, cx: &mut Context<Self>) {
        let home = &mut self.app().home;
        let preview = &mut home.trailer_preview;
        let volume = if preview.muted { FULL_VOLUME } else { 0. };
        if let Some(commands) = &preview.commands
            && commands.try_send(crate::player::Command::Volume(volume)).is_ok()
        {
            preview.muted = !preview.muted;
            if home.detail_trailer.is_none() {
                home.trailer_sound = !preview.muted;
            }
            cx.notify();
        }
    }
}

fn active_preview(a: &Desktop, epoch: u64) -> bool {
    a.home.trailer_preview.epoch == epoch
        && (matches!(a.page, Page::Section(Section::Home))
            || a.home
                .detail_trailer
                .as_ref()
                .is_some_and(|modal| modal.matches(&a.page)))
}

// Kotlin Random(seed), used for the upstream deterministic catalog presentation order only.
struct Shuffle {
    v: [u32; 5],
    add: u32,
}
impl Shuffle {
    fn new(seed: i32) -> Self {
        let x = seed as u32;
        let y = (seed >> 31) as u32;
        let mut s = Self {
            v: [x, y, 0, 0, !x],
            add: (x << 10) ^ (y >> 4),
        };
        for _ in 0..64 {
            s.next();
        }
        s
    }
    fn next(&mut self) -> u32 {
        let [x, y, z, w, v] = self.v;
        let t = x ^ (x >> 2);
        let n = t ^ (t << 1) ^ v ^ (v << 4);
        self.v = [y, z, w, v, n];
        self.add = self.add.wrapping_add(362437);
        n.wrapping_add(self.add)
    }
    fn below(&mut self, n: u32) -> usize {
        if n.is_power_of_two() {
            return (self.next() >> (32 - n.ilog2())) as usize;
        }
        loop {
            let bits = self.next() >> 1;
            let r = bits % n;
            if bits.wrapping_sub(r).wrapping_add(n - 1) as i32 >= 0 {
                return r as usize;
            }
        }
    }
}
fn slides(rails: &[Arc<Rail>], settings: &HomeCatalogSettings) -> Vec<MetaPreview> {
    if !settings.hero_enabled {
        return vec![];
    }
    let mut keys: Vec<_> = rails
        .iter()
        .map(|r| format!("{}|", services::settings::catalog_key(&r.catalog)))
        .collect();
    keys.sort();
    let hash = keys
        .join("|")
        .encode_utf16()
        .fold(0_i32, |h, u| h.wrapping_mul(31).wrapping_add(i32::from(u)));
    let mut rnd = Shuffle::new(hash.wrapping_abs().wrapping_add(1));
    let mut seen = HashSet::new();
    let mut items: Vec<_> = rails
        .iter()
        .flat_map(|r| &r.items)
        .filter(|m| seen.insert(m.stable_key()))
        .collect();
    for i in (1..items.len()).rev() {
        let swap = rnd.below((i + 1) as u32);
        items.swap(i, swap)
    }
    items.into_iter().take(8).cloned().collect()
}
impl Desktop {
    /// What the rows on screen call the title with this id.
    pub(super) fn title_on_home(&self, id: &str) -> String {
        let opened = match &self.page {
            Page::Catalog(rail) => Some(rail),
            _ => None,
        };
        let mut items = self.rails.iter().chain(opened).flat_map(|rail| &rail.items);
        items
            .find(|item| item.id == id)
            .map_or(String::new(), |item| item.name.clone())
    }
}

/// `sectionTitle`: the title the profile gave the row, a server's own, or the catalog's name with
/// what it holds.
pub(super) fn row_title(rail: &Rail, settings: &HomeCatalogSettings, cx: &gpui::App) -> String {
    use crate::locale::tr;
    if let Some(title) = services::home::custom_title(rail, settings) {
        return title;
    }
    let entry = &rail.catalog.entry;
    if let Some(server) = services::media_servers::home::resumed(&rail.catalog) {
        return format!("{server} · {}", tr(cx, "servers_resume_row", "Continue watching"));
    }
    let name = match entry.name.trim() {
        "" => rail.catalog.manifest.name.trim(),
        name => name,
    };
    let server = services::media_servers::home::connection(&rail.catalog).is_some();
    if server || !settings.show_catalog_type || entry.kind.is_empty() {
        return name.into();
    }
    let kind = match entry.kind.trim().to_lowercase().as_str() {
        "movie" => tr(cx, "media_movies", "Movies").to_owned(),
        "series" => tr(cx, "media_series", "Series").to_owned(),
        "anime" => tr(cx, "media_anime", "Anime").to_owned(),
        "channel" => tr(cx, "media_channels", "Channels").to_owned(),
        "tv" => tr(cx, "media_tv", "TV").to_owned(),
        _ => hero_meta::capitalized(&entry.kind),
    };
    let args = [name, &kind].map(crate::locale_format::Arg::Text);
    crate::locale_format::text(cx, "home_catalog_default_title", "%1$s - %2$s", &args)
}
pub(super) fn padding(width: f32) -> f32 {
    if width >= 1440. {
        32.
    } else if width >= 1024. {
        28.
    } else if width >= 768. {
        24.
    } else {
        16.
    }
}
/// `HomeSkeletonRow`: a title block and enough posters to overflow the row.
pub(super) fn skeleton_row(a: &Desktop, width: f32, pad: f32, cx: &Context<Player>) -> Div {
    let since = &a.home.skeleton_since;
    let started = since.get().unwrap_or_else(|| cx.background_executor().now());
    since.set(Some(started));
    let block = move |radius| super::hero_placeholder::skeleton(radius, started, true);
    let style = a.data.as_ref().map(|d| &d.poster);
    let landscape = style.is_some_and(|s| s.catalog_landscape_mode_enabled);
    let labels = !style.is_some_and(|s| s.hide_labels_enabled);
    let radius = style.map_or(12., |s| s.corner_radius_dp.clamp(0, 32) as f32);
    let edge = super::poster_shelf::look(a).width;
    let height = super::poster_shelf::look(a).height;
    let mut posters = div().flex().gap(px(10.)).overflow_hidden();
    for _ in 0..((width - pad).max(0.) / (edge + 10.)) as usize + 2 {
        let mut poster = div()
            .flex_none()
            .w(px(edge))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().h(px(height)).child(block(radius)));
        if labels {
            poster = poster.child(div().w(px(edge * 0.82)).h(px(16.)).child(block(6.)));
            if !landscape {
                poster = poster.child(div().w(px(edge * 0.46)).h(px(12.)).child(block(6.)));
            }
        }
        posters = posters.child(poster);
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .pl(px(pad))
        .pb(px(12.))
        .child(
            div()
                .h(px(32.))
                .flex()
                .items_center()
                .child(div().w(px(128.)).h(px(16.)).child(block(6.))),
        )
        .child(posters)
}

pub(super) fn empty_card(a: &Desktop, pad: f32, cx: &Context<Player>) -> Option<Div> {
    let h = &a.home;
    if h.feed.loading
        || (!h.complete && !h.setup_failed)
        || !a.rails.is_empty()
        || !h.slides.is_empty()
        || a.home_collections.iter().any(|c| !c.folders.is_empty())
    {
        return None;
    }
    let failure = h.setup_failed || !h.feed.failed.is_empty();
    let no_sources = !h.has_catalog_sources && !failure;
    if !no_sources && (!h.continue_rows.items.is_empty() || !h.continue_rows.upcoming.is_empty()) {
        return None;
    }
    let (title, message) = if failure {
        (
            crate::locale::tr(cx, "home_load_failed_title", "Could not load Home"),
            "Some Home catalogs could not be loaded.",
        )
    } else if no_sources {
        (
            crate::locale::tr(cx, "home_empty_no_sources_title", "No sources available"),
            crate::locale::tr(
                cx,
                "home_empty_no_sources_message",
                "No enabled sources are available for Home.",
            ),
        )
    } else {
        (
            crate::locale::tr(cx, "home_empty_no_rows_title", "No catalogs available"),
            crate::locale::tr(
                cx,
                "home_empty_no_rows_message",
                "Your enabled addons do not provide catalogs that can be shown on Home.",
            ),
        )
    };
    let palette = super::shell::colors(a);
    let mut surface = col()
        .p(px(18.))
        .rounded(px(24.))
        .gap(px(8.))
        .bg(rgb(palette.background_card.to_rgb_u32()))
        .child(
            div()
                .text_size(px(18.))
                .line_height(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            super::view::muted(message)
                .text_size(px(15.))
                .line_height(px(22.)),
        );
    if failure {
        let retry = button(
            "retry-home-load",
            crate::locale::tr(cx, "action_retry", "Retry"),
            cx,
            |v, cx| {
                if !v.app().home.feed.loading {
                    v.refresh_home(true, cx);
                }
            },
        )
        .mt(px(8.))
        .h(px(52.))
        .rounded(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(palette.secondary.to_rgb_u32()))
        .text_color(rgb(palette.on_secondary.to_rgb_u32()))
        .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, _, cx| {
            if !e.is_held
                && matches!(e.keystroke.key.as_str(), "enter" | "space")
                && !v.app().home.feed.loading
            {
                v.refresh_home(true, cx);
                cx.stop_propagation();
            }
        }));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let retry = retry.relative().child(
            gpui::canvas(|_, _, _| (), |b, _, _, _| HOME_RETRY_BOUNDS.set(Some(b)))
                .absolute()
                .inset_0(),
        );
        surface = surface.child(retry);
    }
    Some(div().px(px(pad)).child(surface))
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static HOME_RETRY_BOUNDS: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
    static HOME_HERO_DETAILS_BOUNDS: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}

impl Player {
    /// The title on screen stays there while it is one of the new ones.
    fn set_home_slides(&mut self, slides: Vec<MetaPreview>, cx: &mut Context<Self>) {
        let home = &mut self.app().home;
        let keys = |slides: &[MetaPreview]| slides.iter().map(MetaPreview::stable_key).collect::<Vec<_>>();
        let (old, new) = (keys(&home.slides), keys(&slides));
        let shown = home.featured().map(MetaPreview::stable_key);
        home.slides = slides;
        if old != new {
            let place = new.iter().position(|key| Some(key) == shown.as_ref());
            home.pager.place(place.unwrap_or(0));
            if place.is_none() {
                home.cancel_trailer_link();
            }
        }
        self.load_hero_details(cx);
    }

    fn open_home_trailer(&mut self, item: MetaPreview, cx: &mut Context<Self>) {
        let a = self.app();
        let k = item.stable_key();
        if !a.home.trailers
            || a.home.trailer_pending.is_some()
            || !matches!(a.page, Page::Section(Section::Home))
        {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        a.home.trailer_pending = Some(k.clone());
        let route = a.generation;
        let work = rt().spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(8), data.meta(&item.kind, &item.id))
                .await
                .ok()?
                .ok()?;
            services::home::public_trailer_url(&result.trailers)
        });
        self.app().home.trailer_link_lookup = Some(work.abort_handle());
        cx.spawn(async move |weak, cx| {
            let Ok(url) = work.await else { return };
            let _ = weak.update(cx, |v, cx| {
                let Some(a) = v
                    .desktop
                    .as_mut()
                    .filter(|a| a.generation == route && matches!(a.page, Page::Section(Section::Home)))
                else {
                    return;
                };
                if a.home.trailer_pending.as_deref() != Some(&k) {
                    return;
                }
                a.home.trailer_pending = None;
                a.home.trailer_link_lookup = None;
                if a.home.featured().is_some_and(|m| m.stable_key() == k) {
                    if let Some(url) = url {
                        cx.open_url(&url)
                    } else {
                        a.notice = Some("No public trailer link is available for this title.".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
pub(super) fn background_mode(raw: &str) -> nuvio_core::meta_screen::MetaScreenBackgroundMode {
    use nuvio_core::meta_screen::MetaScreenBackgroundMode as Mode;
    match raw {
        "Cinematic" => Mode::Cinematic,
        "DominantColor" => Mode::DominantColor,
        _ => Mode::Normal,
    }
}

fn base_background(a: &Desktop) -> u32 {
    if a.appearance.amoled {
        0
    } else {
        super::shell::colors(a).background.to_rgb_u32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kotlin_shuffle_is_stable_and_uses_upper_bits() {
        let mut r = Shuffle::new(1);
        let x: Vec<_> = (0..128).map(|_| r.below(7)).collect();
        assert!(x.iter().all(|n| *n < 7));
        let mut r2 = Shuffle::new(1);
        assert_eq!(x[0], r2.below(7));
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod native_fixture {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, size};
    fn action<R>(
        app: &mut HeadlessAppContext,
        w: WindowHandle<Player>,
        call: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(w.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, call)
        })
        .unwrap()
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_home_hero_direct_trailer() {
        test_direct_trailer(false);
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_details_direct_trailer() {
        test_direct_trailer(true);
    }

    fn test_direct_trailer(details: bool) {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            sync::atomic::{AtomicBool, Ordering},
        };
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let fixture = base.join(if details {
            "details-direct-trailer"
        } else {
            "home-hero-trailer"
        });
        let clip = base.join("clip.mp4");
        let bytes = std::fs::read(&clip).unwrap();
        let data = rt()
            .block_on(Host::configured(&fixture, "", "").unwrap().select(1, ""))
            .unwrap();
        let initial_progress = data.db.watch_progress_payload(data.profile).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let installed = nuvio_addons::parse_manifest(&format!("{url}/manifest.json"),
            r#"{"id":"fixture.hero","name":"Fixture trailer","version":"1.0.0","types":["movie"],"resources":["catalog","meta","stream"],"catalogs":[{"type":"movie","id":"featured","name":"Fixture trailers"}]}"#)
            .unwrap();
        data.addons().install_inspected(installed, true).unwrap();
        data.set_home_trailer_links(!details).unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let network_done = done.clone();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let requests = seen.clone();
        let worker = std::thread::spawn(move || {
            let start = Instant::now();
            while !network_done.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(30) {
                let Ok((mut stream, _)) = server.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut req = String::new();
                if reader.read_line(&mut req).unwrap_or_default() == 0 {
                    continue;
                }
                let path = req.split_whitespace().nth(1).unwrap().to_owned();
                requests.lock().unwrap().push(path.clone());
                let mut line = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    assert!(!line.to_ascii_lowercase().starts_with("authorization:"));
                }
                let uri = format!("{url}/direct.mp4");
                let json = if path.starts_with("/stream/") {
                    serde_json::json!({"streams":[{"name":"Film","url":uri}]}).to_string()
                } else if path.starts_with("/meta/movie/tt1024") {
                    serde_json::json!({"meta":{"id":"tt1024","type":"movie","name":"Synthetic trailer","trailerStreams":[{"url":uri},{"ytId":"abcdefghijk"}]}}).to_string()
                } else {
                    serde_json::json!({"metas":[{"id":"tt1024","type":"movie","name":"Synthetic trailer"}]})
                        .to_string()
                };
                let (kind, body) = if path == "/direct.mp4" {
                    ("video/mp4", bytes.as_slice())
                } else {
                    ("application/json", json.as_bytes())
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(body);
            }
        });
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut player = Player::new(w, cx);
                    player.start_host(move || Host::configured(&fixture, "", ""), cx);
                    player
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        app.update_window(win.into(), |_, window, _| window.activate_window())
            .unwrap();
        let wait_for = |app: &mut HeadlessAppContext, label: &str, check: fn(&Desktop) -> bool| {
            let start = Instant::now();
            loop {
                app.run_until_parked();
                app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                    .unwrap();
                if action(app, win, |p, _| check(p.desktop.as_ref().unwrap())) {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(10), "{label}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let open_card = |app: &mut HeadlessAppContext| {
            action(app, win, |p, cx| {
                p.app().series_ui.page_scroll.scroll_to_bottom();
                cx.notify();
            });
            app.update_window(win.into(), |_, w, cx| {
                let position = gpui::point(px(148.), px(460.));
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: gpui::MouseButton::Left,
                        position,
                        modifiers: Default::default(),
                        click_count: 1,
                    }),
                    cx,
                );
            })
            .unwrap();
            wait_for(app, "clicking the Details trailer card opens the modal", |a| {
                a.home.detail_trailer.is_some()
            });
        };
        if details {
            wait_for(&mut app, "Home is ready", |a| {
                a.data.is_some() && matches!(a.page, Page::Section(Section::Home))
            });
            action(&mut app, win, |p, cx| {
                p.open_details("movie".into(), "tt1024".into(), cx)
            });
            wait_for(
                &mut app,
                "Details loads real provider trailers",
                |a| matches!(&a.page, Page::Details(m) if m.trailers.len() == 2),
            );
            assert!(
                !seen.lock().unwrap().iter().any(|path| path == "/direct.mp4"),
                "Details must be explicit, not autoplay"
            );
            open_card(&mut app);
        }
        let wait_preview = |app: &mut HeadlessAppContext| {
            let start = Instant::now();
            loop {
                app.run_until_parked();
                let state = app
                    .update_window(win.into(), |root, w, cx| {
                        w.draw(cx).clear(cx);
                        let p = root.downcast::<Player>().ok().unwrap().read(cx);
                        let a = p.desktop.as_ref().unwrap();
                        (
                            w.is_window_active(),
                            a.home.slides.len(),
                            a.home.trailer_preview.key.is_some(),
                            a.home.trailer_preview.commands.is_some(),
                            a.home.trailer_preview.frame.is_some(),
                            a.home
                                .trailer_preview
                                .playback
                                .as_ref()
                                .map(|p| (p.position_ms, p.volume_level)),
                        )
                    })
                    .unwrap();
                if state.4
                    && state
                        .5
                        .is_some_and(|(position, volume)| position > 300 && volume == 0.)
                {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(12),
                    "Home trailer state: {state:?}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait_preview(&mut app);
        let verify = |p: &mut Player, _cx: &mut Context<Player>| {
            assert!(p.commands.is_none());
            assert!(p.output.frame.is_none());
            let preview = &p.app().home.trailer_preview;
            assert!(preview.muted && preview.file.is_some());
        };
        action(&mut app, win, verify);
        if details {
            let image = app.capture_screenshot(win.into()).unwrap();
            assert!(
                image.get_pixel(500, 300).0[..3].iter().any(|c| *c > 35),
                "native preview video is painted"
            );
            image.save(base.join("details-direct-trailer.png")).unwrap();
            let temp_path = action(&mut app, win, |p, _| {
                p.app()
                    .home
                    .trailer_preview
                    .file
                    .as_ref()
                    .unwrap()
                    .path()
                    .to_owned()
            });
            app.update_window(win.into(), |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
            })
            .unwrap();
            wait_for(&mut app, "Escape closes only the trailer", |a| {
                matches!(a.page, Page::Details(_))
                    && a.home.detail_trailer.is_none()
                    && a.home.trailer_preview.frame.is_none()
            });
            assert!(!temp_path.exists(), "modal teardown removes preview media");
            open_card(&mut app);
            wait_preview(&mut app);
            action(&mut app, win, |p, cx| {
                let Page::Details(meta) = p.app().page.clone() else {
                    panic!("expected Details")
                };
                p.streams(meta, "tt1024".into(), cx);
            });
            wait_for(
                &mut app,
                "Streams is still available and dismisses trailer decoding",
                |a| {
                    matches!(&a.page, Page::Streams { rows, .. } if !rows.is_empty())
                        && a.home.detail_trailer.is_none()
                        && a.home.trailer_preview.file.is_none()
                        && a.home.trailer_preview.frame.is_none()
                },
            );
            app.update_window(win.into(), |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
            })
            .unwrap();
            wait_for(&mut app, "Streams returns to Details", |a| {
                matches!(a.page, Page::Details(_))
            });
            assert_eq!(
                data.db.watch_progress_payload(data.profile).unwrap(),
                initial_progress
            );
            done.store(true, Ordering::Relaxed);
            worker.join().unwrap();
            return;
        }
        let capture = app.capture_screenshot(win.into()).unwrap();
        assert_ne!(capture.get_pixel(800, 200).0, [13, 13, 13, 255]);
        capture.save(base.join("home-direct-trailer.png")).unwrap();
        assert!(seen.lock().unwrap().iter().any(|path| path == "/direct.mp4"));

        action(&mut app, win, |p, cx| {
            p.app().home.slides.push(MetaPreview {
                id: "tt2048".into(),
                kind: "movie".into(),
                name: "Synthetic title without a direct trailer".into(),
                ..Default::default()
            });
            p.slide(1, cx);
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        action(&mut app, win, |p, _| {
            let trailer = &p.app().home.trailer_preview;
            assert!(trailer.commands.is_none() && trailer.file.is_none() && trailer.frame.is_none());
        });
        action(&mut app, win, |p, cx| p.slide(-1, cx));
        wait_preview(&mut app);
        action(&mut app, win, |p, cx| p.section(Section::Settings, cx));
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        action(&mut app, win, |p, _| {
            let preview = &p.app().home.trailer_preview;
            assert!(preview.commands.is_none() && preview.file.is_none() && preview.frame.is_none());
        });
        action(&mut app, win, |p, cx| p.section(Section::Home, cx));
        wait_preview(&mut app);
        action(&mut app, win, |p, cx| {
            p.open_config(
                nuvio_core::PlayerInitConfig {
                    source_url: clip.to_string_lossy().into_owned(),
                    ..Default::default()
                },
                "Independent local foreground media".into(),
                cx,
            );
            assert!(p.commands.is_some(), "foreground player still available");
            let preview = &p.app().home.trailer_preview;
            assert!(preview.commands.is_none() && preview.file.is_none() && preview.frame.is_none());
            p.stop(cx);
        });
        assert_eq!(
            data.db.watch_progress_payload(data.profile).unwrap(),
            initial_progress
        );
        done.store(true, Ordering::Relaxed);
        worker.join().unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_home_retry_recovers_to_hero_details() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            sync::atomic::{AtomicBool, Ordering},
        };
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let server = format!("http://{}", socket.local_addr().unwrap());
        let recovering = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (healthy, stop) = (recovering.clone(), done.clone());
        let worker = std::thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let Ok((mut client, _)) = socket.accept() else {
                    std::thread::sleep(Duration::from_millis(6));
                    continue;
                };
                client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&client);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let route = line.split_whitespace().nth(1).unwrap().to_string();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                let (status, body) = match route.as_str() {
                    "/catalog/movie/featured.json" if !healthy.load(Ordering::Acquire) => ("200 OK", "{"),
                    "/catalog/movie/featured.json" => (
                        "200 OK",
                        r#"{"metas":[{"id":"tt0000043","type":"movie","name":"Recovered hero"}]}"#,
                    ),
                    "/meta/movie/tt0000043.json" => (
                        "200 OK",
                        r#"{"meta":{"id":"tt0000043","type":"movie","name":"Recovered Details","description":"Local fixture only."}}"#,
                    ),
                    _ => ("404 Not Found", "{}"),
                };
                let _ = write!(
                    client,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let host = Host::Local(db);
        let fixture = rt().block_on(host.select(1, "")).unwrap();
        let manifest = nuvio_addons::parse_manifest(
            &format!("{server}/manifest.json"),
            r#"{
            "id":"fixture.recovery","name":"Local Recovery","version":"1.0.0","types":["movie"],
            "resources":["catalog","meta"],"catalogs":[{"type":"movie","id":"featured","name":"Recovery"}]
        }"#,
        )
        .unwrap();
        fixture.addons().install_inspected(manifest, true).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(720.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Ok(host), cx);
                    v
                })
            })
            .unwrap();
        let wait_for = |app: &mut HeadlessAppContext, check: fn(&Desktop) -> bool| {
            let start = Instant::now();
            loop {
                app.run_until_parked();
                if action(app, win, |v, _| v.desktop.as_ref().is_some_and(check)) {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "Timed out in Home recovery fixture"
                );
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        let click = |app: &mut HeadlessAppContext, b: gpui::Bounds<gpui::Pixels>| {
            let position = point(b.left() + b.size.width * 0.5, b.top() + b.size.height * 0.5);
            app.update_window(win.into(), |_, w, cx| {
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        modifiers: Default::default(),
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        modifiers: Default::default(),
                    }),
                    cx,
                );
            })
            .unwrap();
        };
        wait_for(&mut app, |a| {
            !a.home.feed.loading && a.home.feed.failed.len() == 1 && a.rails.is_empty()
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(1000.), px(703.)), cx);
            w.draw(cx).clear(cx);
        })
        .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("home-retry-failure.png"))
            .unwrap();
        recovering.store(true, Ordering::Release);
        click(
            &mut app,
            HOME_RETRY_BOUNDS
                .get()
                .expect("failed Home has a native Retry button"),
        );
        wait_for(&mut app, |a| {
            !a.home.feed.loading
                && a.home.feed.failed.is_empty()
                && a.home.slides.iter().any(|m| m.id == "tt0000043")
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.advance_clock(Duration::from_millis(350));
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        click(
            &mut app,
            HOME_HERO_DETAILS_BOUNDS
                .get()
                .expect("recovered Hero has a Details button"),
        );
        wait_for(&mut app, |a| {
            !a.loading && matches!(&a.page, Page::Details(m) if m.name == "Recovered Details")
        });
        done.store(true, Ordering::Release);
        worker.join().unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_home_progressive_and_route_cancellation() {
        let scratch =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("progressive-home");
        std::fs::create_dir_all(&root).unwrap();
        let prep = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let (release, gate) = std::sync::mpsc::channel();
        let slow = services::home::fixture::source(&prep, "fixture.slow", "Slow", Some(gate));
        let fast = services::home::fixture::source(&prep, "fixture.fast", "Fast", None);
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(990.), px(550.)), cx)
        })
        .unwrap();
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if action(&mut app, win, |v, _| {
                v.app()
                    .rails
                    .iter()
                    .any(|r| r.catalog.manifest.id == "fixture.fast")
            }) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "Fast shelf was blocked by the unreleased slow request"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(action(&mut app, win, |v, _| {
            let a = v.app();
            let shelf = a
                .rails
                .iter()
                .find(|r| r.catalog.manifest.id == "fixture.fast")
                .unwrap();
            a.home.feed.loading && a.home.hero_rails.iter().any(|hero| Arc::ptr_eq(shelf, hero))
        }));
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("home-progressive.png"))
            .unwrap();
        action(&mut app, win, |v, cx| v.section(Section::Library, cx));
        let _ = release.send(());
        fast.join().unwrap();
        slow.join().unwrap();
        app.run_until_parked();
        assert!(action(&mut app, win, |v, _| {
            let a = v.app();
            // The load goes on behind another tab.
            matches!(a.page, Page::Section(Section::Library)) && !a.rails.is_empty()
        }));
    }
}
