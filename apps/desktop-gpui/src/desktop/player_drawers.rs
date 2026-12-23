//! The Sources and Episodes panels at the right edge of the player (`sourceModal`,
//! `episodesModal`). The current video plays on until another source was chosen.
use super::next_episode::has_aired;
use super::*;
use crate::services::stream_search::State;
use gpui::{
    AnimationExt as _, AnyElement, Div, FontWeight, ListAlignment, ListState, MouseButton, Role,
    SharedString, Stateful, Task, div, px, rgb, rgba,
};
use nuvio_core::meta::MetaVideo;
use nuvio_core::release_date::now_epoch_ms;
use std::{cell::Cell, collections::HashSet, rc::Rc};

const SECONDARY: u32 = 0xffffffb8;
const MUTED: u32 = 0xffffffa3;

/// A list that only lays out the rows on screen, with its scrollbar.
struct Rows {
    list: ListState,
    estimated: Rc<Cell<f32>>,
}
impl Rows {
    fn new(count: usize) -> Self {
        Self {
            list: ListState::new(count, ListAlignment::Top, px(240.)),
            estimated: Default::default(),
        }
    }
    /// More results arrived: what is on screen stays where it was.
    fn update(&self, count: usize) {
        let top = self.list.logical_scroll_top();
        self.list.reset(count);
        self.list.scroll_to(top);
        self.estimated.set(0.);
    }
}

pub(super) enum Drawer {
    Episodes(Episodes),
    Sources(Sources),
    /// Where a part of the episode starts and ends, for IntroDB.
    Submission,
}
pub(super) struct Episodes {
    season: Option<i32>,
    watched: HashSet<String>,
    rows: Rows,
}
pub(super) struct Sources {
    video: String,
    pub(super) from_episodes: bool,
    filter: Option<String>,
    state: Option<State>,
    failure: Option<String>,
    rows: Rows,
    _search: Option<Task<()>>,
}
impl Sources {
    /// The results under the chosen provider.
    fn shown(&self) -> Vec<&Arc<StreamItem>> {
        let groups = self.state.iter().flat_map(|state| &state.groups);
        groups
            .filter(|group| self.filter.as_ref().is_none_or(|filter| *filter == group.id))
            .flat_map(|group| group.streams.iter())
            .collect()
    }
    fn searching(&self) -> bool {
        self.failure.is_none() && self.state.as_ref().is_none_or(|state| !state.complete)
    }
}

/// The episodes of a season, in order. The first one also has those without a season.
fn episodes_of(meta: &MetaDetails, season: Option<i32>) -> Vec<&MetaVideo> {
    let Some(season) = season else {
        return meta.videos.iter().collect();
    };
    let mut episodes = meta.episodes_of(season);
    if meta.seasons().first() == Some(&season) {
        episodes.extend(meta.videos.iter().filter(|video| video.season.is_none()));
    }
    episodes
}

fn season_label(season: i32, cx: &gpui::App) -> String {
    if season == 0 {
        crate::locale::tr(cx, "episodes_specials", "Specials").to_owned()
    } else {
        crate::locale_format::text(
            cx,
            "episodes_season",
            "Season %1$d",
            &[crate::locale_format::Arg::Number(season)],
        )
    }
}

impl Player {
    fn drawer(&self) -> Option<&Drawer> {
        self.desktop.as_ref()?.playback_navigation.panel.as_ref()
    }
    pub(crate) fn playback_panel_open(&self) -> bool {
        self.drawer().is_some()
    }
    pub(crate) fn episodes_drawer_open(&self) -> bool {
        match self.drawer() {
            Some(Drawer::Episodes(_)) => true,
            Some(Drawer::Sources(sources)) => sources.from_episodes,
            Some(Drawer::Submission) | None => false,
        }
    }
    pub(crate) fn sources_drawer_open(&self) -> bool {
        matches!(self.drawer(), Some(Drawer::Sources(_))) && !self.episodes_drawer_open()
    }
    pub(crate) fn clear_playback_panel(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            a.playback_navigation.panel = None;
        }
    }

    pub(super) fn open_drawer(&mut self, drawer: Drawer) {
        self.cancel_auto_next();
        self.panel = None;
        self.app().playback_navigation.panel = Some(drawer);
    }

    pub(crate) fn show_playback_episodes(&mut self) {
        let Some((meta, current, _)) = self
            .playback_route()
            .filter(|(meta, _, _)| !meta.videos.is_empty())
        else {
            return;
        };
        let (meta, current) = (meta.clone(), current.to_owned());
        let season = meta
            .videos
            .iter()
            .find(|episode| episode.id == current)
            .and_then(|episode| episode.season)
            .or_else(|| meta.seasons().first().copied());
        let watched = self
            .app()
            .data
            .as_ref()
            .and_then(|data| data.details_state(&meta).ok())
            .map(|state| state.watched_episodes)
            .unwrap_or_default();
        let episodes = episodes_of(&meta, season);
        let rows = Rows::new(episodes.len());
        if let Some(at) = episodes.iter().position(|episode| episode.id == current) {
            rows.list.scroll_to(gpui::ListOffset {
                item_ix: at,
                offset_in_item: px(0.),
            });
        }
        self.open_drawer(Drawer::Episodes(Episodes {
            season,
            watched,
            rows,
        }));
    }

    fn show_season(&mut self, season: i32) {
        let Some((meta, _, _)) = self.playback_route() else {
            return;
        };
        let count = episodes_of(meta, Some(season)).len();
        if let Some(Drawer::Episodes(episodes)) = &mut self.app().playback_navigation.panel {
            episodes.season = Some(season);
            episodes.rows = Rows::new(count);
        }
    }

    pub(crate) fn show_playback_sources(&mut self, cx: &mut Context<Self>) {
        if let Some((_, video, _)) = self.playback_route() {
            let video = video.to_owned();
            self.search_drawer_sources(video, false, false, cx);
        }
    }

    /// The sources of an episode chosen in the panel, or that could not start by itself.
    pub(super) fn find_playback_sources(&mut self, video: String, cx: &mut Context<Self>) {
        let aired = self.playback_route().is_some_and(|(meta, _, _)| {
            meta.videos
                .iter()
                .find(|episode| episode.id == video)
                .is_none_or(|episode| has_aired(episode, now_epoch_ms()))
        });
        let Some((meta, current, _)) = self.playback_route() else {
            return;
        };
        let (meta, other) = (meta.clone(), current != video);
        if aired && !(other && self.play_downloaded(&meta, &video, false, cx)) {
            self.search_drawer_sources(video, true, false, cx);
        }
    }

    /// A release played or failed: the list of the open panel says so.
    pub(super) fn arrange_drawer(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.desktop.as_mut() else { return };
        let Some(data) = &a.data else { return };
        if let Some(Drawer::Sources(sources)) = &mut a.playback_navigation.panel
            && let Some(state) = &sources.state
        {
            sources.state = Some(data.with_outcomes(state));
            let count = sources.shown().len();
            sources.rows.update(count);
            cx.notify();
        }
    }

    /// Joins the search for the video, or uses what it already found.
    fn search_drawer_sources(
        &mut self,
        video: String,
        from_episodes: bool,
        again: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((meta, _, _)) = self.playback_route() else {
            return;
        };
        let meta = meta.clone();
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let arranger = data.clone();
        let search = {
            let video = video.clone();
            rt().spawn(async move { data.search_streams(&meta, &video, again).await })
        };
        let wanted = video.clone();
        let task = cx.spawn(async move |this, cx| {
            let update = |cx: &mut gpui::AsyncApp, change: &dyn Fn(&mut Sources)| {
                this.update(cx, |v, cx| {
                    let Some(Drawer::Sources(sources)) = &mut v.app().playback_navigation.panel else {
                        return;
                    };
                    if sources.video == wanted {
                        change(sources);
                        cx.notify();
                    }
                })
                .is_ok()
            };
            let mut search = match search.await {
                Ok(Ok(search)) => search,
                Ok(Err(error)) => {
                    update(cx, &|sources| sources.failure = Some(error.clone()));
                    return;
                }
                Err(_) => return,
            };
            loop {
                let state = arranger.with_outcomes(&search.borrow_and_update());
                let shown = update(cx, &|sources| {
                    sources.state = Some(state.clone());
                    let count = sources.shown().len();
                    sources.rows.update(count);
                });
                if !shown || state.settled() || search.changed().await.is_err() {
                    return;
                }
            }
        });
        self.open_drawer(Drawer::Sources(Sources {
            video,
            from_episodes,
            filter: None,
            state: None,
            failure: None,
            rows: Rows::new(0),
            _search: Some(task),
        }));
        cx.notify();
    }

    fn filter_sources(&mut self, filter: Option<String>) {
        if let Some(Drawer::Sources(sources)) = &mut self.app().playback_navigation.panel {
            sources.filter = filter;
            sources.rows = Rows::new(sources.shown().len());
        }
    }

    /// The player turns to another source or episode. The list behind it follows.
    pub(super) fn change_playing(
        &mut self,
        meta: &Arc<MetaDetails>,
        video: &str,
        state: &State,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        // Sends the final progress and queues the end of the old session.
        self.end_playback(cx);
        let a = self.app();
        a.navigate(
            Page::Streams {
                meta: meta.clone(),
                video: video.to_owned(),
                rows: state.rows(),
            },
            false,
        );
        a.stream_page.goes_on = true;
        a.stream_filter = None;
        a.stream_groups.clone_from(&state.groups);
        self.follow_streams(data, meta.clone(), video.to_owned(), false, None, cx);
    }

    fn play_drawer_source(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((meta, current, _)) = self.playback_route() else {
            return;
        };
        let (meta, current) = (meta.clone(), current.to_owned());
        let paused = self.output.playback.paused;
        let position = self.output.playback.position_ms.max(0);
        let a = self.app();
        let Some(Drawer::Sources(sources)) = &a.playback_navigation.panel else {
            return;
        };
        let (Some(row), Some(state)) = (
            sources.shown().get(index).map(|row| StreamItem::clone(row)),
            &sources.state,
        ) else {
            return;
        };
        if !a.data.as_ref().is_some_and(|data| playable(data, &row)) {
            return;
        }
        let (video, state) = (sources.video.clone(), state.clone());
        let same = current == video;
        self.count_binge(&meta, &video, false);
        self.change_playing(&meta, &video, &state, cx);
        self.play_row_at_with_intent(meta, video, row, same.then_some(position), !same || !paused, cx);
    }

    pub(crate) fn playback_drawer(&self, width: f32, height: f32, cx: &Context<Self>) -> Option<Div> {
        let drawer = self.drawer()?;
        if matches!(drawer, Drawer::Submission) {
            return self.submission_panel(width, height, cx);
        }
        let (meta, current, _) = self.playback_route()?;
        let panel_width = (width - 24.).clamp(0., 520.);
        let content = match drawer {
            Drawer::Episodes(episodes) => self.episodes_panel(episodes, meta, cx),
            Drawer::Sources(sources) => self.sources_panel(sources, meta, cx),
            Drawer::Submission => return None,
        };
        let panel = content
            .absolute()
            .top_0()
            .h_full()
            .w(px(panel_width))
            .occlude()
            .flex()
            .flex_col()
            .p(px(24.))
            .rounded_l(px(16.))
            .bg(rgb(0x16171d))
            .text_color(rgb(0xffffff));
        // The panel of an episode's sources takes the place of the episodes without moving.
        let name = match drawer {
            Drawer::Sources(sources) if sources.video == current && !sources.from_episodes => {
                "sources-drawer"
            }
            _ => "episodes-drawer",
        };
        let panel = if cx.reduce_motion() {
            panel.right_0().into_any_element()
        } else {
            panel
                .with_animation(
                    name,
                    gpui::Animation::new(Duration::from_millis(280)).with_easing(gpui::ease_out_quint()),
                    move |panel, shown| panel.right(px(-panel_width * (1. - shown))),
                )
                .into_any_element()
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .bg(rgba(0x00000057))
                .child(div().id("drawer-backdrop").absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        v.clear_playback_panel();
                        cx.notify()
                    }),
                ))
                .child(panel),
        )
    }

    fn episodes_panel(&self, episodes: &Episodes, meta: &Arc<MetaDetails>, cx: &Context<Self>) -> Div {
        let seasons = meta.seasons();
        let chips = seasons.iter().map(|season| {
            let season = *season;
            chip(
                ("playback-season", season as usize),
                season_label(season, cx),
                episodes.season == Some(season),
                false,
                cx,
                move |v| v.show_season(season),
            )
        });
        let weak = cx.weak_entity();
        let count = episodes_of(meta, episodes.season).len();
        let list = gpui::list(episodes.rows.list.clone(), move |index, _, app| {
            weak.update(app, |v, cx| v.episode_row(index, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        });
        div()
            .child(header(
                crate::locale::tr(cx, "compose_player_panel_episodes", "Episodes"),
                None,
                cx,
            ))
            .when(!seasons.is_empty(), |panel| {
                panel.child(chip_row("playback-season-filter").children(chips))
            })
            .child(body(
                &episodes.rows,
                list,
                (count == 0).then(|| {
                    crate::locale::tr(
                        cx,
                        "compose_player_no_episodes_available",
                        "No episodes available",
                    )
                    .into()
                }),
                self.desktop.as_ref(),
            ))
    }

    fn episode_row(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let Drawer::Episodes(episodes) = self.drawer()? else {
            return None;
        };
        let a = self.desktop.as_ref()?;
        let (meta, current, _) = self.playback_route()?;
        let episode = *episodes_of(meta, episodes.season).get(index)?;
        let playing = episode.id == current;
        let watched = episodes.watched.contains(&episode.id);
        let aired = has_aired(episode, now_epoch_ms());
        let hidden = !watched
            && !playing
            && a.data
                .as_ref()
                .is_some_and(|data| data.meta_screen.blur_unwatched_episodes);
        let art = a
            .data
            .as_ref()
            .and_then(|data| data.images.clone())
            .zip(episode.thumbnail.as_ref())
            .map(|(cache, url)| {
                if hidden {
                    a.artwork.spoiler_panel(cache, url.clone(), 384, 12.)
                } else {
                    a.artwork.panel(cache, url.clone(), 384, 12.)
                }
                .size_full()
            });
        let accent = rgb(shell::colors(a).secondary.to_rgb_u32());
        let on_accent = rgb(shell::colors(a).on_secondary.to_rgb_u32());
        let thumb = div()
            .relative()
            .flex_none()
            .w(px(130.))
            .h(px(90.))
            .overflow_hidden()
            .rounded(px(12.))
            .bg(rgba(0xffffff14))
            .children(art)
            .children(player_overlays::episode_code(episode, cx).map(|code| {
                div()
                    .absolute()
                    .left(px(8.))
                    .bottom(px(8.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .bg(rgba(0x000000bf))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(code)
            }))
            .when(watched, |thumb| {
                thumb.child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .size(px(22.))
                        .rounded_full()
                        .bg(accent)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::hud::icon("icon-check", 14.).text_color(on_accent)),
                )
            });
        let name: SharedString = if episode.title.trim().is_empty() {
            player_overlays::episode_title(episode, cx).into()
        } else {
            episode.title.clone().into()
        };
        let released = if aired {
            episode
                .released
                .as_deref()
                .map(|raw| crate::locale_format::release_date(cx, raw))
        } else {
            Some(crate::locale::tr(cx, "player_next_episode_unaired", "Unaired").to_owned())
        };
        let copy = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(17.5))
                    .font_weight(FontWeight::BOLD)
                    .child(name.clone()),
            )
            .children(released.map(|date| {
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgba(MUTED))
                    .child(date)
            }))
            .children(
                episode
                    .overview
                    .as_ref()
                    .filter(|text| !text.trim().is_empty())
                    .map(|text| {
                        div()
                            .text_size(px(12.))
                            .line_height(px(15.6))
                            .text_color(rgba(MUTED))
                            .line_clamp(2)
                            .child(text.clone())
                    }),
            );
        let id = episode.id.clone();
        let row = div()
            .id(("playback-episode", index))
            .role(Role::Button)
            .aria_label(name)
            .min_h(px(110.))
            .flex()
            .items_start()
            .gap(px(14.))
            .p(px(if playing { 8. } else { 9. }))
            .rounded(px(16.))
            .bg(rgba(0xffffff14))
            .map(|row| {
                if playing {
                    row.border_2().border_color(rgb(0x9ecaff))
                } else {
                    row.border_1().border_color(rgba(0))
                }
            })
            .child(thumb)
            .child(copy)
            .when(!aired, |row| row.opacity(0.5))
            .when(aired, |row| {
                row.tab_index(0)
                    .cursor_pointer()
                    .hover(|row| row.bg(rgba(0xffffff1f)))
                    .focus_visible(|row| row.border_color(rgb(0xf5f5f5)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.find_playback_sources(id.clone(), cx)
                    }))
            });
        Some(div().pb(px(8.)).child(row).into_any_element())
    }

    fn sources_panel(&self, sources: &Sources, meta: &Arc<MetaDetails>, cx: &Context<Self>) -> Div {
        let text = |key, fallback: &'static str| crate::locale::tr(cx, key, fallback);
        let (video, from_episodes) = (sources.video.clone(), sources.from_episodes);
        let reload = action(
            "drawer-reload",
            text("compose_action_reload", "Reload"),
            cx,
            move |v, cx| v.search_drawer_sources(video.clone(), from_episodes, true, cx),
        );
        let title = if from_episodes {
            text("compose_player_panel_streams", "Streams")
        } else {
            text("compose_player_panel_sources", "Sources")
        };
        let context: SharedString = meta
            .videos
            .iter()
            .find(|episode| episode.id == sources.video)
            .map_or_else(
                || meta.name.clone(),
                |episode| player_overlays::episode_title(episode, cx),
            )
            .into();
        let context = div()
            .min_w_0()
            .flex_1()
            .truncate()
            .text_size(px(16.))
            .line_height(px(22.))
            .text_color(rgba(SECONDARY))
            .child(context);
        let groups: Vec<_> = sources
            .state
            .iter()
            .flat_map(|state| &state.groups)
            .filter(|group| group.failed || !group.streams.is_empty())
            .collect();
        let mut chips = vec![chip(
            "playback-source-all",
            text("collections_tab_all", "All").to_owned(),
            sources.filter.is_none(),
            false,
            cx,
            |v| v.filter_sources(None),
        )];
        for (index, group) in groups.iter().enumerate() {
            let id = group.id.clone();
            chips.push(chip(
                ("playback-source-filter", index),
                group.name.clone(),
                sources.filter.as_ref() == Some(&group.id),
                group.failed,
                cx,
                move |v| v.filter_sources(Some(id.clone())),
            ));
        }
        let weak = cx.weak_entity();
        let list = gpui::list(sources.rows.list.clone(), move |index, _, app| {
            weak.update(app, |v, cx| v.source_row(index, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        });
        let empty = sources.shown().is_empty().then(|| {
            if let Some(failure) = &sources.failure {
                failure.clone().into()
            } else if sources.searching() {
                text("streams_fetching", "Fetching…").into()
            } else {
                text("compose_player_no_streams_found", "No streams found").into()
            }
        });
        let back = from_episodes.then(|| {
            action(
                "drawer-episodes-back",
                text("action_back", "Back"),
                cx,
                |v, cx| {
                    v.show_playback_episodes();
                    cx.notify()
                },
            )
        });
        let panel = div().child(header(title, (!from_episodes).then_some(reload), cx));
        let panel = if from_episodes {
            let video = sources.video.clone();
            panel.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .mt(px(16.))
                    .children(back)
                    .child(action(
                        "drawer-reload",
                        text("compose_action_reload", "Reload"),
                        cx,
                        move |v, cx| v.search_drawer_sources(video.clone(), true, true, cx),
                    ))
                    .child(context),
            )
        } else {
            panel.child(div().flex().flex_none().mt(px(6.)).mb(px(4.)).child(context))
        };
        panel
            .when(chips.len() > 1, |panel| {
                panel.child(chip_row("playback-source-filters").children(chips))
            })
            .child(body(&sources.rows, list, empty, self.desktop.as_ref()))
    }

    fn source_row(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let Drawer::Sources(sources) = self.drawer()? else {
            return None;
        };
        let a = self.desktop.as_ref()?;
        let (_, current, _) = self.playback_route()?;
        let row = *sources.shown().get(index)?;
        let look = a.native_settings.stream_appearance.unwrap_or_default();
        let playing = sources.video == current
            && a.stream_page
                .playing
                .as_ref()
                .is_some_and(|playing| streams::same_result(playing, row));
        let enabled = a.data.as_ref().is_some_and(|data| playable(data, row));
        let accent = shell::colors(a).secondary.to_rgb_u32();
        let label: SharedString = row.label().to_owned().into();
        let tags = streams::badge_row(row, look, a, cx).map(|tags| tags.flex_wrap());
        let (above, below) = match look.placement {
            nuvio_core::badges::StreamBadgePlacement::Top => (tags, None),
            nuvio_core::badges::StreamBadgePlacement::Bottom => (None, tags),
        };
        let top = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(14.))
                    .line_height(px(17.5))
                    .font_weight(FontWeight::BOLD)
                    .child(label.clone()),
            )
            .when(playing, |top| {
                top.child(
                    div()
                        .flex_none()
                        .px(px(7.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(rgb(accent))
                        .text_color(rgb(shell::colors(a).on_secondary.to_rgb_u32()))
                        .text_size(px(10.))
                        .line_height(px(11.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(crate::locale::tr(cx, "compose_player_playing", "Playing")),
                )
            });
        let copy = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .children(above.map(|tags| tags.mt(px(2.)).mb(px(6.))))
            .child(top)
            .children(
                row.description
                    .as_ref()
                    .filter(|text| !text.trim().is_empty())
                    .map(|text| {
                        div()
                            .mt(px(4.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(rgba(MUTED))
                            .child(text.clone())
                    }),
            )
            .children(below.map(|tags| tags.mt(px(6.)).mb(px(2.))));
        let addon = look.logos.then(|| {
            let logo = a
                .data
                .as_ref()
                .and_then(|data| data.images.clone())
                .zip(row.addon_logo.as_ref().filter(|url| !url.trim().is_empty()))
                .map(|(cache, url)| {
                    a.artwork
                        .fitted(cache, url.clone(), 48, 6., gpui::ObjectFit::Contain)
                        .size(px(28.))
                        .flex_none()
                });
            div()
                .flex_none()
                .self_center()
                .ml(px(12.))
                .max_w(px(72.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .children(logo)
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(10.))
                        .line_height(px(12.))
                        .text_color(rgba(MUTED))
                        .child(row.addon_name.clone()),
                )
        });
        let tint = |alpha: u32| rgba(accent << 8 | alpha);
        let card = div()
            .id(("playback-source", index))
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .items_center()
            .min_h(px(58.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(12.))
            .border_1()
            .map(|card| {
                if playing {
                    card.border_color(tint(0x85)).bg(tint(0x1f))
                } else {
                    card.border_color(rgba(0)).bg(rgba(0xffffff14))
                }
            })
            .child(copy)
            .children(addon)
            .when(!enabled, |card| card.opacity(0.5))
            .when(enabled, |card| {
                card.tab_index(0)
                    .cursor_pointer()
                    .hover(move |card| card.bg(if playing { tint(0x2e) } else { rgba(0xffffff1f) }))
                    .focus_visible(|card| card.border_color(rgb(0xf5f5f5)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.play_drawer_source(index, cx)
                    }))
            });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let card = card.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| {
                    TEST_SOURCES.with_borrow_mut(|rows| {
                        rows.insert(index, bounds);
                    })
                },
            )
            .absolute()
            .inset_0(),
        );
        Some(div().pb(px(8.)).child(card).into_any_element())
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TEST_SOURCES: std::cell::RefCell<std::collections::BTreeMap<usize, gpui::Bounds<gpui::Pixels>>>
        = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// The centre of a source in the open panel, once it was drawn and the panel stopped moving.
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn drawer_source(
    app: &mut gpui::HeadlessAppContext,
    win: gpui::WindowHandle<Player>,
    index: usize,
) -> (f32, f32) {
    app.update(|cx| cx.set_reduce_motion(true));
    let limit = Instant::now() + Duration::from_secs(20);
    loop {
        TEST_SOURCES.with_borrow_mut(|rows| rows.clear());
        app.run_until_parked();
        app.update_window(win.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx)
        })
        .unwrap();
        if let Some(bounds) = TEST_SOURCES.with_borrow(|rows| rows.get(&index).copied()) {
            return (f32::from(bounds.center().x), f32::from(bounds.center().y));
        }
        assert!(Instant::now() < limit, "source {index} was not drawn");
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// A torrent without P2P asks for it, as in the list.
fn playable(data: &Data, row: &StreamItem) -> bool {
    data.can_play(row) || data.engines.needs_consent(row)
}

/// The panel's title, with what it offers at the right.
fn header(title: &'static str, extra: Option<Stateful<Div>>, cx: &Context<Player>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(24.))
                .line_height(px(32.))
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .children(extra)
                .child(action(
                    "drawer-close",
                    crate::locale::tr(cx, "action_close", "Close"),
                    cx,
                    |v, cx| {
                        v.clear_playback_panel();
                        cx.notify()
                    },
                )),
        )
}

/// `.panel-button`.
fn action(
    id: &'static str,
    label: &'static str,
    cx: &Context<Player>,
    run: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    crate::hud::caption_style::panel_button(id, label, label, false, cx, run)
}

fn chip_row(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .gap(px(8.))
        .mt(px(8.))
        .px(px(8.))
        .py(px(4.))
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
}

fn chip(
    id: impl Into<gpui::ElementId>,
    label: String,
    selected: bool,
    failed: bool,
    cx: &Context<Player>,
    choose: impl Fn(&mut Player) + 'static,
) -> Stateful<Div> {
    let chip = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .h(px(40.))
        .px(px(16.))
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .focus_visible(|chip| chip.border_color(rgb(0x9ecaff)))
        .text_size(px(14.))
        .line_height(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
        .on_click(cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            choose(v);
            v.interact(cx)
        }));
    if selected {
        chip.border_color(rgba(0))
            .bg(rgb(0xffffff))
            .text_color(rgb(0x000000))
    } else if failed {
        chip.border_color(rgba(0xff5c5cb3))
            .bg(rgba(0xff5c5c0f))
            .text_color(rgb(0xff8f8f))
    } else {
        chip.border_color(rgba(0xffffff1f))
            .bg(rgba(0xffffff14))
            .text_color(rgba(SECONDARY))
            .hover(|chip| chip.bg(rgba(0xffffff21)))
    }
}

/// The rows under the chips, or why there are none.
fn body(rows: &Rows, list: gpui::List, empty: Option<SharedString>, a: Option<&Desktop>) -> Div {
    let area = div().relative().flex_1().min_h_0().mt(px(16.));
    if let Some(text) = empty {
        return area.child(
            div()
                .py(px(24.))
                .text_center()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(rgba(MUTED))
                .child(text),
        );
    }
    let bar = a.map(|a| {
        scrollbar::vertical(
            "player-drawer-scrollbar",
            scrollbar::Target::Rows {
                list: rows.list.clone(),
                estimated: rows.estimated.clone(),
            },
            scrollbar::Tone::themed(a),
        )
    });
    area.child(list.size_full().px(px(8.))).children(bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_season_lists_its_episodes_in_order_and_the_first_one_the_loose_ones() {
        let video = |id: &str, season, episode| MetaVideo {
            id: id.into(),
            season,
            episode,
            ..Default::default()
        };
        let meta = MetaDetails {
            videos: vec![
                video("s2", Some(2), Some(1)),
                video("s1e2", Some(1), Some(2)),
                video("loose", None, None),
                video("s1e1", Some(1), Some(1)),
            ],
            ..Default::default()
        };
        let ids = |season| {
            let rows = episodes_of(&meta, season);
            rows.into_iter()
                .map(|video| video.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(Some(1)), ["s1e1", "s1e2", "loose"]);
        assert_eq!(ids(Some(2)), ["s2"]);
        assert_eq!(ids(None).len(), 4);
    }
}
