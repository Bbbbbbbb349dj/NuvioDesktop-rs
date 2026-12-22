//! Native sources/episodes drawers and skip/next prompts. The active decoder is retained until a
//! supported replacement has been selected; all lookups use the current profile's real addons.
use super::view::{button, col, row};
use super::*;
use crate::Command;
use gpui::{Div, FontWeight, MouseButton, div, px, rgb, rgba};
use nuvio_core::meta::MetaVideo;
use nuvio_core::release_date::{is_episode_release_aired, now_epoch_ms};
use nuvio_player::next_episode::{
    STILL_WATCHING_COUNTDOWN_SECONDS, SkipInterval, UpNextSettings, next_consecutive_auto_play_count,
    resolve_next_episode, should_enter_still_watching_prompt, should_show_next_episode_card,
};
use nuvio_player::skip_intro::{SkipSegmentsSettings, active_skip_interval, skip_prompt_label};

pub(super) struct Preferences {
    skip_enabled: bool,
    introdb: bool,
    chapters_enabled: bool,
    caption_languages: Vec<String>,
    up_next: UpNextSettings,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            skip_enabled: SkipSegmentsSettings::default().skip_intro_enabled,
            introdb: false,
            chapters_enabled: true,
            caption_languages: Vec::new(),
            up_next: UpNextSettings::default(),
        }
    }
}
impl From<&crate::services::settings::PlaybackPreferences> for Preferences {
    fn from(prefs: &crate::services::settings::PlaybackPreferences) -> Self {
        Self {
            skip_enabled: prefs.skip_intro,
            introdb: prefs.introdb,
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
        }
    }
}
impl Preferences {
    pub(super) fn introdb_allowed(&self) -> bool {
        self.skip_enabled && self.introdb
    }
    fn chapter_intervals<'a>(&self, intervals: &'a [SkipInterval]) -> &'a [SkipInterval] {
        if self.skip_enabled && self.chapters_enabled {
            intervals
        } else {
            &[]
        }
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    pub(super) preferences: Preferences,
    panel: Option<Drawer>,
    auto: AutoNext,
    binge: Option<BingeRun>,
    pub(super) subtitles: super::playback_subtitles::AddonCaptions,
    pub(super) intro_lookup: super::intro_lookup::Lookup,
}
#[derive(Default)]
struct AutoNext {
    dismissed: bool,
    countdown: Option<(Instant, gpui::Task<()>)>,
    question: Option<(Instant, String, gpui::Task<()>)>,
    continued: bool,
}
struct BingeRun {
    db: std::sync::Weak<nuvio_storage::Database>,
    profile: i32,
    series: String,
    episode: String,
    count: i32,
}
const COUNTDOWN: Duration = Duration::from_secs(8);
enum Drawer {
    Episodes(Option<i32>),
    Sources(Sources),
}
struct Sources {
    video: String,
    from_episodes: bool,
    rows: Option<Vec<StreamItem>>,
    notice: Option<&'static str>,
}

fn episode_label(video: &MetaVideo) -> String {
    match (video.season, video.episode, video.title.trim()) {
        (Some(s), Some(e), "") => format!("S{s} E{e}"),
        (Some(s), Some(e), title) => format!("S{s} E{e} • {title}"),
        (_, _, "") => "Episode".into(),
        (_, _, title) => title.into(),
    }
}
fn has_aired(video: &MetaVideo, now: i64) -> bool {
    is_episode_release_aired(video.released.as_deref(), now).unwrap_or(true)
}
fn next_episode<'a>(meta: &'a MetaDetails, current: &str) -> Option<&'a MetaVideo> {
    let v = meta.videos.iter().find(|v| v.id == current)?;
    resolve_next_episode(&meta.videos, v.season, v.episode)
}
fn source_supported(data: Option<&Data>, row: &StreamItem) -> bool {
    data.is_some_and(|d| d.can_play(row))
}

/// Only unambiguous ordinary network sources are eligible for unattended switching. Keep
/// explicit credentials in an authority component on the manual picker path.
fn automatic_source(rows: &[StreamItem]) -> Option<StreamItem> {
    let mut eligible = rows.iter().filter(|r| {
        r.behavior_hints.clear_keys.is_none()
            && services::network_source(r)
                .and_then(|u| url::Url::parse(u).ok())
                .is_some_and(|u| u.username().is_empty() && u.password().is_none())
    });
    let chosen = eligible.next();
    if eligible.next().is_none() {
        chosen.cloned()
    } else {
        None
    }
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

    pub(crate) fn reset_auto_next(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            a.playback_navigation.auto = Default::default();
            a.playback_navigation.intro_lookup.clear();
        }
    }
    pub(super) fn reset_binge_run(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            a.playback_navigation.binge = None;
        }
    }

    fn binge_count(&self) -> i32 {
        let run = self
            .desktop
            .as_ref()
            .and_then(|a| a.playback_navigation.binge.as_ref());
        let data = self.desktop.as_ref().and_then(|a| a.data.as_ref());
        match (run, data, self.playback_route()) {
            (Some(run), Some(data), Some((meta, episode, _)))
                if run.profile == data.profile
                    && run.db.ptr_eq(&Arc::downgrade(&data.db))
                    && run.series == meta.id
                    && run.episode == episode =>
            {
                run.count
            }
            _ => 0,
        }
    }

    pub(crate) fn still_watching_open(&self) -> bool {
        self.desktop
            .as_ref()
            .is_some_and(|a| a.playback_navigation.auto.question.is_some())
    }

    pub(crate) fn exit_still_watching(&mut self, cx: &mut Context<Self>) {
        self.reset_binge_run();
        self.dismiss_player(cx);
    }

    fn ask_still_watching(&mut self, target: String, cx: &mut Context<Self>) {
        let duration = Duration::from_secs(STILL_WATCHING_COUNTDOWN_SECONDS as u64);
        self.cancel_auto_next();
        self.send(Command::SetPaused(true));
        let task = cx.spawn(async move |this, cx| {
            for _ in 0..duration.as_secs() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if !this
                    .update(cx, |v, cx| {
                        cx.notify();
                        v.still_watching_open()
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
            let _ = this.update(cx, |v, cx| v.exit_still_watching(cx));
        });
        self.app().playback_navigation.auto.question = Some((Instant::now() + duration, target, task));
        cx.notify();
    }

    pub(crate) fn still_watching_prompt(&self, cx: &Context<Self>) -> Option<Div> {
        let (due, _, _) = self
            .desktop
            .as_ref()?
            .playback_navigation
            .auto
            .question
            .as_ref()?;
        let secs = due.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("still-watching-backdrop")
                        .occlude()
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x000000bb)),
                )
                .child(
                    col()
                        .id("still-watching-dialog")
                        .occlude()
                        .w(px(380.))
                        .max_w_full()
                        .rounded(px(18.))
                        .p_5()
                        .gap_3()
                        .bg(rgb(0x232326))
                        .child(div().text_xl().child("Are you still watching?"))
                        .child(div().text_sm().child(format!("Playback will close in {secs}s.")))
                        .child(
                            row()
                                .gap_3()
                                .child(button("leave-binge", "Exit player", cx, |v, cx| {
                                    v.exit_still_watching(cx)
                                }))
                                .child(button("continue-binge", "Continue watching", cx, |v, cx| {
                                    if let Some((_, target, _)) =
                                        v.app().playback_navigation.auto.question.take()
                                    {
                                        v.reset_binge_run();
                                        v.app().playback_navigation.auto.continued = true;
                                        v.lookup_playback_sources(target, true, true, true, cx);
                                    }
                                })),
                        ),
                ),
        )
    }

    fn cancel_auto_next(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            a.playback_navigation.auto.dismissed = true;
            a.playback_navigation.auto.countdown = None;
        }
    }
    pub(crate) fn cancel_active_auto_next(&mut self) -> bool {
        if !self
            .desktop
            .as_ref()
            .is_some_and(|a| a.playback_navigation.auto.countdown.is_some())
        {
            return false;
        }
        self.cancel_auto_next();
        true
    }
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn autoplay_waiting(&self) -> bool {
        self.desktop
            .as_ref()
            .is_some_and(|a| a.playback_navigation.auto.countdown.is_some())
    }
    fn autoplay_target(&self) -> Option<String> {
        let a = self.desktop.as_ref()?;
        let n = &a.playback_navigation;
        let prefs = &n.preferences;
        let p = &self.output.playback;
        if !prefs.up_next.auto_play_next_episode_enabled
            || n.auto.dismissed
            || n.panel.is_some()
            || self.panel.is_some()
            || self.pip.is_some()
            || self.output.error.is_some()
            || self.party_room_active()
            || p.loading
            || (p.paused && !p.ended)
        {
            return None;
        }
        if !self.next_threshold(prefs) {
            return None;
        }
        let (meta, current, _) = self.playback_route()?;
        let next = next_episode(meta, current)?;
        if next
            .released
            .as_deref()
            .is_some_and(|date| is_episode_release_aired(Some(date), now_epoch_ms()) != Some(true))
        {
            return None;
        }
        Some(next.id.clone())
    }
    fn skip_intervals(&self) -> std::borrow::Cow<'_, [SkipInterval]> {
        let Some(a) = self.desktop.as_ref() else {
            return std::borrow::Cow::Borrowed(&[]);
        };
        let nav = &a.playback_navigation;
        let chapters = nav.preferences.chapter_intervals(&self.output.skip_intervals);
        if !nav.preferences.introdb_allowed() {
            return std::borrow::Cow::Borrowed(chapters);
        }
        let movie = self.playback_route().is_some_and(|(m, _, _)| m.kind == "movie");
        nav.intro_lookup
            .combine(chapters, movie, self.output.playback.duration_ms)
    }

    fn next_threshold(&self, prefs: &Preferences) -> bool {
        let p = &self.output.playback;
        let mode = &prefs.up_next;
        p.ended
            || should_show_next_episode_card(
                p.position_ms,
                p.duration_ms,
                &self.skip_intervals(),
                mode.threshold_mode,
                mode.threshold_percent,
                mode.threshold_minutes_before_end,
            )
    }
    pub(crate) fn update_auto_next(&mut self, cx: &mut Context<Self>) {
        self.update_introdb(cx);
        let Some(target) = self.autoplay_target() else {
            if let Some(a) = self.desktop.as_mut() {
                a.playback_navigation.auto.countdown = None;
            }
            return;
        };
        if self.app().playback_navigation.auto.countdown.is_some() {
            return;
        }
        let prefs = &self.app().playback_navigation.preferences.up_next;
        let (enabled, autoplay, threshold) = (
            prefs.still_watching_enabled,
            prefs.auto_play_next_episode_enabled,
            prefs.still_watching_episode_threshold,
        );
        if should_enter_still_watching_prompt(enabled, autoplay, true, self.binge_count(), threshold) {
            self.ask_still_watching(target, cx);
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            for _ in 0..COUNTDOWN.as_secs() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if !this
                    .update(cx, |v, cx| {
                        if v.autoplay_target().as_ref() != Some(&target) {
                            v.app().playback_navigation.auto.countdown = None;
                            cx.notify();
                            return false;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
            let _ = this.update(cx, move |v, cx| {
                if v.autoplay_target().as_ref() != Some(&target) {
                    return;
                }
                let fallback = v
                    .app()
                    .playback_navigation
                    .preferences
                    .up_next
                    .auto_play_next_episode_fallback_enabled;
                v.cancel_auto_next();
                v.lookup_playback_sources(target, true, true, fallback, cx);
            });
        });
        self.app().playback_navigation.auto.countdown = Some((Instant::now() + COUNTDOWN, task));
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
    pub(crate) fn playback_panel_open(&self) -> bool {
        self.desktop
            .as_ref()
            .is_some_and(|a| a.playback_navigation.panel.is_some())
    }
    fn drawer(&self) -> Option<&Drawer> {
        self.desktop.as_ref()?.playback_navigation.panel.as_ref()
    }
    pub(crate) fn episodes_drawer_open(&self) -> bool {
        matches!(
            self.drawer(),
            Some(
                Drawer::Episodes(_)
                    | Drawer::Sources(Sources {
                        from_episodes: true,
                        ..
                    })
            )
        )
    }
    pub(crate) fn sources_drawer_open(&self) -> bool {
        matches!(
            self.drawer(),
            Some(Drawer::Sources(Sources {
                from_episodes: false,
                ..
            }))
        )
    }
    pub(crate) fn clear_playback_panel(&mut self) {
        if let Some(a) = self.desktop.as_mut()
            && a.playback_navigation.panel.take().is_some()
        {
            a.cancel();
            a.loading = false;
        }
    }

    pub(crate) fn show_playback_episodes(&mut self) {
        if let Some((m, vid, _)) = self.playback_route()
            && !m.videos.is_empty()
        {
            let season = m
                .videos
                .iter()
                .find(|e| e.id == vid)
                .and_then(|e| e.season)
                .or_else(|| m.seasons().first().copied());
            self.cancel_auto_next();
            self.clear_playback_panel();
            self.panel = None;
            self.app().playback_navigation.panel = Some(Drawer::Episodes(season));
        }
    }

    pub(crate) fn show_playback_sources(&mut self) {
        if let Some((_, video, rows)) = self.playback_route() {
            let (video, rows) = (video.to_owned(), rows.to_vec());
            self.cancel_auto_next();
            self.clear_playback_panel();
            self.panel = None;
            self.app().playback_navigation.panel = Some(Drawer::Sources(Sources {
                video,
                from_episodes: false,
                rows: Some(rows),
                notice: None,
            }));
        }
    }

    fn find_playback_sources(&mut self, video: String, from_episodes: bool, cx: &mut Context<Self>) {
        self.cancel_auto_next();
        self.lookup_playback_sources(video, from_episodes, false, true, cx)
    }
    fn lookup_playback_sources(
        &mut self,
        video: String,
        from_episodes: bool,
        automatic: bool,
        fallback: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((meta, _, _)) = self.playback_route() else {
            return;
        };
        let meta = meta.clone();
        let Some(data) = self.app().data.clone() else {
            return;
        };
        if meta
            .videos
            .iter()
            .find(|ep| ep.id == video)
            .is_some_and(|ep| !has_aired(ep, now_epoch_ms()))
        {
            return;
        }
        self.clear_playback_panel();
        self.panel = None;
        self.app().playback_navigation.panel = Some(Drawer::Sources(Sources {
            video: video.clone(),
            from_episodes,
            rows: None,
            notice: None,
        }));
        self.job(
            async move { Ok(data.streams(&meta, &video).await) },
            cx,
            move |v, outcome, cx| {
                let (rows, notice) = match outcome {
                    Ok((rows, 0)) => (rows, None),
                    Ok((rows, _)) => (rows, Some("Some stream providers couldn’t be reached.")),
                    Err(_) => (Vec::new(), Some("Couldn’t load sources. Try reloading.")),
                };
                // No ambiguous provider choice or automatic starting of another playback engine.
                let auto = (automatic && notice.is_none())
                    .then(|| automatic_source(&rows))
                    .flatten();
                let Some(Drawer::Sources(s)) = v.app().playback_navigation.panel.as_mut() else {
                    return;
                };
                let id = s.video.clone();
                s.rows = Some(rows);
                s.notice = notice;
                if let Some(chosen) = auto {
                    let automatic = !v.app().playback_navigation.auto.continued;
                    v.launch_drawer_source(id, chosen, automatic, cx);
                } else if automatic && !fallback {
                    v.clear_playback_panel();
                }
            },
        );
    }

    fn launch_drawer_source(
        &mut self,
        video: String,
        source: StreamItem,
        automatic: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((meta, current, _)) = self.playback_route() else {
            return;
        };
        let same_episode = current == video;
        let play_when_ready = !same_episode || !self.output.playback.paused;
        let position = same_episode.then(|| self.output.playback.position_ms.max(0));
        if !source_supported(self.desktop.as_ref().and_then(|a| a.data.as_ref()), &source) {
            return;
        }
        let meta = meta.clone();
        let Some(Drawer::Sources(s)) = self.app().playback_navigation.panel.as_ref() else {
            return;
        };
        let Some(rows) = s.rows.clone() else { return };
        if s.video != video {
            return;
        }
        let count = next_consecutive_auto_play_count(self.binge_count(), automatic && !same_episode);
        self.app().playback_navigation.binge = (count > 0)
            .then(|| {
                self.desktop.as_ref()?.data.as_ref().map(|d| BingeRun {
                    db: Arc::downgrade(&d.db),
                    profile: d.profile,
                    series: meta.id.clone(),
                    episode: video.clone(),
                    count,
                })
            })
            .flatten();
        self.stop(cx); // Sends final progress and queues teardown of the old session.
        self.app().navigate(
            Page::Streams {
                meta: meta.clone(),
                video: video.clone(),
                rows,
            },
            false,
        );
        self.play_row_at_with_intent(meta, video, source, position, play_when_ready, cx);
    }

    pub(crate) fn playback_drawer(&self, width: f32, cx: &Context<Self>) -> Option<Div> {
        let a = self.desktop.as_ref()?;
        let drawer = a.playback_navigation.panel.as_ref()?;
        let (meta, current, _) = self.playback_route()?;
        let top = row()
            .justify_between()
            .child(div().text_xl().font_weight(FontWeight::BOLD).child(match drawer {
                Drawer::Episodes(_) => "Episodes",
                Drawer::Sources(_) => "Sources",
            }));
        let controls = row().child(button("drawer-close", "Close", cx, |v, cx| {
            v.clear_playback_panel();
            cx.notify()
        }));
        let panel = col()
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(px((width - 24.).clamp(0., 520.)))
            .occlude()
            .bg(rgb(0x1a1a1a))
            .rounded_l(px(16.))
            .p_6()
            .text_color(rgb(0xf5f5f5));
        let content = match drawer {
            Drawer::Episodes(season) => {
                let mut tabs = row().id("playback-season-filter").overflow_x_scroll();
                for s in meta.seasons() {
                    let label = if s == 0 {
                        "Specials".to_owned()
                    } else {
                        format!("Season {s}")
                    };
                    tabs = tabs.child(
                        button(("playback-season", s as usize), label, cx, move |v, cx| {
                            v.app().playback_navigation.panel = Some(Drawer::Episodes(Some(s)));
                            cx.notify()
                        })
                        .when(*season == Some(s), |b| b.bg(rgb(0x424242))),
                    );
                }
                let mut list = col()
                    .id("playback-episodes")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll();
                let now = now_epoch_ms();
                let mut episodes: Vec<&MetaVideo> =
                    season.map_or_else(|| meta.videos.iter().collect(), |s| meta.episodes_of(s));
                if let Some(s) = season
                    && Some(*s) == meta.seasons().first().copied()
                {
                    episodes.extend(meta.videos.iter().filter(|v| v.season.is_none()))
                }
                for (i, episode) in episodes.into_iter().enumerate() {
                    let id = episode.id.clone();
                    let playing = id == current;
                    let label = episode_label(episode);
                    let aired = has_aired(episode, now);
                    list = list.child(if aired {
                        button(
                            ("playback-episode", i),
                            if playing {
                                format!("{label} • Playing")
                            } else {
                                label
                            },
                            cx,
                            move |v, cx| v.find_playback_sources(id.clone(), true, cx),
                        )
                        .w_full()
                        .whitespace_normal()
                        .when(playing, |b| b.bg(rgb(0x424242)))
                        .into_any_element()
                    } else {
                        div()
                            .px_4()
                            .py_2()
                            .text_color(rgb(0xbdbdbd))
                            .child(format!("{label} • Not yet released"))
                            .into_any_element()
                    });
                }
                panel.child(top.child(controls)).child(tabs).child(list)
            }
            Drawer::Sources(s) => {
                let loading = s.rows.is_none();
                let video = s.video.clone();
                let from_episodes = s.from_episodes;
                let toolbar = row()
                    .when(from_episodes, |r| {
                        r.child(button("drawer-episodes-back", "Back", cx, |v, cx| {
                            v.show_playback_episodes();
                            cx.notify()
                        }))
                    })
                    .child(button("drawer-reload", "Reload", cx, move |v, cx| {
                        v.find_playback_sources(video.clone(), from_episodes, cx)
                    }));
                let mut list = col()
                    .id("playback-sources")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll();
                if let Some(rows) = &s.rows {
                    for (i, item) in rows.iter().enumerate() {
                        let label = [
                            Some(item.addon_name.as_str()),
                            item.name.as_deref(),
                            item.title.as_deref().or(item.description.as_deref()),
                        ]
                        .into_iter()
                        .flatten()
                        .filter(|s| !s.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" • ");
                        let label = if label.is_empty() { "Stream".into() } else { label };
                        let video = s.video.clone();
                        let source = item.clone();
                        list = list.child(if source_supported(a.data.as_ref(), item) {
                            button(("playback-source", i), label, cx, move |v, cx| {
                                v.launch_drawer_source(video.clone(), source.clone(), false, cx)
                            })
                            .w_full()
                            .whitespace_normal()
                            .into_any_element()
                        } else {
                            div()
                                .px_4()
                                .py_2()
                                .text_color(rgb(0xbdbdbd))
                                .child(format!("{label} • Playback engine not available"))
                                .into_any_element()
                        })
                    }
                    if rows.is_empty() {
                        list = list.child("No sources found.")
                    }
                }
                panel
                    .child(top.child(controls))
                    .child(toolbar)
                    .child(
                        meta.videos
                            .iter()
                            .find(|v| v.id == s.video)
                            .map_or_else(|| meta.name.clone(), episode_label),
                    )
                    .when(loading, |p| p.child("Loading sources…"))
                    .when_some(s.notice, |p, n| p.child(n))
                    .child(list)
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(rgba(0x00000055))
                .child(div().id("drawer-backdrop").absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        v.clear_playback_panel();
                        cx.notify()
                    }),
                ))
                .child(content),
        )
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
        self.send(Command::SeekTo(target));
        self.interact(cx)
    }

    pub(crate) fn play_next_episode(&mut self, cx: &mut Context<Self>) {
        let next = self
            .playback_route()
            .and_then(|(meta, video, _)| next_episode(meta, video))
            .map(|next| next.id.clone());
        if let Some(next) = next {
            self.find_playback_sources(next, true, cx);
        }
    }

    pub(crate) fn playback_prompts(
        &self,
        pad: f32,
        bottom: f32,
        width: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let a = self.desktop.as_ref()?;
        let (meta, video, _) = self.playback_route()?;
        let playback = &self.output.playback;
        let prefs = &a.playback_navigation.preferences;
        let intervals = self.skip_intervals();
        let mut layer = div().absolute().inset_0();
        let mut any = false;
        if self.skip_target().is_some()
            && let Some((i, action)) =
                active_skip_interval(&intervals, playback.position_ms, playback.duration_ms)
        {
            any = true;
            let position = playback.position_ms as f64 / 1000.0;
            let fraction = ((position - i.start_time) / (i.end_time - i.start_time)).clamp(0., 1.) as f32;
            layer = layer.child(
                div()
                    .id("skip-segment")
                    .role(gpui::Role::Button)
                    .tab_stop(true)
                    .cursor_pointer()
                    .aria_label(skip_prompt_label(i, action))
                    .child(skip_prompt_label(i, action))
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
        if self.next_threshold(prefs)
            && let Some(next) = next_episode(meta, video)
        {
            let skip_visible = any;
            any = true;
            let label = episode_label(next);
            let video = next.id.clone();
            let aired = has_aired(next, now_epoch_ms());
            // controls.css (.next-episode-thumb / .next-episode-copy / .next-episode-action)
            let mut thumb = div()
                .w(px(78.))
                .h(px(44.))
                .flex_none()
                .rounded(px(9.))
                .overflow_hidden()
                .bg(rgba(0xffffff14));
            if let Some((cache, url)) = a
                .data
                .as_ref()
                .and_then(|d| d.images.clone())
                .zip(next.thumbnail.as_ref().or(meta.background.as_ref()))
            {
                thumb = thumb.child(a.artwork.panel(cache, url.clone(), 384, 9.).size_full());
            }
            let copy = col()
                .min_w_0()
                .flex_1()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(10.))
                        .line_height(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgba(0xffffffcc))
                        .child("Next episode"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .line_height(px(12.5))
                        .truncate()
                        .text_color(rgba(0xffffffc7))
                        .child(if aired {
                            "Choose a source"
                        } else {
                            "Not yet released"
                        }),
                );
            let item =
                row()
                    .w_full()
                    .gap(px(8.))
                    .child(thumb)
                    .child(copy)
                    .when(aired && width >= 480., |r| {
                        r.child(
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .px_2()
                                .py_1()
                                .rounded_full()
                                .border_1()
                                .border_color(rgba(0xffffff33))
                                .child("Play"),
                        )
                    });
            let card = if let Some((due, _)) = a.playback_navigation.auto.countdown.as_ref() {
                let secs = due.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
                row()
                    .w_full()
                    .px_2()
                    .py_2()
                    .child(div().text_sm().child(format!("Next episode in {secs}s")))
                    .child(
                        button("cancel-next", "Cancel", cx, |v, cx| {
                            cx.stop_propagation();
                            v.cancel_auto_next();
                            cx.notify()
                        })
                        .occlude(),
                    )
                    .into_any_element()
            } else if aired {
                div()
                    .id("up-next")
                    .occlude()
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .cursor_pointer()
                    .aria_label("Next episode: choose a source")
                    .w_full()
                    .px(px(9.))
                    .py_2()
                    .rounded(px(16.))
                    .bg(rgba(0x191919e3))
                    .hover(|style| style.bg(rgb(0x292929)))
                    .focus(|style| style.border_1().border_color(rgb(0xf5f5f5)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.find_playback_sources(video.clone(), true, cx)
                    }))
                    .child(item)
                    .into_any_element()
            } else {
                div().px(px(9.)).py_2().child(item).into_any_element()
            };
            layer = layer.child(
                div()
                    .absolute()
                    .right(px(pad))
                    .bottom(px(if skip_visible && width < 560. {
                        bottom + 55.
                    } else {
                        bottom
                    }))
                    .w(px((width - 2. * pad).clamp(0., 292.)))
                    .rounded(px(16.))
                    .bg(rgba(0x191919e3))
                    .border_1()
                    .border_color(rgba(0xffffff1f))
                    .child(card),
            );
        }
        any.then_some(layer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unattended_selection_requires_one_unambiguous_unprotected_source() {
        let direct = |url: &str| StreamItem {
            url: Some(url.into()),
            ..Default::default()
        };
        let clear = direct("https://example.invalid/episode.mkv");
        assert!(automatic_source(std::slice::from_ref(&clear)).is_some());
        assert!(automatic_source(&[clear.clone(), direct("https://other.invalid/source.mkv")]).is_none());
        let mut protected = clear;
        protected.behavior_hints.clear_keys = Some("not-attachable".into());
        assert!(automatic_source(&[protected]).is_none());
        assert!(automatic_source(&[direct("https://user:password@example.invalid/episode.mkv")]).is_none());
    }
    #[test]
    fn next_episode_is_ordered_across_seasons_and_respects_release_date() {
        let episode = |id: &str, season, episode, released: Option<&str>| MetaVideo {
            id: id.into(),
            season: Some(season),
            episode: Some(episode),
            released: released.map(str::to_owned),
            ..Default::default()
        };
        let details = MetaDetails {
            videos: vec![
                episode("next", 2, 1, Some("2200-01-01")),
                episode("first", 1, 1, None),
                episode("current", 1, 2, None),
            ],
            ..Default::default()
        };
        let next = next_episode(&details, "current").unwrap();
        assert_eq!(next.id, "next");
        assert!(!has_aired(next, now_epoch_ms()));
        assert!(next_episode(&details, "next").is_none());
        assert!(next_episode(&details, "missing").is_none());
    }
}
