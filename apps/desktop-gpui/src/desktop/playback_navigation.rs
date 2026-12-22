//! Native sources/episodes drawers and skip/next prompts. The active decoder is retained until a
//! supported replacement has been selected; all lookups use the current profile's real addons.
use super::next_episode::has_aired;
use super::view::{button, col, row};
use super::*;
use crate::Command;
use gpui::{Div, FontWeight, MouseButton, div, px, rgb, rgba};
use nuvio_core::meta::MetaVideo;
use nuvio_core::release_date::now_epoch_ms;
use nuvio_player::next_episode::{SkipInterval, UpNextSettings};
use nuvio_player::skip_intro::{
    SkipSegmentsSettings, active_skip_interval, skip_prompt_label, skip_prompt_label_key,
};

pub(super) struct Preferences {
    skip_enabled: bool,
    introdb: bool,
    chapters_enabled: bool,
    caption_languages: Vec<String>,
    pub(super) up_next: UpNextSettings,
    /// How long a search waits for a better source, which sets how early the next one starts.
    pub(super) search_seconds: i32,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            skip_enabled: SkipSegmentsSettings::default().skip_intro_enabled,
            introdb: false,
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
    pub(super) next: super::next_episode::State,
    pub(super) binge: Option<super::next_episode::BingeRun>,
    pub(super) subtitles: super::playback_subtitles::AddonCaptions,
    pub(super) intro_lookup: super::intro_lookup::Lookup,
}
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
fn source_supported(data: Option<&Data>, row: &StreamItem) -> bool {
    data.is_some_and(|d| d.can_play(row))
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

    pub(super) fn skip_intervals(&self) -> std::borrow::Cow<'_, [SkipInterval]> {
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

    pub(super) fn find_playback_sources(
        &mut self,
        video: String,
        from_episodes: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_auto_next();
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
            move |v, outcome, _| {
                let (rows, notice) = match outcome {
                    Ok((rows, 0)) => (rows, None),
                    Ok((rows, _)) => (rows, Some("Some stream providers couldn’t be reached.")),
                    Err(_) => (Vec::new(), Some("Couldn’t load sources. Try reloading.")),
                };
                if let Some(Drawer::Sources(sources)) = v.app().playback_navigation.panel.as_mut() {
                    sources.rows = Some(rows);
                    sources.notice = notice;
                }
            },
        );
    }

    fn launch_drawer_source(&mut self, video: String, source: StreamItem, cx: &mut Context<Self>) {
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
        self.count_binge(&meta, &video, false);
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
                                v.launch_drawer_source(video.clone(), source.clone(), cx)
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
