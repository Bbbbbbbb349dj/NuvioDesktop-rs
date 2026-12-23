//! Release-style season selection and the native episode shelf.
use super::{
    spatial,
    view::{col, row},
    *,
};
use gpui::{
    Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Role, ScrollHandle, div, linear_color_stop,
    linear_gradient, point, px, rgb, rgba,
};
use nuvio_core::meta::MetaVideo;
use std::collections::BTreeSet;

#[path = "season_actions.rs"]
pub(super) mod season_actions;

#[derive(Default)]
pub(super) struct Ui {
    pub(super) page_scroll: ScrollHandle,
    pub(super) rail: ScrollHandle,
    pub(super) reveal_target: std::cell::Cell<bool>,
    pub(super) season_menu: Option<season_actions::Open>,
    lines: super::near::Lines,
}

fn normalized(season: Option<i32>) -> i32 {
    nuvio_trackers::series::normalize_details_season(season)
}

fn order(season: i32) -> i32 {
    if season == 0 { i32::MAX } else { season }
}
fn seasons(m: &MetaDetails) -> Vec<i32> {
    let mut result = m
        .videos
        .iter()
        .filter(|v| v.season.is_some() || v.episode.is_some())
        .map(|v| normalized(v.season))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if result.is_empty() && m.kind != "series" && !m.videos.is_empty() {
        result.push(0)
    }
    result.sort_unstable_by_key(|&s| order(s));
    result
}
fn episodes(m: &MetaDetails, season: i32) -> Vec<&MetaVideo> {
    let episodes = nuvio_trackers::series::sorted_playable_episodes(m);
    if episodes.is_empty() && m.kind != "series" && season == 0 {
        return m.videos.iter().collect();
    }
    episodes
        .into_iter()
        .filter(|v| normalized(v.season) == season)
        .collect()
}

pub(super) fn initial_season(m: &MetaDetails, target: Option<&str>) -> Option<i32> {
    let available = seasons(m);
    target
        .and_then(|id| m.videos.iter().find(|e| e.id == id))
        .map(|e| normalized(e.season))
        .filter(|n| available.contains(n))
        .or_else(|| available.first().copied())
}

pub(super) fn available(ep: &MetaVideo) -> bool {
    nuvio_trackers::series::is_released_by(ep.released.as_deref(), ep.available, services::now())
}

fn label(season: i32, cx: &Context<Player>) -> String {
    if season == 0 {
        crate::locale::tr(cx, "episodes_specials", "Specials").into()
    } else {
        crate::locale_format::text(
            cx,
            "episodes_season",
            "Season %1$d",
            &[crate::locale_format::Arg::Number(season)],
        )
    }
}
fn season_image(m: &MetaDetails, season: i32) -> Option<&str> {
    m.season_posters
        .iter()
        .find(|(s, _)| *s == season)
        .map(|(_, url)| url.as_str())
        .or_else(|| {
            m.videos
                .iter()
                .filter(|v| normalized(v.season) == season && v.season_poster.is_some())
                .min_by(|a, b| {
                    (a.episode.unwrap_or(i32::MAX), a.released.as_deref().unwrap_or(""))
                        .cmp(&(b.episode.unwrap_or(i32::MAX), b.released.as_deref().unwrap_or("")))
                })
                .and_then(|v| v.season_poster.as_deref())
        })
}
#[derive(Clone, Copy)]
struct Size {
    w: f32,
    h: f32,
    gap: f32,
    inner: f32,
    bottom: f32,
    title: f32,
    title_line: f32,
    body: f32,
    body_line: f32,
    secondary: f32,
    badge: f32,
    badge_h: f32,
    badge_v: f32,
    radius: f32,
    lines: usize,
}

fn size(width: f32) -> Size {
    if width >= 1300. {
        Size {
            w: 420.,
            h: 256.,
            gap: 18.,
            inner: 16.,
            bottom: 18.,
            title: 18.,
            title_line: 24.,
            body: 14.,
            body_line: 20.,
            secondary: 12.,
            badge: 11.,
            badge_h: 10.,
            badge_v: 5.,
            radius: 8.,
            lines: 3,
        }
    } else if width >= 1000. {
        Size {
            w: 384.,
            h: 236.,
            gap: 16.,
            inner: 14.,
            bottom: 16.,
            title: 17.,
            title_line: 22.,
            body: 13.,
            body_line: 18.,
            secondary: 12.,
            badge: 10.,
            badge_h: 9.,
            badge_v: 4.,
            radius: 7.,
            lines: 3,
        }
    } else if width >= 760. {
        Size {
            w: 340.,
            h: 212.,
            gap: 14.,
            inner: 12.,
            bottom: 14.,
            title: 16.,
            title_line: 21.,
            body: 12.,
            body_line: 17.,
            secondary: 11.,
            badge: 10.,
            badge_h: 8.,
            badge_v: 4.,
            radius: 6.,
            lines: 2,
        }
    } else {
        Size {
            w: 296.,
            h: 184.,
            gap: 12.,
            inner: 10.,
            bottom: 12.,
            title: 14.,
            title_line: 19.,
            body: 11.,
            body_line: 15.,
            secondary: 10.,
            badge: 9.,
            badge_h: 7.,
            badge_v: 3.,
            radius: 5.,
            lines: 2,
        }
    }
}

fn art(a: &Desktop, url: Option<&str>, width: f32, height: f32, radius: f32, blur: bool) -> Div {
    let ground = div().absolute().inset_0().rounded(px(radius)).bg(rgb(0x222222));
    ground.when_some(
        a.data.as_ref().and_then(|d| d.images.clone()).zip(url),
        |art, (cache, url)| {
            let frame = if blur {
                a.artwork.spoiler_panel(cache, url.to_owned(), 768, radius)
            } else {
                a.card_art().panel(cache, url.to_owned(), 768, radius)
            };
            art.child(frame.w(px(width)).h(px(height)))
        },
    )
}

fn fade(height: f32, radius: f32) -> Div {
    let mut gradient = div().absolute().inset_0();
    for (from, to, start, end) in [
        (0.42, 0.56, 0, 51),
        (0.56, 0.70, 51, 115),
        (0.70, 0.84, 115, 173),
        (0.84, 1., 173, 235),
    ] {
        gradient = gradient.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((height * from).round()))
                .h(px((height * to).round() - (height * from).round()))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(start), 0.),
                    linear_color_stop(rgba(end), 1.),
                ))
                .when(to >= 1., |piece| piece.rounded_b(px(radius))),
        );
    }
    gradient
}

fn card(
    a: &Desktop,
    m: &Arc<MetaDetails>,
    ep: &MetaVideo,
    (s, list_width): (Size, Option<f32>),
    i: usize,
    cx: &Context<Player>,
) -> Div {
    let active = available(ep);
    let watched = a.details.watched_episodes.contains(&ep.id);
    let progress = a.details.episode_progress.get(&ep.id).copied();
    let r = a
        .data
        .as_ref()
        .map_or(12., |d| d.poster.corner_radius_dp.clamp(0, 32) as f32);
    let list = list_width.is_some();
    let w = list_width.unwrap_or(s.w);
    let spoiler = !watched
        && (ep.season.is_some() || ep.episode.is_some())
        && a.data
            .as_ref()
            .is_some_and(|d| d.meta_screen.blur_unwatched_episodes);
    let thumb = ep
        .thumbnail
        .as_deref()
        .or(m.background.as_deref())
        .or(m.poster.as_deref());
    let title = m.clone();
    let video = ep.id.clone();
    let action = move |v: &mut Player, cx: &mut Context<Player>| v.streams(title.clone(), video.clone(), cx);
    let pointer = action.clone();

    let mut copy = col()
        .absolute()
        .left(px(if list { s.w + s.inner } else { s.inner }))
        .right(px(s.inner))
        .when(list, |el| el.top(px(s.inner)))
        .when(!list, |el| {
            el.bottom(px(if progress.is_some() { 18. } else { s.bottom }))
        })
        .gap(px(6.));
    if !list && (ep.season.is_some() || ep.episode.is_some()) {
        let n = normalized(ep.season);
        let badge = ep.episode.map_or_else(
            || label(n, cx),
            |e| {
                crate::locale_format::text(
                    cx,
                    "compose_player_episode_code_full",
                    "S%1$d E%2$d",
                    &[
                        crate::locale_format::Arg::Number(n),
                        crate::locale_format::Arg::Number(e),
                    ],
                )
            },
        );
        copy = copy.child(
            div()
                .self_start()
                .rounded(px(s.radius))
                .bg(rgba(0x0000006b))
                .px(px(s.badge_h))
                .py(px(s.badge_v))
                .text_size(px(s.badge * 1.08))
                .line_height(px((s.badge + 1.) * 1.08))
                .font_weight(FontWeight::SEMIBOLD)
                .child(badge),
        );
    }
    copy = copy.child(
        div()
            .text_size(px(s.title * 1.08))
            .line_height(px(s.title_line * 1.08))
            .font_weight(FontWeight::EXTRA_BOLD)
            .line_clamp(2)
            .child(ep.title.clone()),
    );
    if let Some(overview) = ep.overview.as_ref().filter(|s| !s.trim().is_empty()) {
        copy = copy.child(
            div()
                .relative()
                .top(px(-1.))
                .text_size(px(s.body * 1.14))
                .line_height(px(s.body_line * 1.08))
                .text_color(rgba(0xffffffdb))
                .line_clamp(s.lines)
                .child(overview.clone()),
        );
    }
    let date = ep.released.as_deref().filter(|raw| !raw.trim().is_empty());
    let date = date.map(|raw| crate::locale_format::release_date(cx, raw));
    let runtime = ep.runtime.filter(|m| *m > 0).map(|m| format!("{m}m"));
    let rating = ep
        .rating
        .filter(|r| {
            r.is_finite()
                && *r > 0.
                && a.data
                    .as_ref()
                    .is_none_or(|d| d.meta_screen.episode_ratings_visibility.show_rating(watched))
        })
        .map(|r| format!("IMDb {r:.1}"));
    if date.is_some() || runtime.is_some() || rating.is_some() {
        copy = copy.child(
            row()
                .gap(px(12.))
                .text_size(px(s.secondary * if s.secondary <= 10. { 1.16 } else { 1.11 }))
                .line_height(px((s.secondary + 3.) * 1.08))
                .text_color(rgba(0xffffffc7))
                .children(runtime)
                .children(rating)
                .child(div().flex_1())
                .children(date),
        );
    }
    let image = art(a, thumb, s.w, s.h, r, spoiler);
    let mut item = div()
        .id(("episode", i))
        .relative()
        .w(px(w))
        .h(px(s.h))
        .flex_none()
        .rounded(px(r))
        .overflow_hidden()
        .text_color(rgb(0xffffff))
        .when(list, |el| el.bg(rgb(0x1a1a1a)))
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(s.w))
                .h(px(s.h))
                .overflow_hidden()
                .child(image)
                .when(!list, |el| el.child(fade(s.h, r))),
        )
        .child(copy);
    if list && (ep.season.is_some() || ep.episode.is_some()) {
        item = item.child(
            div()
                .absolute()
                .top(px(8.))
                .left(px(8.))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(5.))
                .bg(rgba(0x000000d9))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("S{} E{}", normalized(ep.season), ep.episode.unwrap_or(0))),
        );
    }
    if !active {
        item = item.child(
            div()
                .absolute()
                .when(list, |el| {
                    el.left(px(8.))
                        .bottom(px(if progress.is_some() { 24. } else { 8. }))
                })
                .when(!list, |el| el.top(px(s.inner)).right(px(s.inner)))
                .px(px(6.))
                .py(px(3.))
                .rounded(px(4.))
                .bg(rgba(0x5d4037cc))
                .text_size(px(13.))
                .line_height(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(crate::locale::tr(cx, "episodes_unavailable", "UNAVAILABLE").to_uppercase()),
        );
    }
    if watched {
        let round = || {
            div()
                .absolute()
                .top(px(s.inner))
                .size(px(26.))
                .rounded_full()
                .flex()
                .justify_center()
                .items_center()
                .bg(rgba(0x191919cc))
                .text_color(rgb(0xffffff))
        };
        let mut again = a.details.rewatched_episodes.contains(&ep.id).then(|| {
            let name = crate::locale::tr(cx, "episode_cd_rewatched", "Rewatched");
            round().id("rewatched").aria_label(name).child(
                gpui::svg()
                    .path("material:refresh")
                    .size(px(14.))
                    .text_color(rgb(0xffffff)),
            )
        });
        let mut badge = round().child("✓");
        // It stands beside the other one, before it.
        const BESIDE: f32 = 30.;
        if list {
            badge = badge.left(px(s.w - 34.));
            again = again.map(|again| again.left(px(s.w - 34. - BESIDE)));
        } else if active {
            badge = badge.right(px(s.inner));
            again = again.map(|again| again.right(px(s.inner + BESIDE)));
        } else {
            badge = badge.left(px(s.inner));
            again = again.map(|again| again.left(px(s.inner + BESIDE)));
        }
        item = item.children(again).child(badge);
    }
    if let Some(progress) = progress {
        let width = s.w - s.inner * 2.;
        item = item.child(
            div()
                .absolute()
                .left(px(s.inner))
                .w(px(width))
                .bottom(px(8.))
                .h(px(4.))
                .rounded_full()
                .bg(rgba(0xffffff38))
                .child(
                    div()
                        .w(px(width * progress.clamp(0., 1.)))
                        .h_full()
                        .rounded_full()
                        .bg(rgb(super::shell::colors(a).secondary.to_rgb_u32())),
                ),
        );
    }
    item = item.child(
        div()
            .absolute()
            .inset_0()
            .rounded(px(r))
            .border_1()
            .border_color(rgba(0xffffff1f)),
    );
    if !active {
        return div().flex_none().w(px(w)).child(item);
    }

    let key = format!("episode:{}", ep.id);
    let bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>> = Default::default();
    let item = item
        .role(Role::Button)
        .aria_label(ep.title.clone())
        .cursor_pointer()
        .when(a.zoom.as_ref().is_some_and(|menu| menu.lifts(&key)), |item| {
            item.opacity(0.)
        })
        .child(
            a.spatial
                .ring(key.clone(), r, shell::colors(a).focus_ring.to_rgb_u32()),
        )
        .child(zoom_menu::measure(bounds.clone()))
        .on_click(cx.listener(move |v, _, _, cx| {
            // The release of a press that opened the menu is no click.
            if v.app().zoom.is_none() {
                pointer(v, cx)
            }
        }));
    let (episode, source, picture) = (ep.id.clone(), key.clone(), thumb.map(str::to_owned));
    let (artwork, cache) = (a.card_art(), a.data.as_ref().and_then(|d| d.images.clone()));
    let name = ep.title.clone();
    let item = zoom_menu::opens(
        item,
        bounds,
        move |v, bounds, cx| {
            let (artwork, name) = (artwork.clone(), name.clone());
            let image = cache.clone().zip(picture.clone());
            let cover = move |width: f32, height: f32| {
                let scale = width / w;
                let image = image.clone().map(|(cache, url)| {
                    let radius = r * scale;
                    let image = if spoiler {
                        artwork.spoiler_panel(cache, url, 768, radius)
                    } else {
                        artwork.panel(cache, url, 768, radius)
                    };
                    image.absolute().inset_0().into_any_element()
                });
                let caption = div()
                    .absolute()
                    .left(px(s.inner * scale))
                    .right(px(s.inner * scale))
                    .bottom(px(s.bottom * scale))
                    .text_color(rgb(0xffffff))
                    .text_size(px(s.title * 1.08 * scale))
                    .line_height(px(s.title_line * 1.08 * scale))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .line_clamp(2)
                    .child(name.clone());
                let mut parts: Vec<_> = image.into_iter().collect();
                parts.push(fade(height, r * scale).into_any_element());
                parts.push(caption.into_any_element());
                parts
            };
            let source = zoom_menu::Source {
                key: source.clone(),
                bounds,
                radius: r,
                art: None,
                fills: false,
                cover: std::rc::Rc::new(cover),
            };
            v.open_episode_actions(&episode, source, cx);
        },
        cx,
    );
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let item = item.child(episode_action_fixture::marker(format!("episode-card:{}", ep.id)));
    div()
        .flex_none()
        .w(px(w))
        .child(spatial::bare_target(item, key, a, cx, action))
}

pub(super) fn render(a: &Desktop, m: &Arc<MetaDetails>, width: f32, pad: f32, cx: &Context<Player>) -> Div {
    let available_seasons = seasons(m);
    let selected = a
        .season
        .filter(|s| available_seasons.contains(s))
        .or_else(|| initial_season(m, a.details.target.as_deref()));
    let Some(season) = selected else {
        return col()
            .px(px(pad))
            .child(crate::locale::tr(cx, "compose_player_episodes", "Episodes"))
            .child(crate::locale::resource(cx, "details_series_missing_numbers", ""));
    };
    let inner = width - pad * 2.;
    let list = a.data.as_ref().is_some_and(|d| {
        d.meta_screen.episode_card_style == nuvio_core::meta_screen::MetaEpisodeCardStyle::List
    });
    let mut s = size(inner);
    if list {
        let side = if inner >= 1440. {
            200.
        } else if inner >= 1024. {
            180.
        } else if inner >= 768. {
            160.
        } else {
            120.
        };
        s.w = side;
        s.h = side;
    }
    let (header, chip_gap, chip_h, chip_v, chip_font, poster_w, poster_h, poster_r) = if inner >= 1440. {
        (28., 20., 20., 16., 16., 140., 210., 16.)
    } else if inner >= 1024. {
        (26., 18., 18., 14., 15., 130., 195., 14.)
    } else if inner >= 768. {
        (24., 16., 16., 12., 17., 120., 180., 12.)
    } else {
        (18., 16., 16., 12., 15., 100., 150., 8.)
    };
    let header = header * 1.08;
    let has_posters = available_seasons.iter().any(|n| season_image(m, *n).is_some());
    let use_posters = has_posters && !a.details.season_text_mode;
    let mut body = col().id("series-seasons").w_full().gap(px(12.));
    if available_seasons.len() > 1 {
        let mut title = row()
            .pl(px(pad))
            .h(px(if inner >= 768. { 30. } else { 23. }))
            .child(
                div()
                    .text_size(px(header))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(crate::locale::tr(cx, "details_seasons", "Seasons")),
            );
        if has_posters {
            title = title.child(view::button(
                "series-mode",
                if use_posters {
                    crate::locale::tr(cx, "details_season_view_text", "Text")
                } else {
                    crate::locale::tr(cx, "details_season_view_posters", "Posters")
                },
                cx,
                move |v, cx| {
                    let Some(data) = v.app().data.clone() else { return };
                    v.job(
                        async move { data.set_season_text_mode(use_posters) },
                        cx,
                        move |v, _, cx| {
                            v.app().details.season_text_mode = use_posters;
                            cx.notify();
                        },
                    );
                },
            ));
        }
        let mut chips = row()
            .id("detail-seasons")
            .w_full()
            .pl(px(pad))
            .pr(px(pad))
            .pb(px(4.))
            .gap(px(chip_gap))
            .overflow_x_scroll()
            .steer(gpui::Axis::Horizontal, cx);
        for n in available_seasons {
            let active = n == season;
            let name = label(n, cx);
            let activate = move |v: &mut Player, cx: &mut Context<Player>| {
                let state = v.app();
                if state.season != Some(n) {
                    state.season = Some(n);
                    state.series_ui.rail.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            };
            let mut item = div()
                .id(("season", n as usize))
                .role(Role::Button)
                .aria_label(name.clone())
                .aria_selected(active)
                .cursor_pointer()
                .flex_none()
                .relative()
                .text_color(rgb(if active { 0xf5f7f8 } else { 0x969da4 }))
                .on_click(cx.listener(move |v, _, _, cx| activate(v, cx)));
            if use_posters {
                item = item
                    .w(px(poster_w))
                    .h(px(poster_h))
                    .rounded(px(poster_r))
                    .overflow_hidden()
                    .child(art(a, season_image(m, n), poster_w, poster_h, poster_r, false))
                    .child(fade(poster_h, poster_r))
                    .child(
                        div()
                            .absolute()
                            .bottom(px(12.))
                            .left(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .child(name),
                    )
                    .when(active, |c| {
                        c.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_2()
                                .rounded(px(poster_r))
                                .border_color(rgb(0xf5f7f8)),
                        )
                    });
            } else {
                item = item
                    .rounded(px(12.))
                    .px(px(chip_h))
                    .py(px(chip_v))
                    .text_size(px(chip_font * 1.08))
                    .line_height(px(if inner >= 768. { 21. } else { 19. }))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .when(active, |c| c.bg(rgb(0x1a1a1a)))
                    .child(name);
            }
            let item = season_actions::chip(item, n, a, cx);
            chips = chips.child(spatial::target(item, format!("season:{n}"), a, cx, activate));
        }
        body = body.child(col().gap(px(12.)).child(title).child(chips));
    } else {
        body = body.child(
            div()
                .pl(px(pad))
                .text_size(px(header))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if m.kind != "series" && season == 0 {
                    crate::locale::tr(cx, "details_videos", "Videos").into()
                } else {
                    label(season, cx)
                }),
        );
    }
    let episodes = episodes(m, season);
    if list {
        let page = (&a.series_ui.page_scroll, a.spatial.page_ahead());
        let line = |i: usize| card(a, m, episodes[i], (s, Some(inner)), i, cx);
        let rows = a.series_ui.lines.draw(page, (s.h, 16.), episodes.len(), line);
        return div().child(body.child(rows.id("series-episode-list").w_full().px(px(pad))));
    }
    let count = episodes.len();
    let stride = s.w + s.gap;
    let total = 2. * pad + count as f32 * s.w + count.saturating_sub(1) as f32 * s.gap;
    if a.series_ui.reveal_target.replace(false)
        && let Some(index) = a
            .details
            .target
            .as_deref()
            .and_then(|id| episodes.iter().position(|v| v.id == id))
    {
        a.series_ui.rail.set_offset(point(
            px(-(index as f32 * stride).min((total - width).max(0.))),
            px(0.),
        ));
    }
    let offset = (-f32::from(a.series_ui.rail.offset().x)).max(0.);
    let first = ((offset / stride).floor() as usize).saturating_sub(2).min(count);
    let last = (((offset + width) / stride).ceil() as usize)
        .saturating_add(2)
        .min(count);
    let mut rail = row()
        .id("detail-episodes")
        .w_full()
        .pl(px(pad))
        .pr(px(pad))
        .gap_0()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .steer_by(&a.series_ui.rail, gpui::Axis::Horizontal)
        .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
    if first > 0 {
        rail = rail.child(div().flex_none().w(px(first as f32 * stride)));
    }
    for (i, ep) in episodes.into_iter().enumerate().take(last).skip(first) {
        rail = rail.child(card(a, m, ep, (s, None), i, cx));
        if i + 1 < count {
            rail = rail.child(div().flex_none().w(px(s.gap)));
        }
    }
    if last < count {
        rail = rail.child(div().flex_none().w(px((count - last) as f32 * stride - s.gap)));
    }
    let mut shelf = col().id("series-shelf").w_full().gap(px(8.)).child(rail);
    if total > width {
        let thumb_width = inner * width / total;
        let range = total - width;
        let offset = -f32::from(a.series_ui.rail.offset().x);
        let left = pad + (inner - thumb_width) * (offset / range).clamp(0., 1.);
        shelf = shelf.child(
            div()
                .id("series-scrollbar")
                .relative()
                .h(px(6.))
                .w_full()
                .cursor_pointer()
                .child(
                    div()
                        .absolute()
                        .left(px(left))
                        .w(px(thumb_width))
                        .h_full()
                        .rounded_full()
                        .bg(rgba(0xffffff30)),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                        let x = f32::from(event.position.x);
                        let fraction =
                            ((x - pad - thumb_width / 2.) / (inner - thumb_width).max(1.)).clamp(0., 1.);
                        v.app()
                            .series_ui
                            .rail
                            .set_offset(point(px(-range * fraction), px(0.)));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        );
    }
    div().child(body.child(shelf))
}

impl Player {
    fn set_episode_group_watched(
        &mut self,
        meta: Arc<MetaDetails>,
        target: String,
        scope: crate::services::details::EpisodeScope,
        expected: Vec<(String, bool)>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Details(m) if Arc::ptr_eq(m, &meta)) {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        self.job(
            async move { data.toggle_episode_group(&meta, &target, scope, &expected) },
            cx,
            |v, state, _| {
                v.app().details = state;
            },
        );
    }

    /// `openEpisodeOverlay`: the watched actions of the episode, of the ones before it and of its
    /// season, and the choice of a source while the profile chooses by itself.
    fn open_episode_actions(&mut self, id: &str, source: zoom_menu::Source, cx: &mut Context<Self>) {
        use crate::{
            locale::tr,
            locale_format::{Arg, text},
            services::details::{EpisodeScope, scoped_episodes},
        };
        use zoom_menu::Row;
        let a = self.app();
        let Page::Details(meta) = &a.page else { return };
        let meta = meta.clone();
        let Some(ep) = meta.videos.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        let seen = &a.details.watched_episodes;
        let caption = if seen.contains(id) {
            tr(cx, "episode_mark_unwatched", "Mark as unwatched")
        } else {
            tr(cx, "episode_mark_watched", "Mark as watched")
        };
        let mut rows = Vec::new();
        let again = a.details.rewatched_episodes.contains(id);
        if seen.contains(id) && a.details.rewatching {
            let label = if again {
                tr(cx, "episode_mark_not_rewatched", "Mark as not rewatched")
            } else {
                tr(cx, "episode_mark_rewatched", "Mark as rewatched")
            };
            let (title, video) = (meta.clone(), ep.id.clone());
            rows.push(Row::new("material:refresh", label, move |v, cx| {
                v.set_episode_rewatched(title.clone(), video.clone(), !again, cx)
            }));
        }
        // The original watch can go once its rewatch is gone.
        if !again {
            let (title, video) = (meta.clone(), ep.id.clone());
            rows.push(Row::new("material:checkCircle", caption, move |v, cx| {
                v.set_title_watched(title.clone(), Some(video.clone()), cx)
            }));
        }
        let season = label(normalized(ep.season), cx);
        let stamp = services::now();
        for (scope, icon) in [
            (EpisodeScope::Previous, "material:doneAll"),
            (EpisodeScope::Season, "material:playlistAddCheckCircle"),
        ] {
            let Ok(group) = scoped_episodes(&meta, id, scope, stamp) else {
                continue;
            };
            if group.is_empty() {
                continue;
            }
            let expected: Vec<_> = group
                .iter()
                .map(|ep| (ep.id.clone(), seen.contains(&ep.id)))
                .collect();
            let all_seen = expected.iter().all(|(_, seen)| *seen);
            let caption = match (scope, all_seen) {
                (EpisodeScope::Previous, false) => {
                    tr(cx, "episode_mark_previous_watched", "Mark previous as watched").into()
                }
                (EpisodeScope::Previous, true) => tr(
                    cx,
                    "episode_mark_previous_unwatched",
                    "Mark previous as unwatched",
                )
                .into(),
                (EpisodeScope::Season, false) => text(
                    cx,
                    "episode_mark_season_watched",
                    "Mark %1$s as watched",
                    &[Arg::Text(&season)],
                ),
                (EpisodeScope::Season, true) => text(
                    cx,
                    "episode_mark_season_unwatched",
                    "Mark %1$s as unwatched",
                    &[Arg::Text(&season)],
                ),
            };
            let (meta, target) = (meta.clone(), ep.id.clone());
            rows.push(Row::new(icon, caption, move |v, cx| {
                v.set_episode_group_watched(meta.clone(), target.clone(), scope, expected.clone(), cx)
            }));
        }
        if a.data.as_ref().is_some_and(|data| data.chooses_sources()) {
            let (title, video) = (meta.clone(), ep.id.clone());
            rows.push(Row::new(
                "material:playArrow",
                tr(cx, "play_manually", "Play manually"),
                move |v, cx| {
                    v.streams(title.clone(), video.clone(), cx);
                    v.cancel_pending_auto_stream(cx);
                },
            ));
        }
        let subtitle = match ep.season.zip(ep.episode) {
            Some((season, episode)) => text(
                cx,
                "streams_episode_badge",
                "S%1$d E%2$d",
                &[Arg::Number(season), Arg::Number(episode)],
            ),
            None => season,
        };
        self.open_zoom_menu(source, ep.title, subtitle, rows, cx);
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
#[path = "episode_action_fixture.rs"]
mod episode_action_fixture;
