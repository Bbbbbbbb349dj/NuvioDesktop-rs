//! What the player knows about the title it has open, and the prompts over the video.
use super::*;
use gpui::{Div, div, px, rgb, rgba};
use nuvio_player::content_end::{content_end_percent, credits_start_seconds};
use nuvio_player::next_episode::{SkipInterval, UpNextSettings};
use nuvio_player::skip_intro::{
    SkipSegmentsSettings, active_skip_interval, skip_prompt_label, skip_prompt_label_key,
};
use nuvio_player::skip_sources::merge_skip_intervals;
use std::borrow::Cow;

#[derive(Clone)]
pub(super) struct Preferences {
    pub(super) skip: SkipSegmentsSettings,
    chapters_enabled: bool,
    caption_languages: Vec<String>,
    pub(super) up_next: UpNextSettings,
    /// How long a search waits for a better source, which sets how early the next one starts.
    pub(super) search_seconds: i32,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            skip: SkipSegmentsSettings::default(),
            chapters_enabled: true,
            caption_languages: Vec::new(),
            up_next: UpNextSettings::default(),
            search_seconds: 3,
        }
    }
}
impl From<&crate::services::settings::PlaybackPreferences> for Preferences {
    fn from(prefs: &crate::services::settings::PlaybackPreferences) -> Self {
        Self {
            skip: prefs.skip.clone(),
            chapters_enabled: prefs.chapters,
            caption_languages: if prefs.subtitle_show_preferred {
                prefs
                    .caption_filter_targets()
                    .into_iter()
                    .filter(|target| target != nuvio_player::languages::subtitle_option::FORCED)
                    .collect()
            } else {
                Vec::new()
            },
            up_next: prefs.threshold.clone(),
            search_seconds: prefs.search_seconds,
        }
    }
}
impl Desktop {
    /// Where the player saves what the user changes during playback.
    pub(crate) fn playback_profile(&self) -> Option<Data> {
        self.data.clone()
    }
}
#[derive(Default)]
pub(super) struct Navigation {
    pub(super) preferences: Preferences,
    pub(super) panel: Option<super::player_drawers::Drawer>,
    pub(super) next: super::next_episode::State,
    pub(super) binge: Option<super::next_episode::BingeRun>,
    pub(super) subtitles: super::playback_subtitles::AddonCaptions,
    pub(super) segments: super::skip_segments::Segments,
    pub(super) draft: super::submit_segment::Draft,
}
impl Player {
    pub(crate) fn cycle_resize_mode(&mut self, cx: &mut Context<Self>) {
        if self.commands.is_none() || self.pip.is_some() {
            return;
        }
        let mode = self.resize_mode.next_on_desktop();
        self.resize_mode = mode;
        self.toast(mode.label(), Some("icon-aspect"), cx);
        if let Some(a) = self.desktop.as_mut()
            && let Some(data) = a.data.clone()
        {
            // Ordered writes avoid a stale mode winning when a user cycles rapidly.
            // Reopening a source and shutdown already await the finishing barrier.
            let previous = a.resize_write.take();
            let write = rt()
                .spawn(async move {
                    if let Some(previous) = previous {
                        previous.await;
                    }
                    let result =
                        tokio::task::spawn_blocking(move || data.save_native_resize_mode(mode)).await;
                    if !matches!(result, Ok(Ok(()))) {
                        eprintln!("Could not save player resize preference.");
                    }
                })
                .map(|_| ())
                .boxed()
                .shared();
            a.finishing.retain(|prev| prev.clone().now_or_never().is_none());
            a.finishing.push(write.clone());
            a.resize_write = Some(write);
        }
        self.interact(cx);
    }

    /// Snapshot of the selected profile preference for this decoder session.
    /// Standalone CLI playback has no profile; no reads take place in the HUD.
    pub(crate) fn playback_caption_languages(&self) -> &[String] {
        self.desktop
            .as_ref()
            .map(|a| a.playback_navigation.preferences.caption_languages.as_slice())
            .unwrap_or_default()
    }

    pub(crate) fn has_playback_chapters(&self) -> bool {
        self.output.chapters.len() > 1
            && self
                .desktop
                .as_ref()
                .is_none_or(|app| app.playback_navigation.preferences.chapters_enabled)
    }

    /// The authenticated application's file picker uses the same profile settings as a stream.
    /// A command-line/standalone player has no Data and must not consult any persisted profile.
    pub(crate) fn open_using_current_profile(
        &mut self,
        mut cfg: nuvio_core::PlayerInitConfig,
        title: String,
        cx: &mut Context<Self>,
    ) {
        self.reset_binge_run();
        let data = self.desktop.as_ref().and_then(|a| a.data.clone());
        let Some(data) = data else {
            self.open_config(cfg, title, cx);
            return;
        };
        self.stop(cx);
        let writes = self.app().finishing.clone();
        self.job(
            async move {
                futures::future::join_all(writes).await;
                data.native_playback_settings()
            },
            cx,
            move |v, prefs, cx| {
                let navigation = Preferences::from(&prefs);
                cfg.decoder_priority = prefs.decoder_priority;
                let resize_mode = prefs.resize_mode;
                let interface = prefs.interface;
                let tracks = crate::player::TrackPreferences::from_profile(prefs);
                v.open_config_with_tracks(cfg, title, tracks, resize_mode, cx);
                v.interface = interface;
                v.app().playback_navigation.preferences = navigation;
            },
        );
    }

    /// The parts that can be skipped: those the services know of and those the chapters name.
    pub(super) fn skip_intervals(&self) -> Cow<'_, [SkipInterval]> {
        match self.desktop.as_ref() {
            Some(a) if a.playback_navigation.preferences.skip.skip_intro_enabled => self.marked_parts(),
            _ => Cow::Borrowed(&[]),
        }
    }
    fn marked_parts(&self) -> Cow<'_, [SkipInterval]> {
        let Some(a) = self.desktop.as_ref() else {
            return Cow::Borrowed(&[]);
        };
        let nav = &a.playback_navigation;
        let chapters = if nav.preferences.skip.skip_intro_enabled {
            &*self.output.skip_intervals
        } else {
            &[]
        };
        let known = &nav.segments.known;
        if known.is_empty() {
            return Cow::Borrowed(chapters);
        }
        let movie = self.playback_route().is_some_and(|(m, _, _)| m.kind == "movie");
        Cow::Owned(merge_skip_intervals(known, chapters, movie))
    }

    /// `currentContentEndPercent`: from the credits of what is playing, with skipping off too.
    pub(super) fn content_end_percent(&self) -> Option<f64> {
        let credits = credits_start_seconds(&self.marked_parts());
        content_end_percent(credits, self.output.playback.duration_ms)
    }

    pub(super) fn playback_route(&self) -> Option<(&Arc<MetaDetails>, &str, &[StreamItem])> {
        let a = self.desktop.as_ref()?;
        a.active.as_ref()?;
        if let Page::Streams { meta, video, rows } = &a.page {
            Some((meta, video, rows))
        } else {
            None
        }
    }

    pub(crate) fn integrated_playback(&self) -> bool {
        self.playback_route().is_some()
    }
    pub(crate) fn can_show_episodes(&self) -> bool {
        self.playback_route()
            .is_some_and(|(m, _, _)| !m.videos.is_empty())
    }
    /// Where the visible skip prompt goes.
    fn skip_target(&self) -> Option<i64> {
        let playback = &self.output.playback;
        if self.party_timeline_locked() || self.playback_route().is_none() {
            return None;
        }
        active_skip_interval(&self.skip_intervals(), playback.position_ms, playback.duration_ms)
            .map(|(_, action)| action.target_ms)
            .filter(|target| (playback.position_ms + 1..=playback.duration_ms).contains(target))
    }

    pub(crate) fn skip_segment(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(target) = self.skip_target() else { return };
        // The button disappears after seeking. Return focus to the persistent player root
        // instead of leaving keyboard shortcuts on a dead hit target.
        self.focus.focus(window, cx);
        self.jump(target);
        self.interact(cx)
    }

    pub(crate) fn playback_prompts(
        &self,
        pad: f32,
        bottom: f32,
        width: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        self.playback_route()?;
        let playback = &self.output.playback;
        let intervals = self.skip_intervals();
        let mut layer = div().absolute().inset_0();
        let mut any = false;
        if self.skip_target().is_some()
            && let Some((i, action)) =
                active_skip_interval(&intervals, playback.position_ms, playback.duration_ms)
        {
            any = true;
            let label = crate::locale::tr(cx, skip_prompt_label_key(i, action), skip_prompt_label(i, action));
            let position = playback.position_ms as f64 / 1000.0;
            let fraction = ((position - i.start_time) / (i.end_time - i.start_time)).clamp(0., 1.) as f32;
            layer = layer.child(
                div()
                    .id("skip-segment")
                    .role(gpui::Role::Button)
                    .tab_stop(true)
                    .cursor_pointer()
                    .aria_label(label)
                    .child(label)
                    .on_click(cx.listener(move |v, _, window, cx| {
                        cx.stop_propagation();
                        if v.skip_target() == Some(action.target_ms) {
                            v.skip_segment(window, cx);
                        }
                    }))
                    .occlude()
                    .absolute()
                    .left(px(pad))
                    .bottom(px(bottom))
                    .h(px(48.))
                    .py(px(12.))
                    .px(px(18.))
                    .text_size(px(14.))
                    .overflow_hidden()
                    .rounded(px(16.))
                    .bg(rgba(0x1e1e1ed9))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w(gpui::relative(fraction))
                            .h(px(2.))
                            .bg(rgb(0xf5f5f5)),
                    ),
            );
        }
        if let Some(card) = self.next_episode_card(width, cx) {
            let skip_visible = std::mem::replace(&mut any, true);
            // `min(292px, …)`, and from 768 px `clamp(380px, 30vw, 460px)`.
            let wanted = if width >= 768. {
                (width * 0.3).clamp(380., 460.)
            } else {
                292.
            };
            layer = layer.child(
                card.absolute()
                    .right(px(pad))
                    .bottom(px(if skip_visible && width < 560. {
                        bottom + 55.
                    } else {
                        bottom
                    }))
                    .w(px(wanted.min(width - 2. * pad).max(0.))),
            );
        }
        any.then_some(layer)
    }
}
