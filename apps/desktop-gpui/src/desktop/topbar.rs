//! Settled desktop Jelly top-bar geometry from release 0.1.44-beta.
//! The navigation controls remain real GPUI focus and pointer targets.
use super::{shell, spatial, *};
use gpui::{
    Div, FontWeight, KeyDownEvent, MouseButton, Role, Stateful, div, linear_color_stop, linear_gradient, px,
    rgb, rgba, svg,
};
use nuvio_core::settings::NavBarStyle;
use std::time::Duration;

pub(super) const CHROME: f32 = 112.;
const INSET: f32 = 4.;
const LARGE: f32 = 1600.;
const NARROW: f32 = 800.;
const TABS: [(Section, &str); 4] = [
    (Section::Home, "top-home"),
    (Section::Search, "nav-search"),
    (Section::Library, "nav-library"),
    (Section::Settings, "top-person"),
];

#[derive(Clone, Copy)]
struct Geometry {
    width: f32,
    icon: f32,
    height: f32,
    tab: f32,
    expanded: bool,
}
impl Geometry {
    fn new(viewport: f32, expanded: bool) -> Self {
        let icon = if viewport < NARROW {
            26.
        } else if viewport > LARGE {
            30.
        } else {
            28.
        };
        // Apply the release's 16px window margin before distributing four equal hit regions.
        let width =
            ((icon + 20. + if expanded { 64. } else { 0. }) * 4. + INSET * 2.).min((viewport - 32.).max(40.));
        Self {
            width,
            height: icon + 20.,
            tab: (width - INSET * 2.) / 4.,
            icon,
            expanded,
        }
    }
}

fn expanded(style: NavBarStyle, on_home: bool, hero: bool, hovered: bool, scrolled: bool) -> bool {
    match style {
        NavBarStyle::Expanded => true,
        NavBarStyle::Compact => false,
        _ => hovered || !on_home || (!hero && !scrolled),
    }
}

fn slot_icon(a: &Desktop, tab: Section, asset: &'static str, active: bool, size: f32) -> Div {
    let square = div()
        .size(px(size))
        .flex_none()
        .flex()
        .justify_center()
        .items_center();
    if tab == Section::Settings
        && let Some(p) = &a.topbar_profile
    {
        let shade = u32::from_str_radix(p.avatar_color_hex.trim_start_matches('#'), 16).unwrap_or(0x1e88e5)
            & 0x00ffffff;
        let avatar = div()
            .size_full()
            .rounded_full()
            .overflow_hidden()
            .flex()
            .justify_center()
            .items_center()
            .border_1()
            .border_color(rgba(if active { 0xf5f7f899 } else { shade << 8 | 128 }))
            .bg(rgba(shade << 8 | 38))
            .text_color(rgb(shade))
            .text_size(px(size * 0.45))
            .font_weight(FontWeight::BOLD);
        let artwork = p.avatar_url.as_deref().and_then(|url| {
            let cache = a.data.as_ref()?.images.as_ref()?.clone();
            Some(a.artwork.panel(cache, url.to_owned(), 128, size / 2.).size_full())
        });
        return square.child(if let Some(picture) = artwork {
            avatar.child(picture)
        } else if let Some(ch) = p.name.chars().next() {
            avatar.child(ch.to_uppercase().collect::<String>())
        } else {
            avatar.child(svg().path(asset).size(px(size * 0.6)))
        });
    }
    let tint = if tab == Section::Settings {
        0xf5f7f8
    } else if active {
        0xffffff
    } else {
        0x969da4
    };
    square.child(
        svg()
            .path(asset)
            .size(px(if tab == Section::Settings {
                size
            } else {
                size - 10.
            }))
            .text_color(rgb(tint)),
    )
}

pub(super) fn render(a: &Desktop, selected: Section, viewport: f32, cx: &Context<Player>) -> Stateful<Div> {
    let home = selected == Section::Home;
    let scrolled = home && f32::from(a.home.scroll.offset().y) < -35.;
    let g = Geometry::new(
        viewport,
        expanded(
            a.appearance.style,
            home,
            a.home.settings.hero_enabled,
            a.topbar_hovered,
            scrolled,
        ),
    );
    let frost = a.topbar_hovered || scrolled;
    let accent = shell::colors(a).secondary.to_rgb_u32();
    let radius = (g.height - 2. * INSET) / 2.;
    let can_switch = matches!(&a.host, Some(Host::Cloud(_))) && a.data.is_some();
    let mut track = div()
        .id("top-navigation-track")
        .role(Role::TabList)
        .w(px(g.width))
        .h(px(g.height))
        .px(px(INSET))
        .rounded_full()
        .overflow_hidden()
        .relative()
        .flex()
        .items_center()
        .occlude()
        .bg(rgba(if frost { 0x1c1c1e4d } else { 0x0f0f1133 }))
        .on_hover(cx.listener(|v, hovered: &bool, _, cx| {
            let a = v.app();
            if a.topbar_hovered != *hovered {
                a.topbar_hovered = *hovered;
                cx.notify()
            }
        }));
    if frost {
        let half = px(g.height / 2.);
        track = track.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(half)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(0xffffff24), 0.),
                    linear_color_stop(rgba(0xffffff08), 1.),
                )),
        );
        track = track.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(half)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(0xffffff08), 0.),
                    linear_color_stop(rgba(0xffffff00), 1.),
                )),
        );
    }
    for (i, (tab, asset)) in TABS.into_iter().enumerate() {
        let active = tab == selected;
        let profile_button = tab == Section::Settings && can_switch;
        let caption = tab.caption(cx);
        let action = move |v: &mut Player, cx: &mut Context<Player>| v.tab_click(tab, cx);
        let item = div()
            .id(("top-tab", i))
            .role(Role::Tab)
            .aria_selected(active)
            .aria_label(if profile_button {
                format!("{caption}; hold or use Shift+Enter to switch profile")
            } else {
                caption.to_owned()
            })
            .tab_index(0)
            .relative()
            .w(px(g.tab))
            .h(px(g.height))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .overflow_hidden()
            .when(active, |item| {
                item.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(INSET))
                        .bottom(px(INSET))
                        .rounded(px(radius))
                        .bg(rgba(accent << 8 | 38)),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(slot_icon(a, tab, asset, active, g.icon)),
            )
            .when(g.expanded, |item| {
                item.child(
                    div()
                        .relative()
                        .flex_none()
                        .max_w(px((g.tab - g.icon - 22.).max(0.)))
                        .truncate()
                        .text_size(px(14.5))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if active { 0xf5f7f8 } else { 0x969da4 }))
                        .child(caption),
                )
            })
            .when(profile_button, |item| {
                item.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, _| {
                        v.app().topbar_profile_press = Some(Instant::now());
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|v, _, _, cx| {
                        cx.stop_propagation();
                        v.open_setting("Profiles", cx);
                    }),
                )
            })
            .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                let modifiers = event.keystroke.modifiers;
                if event.is_held || modifiers.control || modifiers.platform || modifiers.alt {
                    return;
                }
                if profile_button && ((modifiers.shift && key == "enter") || key == "menu") {
                    cx.stop_propagation();
                    v.open_setting("Profiles", cx);
                } else if !modifiers.shift
                    && (key == "space" || key == "enter" && spatial::scope(v.app()).is_none())
                {
                    cx.stop_propagation();
                    action(v, cx);
                }
            }))
            .on_click(cx.listener(move |v, _, _, cx| {
                let pressed = v.app().topbar_profile_press.take();
                if profile_button
                    && pressed.is_some_and(|start| start.elapsed() >= Duration::from_millis(450))
                {
                    v.open_setting("Profiles", cx);
                } else {
                    action(v, cx);
                }
            }));
        track = track.child(spatial::target(item, format!("nav:{i}"), a, cx, action));
    }
    div()
        .id("top-navigation")
        .absolute()
        .top(px(10.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(track)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn released_width_bands_and_labels() {
        for (window, labels, size) in [
            (720., true, 448.),
            (1024., false, 200.),
            (1024., true, 456.),
            (1920., true, 464.),
        ] {
            assert_eq!(Geometry::new(window, labels).width, size);
        }
        assert!(!expanded(NavBarStyle::Adaptive, true, true, false, false));
        assert!(expanded(NavBarStyle::Adaptive, true, true, true, false));
        assert!(expanded(NavBarStyle::Adaptive, false, true, false, false));
        assert!(!expanded(NavBarStyle::Compact, false, false, true, false));
        assert!(expanded(NavBarStyle::Expanded, true, true, false, false));
    }
}
