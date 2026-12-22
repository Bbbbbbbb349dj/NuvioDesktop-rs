//! Native MetaDetailsScreen. Show only sections backed by the returned metadata.
use super::{
    view::{button, col, muted, row},
    *,
};
use gpui::{Div, FontWeight, ObjectFit, Role, div, linear_color_stop, linear_gradient, px, rgb, rgba, svg};
use nuvio_core::meta_screen::{MetaScreenBackgroundMode as BackMode, MetaScreenSectionKey as SectionKey};

mod open;
const TEXT: u32 = 0xf5f7f8;

/// Over a backdrop the page's scrollbar contrasts with its color, not with the theme.
pub(super) fn scrollbar_tone(m: &MetaDetails, a: &Desktop) -> Option<super::scrollbar::Tone> {
    a.data.as_ref()?.images.as_ref()?;
    let url = m.background.as_ref().or(m.poster.as_ref())?;
    let backdrop = a.artwork.detail_swatch(url);
    Some(super::scrollbar::Tone::over(backdrop.unwrap_or_else(|| {
        super::shell::colors(a).background.to_rgb_u32()
    })))
}

pub(super) fn backdrop_tint(swatch: Option<u32>, base: u32) -> u32 {
    let Some(swatch) = swatch else { return base };
    let blend = |shift: u32| {
        let start = ((base >> shift) & 255) as f32;
        let end = ((swatch >> shift) & 255) as f32;
        (start + (end - start) * 0.42).round() as u32
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

fn backdrop(m: &MetaDetails, a: &Desktop, height: f32, base: u32) -> Div {
    let mut stage = div()
        .absolute()
        .left_0()
        .right_0()
        .top_0()
        .h(px(height))
        .bg(rgb(base));
    if let Some((cache, url)) = a
        .data
        .as_ref()
        .and_then(|d| d.images.as_ref())
        .zip(m.background.as_ref().or(m.poster.as_ref()))
    {
        let mode = a
            .data
            .as_ref()
            .map(|d| d.meta_screen.background_mode)
            .unwrap_or_default();
        let tint = if mode == BackMode::Normal {
            base
        } else {
            backdrop_tint(a.artwork.detail_swatch(url), base)
        };
        stage = stage.child(
            a.artwork
                .panel(cache.clone(), url.clone(), 1920, 0.)
                .absolute()
                .inset_0(),
        );
        // Details has a tinted horizontal fade in its regular backdrop mode.
        // GPUI takes two linear stops; neighboring pieces meet at the release percentages.
        let stops = [
            (0., 255),
            (0.12, 250),
            (0.34, 209),
            (0.62, 89),
            (0.86, 15),
            (1., 0),
        ];
        for chunk in stops.windows(2) {
            let (start, a) = chunk[0];
            let (end, b) = chunk[1];
            stage = stage.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gpui::relative(start))
                    .w(gpui::relative(end - start))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(rgba((tint << 8) | a), 0.),
                        linear_color_stop(rgba((tint << 8) | b), 1.),
                    )),
            );
        }
        if mode == BackMode::Cinematic {
            stage = stage.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(gpui::relative(0.52))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(tint << 8), 0.),
                        linear_color_stop(rgba((tint << 8) | 255), 1.),
                    )),
            );
        }
    }
    stage
}

pub(super) fn trailer_backdrop(m: &MetaDetails, a: &Desktop, height: f32) -> Div {
    backdrop(m, a, height, super::shell::colors(a).background.to_rgb_u32())
}

fn round_action(
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    active: bool,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .size(px(56.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if active {
            rgba((TEXT << 8) | 255)
        } else {
            rgba(0xffffff14)
        })
        .hover(|s| {
            s.bg(if active {
                rgba(0xffffffff)
            } else {
                rgba(0xffffff3d)
            })
        })
        .focus(|s| s.border_1().border_color(rgb(TEXT)))
        .child(
            svg()
                .path(icon)
                .size(px(21.))
                .text_color(rgb(if active { 0x0d0d0d } else { TEXT })),
        )
        .on_click(cx.listener(move |v, _, _, cx| action(v, cx)))
}

/// `seriesPrimaryActionLabel`: what the play button does, and with which episode.
fn series_action_label(
    action: &nuvio_trackers::primary_action::SeriesPrimaryAction,
    cx: &Context<Player>,
) -> String {
    use crate::locale_format::{Arg, text};
    use nuvio_trackers::primary_action::SeriesPrimaryActionKind as Kind;
    let code = match (action.season_number, action.episode_number) {
        (Some(season), Some(episode)) if action.kind == Kind::UpNext => {
            return text(
                cx,
                "continue_watching_up_next_episode",
                "Next Up • S%1$d E%2$d",
                &[Arg::Number(season), Arg::Number(episode)],
            );
        }
        _ if action.kind == Kind::UpNext => {
            return crate::locale::tr(cx, "continue_watching_up_next", "Next Up").into();
        }
        (Some(season), Some(episode)) => Some(text(
            cx,
            "compose_player_episode_code_full",
            "S%1$d E%2$d",
            &[Arg::Number(season), Arg::Number(episode)],
        )),
        (None, Some(episode)) => Some(text(
            cx,
            "compose_player_episode_code_episode_only",
            "E%1$d",
            &[Arg::Number(episode)],
        )),
        _ => None,
    };
    match (action.kind, code) {
        (Kind::Resume, Some(code)) => text(cx, "action_resume_episode", "Resume %1$s", &[Arg::Text(&code)]),
        (Kind::Resume, None) => crate::locale::tr(cx, "action_resume", "Resume").into(),
        (_, Some(code)) => text(cx, "action_play_episode", "Play %1$s", &[Arg::Text(&code)]),
        (_, None) => crate::locale::tr(cx, "action_play", "Play").into(),
    }
}

fn actions(m: &Arc<MetaDetails>, a: &Desktop, cx: &Context<Player>) -> Div {
    let can_play = a.details.target.is_some();
    let label: gpui::SharedString = if !can_play {
        crate::locale::tr(cx, "playback_unavailable", "Playback unavailable").into()
    } else if let Some(action) = &a.details.series_action {
        series_action_label(action, cx).into()
    } else if a.details.movie_resume {
        crate::locale::tr(cx, "action_resume", "Resume").into()
    } else {
        crate::locale::tr(cx, "action_play", "Play").into()
    };
    let playable = a.details.target.clone();
    let parent = m.clone();
    let play = div()
        .id("show-streams")
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_stop(can_play)
        .flex_1()
        .min_w_0()
        .h(px(56.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .bg(rgb(if can_play { TEXT } else { 0x222222 }))
        .text_color(rgb(if can_play { 0x0d0d0d } else { 0x909090 }))
        .when(can_play, |b| {
            b.cursor_pointer()
                .hover(|s| s.bg(rgb(0xffffff)))
                .focus(|s| s.border_1().border_color(rgb(0x61a7e6)))
        })
        .child(svg().path("icon-play").size(px(20.)).text_color(rgb(if can_play {
            0x0d0d0d
        } else {
            0x909090
        })))
        .child(
            div()
                .text_size(px(17.28))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(label),
        )
        .on_click(cx.listener(move |v, _, _, cx| {
            if let Some(id) = &playable {
                v.app().details_menu = false;
                v.streams(parent.clone(), id.clone(), cx);
            }
        }));
    let play = if let Some(video) = a.details.target.clone() {
        let parent = m.clone();
        super::spatial::target(play, "details:play".into(), a, cx, move |v, cx| {
            v.app().details_menu = false;
            v.streams(parent.clone(), video.clone(), cx);
        })
    } else {
        play
    };
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let play = if nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&m.id)) {
        play.relative()
            .child(super::media_servers::tests::saved_provider_fixture::mark((
                "details-play",
                0,
            )))
    } else {
        play
    };
    let open = a.details_menu;
    let overflow = div()
        .id("details-more")
        .aria_label(if open {
            crate::locale::tr(cx, "action_close", "Close title actions")
        } else {
            crate::locale::tr(cx, "details_actions_menu_label", "More title actions")
        })
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .size(px(56.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(2.))
        .bg(rgba(if open { (TEXT << 8) | 255 } else { 0xffffff14 }))
        .hover(|s| s.bg(rgba(if open { 0xffffffff } else { 0xffffff3d })))
        .focus(|s| s.border_1().border_color(rgb(TEXT)))
        .when(open, |d| d.flex_col())
        .children((0..3).map(|_| {
            div()
                .size(px(4.))
                .rounded_full()
                .bg(rgb(if open { 0x0d0d0d } else { TEXT }))
        }))
        .on_click(cx.listener(|v, _, _, cx| {
            let a = v.app();
            a.details_menu = !a.details_menu;
            cx.notify();
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let overflow = {
        let caption = if open {
            crate::locale::tr(cx, "action_close", "Close title actions")
        } else {
            crate::locale::tr(cx, "details_actions_menu_label", "More title actions")
        };
        overflow.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| super::localized_stream_details_fixture::record(caption, bounds),
            )
            .absolute()
            .inset_0(),
        )
    };
    let mut group = row()
        .id("detail-action-group")
        .relative()
        .gap(px(12.))
        .w_full()
        .max_w(px(520.))
        .child(play);
    if open {
        let saved = m.clone();
        let watched = m.clone();
        if matches!(&a.host, Some(Host::Cloud(_)))
            && let Some(target) = crate::services::party::media(m, a.details.target.as_deref())
        {
            group = group.child(round_action(
                "party-with-title",
                crate::locale::tr(cx, "party_title", "Watch Party"),
                "icon-party",
                false,
                cx,
                move |v, cx| {
                    v.app().details_menu = false;
                    v.open_party(Some(target.clone()), cx)
                },
            ));
        }
        group = group
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.app().details_menu = false;
                cx.notify();
            }))
            .child(round_action(
                "toggle-watched",
                if a.details.watched {
                    crate::locale::tr(cx, "hero_mark_unwatched", "Mark as unwatched")
                } else {
                    crate::locale::tr(cx, "hero_mark_watched", "Mark as watched")
                },
                "icon-check",
                a.details.watched,
                cx,
                move |v, cx| {
                    v.app().details_menu = false;
                    v.set_title_watched(watched.clone(), None, cx)
                },
            ))
            .child(round_action(
                "toggle-library",
                if a.saved {
                    crate::locale::tr(cx, "hero_remove_from_library", "Remove from library")
                } else {
                    crate::locale::tr(cx, "hero_add_to_library", "Add to library")
                },
                if a.saved { "icon-check" } else { "icon-add" },
                a.saved,
                cx,
                move |v, cx| {
                    v.app().details_menu = false;
                    v.toggle_saved(saved.clone(), cx)
                },
            ));
    }
    let group = group.child(overflow);
    div().pt(px(28.)).child(group)
}
fn section(title: impl Into<gpui::SharedString>, content: Div, pad: f32) -> Div {
    col()
        .px(px(pad))
        .gap(px(14.))
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::BOLD)
                .child(title.into()),
        )
        .child(content)
}
fn tile(a: &Desktop, url: Option<&str>, w: f32, h: f32, radius: f32) -> Div {
    let mut tile = div()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(radius))
        .bg(rgb(0x222222))
        .overflow_hidden();
    if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.as_ref()).zip(url) {
        tile = tile.child(
            a.artwork
                .panel(cache.clone(), url.into(), 384, radius)
                .size_full(),
        )
    }
    tile
}
pub(super) fn screen(
    m: &Arc<MetaDetails>,
    a: &Desktop,
    width: f32,
    height: f32,
    cx: &Context<Player>,
) -> Div {
    let visible = |key| a.data.as_ref().is_none_or(|d| d.meta_screen.is_enabled(key));
    let show_ratings = a.data.as_ref().is_none_or(|d| d.meta_screen.show_overall_ratings);
    let pad = super::home::padding(width);
    let ink = if a.appearance.amoled {
        0
    } else {
        super::shell::colors(a).background.to_rgb_u32()
    };
    let hero = col()
        .relative()
        .flex_none()
        .w_full()
        .min_h(px(660.))
        .justify_end();
    let cache = a.data.as_ref().and_then(|d| d.images.as_ref());
    let mut info = col()
        .relative()
        .pl(px(pad))
        .pr(px(32.))
        .pb(px(40.))
        .max_w(px(760.))
        .gap_0();
    let title = div()
        .text_color(rgb(TEXT))
        .text_size(px(48. * 1.08))
        .line_height(px(52. * 1.08))
        .font_weight(FontWeight::EXTRA_BOLD)
        .line_clamp(3)
        .child(m.name.clone());
    if let Some((cache, url)) = cache.zip(m.logo.as_ref()) {
        info = info.child(
            a.artwork
                .fitted(cache.clone(), url.clone(), 700, 0., ObjectFit::Contain)
                .w(px((width * 0.68).min(560.)))
                .h(px(120.)),
        )
    } else {
        info = info.child(title)
    }
    info = info.child(div().h(px(20.)).flex_none());
    let metadata = [
        m.release_info.clone(),
        m.age_rating.clone(),
        m.runtime.clone(),
        m.imdb_rating
            .as_ref()
            .filter(|_| show_ratings)
            .map(|x| format!("IMDb {x}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("   ·   ");
    if !metadata.is_empty() {
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let captured = metadata.clone();
        let line = div().font_weight(FontWeight::SEMIBOLD).child(metadata);
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let line = rating_paint_probe(line, captured);
        info = info.child(line);
    }
    if let Some(value) = a
        .details
        .personal_rating
        .as_ref()
        .and_then(|rating| rating.value_at(m, nuvio_core::release_date::now_epoch_ms()))
    {
        let label = format!("Your MDBList rating: {value}/10 (cached)");
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let captured = label.clone();
        let line = muted(label).pt(px(6.));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let line = rating_paint_probe(line, captured);
        info = info.child(line);
    }
    if show_ratings && !m.external_ratings.is_empty() {
        info = info.child(
            row().pt(px(12.)).flex_wrap().children(
                m.external_ratings
                    .iter()
                    .map(|r| div().child(format!("{}  {}", r.source, r.value))),
            ),
        )
    }
    if !m.genres.is_empty() {
        info =
            info.child(muted(m.genres.iter().take(4).cloned().collect::<Vec<_>>().join("  •  ")).pt(px(12.)))
    }
    if let Some(desc) = m.description.as_ref().filter(|s| !s.trim().is_empty()) {
        info = info.child(
            div()
                .id("synopsis")
                .role(Role::Button)
                .aria_label(if a.description_expanded {
                    crate::locale::tr(cx, "action_collapse", "Collapse description")
                } else {
                    crate::locale::tr(cx, "action_expand", "Expand description")
                })
                .tab_index(0)
                .cursor_pointer()
                .pt(px(16.))
                .text_size(px(17.28))
                .line_height(px(23.76))
                .when(!a.description_expanded, |v| v.line_clamp(4))
                .child(desc.clone())
                .on_click(cx.listener(|v, _, _, cx| {
                    v.app().description_expanded = !v.app().description_expanded;
                    cx.notify()
                })),
        )
    }
    let mut p = col()
        .relative()
        .w_full()
        .min_h(px(height.max(660.)))
        .gap(px(32.))
        .child(backdrop(m, a, height.max(660.), ink))
        .child(hero.child(info.child(actions(m, a, cx))));
    if m.kind != "movie"
        && !m.videos.is_empty()
        && a.data.as_ref().is_none_or(|data| {
            data.meta_screen
                .is_enabled(nuvio_core::meta_screen::MetaScreenSectionKey::Episodes)
        })
    {
        p = p.child(super::series::render(a, m, width, pad, cx));
    }
    if visible(SectionKey::Cast) && !m.cast.is_empty() {
        let mut cast = row().id("cast-scroll").overflow_x_scroll().items_start();
        for (i, person) in m.cast.iter().enumerate() {
            let item = col()
                .w(px(106.))
                .gap_1()
                .child(tile(a, person.photo.as_deref(), 86., 86., 43.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_clamp(2)
                        .child(person.name.clone()),
                )
                .when_some(person.role.clone(), |el, role| {
                    el.child(muted(role).line_clamp(2))
                });
            if let Some(id) = person.tmdb_id.filter(|id| *id > 0) {
                let label = person.name.clone();
                let prefer_crew = person.role.as_deref().is_some_and(|role| {
                    role.split(',').map(str::trim).any(|role| {
                        ["director", "writer", "creator"]
                            .iter()
                            .any(|key| role.eq_ignore_ascii_case(key))
                    })
                });
                let query = super::people::Query::Person {
                    id,
                    label: label.clone(),
                    prefer_crew,
                };
                cast = cast.child(
                    item.id(("person-credit", i))
                        .role(Role::Button)
                        .aria_label(label)
                        .tab_stop(true)
                        .cursor_pointer()
                        .hover(|item| item.bg(rgb(0x28282a)))
                        .on_click(cx.listener(move |v, _, _, cx| v.open_people(query.clone(), cx))),
                );
            } else {
                cast = cast.child(item);
            }
        }
        p = p.child(section("Cast", div().child(cast), pad))
    }
    if visible(SectionKey::Trailers)
        && let Some(cards) = super::detail_trailer::cards(m, a, width - 2. * pad, cx)
    {
        p = p.child(section(
            crate::locale::tr(cx, "detail_trailers_title", "Trailers"),
            cards,
            pad,
        ));
    }
    for (group, title, items) in [
        (
            0,
            crate::locale::tr(cx, "details_more_like_this", "More like this").to_owned(),
            &m.more_like_this,
        ),
        (
            1,
            m.collection_name.clone().unwrap_or_else(|| {
                crate::locale::tr(cx, "meta_section_collection_title", "Collection").into()
            }),
            &m.collection_items,
        ),
    ] {
        if visible(if group == 1 {
            SectionKey::Collection
        } else {
            SectionKey::MoreLikeThis
        }) && !items.is_empty()
        {
            let mut list = row()
                .id(("detail-shelf", group))
                .items_start()
                .overflow_x_scroll();
            for (i, m) in items.iter().enumerate() {
                list = list.child(super::poster_card::card(
                    ("detail-tile", group * 10000 + i),
                    m,
                    super::poster_shelf::poster_look(a),
                    a,
                    cx,
                ))
            }
            let mut shelf = col().child(list);
            if group == 1 {
                let query = super::people::Query::Collection {
                    label: title.clone(),
                    items: Arc::new(items.clone()),
                };
                shelf = shelf.child(button(
                    "details-collection",
                    "View collection",
                    cx,
                    move |v, cx| {
                        v.open_people(query.clone(), cx);
                    },
                ));
            }
            p = p.child(section(title, div().child(shelf), pad))
        }
    }
    if visible(SectionKey::Comments)
        && let Some(comments) = super::comments::section(m, a, width, pad, cx)
    {
        p = p.child(comments);
    }
    let mut facts = col();
    let mut count = 0;
    for (group, (label, items, kind)) in [
        (
            crate::locale::tr(cx, "meta_section_production_title", "Production"),
            &m.production_companies,
            nuvio_metadata::tmdb::metadata::TmdbEntityKind::Company,
        ),
        (
            crate::locale::tr(cx, "details_networks", "Networks"),
            &m.networks,
            nuvio_metadata::tmdb::metadata::TmdbEntityKind::Network,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if visible(SectionKey::Production) && !items.is_empty() {
            let mut names = row().flex_wrap();
            for (i, item) in items.iter().enumerate() {
                names = names.child(super::people::entity_link(
                    item.name.clone(),
                    item.tmdb_id,
                    kind,
                    &m.kind,
                    group * 1000 + i,
                    cx,
                ));
            }
            count += 1;
            facts = facts.child(row().child(muted(label)).child(names));
        }
    }
    for (name, value) in [
        (
            crate::locale::tr(cx, "details_director", "Director"),
            m.director.join(", "),
        ),
        (
            crate::locale::tr(cx, "details_writer", "Writer"),
            m.writer.join(", "),
        ),
        ("Country", m.country.clone().unwrap_or_default()),
        ("Language", m.language.clone().unwrap_or_default()),
        ("Awards", m.awards.clone().unwrap_or_default()),
        (
            crate::locale::tr(cx, "details_status", "Status"),
            m.status.clone().unwrap_or_default(),
        ),
    ] {
        if visible(SectionKey::Details) && !value.is_empty() {
            count += 1;
            facts = facts.child(row().child(muted(name)).child(value))
        }
    }
    if count > 0 {
        p = p.child(section("Additional info", facts, pad))
    }
    p.pb_8()
}
pub(super) fn overlay(fullscreen: bool, cx: &Context<Player>) -> Div {
    div()
        .absolute()
        .top(px(32.))
        .left(px(28.))
        .right(px(28.))
        .child(
            div()
                .id("details-back")
                .role(Role::Button)
                .aria_label(crate::locale::tr(cx, "action_back", "Back"))
                .tab_index(0)
                .cursor_pointer()
                .size(px(48.))
                .rounded_full()
                .bg(rgba(0x151515bb))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui::svg()
                        .path("nav-back")
                        .size(px(24.))
                        .text_color(rgb(0xf5f5f5)),
                )
                .on_click(cx.listener(|v, _, _, cx| v.back_screen(cx))),
        )
        .when(fullscreen, |root| {
            root.child(
                div()
                    .id("details-fullscreen")
                    .role(Role::Button)
                    .tab_index(0)
                    .aria_label(crate::locale::tr(
                        cx,
                        "action_exit_fullscreen",
                        "Toggle fullscreen",
                    ))
                    .cursor_pointer()
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(px(48.))
                    .rounded_full()
                    .bg(rgba(0x151515bb))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(svg().path("icon-fullscreen").size(px(24.)).text_color(rgb(TEXT)))
                    .on_click(|_, w, _| w.toggle_fullscreen()),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_tint_blends_art_swatch_over_profile_theme() {
        assert_eq!(backdrop_tint(Some(0x5090c0), 0x0d0d0d), 0x294458);
        assert_eq!(backdrop_tint(None, 0x11151c), 0x11151c);
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    pub(super) static PAINTED_RATINGS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn rating_paint_probe(line: Div, text: String) -> Div {
    line.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
                    PAINTED_RATINGS.with_borrow_mut(|lines| lines.push(text.clone()));
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}
