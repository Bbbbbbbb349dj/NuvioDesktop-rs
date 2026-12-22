//! Native Home Continue Watching shelf. Source selection still uses the guarded streams page.
use super::{
    view::{button, col, row},
    *,
};
use gpui::{
    Animation, AnimationExt, Div, FontWeight, MouseButton, Role, Stateful, div, linear_color_stop,
    linear_gradient, px, relative, rgb, rgba,
};
use nuvio_trackers::{
    ContinueWatchingItem,
    preferences::{self, ClickAction, SectionStyle},
};

type Item = ContinueWatchingItem;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    pub(super) static TEST_REMOVE: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
    pub(super) static TEST_RESTART: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}

const HOLD_DURATION: Duration = Duration::from_millis(500);
const HOLD_SLOP: f32 = 8.;

pub(super) struct Hold {
    token: Arc<()>,
    origin: gpui::Point<gpui::Pixels>,
}

pub(super) struct Actions {
    item: Item,
    profile: i32,
    removal: Option<services::continue_watching::Removal>,
    anchor: Option<gpui::Bounds<gpui::Pixels>>,
    focus: gpui::FocusHandle,
    focus_pending: std::cell::Cell<bool>,
    buttons: std::cell::OnceCell<[gpui::FocusHandle; 5]>,
    scroll: gpui::ScrollHandle,
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl Actions {
    pub(super) fn test_is_anchored(&self) -> bool {
        self.anchor.is_some()
    }
}

pub(super) fn actions(
    a: &Desktop,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> Option<gpui::AnyElement> {
    let menu = a.home.continue_actions.as_ref()?;
    if !matches!(a.page, Page::Section(Section::Home)) || a.data.as_ref()?.profile != menu.profile {
        return None;
    }
    let buttons = menu
        .buttons
        .get_or_init(|| std::array::from_fn(|_| cx.focus_handle().tab_index(0).tab_stop(true)));
    if menu.focus_pending.replace(false) {
        buttons[0].focus(window, cx);
    }
    let item = &menu.item;
    let zoom = menu.anchor.is_some();
    let style = &a.home.continue_rows;
    let art = art_url(
        item,
        style.prefs.style,
        style.prefs.use_episode_thumbnails,
        style.prefs.blur_next_up,
    );
    let mut panel = col()
        .id("cw-action-panel")
        .track_focus(&menu.focus)
        .w_full()
        .max_w(px(620.))
        .rounded(px(24.))
        .bg(rgb(0x1a1a1a));
    let viewport = window.viewport_size();
    let action_button = |slot: usize, id, title, action: fn(&mut Player, &mut Context<Player>)| {
        let control = button(id, title, cx, action)
            .track_focus(&buttons[slot])
            .on_key_down(cx.listener(move |v, event: &gpui::KeyDownEvent, _, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    action(v, cx);
                    cx.stop_propagation();
                }
            }));
        let icon = [
            "cw-icon-details",
            "cw-icon-manual",
            "cw-icon-restart",
            "cw-icon-watched",
            "cw-icon-remove",
        ][slot];
        let tint = rgb(if zoom && slot == 4 { 0xff7777 } else { 0xf5f5f5 });
        if zoom {
            control
                .rounded_none()
                .bg(rgba(0))
                .px(px(18.))
                .py_0()
                .flex()
                .items_center()
                .justify_between()
                .h(px(53.))
                .text_color(tint)
                .border_b_1()
                .border_color(rgb(0x2a2a2a))
                .child(gpui::svg().path(icon).size(px(20.)).text_color(tint))
        } else {
            // The unanchored release uses the icon tile to the left of the label.
            control
                .relative()
                .rounded(px(12.))
                .bg(rgba(0))
                .pl(px(50.))
                .pr(px(10.))
                .py_0()
                .h(px(56.))
                .flex()
                .items_center()
                .text_color(tint)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(10.))
                        .size(px(36.))
                        .rounded(px(10.))
                        .bg(rgb(0x3b3b3b))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(gpui::svg().path(icon).size(px(20.)).text_color(tint)),
                )
        }
    };
    {
        panel = panel.child(action_button(0, "cw-details", "Go to details", |v, cx| {
            if let Some(menu) = v.app().home.continue_actions.take() {
                v.open_details(menu.item.parent_meta_type, menu.item.parent_meta_id, cx);
            }
        }));
        if !preferences::is_upcoming(item, services::now()) {
            panel = panel.child(action_button(1, "cw-manual", "Play manually", |v, cx| {
                if let Some(menu) = v.app().home.continue_actions.take() {
                    v.launch_continue_item(menu.item, false, cx);
                }
            }));
            if !item.is_next_up && item.progress_fraction > 0. {
                let restart_button = action_button(2, "cw-restart", "Start from beginning", |v, cx| {
                    if let Some(menu) = v.app().home.continue_actions.take() {
                        v.launch_continue_item(menu.item, true, cx);
                    }
                });
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let restart_button = restart_button.relative().child(
                    gpui::canvas(|_, _, _| (), |bounds, _, _, _| TEST_RESTART.set(Some(bounds)))
                        .absolute()
                        .inset_0(),
                );
                panel = panel.child(restart_button);
            }
        }
        if menu.removal.is_some() && !item.is_watched && !preferences::is_upcoming(item, services::now()) {
            panel = panel.child(action_button(
                3,
                "cw-mark-watched",
                "Mark as watched",
                Player::mark_continue_from_home,
            ));
        }
        if menu.removal.is_some() {
            let remove_button = action_button(4, "cw-remove", "Remove", Player::confirm_continue_removal);
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let remove_button = remove_button.relative().child(
                gpui::canvas(|_, _, _| (), |bounds, _, _, _| TEST_REMOVE.set(Some(bounds)))
                    .absolute()
                    .inset_0(),
            );
            panel = panel.child(remove_button);
        }
    }
    let available = [
        true,
        !preferences::is_upcoming(item, services::now()),
        !preferences::is_upcoming(item, services::now()) && !item.is_next_up && item.progress_fraction > 0.,
        menu.removal.is_some() && !item.is_watched && !preferences::is_upcoming(item, services::now()),
        menu.removal.is_some(),
    ];
    let focus_order = buttons
        .iter()
        .zip(available)
        .filter(|(_, included)| *included)
        .map(|(focus, _)| focus.clone())
        .collect::<Vec<_>>();
    let menu_scroll = menu.scroll.clone();
    panel = panel.on_key_down(cx.listener(move |_, event: &gpui::KeyDownEvent, window, cx| {
        if event.keystroke.key == "tab" {
            let count = focus_order.len();
            let index = focus_order.iter().position(|f| f.is_focused(window)).unwrap_or(0);
            let next = if event.keystroke.modifiers.shift {
                (index + count - 1) % count
            } else {
                (index + 1) % count
            };
            focus_order[next].focus(window, cx);
            menu_scroll.scroll_to_item(next);
            cx.notify();
            cx.stop_propagation();
        }
    }));
    if let Some(anchor) = menu.anchor {
        let placement = zoom_placement(anchor, viewport, style.prefs.style);
        let cover = div()
            .absolute()
            .left(placement.left)
            .top(placement.top)
            .w(placement.width)
            .h(placement.height)
            .rounded(px(12.))
            .overflow_hidden()
            .child(image(a, art, 12., false))
            .when(
                style.prefs.style == SectionStyle::Poster && item.progress_fraction > 0.,
                |tile| {
                    tile.child(
                        div()
                            .absolute()
                            .left(px(10.))
                            .right(px(10.))
                            .bottom(px(10.))
                            .h(px(15.))
                            .rounded_full()
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .bg(rgb(0x1a1a1a))
                            .child(
                                div().h(px(3.)).w_full().rounded_full().bg(rgb(0x3c3c3c)).child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(item.progress_fraction.clamp(0., 1.)))
                                        .bg(rgb(0xf5f5f5)),
                                ),
                            ),
                    )
                },
            );
        let cover = if cx.reduce_motion() {
            cover.into_any_element()
        } else {
            cover
                .with_animation(
                    "cw-zoom-lift",
                    Animation::new(Duration::from_millis(220)),
                    move |node, t| {
                        let mix = |from: gpui::Pixels, to: gpui::Pixels| from + (to - from) * t;
                        node.left(mix(anchor.left(), placement.left))
                            .top(mix(anchor.top(), placement.top))
                            .w(mix(anchor.size.width, placement.width))
                            .h(mix(anchor.size.height, placement.height))
                    },
                )
                .into_any_element()
        };
        let caption = col()
            .absolute()
            .left_0()
            .right_0()
            .top(placement.height + px(15.))
            .items_center()
            .gap_0()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .child(item.title.clone()),
            )
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .text_color(rgb(0x969da4))
                    .child(item.subtitle.clone()),
            );
        let panel = panel
            .absolute()
            .left(placement.menu_left)
            .top(placement.menu_top)
            .w(placement.menu_width)
            .p_0()
            .gap_0()
            .bg(rgb(0x1a1a1a))
            .occlude()
            .max_h((viewport.height - placement.menu_top).max(px(1.)))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll);
        return Some(
            div()
                .id("cw-zoom")
                .relative()
                .size_full()
                .child(
                    div()
                        .id("cw-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000073))
                        .on_scroll(cx.listener(|v, _, _, cx| {
                            v.app().home.continue_actions = None;
                            cx.stop_propagation();
                            cx.notify();
                        }))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.app().home.continue_actions = None;
                            cx.notify();
                        })),
                )
                .child(cover)
                .child(caption)
                .child(panel)
                .into_any_element(),
        );
    }
    let sheet = col()
        .id("cw-unanchored-sheet")
        .w_full()
        .max_w(px(620.))
        .gap_0()
        .p_4()
        .rounded(px(28.))
        .bg(rgb(0x1a1a1a))
        .relative()
        .occlude()
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(28.))
                .border_1()
                .border_color(rgba(0xffffff1c)),
        )
        .child(
            div()
                .absolute()
                .top(px(10.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(div().w(px(36.)).h(px(4.)).rounded_full().bg(rgb(0x3a4040))),
        )
        .child(
            row()
                .h(px(122.))
                .gap(px(14.))
                .child(
                    div()
                        .relative()
                        .top(px(1.))
                        .w(px(64.))
                        .h(px(92.))
                        .child(image(a, art, 12., false)),
                )
                .child(
                    col()
                        .gap(px(4.))
                        .child(
                            div()
                                .relative()
                                .top(px(3.))
                                .text_size(px(19.25))
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(item.title.clone()),
                        )
                        .child(
                            div()
                                .relative()
                                .top(px(-1.))
                                .text_size(px(15.))
                                .line_height(px(20.))
                                .text_color(rgb(0x969da4))
                                .child(item.subtitle.clone()),
                        ),
                ),
        )
        .child(div().h(px(1.)).bg(rgb(0x1d1f1f)))
        .child(
            panel
                .gap_0()
                .rounded_none()
                .max_h((viewport.height - px(180.)).max(px(56.)))
                .overflow_y_scroll()
                .track_scroll(&menu.scroll),
        );
    Some(
        div()
            .id("cw-fallback")
            .relative()
            .flex()
            .size_full()
            .items_end()
            .justify_center()
            .px(px(10.))
            .pb(px(10.))
            .child(
                div()
                    .id("cw-fallback-scrim")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x000000aa))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.app().home.continue_actions = None;
                        cx.notify();
                    })),
            )
            .child(sheet)
            .into_any_element(),
    )
}

#[derive(Clone, Copy)]
struct ZoomPlacement {
    left: gpui::Pixels,
    top: gpui::Pixels,
    width: gpui::Pixels,
    height: gpui::Pixels,
    menu_left: gpui::Pixels,
    menu_top: gpui::Pixels,
    menu_width: gpui::Pixels,
}

fn zoom_placement(
    anchor: gpui::Bounds<gpui::Pixels>,
    viewport: gpui::Size<gpui::Pixels>,
    style: SectionStyle,
) -> ZoomPlacement {
    let v_w = f32::from(viewport.width);
    let v_h = f32::from(viewport.height);
    let menu = 280.0_f32.min((v_w - 48.).max(60.));
    let native_h = f32::from(anchor.size.height).max(1.);
    let native_w = if style == SectionStyle::Poster {
        native_h * (171. / 253.)
    } else {
        f32::from(anchor.size.width).max(1.)
    };
    let zoom = (v_h * 0.44 / native_h).min((v_w - 48.).max(32.) / native_w);
    let width = native_w * zoom;
    let height = native_h * zoom;
    ZoomPlacement {
        left: px(((v_w - width) / 2.).ceil()),
        top: px(0.),
        width: px(width),
        height: px(height),
        menu_left: px((v_w - menu) / 2.),
        menu_top: px(height + 74.),
        menu_width: px(menu),
    }
}

#[derive(Clone)]
pub(super) struct Resume {
    pub(super) profile: i32,
    pub(super) parent: String,
    pub(super) video: String,
    pub(super) position: i64,
    pub(super) restart: bool,
    pub(super) fraction: Option<f32>,
}

fn art_url(item: &Item, style: SectionStyle, thumbs: bool, spoilers: bool) -> Option<&str> {
    fn pick(urls: [Option<&String>; 4]) -> Option<&str> {
        urls.into_iter()
            .flatten()
            .map(String::as_str)
            .map(str::trim)
            .find(|s| !s.is_empty())
    }
    let episodic = item.season_number.is_some() && item.episode_number.is_some();
    let thumbnail = item.episode_thumbnail.as_ref();
    let avoid_thumbnail =
        !thumbs || (spoilers && !item.is_watched && (item.is_next_up || item.progress_fraction < 0.9));
    let safe_thumbnail = if avoid_thumbnail { None } else { thumbnail };
    let safe_fallback = item
        .image_url
        .as_ref()
        .filter(|url| !avoid_thumbnail || !thumbnail.is_some_and(|t| t.trim() == url.trim()));
    match style {
        SectionStyle::Poster if episodic => pick([
            item.poster.as_ref(),
            item.background.as_ref(),
            safe_fallback,
            safe_thumbnail,
        ]),
        SectionStyle::Wide | SectionStyle::Poster => pick([
            safe_thumbnail,
            item.poster.as_ref(),
            item.background.as_ref(),
            safe_fallback,
        ]),
        SectionStyle::Card if item.is_next_up && item.released.is_some() && !item.is_release_alert => pick([
            item.background.as_ref(),
            item.poster.as_ref(),
            safe_thumbnail,
            safe_fallback,
        ]),
        SectionStyle::Card => pick([
            safe_thumbnail,
            item.background.as_ref(),
            item.poster.as_ref(),
            safe_fallback,
        ]),
    }
}

fn watched_percent(item: &Item, cx: &gpui::App) -> String {
    let count = (item.progress_fraction * 100.).round().clamp(1., 99.) as u32;
    crate::locale::tr(cx, "home_continue_watching_watched", "%1$s watched")
        .replace("%1$s", &format!("{count}%"))
}

fn air_badge(item: &Item, cx: &gpui::App) -> Option<String> {
    use nuvio_core::release_date::{
        SystemZone, days_until_episode_release_in, is_episode_release_aired, today_iso_date,
    };
    if !item.is_next_up
        || item.progress_fraction > 0.
        || is_episode_release_aired(item.released.as_deref(), services::now()) == Some(true)
    {
        return None;
    }
    let raw = item.released.as_deref()?.trim();
    let days = days_until_episode_release_in(&today_iso_date(), Some(raw), &SystemZone)?;
    match days {
        v if v < 0 => None,
        0 => Some(crate::locale::tr(cx, "cw_airs_today", "Airs today").into()),
        1 => Some(crate::locale::tr(cx, "cw_airs_tomorrow", "Airs tomorrow").into()),
        v if v <= 7 => Some(
            crate::locale::tr(cx, "cw_airs_in_days_format", "Airs in %1$d days")
                .replace("%1$d", &days.to_string()),
        ),
        _ => Some(
            crate::locale::tr(cx, "cw_airs_date", "Airs %1$s").replace("%1$s", raw.get(..10).unwrap_or(raw)),
        ),
    }
}

fn badge(item: &Item, landscape: bool, cx: &gpui::App) -> Option<String> {
    use crate::locale::tr;
    if item.progress_fraction > 0.0 {
        if !landscape {
            return None;
        }
        if item.duration_ms <= 0 {
            return Some(watched_percent(item, cx));
        }
        let pos = if item.resume_position_ms > 0 {
            item.resume_position_ms
        } else {
            (item.duration_ms as f32 * item.progress_fraction.clamp(0., 1.)) as i64
        };
        let minutes = (item.duration_ms.saturating_sub(pos) / 60_000).max(1);
        return Some(if minutes < 60 {
            tr(cx, "home_continue_watching_minutes_left", "%1$dm left").replace("%1$d", &minutes.to_string())
        } else {
            tr(
                cx,
                "home_continue_watching_hours_minutes_left",
                "%1$dh %2$dm left",
            )
            .replace("%1$d", &(minutes / 60).to_string())
            .replace("%2$d", &(minutes % 60).to_string())
        });
    }
    if item.is_premiere {
        Some(tr(cx, "cw_premiere", "Premiere").into())
    } else if item.is_new_season_release {
        Some(tr(cx, "cw_new_season", "New Season").into())
    } else if item.is_release_alert {
        Some(tr(cx, "cw_new_episode", "New Episode").into())
    } else if item.is_next_up {
        air_badge(item, cx).or_else(|| Some(tr(cx, "home_continue_watching_up_next", "Next Up").into()))
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct Layout {
    gap: f32,
    wide_w: f32,
    wide_h: f32,
    strip: f32,
    inset: f32,
    title: f32,
    meta: f32,
    bar: f32,
}
impl Layout {
    fn new(w: f32) -> Self {
        let (gap, wide_w, wide_h, strip, inset, title, meta, bar) = if w >= 1440. {
            (20., 400., 160., 100., 16., 20., 16., 6.)
        } else if w >= 1024. {
            (18., 350., 140., 90., 14., 18., 15., 5.)
        } else if w >= 768. {
            (16., 320., 130., 85., 12., 17., 14., 4.)
        } else {
            (16., 280., 120., 80., 12., 16., 13., 4.)
        };
        Self {
            gap,
            wide_w,
            wide_h,
            strip,
            inset,
            title,
            meta,
            bar,
        }
    }
}
fn image(a: &Desktop, url: Option<&str>, corner: f32, only_left: bool) -> Div {
    let edge = px(corner);
    let far = if only_left { px(0.) } else { edge };
    let mut surface = div()
        .size_full()
        .overflow_hidden()
        .rounded_tl(edge)
        .rounded_bl(edge)
        .rounded_tr(far)
        .rounded_br(far)
        .bg(rgb(super::shell::colors(a).background_card.to_rgb_u32()));
    if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.clone()).zip(url) {
        let corners = gpui::Corners {
            top_left: edge,
            bottom_left: edge,
            top_right: far,
            bottom_right: far,
        };
        surface = surface.child(
            a.artwork
                .fitted_corners(cache, url.to_owned(), 512, corners, gpui::ObjectFit::Cover)
                .size_full(),
        );
    }
    surface
}
fn bar(item: &Item, h: f32, backdrop: u32) -> Div {
    div().h(px(h)).w_full().rounded_full().bg(rgba(backdrop)).child(
        div()
            .h_full()
            .w(relative(item.progress_fraction.clamp(0., 1.)))
            .rounded_full()
            .bg(rgb(0xf5f7f8)),
    )
}
fn label(text: String, size: f32) -> Div {
    div()
        .rounded(px(7.))
        .px(px(7.))
        .py(px(4.))
        .bg(rgba(0x000000cc))
        .text_color(rgb(0xfafafa))
        .text_size(px(size))
        .child(text)
}
fn card(a: &Desktop, item: &Item, i: usize, group: usize, width: f32, cx: &Context<Player>) -> Stateful<Div> {
    let pref = &a.home.continue_rows.prefs;
    let layout = Layout::new(width);
    let poster = &a.home.continue_rows.poster;
    let radius = poster.corner_radius_dp.clamp(0, 40) as f32;
    let base = (poster.width_dp.clamp(72, 254) as f32 * 1.4).round();
    let art = art_url(item, pref.style, pref.use_episode_thumbnails, pref.blur_next_up);
    let episodic = item.season_number.zip(item.episode_number).map(|(s, e)| {
        crate::locale::tr(cx, "streams_episode_badge", "S%1$d E%2$d")
            .replace("%1$d", &s.to_string())
            .replace("%2$d", &e.to_string())
    });
    let item_for_click = item.clone();
    let bounds = std::rc::Rc::new(std::cell::Cell::new(None));
    let measure = bounds.clone();
    let poster_measure = bounds.clone();
    let right_bounds = bounds.clone();
    let hold_bounds = bounds;
    let for_context = item.clone();
    let for_hold = item.clone();
    let for_key = item.clone();

    let clickable = div()
        .id(("continue-card", group * 64 + i))
        .role(Role::Button)
        .tab_index(0)
        .aria_label(if item.subtitle.is_empty() {
            item.title.clone()
        } else {
            format!("{} · {}", item.title, item.subtitle)
        })
        .flex_none()
        .relative()
        .cursor_pointer()
        .hover(|s| s.opacity(0.90))
        .focus_visible(|s| s.border_1().border_color(rgb(0xf5f2fb)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |v, _, _, cx| {
                v.set_continue_actions(for_context.clone(), right_bounds.get(), cx);
                cx.stop_propagation();
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, event: &gpui::MouseDownEvent, _, cx| {
                let item = for_hold.clone();
                let anchor = hold_bounds.get();
                let hold = Arc::new(());
                v.app().home.continue_hold = Some(Hold {
                    token: hold.clone(),
                    origin: event.position,
                });
                cx.spawn(async move |entity, cx| {
                    cx.background_executor().timer(HOLD_DURATION).await;
                    let _ = entity.update(cx, |v, cx| {
                        let a = v.app();
                        if matches!(a.page, Page::Section(Section::Home))
                            && a.home
                                .continue_hold
                                .as_ref()
                                .is_some_and(|active| Arc::ptr_eq(&active.token, &hold))
                        {
                            v.set_continue_actions(item, anchor, cx);
                        }
                    });
                })
                .detach();
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|v, _, _, _| {
                v.app().home.continue_hold = None;
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|v, _, _, _| {
                v.app().home.continue_hold = None;
            }),
        )
        .on_mouse_move(cx.listener(|v, event: &gpui::MouseMoveEvent, _, _| {
            let home = &mut v.app().home;
            if home.continue_hold.as_ref().is_some_and(|hold| {
                let dx = f32::from(event.position.x - hold.origin.x);
                let dy = f32::from(event.position.y - hold.origin.y);
                dx * dx + dy * dy >= HOLD_SLOP * HOLD_SLOP
            }) {
                home.continue_hold = None;
            }
        }))
        .on_hover(cx.listener(|v, hovered: &bool, _, _| {
            if !*hovered {
                v.app().home.continue_hold = None;
            }
        }))
        .on_key_down(cx.listener(move |v, event: &gpui::KeyDownEvent, _, cx| {
            let key = event.keystroke.key.as_str();
            if key == "menu" || key == "contextmenu" || key == "f10" && event.keystroke.modifiers.shift {
                v.set_continue_actions(for_key.clone(), None, cx);
                cx.stop_propagation();
            }
        }))
        .on_click(cx.listener(move |v, _, _, cx| {
            if v.app().home.continue_actions.is_none() {
                v.continue_from_home(item_for_click.clone(), cx)
            }
        }));

    let lifted_poster = pref.style == SectionStyle::Poster
        && a.home.continue_actions.as_ref().is_some_and(|menu| {
            menu.anchor.is_some()
                && a.data.as_ref().is_some_and(|d| d.profile == menu.profile)
                && item.parent_meta_id == menu.item.parent_meta_id
                && item.parent_meta_type == menu.item.parent_meta_type
                && item.video_id == menu.item.video_id
        });
    let rendered = match pref.style {
        SectionStyle::Card => {
            let w = base * (180. / 110.) * 1.2;
            let subtitle = item.episode_title.clone().or_else(|| air_badge(item, cx));
            clickable
                .w(px(w))
                .h(px(w * (9. / 16.)))
                .rounded(px(radius))
                .overflow_hidden()
                .child(image(a, art, radius, false).absolute().inset_0())
                .child(div().absolute().inset_0().rounded(px(radius)).bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(0x00000000), 0.44),
                    linear_color_stop(rgba(0x000000e8), 1.),
                )))
                .when_some(badge(item, true, cx), |c, b| {
                    c.child(div().absolute().right(px(7.)).top(px(7.)).child(label(b, 11.)))
                })
                .child(
                    col()
                        .absolute()
                        .left(px(10.))
                        .right(px(10.))
                        .bottom(px(4.))
                        .gap(px(2.))
                        .when_some(episodic, |c, code| {
                            c.child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(code),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .when_some(subtitle, |c, t| {
                            c.child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(rgb(0xc3c6c8))
                                    .truncate()
                                    .child(t),
                            )
                        })
                        .when(item.progress_fraction > 0., |c| {
                            c.child(bar(item, 3., 0x040608ba))
                        }),
                )
        }
        SectionStyle::Wide => clickable
            .w(px(layout.wide_w))
            .h(px(layout.wide_h))
            .rounded(px(radius))
            .overflow_hidden()
            .bg(rgb(super::shell::colors(a).background_card.to_rgb_u32()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(radius))
                    .border_2()
                    .border_color(rgba(0xffffff29)),
            )
            .child(
                row()
                    .size_full()
                    .gap_0()
                    .items_center()
                    .child(
                        div()
                            .w(px(layout.strip))
                            .h_full()
                            .flex_none()
                            .child(image(a, art, radius, true)),
                    )
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .px(px(layout.inset))
                            .h_full()
                            .py(px(layout.inset))
                            .gap(px(5.))
                            .child(
                                div()
                                    .text_size(px(layout.title + 1.))
                                    .line_height(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(layout.meta))
                                    .line_height(px(18.))
                                    .text_color(rgb(0xa6aab0))
                                    .truncate()
                                    .child(episodic.unwrap_or_else(|| {
                                        crate::locale::tr(cx, "media_movie", "Movie").into()
                                    })),
                            )
                            .when_some(item.episode_title.clone(), |c, t| {
                                c.child(
                                    div()
                                        .text_size(px(layout.meta))
                                        .line_height(px(18.))
                                        .text_color(rgb(0xa6aab0))
                                        .truncate()
                                        .child(t),
                                )
                            })
                            .when_some(badge(item, false, cx), |c, b| {
                                c.child(div().child(label(b, layout.meta)))
                            })
                            .when(item.progress_fraction > 0., |c| {
                                c.child(div().flex_1()).child(
                                    div().child(bar(item, layout.bar, 0xffffff24)).child(
                                        div()
                                            .mt(px(4.))
                                            .text_size(px(12.))
                                            .line_height(px(14.))
                                            .text_color(rgb(0xa6aab0))
                                            .child(watched_percent(item, cx)),
                                    ),
                                )
                            }),
                    ),
            ),
        SectionStyle::Poster => clickable.w(px(base)).child(
            col()
                .gap(px(5.))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(base * (261. / 176.)))
                        .rounded(px(radius))
                        .when(lifted_poster, |artwork| artwork.opacity(0.))
                        .overflow_hidden()
                        .child(image(a, art, radius, false))
                        .child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |bounds, _, _, _| poster_measure.set(Some(bounds)),
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .when_some(badge(item, false, cx), |c, b| {
                            c.child(div().absolute().top_2().left_2().child(label(b, 10.)))
                        })
                        .when(item.progress_fraction > 0., |c| {
                            c.child(
                                div()
                                    .absolute()
                                    .bottom(px(10.))
                                    .left(px(10.))
                                    .right(px(10.))
                                    .rounded_full()
                                    .px(px(6.))
                                    .py(px(6.))
                                    .bg(rgba(0x101212e8))
                                    .child(bar(item, 4., 0xffffff28)),
                            )
                        }),
                )
                .child(
                    row()
                        .px(px(4.))
                        .justify_between()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(19.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .min_w_0()
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .when_some(episodic, |c, code| {
                            c.child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xa6aab0))
                                    .child(code),
                            )
                        }),
                ),
        ),
    };
    let rendered = rendered.when(pref.style != SectionStyle::Poster, |card| {
        card.child(
            gpui::canvas(|_, _, _| (), move |bounds, _, _, _| measure.set(Some(bounds)))
                .absolute()
                .inset_0(),
        )
    });
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let rendered = rendered.child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                TEST_BOUNDS.with(|stored| stored.borrow_mut().insert((group, i), bounds));
            },
        )
        .absolute()
        .inset_0(),
    );
    let activation = item.clone();
    super::spatial::target(
        rendered,
        format!("continue:{group}:{}", item.video_id),
        a,
        cx,
        move |v, cx| v.continue_from_home(activation.clone(), cx),
    )
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TEST_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<(usize, usize), gpui::Bounds<gpui::Pixels>>>
        = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn test_bounds(index: usize) -> Option<gpui::Bounds<gpui::Pixels>> {
    TEST_BOUNDS.with(|map| map.borrow().get(&(0, index)).copied())
}

pub(super) fn shelf(a: &Desktop, width: f32, pad: f32, cx: &Context<Player>) -> Div {
    let mut section = col().min_w_0().pt(px(10.)).gap(px(18.));
    let rows = &a.home.continue_rows;
    for (group, (title, items)) in [
        (
            crate::locale::tr(cx, "compose_settings_page_continue_watching", "Continue Watching"),
            &rows.items,
        ),
        (
            crate::locale::tr(cx, "upcoming_section_title", "Upcoming"),
            &rows.upcoming,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if items.is_empty() {
            continue;
        }
        let mut list = row()
            .min_w_0()
            .items_start()
            .px(px(pad))
            .gap(px(Layout::new(width).gap));
        for (i, item) in items.iter().take(64).enumerate() {
            list = list.child(card(a, item, i, group, width, cx));
        }
        let kind = if group == 0 {
            super::home_scroll::ShelfKey::ContinueWatching
        } else {
            super::home_scroll::ShelfKey::Upcoming
        };
        let list = super::view::home_shelf(("continue-shelf", group), kind, list, a, cx);
        section = section
            .child(
                div()
                    .px(px(pad))
                    .text_size(px(18.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(list);
    }
    section
}

impl Player {
    fn set_continue_actions(
        &mut self,
        item: Item,
        anchor: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        a.home.continue_hold = None;
        let Some(data) = a.data.as_ref() else { return };
        if !matches!(a.page, Page::Section(Section::Home)) {
            return;
        }
        let removal = data.continue_removal(&item).ok().flatten();
        a.home.continue_actions = Some(Actions {
            item,
            profile: data.profile,
            removal,
            anchor,
            focus: cx.focus_handle(),
            focus_pending: std::cell::Cell::new(true),
            buttons: std::cell::OnceCell::new(),
            scroll: gpui::ScrollHandle::new(),
        });
        cx.notify();
    }

    fn mark_continue_from_home(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(menu) = a.home.continue_actions.take() else {
            return;
        };
        let Some(data) = a.data.clone().filter(|d| d.profile == menu.profile) else {
            return;
        };
        let Some(removal) = menu.removal else { return };
        self.job(
            async move { data.mark_continue_watched(&menu.item, &removal) },
            cx,
            |v, rows, _| v.app().home.continue_rows = rows,
        );
    }

    fn confirm_continue_removal(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(menu) = a.home.continue_actions.take() else {
            return;
        };
        let Some(data) = a.data.clone().filter(|d| d.profile == menu.profile) else {
            return;
        };
        let Some(removal) = menu.removal else { return };
        self.job(
            async move { data.remove_continue_item(&menu.item, &removal) },
            cx,
            |v, rows, _| v.app().home.continue_rows = rows,
        );
    }

    fn continue_from_home(&mut self, item: Item, cx: &mut Context<Self>) {
        if item.parent_meta_type.eq_ignore_ascii_case("cloud") || item.parent_meta_id.starts_with("cloud:") {
            self.app().notice =
                Some("This cloud-library recording is not bound to a playable native account.".into());
            cx.notify();
            return;
        }
        let a = self.app();
        let click = a.home.continue_rows.prefs.click_action;
        let upcoming = preferences::is_upcoming(&item, services::now());
        if click == ClickAction::Details || click == ClickAction::DetailsForUpcoming && upcoming {
            self.open_details(item.parent_meta_type, item.parent_meta_id, cx);
            return;
        }
        if upcoming {
            a.notice = Some("This episode hasn't aired yet.".into());
            cx.notify();
            return;
        }
        self.launch_continue_item(item, false, cx);
    }

    pub(super) fn launch_continue_item(&mut self, item: Item, restart: bool, cx: &mut Context<Self>) {
        if item.parent_meta_type.eq_ignore_ascii_case("cloud") || item.parent_meta_id.starts_with("cloud:") {
            self.app().notice =
                Some("This cloud-library recording is not bound to a playable native account.".into());
            cx.notify();
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let meta = Arc::new(d.meta(&item.parent_meta_type, &item.parent_meta_id).await?);
                let video = services::continue_watching::target(&meta, &item)?;
                let (rows, failed) = d.streams(&meta, &video).await?;
                let resume = Resume {
                    profile: d.profile,
                    parent: meta.id.clone(),
                    video: video.clone(),
                    position: item.resume_position_ms,
                    restart,
                    fraction: item.resume_progress_fraction,
                };
                let appearance = d.stream_appearance().ok();
                Ok((meta, video, rows, failed, resume, appearance))
            },
            cx,
            |v, (meta, video, rows, n, resume, appearance), _| {
                let a = v.app();
                a.native_settings.stream_appearance = appearance;
                a.stream_menu = None;
                a.stream_filter = None;
                a.navigate(Page::Streams { meta, video, rows }, true);
                a.home.continue_resume = Some(resume);
                if n > 0 {
                    a.notice = Some(format!("{n} stream providers could not be reached."));
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_trackers::WatchProgressEntry;

    #[test]
    fn spoiler_preference_never_uses_an_episode_thumbnail_fallback() {
        let mut item =
            WatchProgressEntry::new("series", "tt1", "series", "ep1", "Series").to_continue_watching_item();
        item.episode_thumbnail = Some("https://synthetic.invalid/episode.png".into());
        item.image_url = item.episode_thumbnail.clone();
        item.background = Some("https://synthetic.invalid/series.png".into());
        item.season_number = Some(1);
        item.episode_number = Some(1);
        item.progress_fraction = 0.4;
        for style in [SectionStyle::Card, SectionStyle::Wide, SectionStyle::Poster] {
            assert_eq!(art_url(&item, style, true, true), item.background.as_deref());
            assert_eq!(art_url(&item, style, false, false), item.background.as_deref());
        }
        assert_eq!(
            art_url(&item, SectionStyle::Card, true, false),
            item.episode_thumbnail.as_deref()
        );
        item.background = None;
        for style in [SectionStyle::Card, SectionStyle::Wide, SectionStyle::Poster] {
            assert!(art_url(&item, style, true, true).is_none());
        }
    }
}
