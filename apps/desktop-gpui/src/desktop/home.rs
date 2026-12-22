//! Release HomeHeroSection: the underlying catalog is never synthesized in production.
use super::{
    view::{button, col, row},
    *,
};
use gpui::{
    Animation, AnimationExt, Div, FontWeight, MouseButton, ObjectFit, Role, div, linear_color_stop,
    linear_gradient, point, px, rgb, rgba,
};
use nuvio_core::home_catalog::HomeCatalogSettings;
use std::collections::HashSet;
#[derive(Default)]
pub(super) struct Home {
    pub(super) trailer_preview: TrailerPreview,
    pub(super) detail_trailer: Option<super::detail_trailer::Modal>,
    pub(super) continue_rows: services::continue_watching::Rows,
    pub(super) continue_resume: Option<super::continue_watching::Resume>,
    pub(super) continue_actions: Option<super::continue_watching::Actions>,
    pub(super) continue_hold: Option<super::continue_watching::Hold>,

    pub(super) settings: HomeCatalogSettings,
    catalog_order: Vec<String>,
    pub(super) shelves: Vec<super::home_index::Shelf>,
    placeholder_since: std::cell::Cell<Option<Instant>>,
    metadata_fade: std::cell::RefCell<super::hero_fade::HeroFade>,
    pub(super) slides: Vec<MetaPreview>,
    index: usize,
    last_move: Option<Instant>,
    drag: Option<(f32, f32)>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) shelf_scroll: super::home_scroll::HomeScroll,
    generation: u64,
    shelf_positions: Vec<usize>,
    hero_rails: Vec<(usize, Arc<Rail>)>,
    pub(super) trailers: bool,
    trailer_pending: Option<String>,
    trailer_link_lookup: Option<tokio::task::AbortHandle>,
    failed_providers: usize,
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
        self.continue_actions = None;
        self.continue_hold = None;
        self.trailer_preview.cancel();
        self.cancel_trailer_link();
    }
    fn cancel_trailer_link(&mut self) {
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
        let Some(a) = self.desktop.as_ref() else { return };
        if let Some(modal) = &a.home.detail_trailer {
            if !window.is_window_active() || self.commands.is_some() || !modal.matches(&a.page) {
                self.end_home_preview(cx);
            }
            return;
        }
        let viewport = window.viewport_size();
        let height = dimensions(viewport.width.into(), viewport.height.into()).0;
        let active = window.is_window_active()
            && self.commands.is_none()
            && matches!(a.page, Page::Section(Section::Home))
            && a.home.trailers
            && a.home.settings.hero_enabled
            && a.home.drag.is_none()
            && f32::from(a.home.scroll.offset().y) > -height * 0.35;
        let choice = active.then(|| a.home.slides.get(a.home.index)).flatten();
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
        let preview = &mut self.app().home.trailer_preview;
        preview.muted = true;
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
        let volume = if preview.muted { 0. } else { 35. };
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
        let preview = &mut self.app().home.trailer_preview;
        if let Some(commands) = &preview.commands
            && commands
                .try_send(crate::player::Command::Volume(if preview.muted {
                    35.
                } else {
                    0.
                }))
                .is_ok()
        {
            preview.muted = !preview.muted;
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
fn slides(rails: &[(usize, Arc<Rail>)], settings: &HomeCatalogSettings) -> Vec<MetaPreview> {
    if !settings.hero_enabled {
        return vec![];
    }
    let mut keys: Vec<_> = rails
        .iter()
        .map(|(_, r)| format!("{}|", services::settings::catalog_key(&r.catalog)))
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
        .flat_map(|(_, r)| &r.items)
        .filter(|m| seen.insert(m.stable_key()))
        .collect();
    for i in (1..items.len()).rev() {
        let swap = rnd.below((i + 1) as u32);
        items.swap(i, swap)
    }
    items.into_iter().take(8).cloned().collect()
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
fn dimensions(width: f32, height: f32) -> (f32, f32, f32) {
    let u = ((width / height.max(1.) - 2.0) / (32. / 9. - 2.0)).clamp(0., 1.);
    let h = (width * 0.56).clamp(460., 640.);
    let p = padding(width);
    (h + (height - h).max(0.) * u, p + (120. - p) * u, 40. + 152. * u)
}
pub(super) fn empty_card(a: &Desktop, pad: f32, cx: &Context<Player>) -> Option<Div> {
    let h = &a.home;
    if a.loading
        || (!h.complete && !h.setup_failed)
        || !a.rails.is_empty()
        || !h.slides.is_empty()
        || a.home_collections.iter().any(|c| !c.folders.is_empty())
    {
        return None;
    }
    let failure = h.setup_failed || h.failed_providers > 0;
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
                if matches!(v.app().page, Page::Section(Section::Home)) && !v.app().loading {
                    v.section(Section::Home, cx);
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
            if !e.is_held && matches!(e.keystroke.key.as_str(), "enter" | "space") && !v.app().loading {
                v.section(Section::Home, cx);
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
    pub(super) fn start_home(&mut self, data: Data, writes: Vec<ProgressBarrier>, cx: &mut Context<Self>) {
        self.job(
            async move {
                futures::future::join_all(writes).await;
                let plan = match data.native_home_spec() {
                    Ok(plan) => plan,
                    Err(_) => return Ok(None),
                };
                let continue_rows = data.continue_watching().unwrap_or_default();
                Ok(Some((data, plan, continue_rows)))
            },
            cx,
            |v, result, cx| {
                let a = v.app();
                let Some((data, mut plan, continue_rows)) = result else {
                    a.home.setup_failed = true;
                    return;
                };
                a.home.has_catalog_sources = plan.has_catalog_sources;
                a.home.settings = plan.settings.clone();
                a.home.trailers = plan.trailers;
                a.home.last_move = Some(Instant::now());
                a.home.generation = a.home.generation.wrapping_add(1);
                a.home.shelf_scroll.reset();
                a.home_collections = plan.collections.clone();
                a.home.catalog_order = std::mem::take(&mut plan.catalog_order);
                update_shelves(a);
                a.home.continue_rows = continue_rows;
                if plan.collection_error {
                    a.notice = Some("Could not load your saved collections.".into())
                }
                let token = a.generation;
                a.loading = true;
                let (tx, mut rx) = tokio::sync::mpsc::channel(8);
                let worker = rt().spawn(data.home_feed(plan, tx));
                a.job = Some(worker.abort_handle());
                cx.spawn(async move |weak, cx| {
                    while let Some(event) = rx.recv().await {
                        let alive = weak
                            .update(cx, |v, cx| {
                                if v.desktop.as_ref().is_none_or(|a| {
                                    a.generation != token || !matches!(a.page, Page::Section(Section::Home))
                                }) {
                                    return false;
                                }
                                v.apply_home_event(event, cx);
                                true
                            })
                            .unwrap_or(false);
                        if !alive {
                            worker.abort();
                            return;
                        }
                    }
                    let result = worker.await;
                    let _ = weak.update(cx, |v, cx| {
                        let Some(a) = v.desktop.as_mut().filter(|a| {
                            a.generation == token && matches!(a.page, Page::Section(Section::Home))
                        }) else {
                            return;
                        };
                        a.loading = false;
                        a.job = None;
                        a.home.complete = result.is_ok();
                        if result.is_err() {
                            a.home.setup_failed = true;
                            a.notice = Some("Catalog loading was interrupted.".into());
                        } else if a.home.failed_providers > 0 {
                            a.notice = Some(format!("{} catalog requests failed.", a.home.failed_providers))
                        }
                        v.maybe_resume_launch(cx);
                        cx.notify();
                    });
                })
                .detach();
                v.schedule_home_rotation(cx);
            },
        )
    }

    fn set_home_slides(&mut self, slides: Vec<MetaPreview>) {
        let home = &mut self.app().home;
        let old = home.slides.get(home.index).map(MetaPreview::stable_key);
        home.slides = slides;
        home.index = old
            .as_ref()
            .and_then(|k| home.slides.iter().position(|m| m.stable_key() == *k))
            .unwrap_or(0);
        if home.slides.get(home.index).map(MetaPreview::stable_key) != old {
            home.last_move = Some(Instant::now());
            home.cancel_trailer_link();
        }
    }

    fn apply_home_event(&mut self, event: services::home::HomeEvent, cx: &mut Context<Self>) {
        use services::home::HomeEvent::*;
        let a = self.app();
        match event {
            Rail {
                position,
                visible,
                hero,
                rail,
            } => {
                let rail: Arc<services::Rail> = Arc::from(rail);
                if hero && !rail.items.is_empty() {
                    let i = a.home.hero_rails.partition_point(|(p, _)| *p < position);
                    a.home.hero_rails.insert(i, (position, Arc::clone(&rail)));
                }
                if visible && !rail.items.is_empty() {
                    let i = a.home.shelf_positions.partition_point(|p| *p < position);
                    a.home.shelf_positions.insert(i, position);
                    a.rails.insert(i, rail);
                    update_shelves(a);
                }
                if hero {
                    let items = slides(&a.home.hero_rails, &a.home.settings);
                    self.set_home_slides(items);
                }
            }
            Failed => a.home.failed_providers += 1,
            Fallback(items) => self.set_home_slides(items),
        }
        cx.notify();
    }

    pub(super) fn resume_home(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        a.home.cancel_trailer_link();
        let Some(data) = a.data.clone() else { return };
        let writes = a.finishing.clone();
        self.job(
            async move {
                futures::future::join_all(writes).await;
                Ok(data.continue_watching().ok())
            },
            cx,
            |v, rows, cx| {
                if let Some(rows) = rows {
                    v.app().home.continue_rows = rows;
                }
                v.maybe_resume_launch(cx);
                v.schedule_home_rotation(cx);
            },
        );
    }
    fn schedule_home_rotation(&mut self, cx: &mut Context<Self>) {
        let token = self.app().home.generation;
        let route = self.app().generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(8)).await;
                let alive = this
                    .update(cx, |v, cx| {
                        let Some(a) = v.desktop.as_mut() else { return false };
                        if a.home.generation != token
                            || a.generation != route
                            || !matches!(a.page, Page::Section(Section::Home))
                        {
                            return false;
                        }
                        if a.home.slides.len() > 1
                            && a.home.drag.is_none()
                            && a.home.trailer_pending.is_none()
                            && a.home.trailer_preview.commands.is_none()
                            && f32::from(a.home.scroll.offset().y) > -150.
                            && a.home
                                .last_move
                                .is_none_or(|t| t.elapsed() >= Duration::from_secs(8))
                        {
                            a.home.index = (a.home.index + 1) % a.home.slides.len();
                            a.home.last_move = Some(Instant::now());
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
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
                if a.home
                    .slides
                    .get(a.home.index)
                    .is_some_and(|m| m.stable_key() == k)
                {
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
    fn slide(&mut self, direction: isize, cx: &mut Context<Self>) {
        let h = &mut self.app().home;
        if !h.slides.is_empty() {
            h.index = (h.index as isize + direction).rem_euclid(h.slides.len() as isize) as usize;
            h.last_move = Some(Instant::now());
            h.cancel_trailer_link();
            cx.notify()
        }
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

pub(super) fn hero_background_color(a: &Desktop) -> u32 {
    let base = base_background(a);
    let Some(d) = a.data.as_ref() else {
        return base;
    };
    if background_mode(&d.poster.home_background_mode)
        == nuvio_core::meta_screen::MetaScreenBackgroundMode::Normal
    {
        return base;
    }
    let swatch = a
        .home
        .slides
        .get(a.home.index)
        .and_then(|item| item.banner.as_ref().or(item.poster.as_ref()))
        .and_then(|url| a.artwork.detail_swatch(url));
    // Same 42% blend used in the original HomeBackdrop/ThemeColors.
    super::details::backdrop_tint(swatch, base)
}

pub(super) fn persistent_background(a: &Desktop) -> Option<Div> {
    use nuvio_core::meta_screen::MetaScreenBackgroundMode as Mode;
    if !a.home.settings.hero_enabled {
        return None;
    }
    let data = a.data.as_ref()?;
    let mode = background_mode(&data.poster.home_background_mode);
    if mode == Mode::Normal {
        return None;
    }
    let item = a.home.slides.get(a.home.index)?;
    let color = hero_background_color(a);
    let mut layer = div().absolute().inset_0().bg(rgb(color));
    if mode == Mode::Cinematic
        && let Some((cache, url)) = data
            .images
            .as_ref()
            .zip(item.banner.as_ref().or(item.poster.as_ref()))
    {
        layer = layer
            .child(
                a.artwork
                    .spoiler_panel(cache.clone(), url.clone(), 384, 0.)
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba((base_background(a) << 8) | 158)),
            );
    }
    Some(layer)
}

pub(super) fn shows_hero_slot(a: &Desktop) -> bool {
    let home = &a.home;
    a.data.is_some()
        && home.settings.hero_enabled
        && (home.index < home.slides.len()
            || (a.loading && !home.complete && !home.setup_failed)
            || !a.rails.is_empty()
            || a.home_collections.iter().any(|c| !c.folders.is_empty()))
}

pub(super) fn hero(a: &Desktop, width: f32, height: f32, active: bool, cx: &Context<Player>) -> Option<Div> {
    use super::{
        hero_fade::HeroSlot,
        hero_placeholder::{PlaceholderOptions, pending_kind, placeholder},
    };
    let home = &a.home;
    let now = cx.background_executor().now();
    let slot = if !shows_hero_slot(a) {
        HeroSlot::NoSlot
    } else if home.index >= home.slides.len() && a.loading && !home.complete && !home.setup_failed {
        HeroSlot::MetadataPending
    } else {
        HeroSlot::Content
    };
    home.metadata_fade
        .borrow_mut()
        .update(home.generation, slot, active && !cx.reduce_motion(), now);
    if slot == HeroSlot::NoSlot {
        home.placeholder_since.set(None);
        return None;
    }
    let cache = a.data.as_ref()?.images.as_ref();
    let (h, pad, bottom) = dimensions(width, height);
    let options = || {
        let started = home.placeholder_since.get().unwrap_or_else(|| {
            let time = cx.background_executor().now();
            home.placeholder_since.set(Some(time));
            time
        });
        PlaceholderOptions {
            background: base_background(a),
            section_padding: pad,
            bottom_padding: bottom,
            active,
            started,
        }
    };
    // The overlay paints only the decorative skeleton. The actual controls below are
    // created once and remain responsive during the release's 320ms exit transition.
    let metadata_overlay = home.metadata_fade.borrow().overlay(options, now);
    let Some(item) = home.slides.get(home.index) else {
        if metadata_overlay.is_none() {
            home.placeholder_since.set(None);
        }
        // Settled Home with real rows reserves the slot after the skeleton exits.
        return Some(
            div()
                .w_full()
                .h(px(h))
                .relative()
                .flex_none()
                .children(metadata_overlay),
        );
    };
    let id = item.id.clone();
    let kind = item.kind.clone();
    let bg = hero_background_color(a);
    let surface = |alpha: u32| rgba(bg << 8 | alpha);
    let backdrop = h.max(height);
    let cinematic = a.data.as_ref().is_some_and(|d| {
        background_mode(&d.poster.home_background_mode)
            == nuvio_core::meta_screen::MetaScreenBackgroundMode::Cinematic
            && item.banner.as_ref().or(item.poster.as_ref()).is_some()
    });
    let mut stage = div()
        .absolute()
        .top_0()
        .left_0()
        .flex_none()
        .w_full()
        .h(px(backdrop))
        .overflow_hidden()
        .when(!cinematic, |stage| stage.bg(rgb(bg)));
    let current_video = home.trailer_preview.frame.as_ref().filter(|_| {
        home.trailer_preview.key.as_deref() == Some(item.stable_key().as_str())
    });
    let artwork = cache.zip(item.banner.as_ref().or(item.poster.as_ref()).filter(|u| !u.trim().is_empty()));
    let waiting = current_video.is_none() && artwork.is_some_and(|(_, url)| a.artwork.variant_outcome(url, 1920).is_none());
    if let Some(kind) = pending_kind(true, true, false, waiting, false) {
        stage = stage.child(placeholder(kind, options()).absolute().top_0().left_0().w_full().h(px(h)));
    } else if metadata_overlay.is_none() {
        home.placeholder_since.set(None);
    }
    if let Some((c, url)) = artwork {
        stage = stage.child(
            a.artwork
                .panel(c.clone(), url.clone(), 1920, 0.)
                .absolute()
                .inset_0()
                .size_full(),
        )
    }
    if let Some(frame) = current_video {
        stage = stage.child(
            gpui::img(frame.clone())
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        );
    }
    // Actual release gradient stops, rendered as adjacent two-stop native GPUI fills.
    let stops = [
        (0., 245_u32),
        (0.08, 230),
        (0.16, 194),
        (0.26, 138),
        (0.36, 77),
        (0.46, 31),
        (0.54, 0),
    ];
    let shades = stops.map(|(stop, alpha)| (width * stop, surface(alpha)));
    stage = stage.child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let scale = window.scale_factor();
                let edge = |x| px(super::hero_placeholder::shared_edge(bounds.origin.x, x, scale));
                for pair in shades.windows(2) {
                    let ((start, from), (end, to)) = (pair[0], pair[1]);
                    window.paint_quad(gpui::fill(
                        gpui::Bounds::from_corners(
                            point(bounds.left() + edge(start), bounds.top()),
                            point(bounds.left() + edge(end), bounds.bottom()),
                        ),
                        linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.)),
                    ));
                }
            },
        )
        .absolute()
        .inset_0(),
    );
    stage = stage
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(backdrop.min(160.)))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(surface(208), 0.),
                    linear_color_stop(surface(0), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(backdrop.min(if cinematic { 420. } else { 300. })))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(surface(0), 0.),
                    linear_color_stop(surface(255), 1.),
                )),
        );
    let mut info = col()
        .absolute()
        .left(px(pad))
        .bottom(px(bottom + (backdrop - h)))
        .w(px(((width - pad - 32.) * 0.58).clamp(100., 760.)))
        .gap_0();
    let title = || {
        div()
            .text_size(px(48. * 1.08))
            .line_height(px(52. * 1.08))
            .font_weight(FontWeight::EXTRA_BOLD)
            .line_clamp(3)
            .child(item.name.clone())
    };
    if let Some((c, url)) = cache.zip(item.logo.as_ref().filter(|u| !u.trim().is_empty())) {
        let status = a.artwork.variant_outcome(url, 704);
        if status == Some(false) {
            info = info.child(title());
        } else {
            let logo = a.artwork.fitted(c.clone(), url.clone(), 704, 0., ObjectFit::Contain);
            let slot = div()
                .relative()
                .w(px((width * 0.42).clamp(100., 562.)))
                .h(px(120.))
                .overflow_hidden();
            // The real logo canvas stays visible so its existing lazy, profile-owned
            // request still starts. Do not lose the known title while waiting for it.
            info = info.child(slot.when(status.is_none(), |s| s.child(title())).child(logo.absolute().inset_0()));
        }
    } else {
        info = info.child(title());
    }
    let category = match item.kind.as_str() {
        "movie" => crate::locale::tr(cx, "media_movie", "Movie"),
        "series" => crate::locale::tr(cx, "media_series", "Series"),
        "anime" => crate::locale::tr(cx, "media_anime", "Anime"),
        s => s,
    };
    let mut metadata = vec![category.to_string()];
    metadata.extend(item.genres.first().cloned());
    metadata.extend(item.runtime.clone());
    metadata.extend(item.release_info.clone());
    if let Some(rating) = &item.imdb_rating {
        metadata.push(format!("IMDb {rating}"))
    }
    info = info.child(
        div()
            .pt(px(12.))
            .text_size(px(14. * 1.08))
            .line_height(px(18. * 1.08))
            .font_weight(FontWeight::SEMIBOLD)
            .child(metadata.join("   ·   ")),
    );
    if let Some(desc) = item.description.as_ref().filter(|s| !s.trim().is_empty()) {
        info = info.child(
            div()
                .pt(px(16.))
                .text_size(px(16. * 1.08))
                .line_height(px(22. * 1.08))
                .line_clamp(4)
                .child(desc.clone()),
        )
    }
    info = info.child(
        row()
            .pt(px(24.))
            .child({
                let control = button(
                    "hero-details",
                    crate::locale::tr(cx, "home_view_details", "View Details"),
                    cx,
                    move |v, cx| v.open_details(kind.clone(), id.clone(), cx),
                )
                .py_0()
                .px(px(24.))
                .min_w(px(142.))
                .h(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(16.2))
                .font_weight(FontWeight::BOLD)
                .rounded_full()
                .bg(rgb(super::shell::colors(a).secondary.to_rgb_u32()))
                .text_color(rgb(super::shell::colors(a).on_secondary.to_rgb_u32()));
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let control = control.relative().child(
                    gpui::canvas(|_, _, _| (), |b, _, _, _| HOME_HERO_DETAILS_BOUNDS.set(Some(b)))
                        .absolute()
                        .inset_0(),
                );
                control
            })
            .when(home.trailers, |actions| {
                let selected = item.clone();
                actions.child(button(
                    "hero-trailer-link",
                    if home.trailer_pending.is_some() {
                        "Looking up trailer…".into()
                    } else {
                        format!("{} ↗", crate::locale::tr(cx, "generic_trailer", "Trailer"))
                    },
                    cx,
                    move |v, cx| v.open_home_trailer(selected.clone(), cx),
                ))
            }),
    );

    stage = stage.child(info.with_animation(
        ("hero-transition", home.index),
        Animation::new(Duration::from_millis(330)),
        |el, t| el.opacity(t),
    ));
    if home.slides.len() > 1 {
        let mut dots = row()
            .absolute()
            .bottom(px(16. + (backdrop - h)))
            .left(px(pad))
            .gap(px(5.));
        for n in 0..home.slides.len() {
            dots = dots.child(
                div()
                    .id(("hero-page", n))
                    .role(Role::Button)
                    .aria_label(format!("Show featured title {}", n + 1))
                    .tab_index(0)
                    .cursor_pointer()
                    .h(px(8.))
                    .w(px(if n == home.index { 22. } else { 8. }))
                    .rounded_full()
                    .bg(rgba(if n == home.index { 0xfffffff0 } else { 0xffffff66 }))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let h = &mut v.app().home;
                        h.index = n;
                        h.cancel_trailer_link();
                        h.last_move = Some(Instant::now());
                        cx.notify()
                    })),
            )
        }
        stage = stage.child(dots);
    }
    if home.trailer_preview.frame.is_some() {
        let label = if home.trailer_preview.muted {
            "Unmute trailer"
        } else {
            "Mute trailer"
        };
        stage = stage.child(
            button("hero-preview-mute", label, cx, Player::toggle_preview_audio)
                .absolute()
                .right(px(82.))
                .top(px(32.))
                .h(px(48.))
                .rounded_full(),
        );
    }
    stage = stage.child(
        div()
            .id("home-fullscreen")
            .role(Role::Button)
            .aria_label("Toggle fullscreen")
            .tab_index(0)
            .cursor_pointer()
            .absolute()
            .right(px(24.))
            .top(px(32.))
            .size(px(48.))
            .rounded_full()
            .bg(rgba(0x151515bb))
            .flex()
            .items_center()
            .justify_center()
            .child(
                gpui::svg()
                    .path("icon-fullscreen")
                    .size(px(24.))
                    .text_color(rgb(0xf5f5f5)),
            )
            .on_click(|_, w, _| w.toggle_fullscreen()),
    );
    Some(
        div().w_full().h(px(h)).relative().flex_none().child(
            stage
                .id("home-feature")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, e: &gpui::MouseDownEvent, _, _| {
                        v.app().home.drag = Some((e.position.x.into(), e.position.y.into()))
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseUpEvent, _, cx| {
                        if let Some((x, y)) = v.app().home.drag.take() {
                            let dx = f32::from(e.position.x) - x;
                            let dy = f32::from(e.position.y) - y;
                            if dx.abs() > width * 0.16 && dx.abs() > dy.abs() {
                                v.slide(if dx < 0. { 1 } else { -1 }, cx);
                                cx.stop_propagation()
                            }
                        }
                    }),
                ),
        )
        .children(metadata_overlay),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_and_ultrawide_hero_geometry() {
        assert_eq!(dimensions(956., 576.), (535.36, 24., 40.));
        let wide = dimensions(3840., 1080.);
        assert_eq!(wide.0, 1080.);
        assert_eq!(wide.1, 120.);
    }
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
            !a.loading && a.home.failed_providers == 1 && a.rails.is_empty()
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
            !a.loading && a.home.failed_providers == 0 && a.home.slides.iter().any(|m| m.id == "tt0000043")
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
            a.loading && a.home.hero_rails.iter().any(|(_, hero)| Arc::ptr_eq(shelf, hero))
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
            matches!(a.page, Page::Section(Section::Library)) && a.rails.is_empty()
        }));
    }
}
