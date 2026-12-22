//! MainTabsDestination/AppShellComponents (0.1.44-beta). A detail route covers the rail.
//! The adaptive rail overlays content when hovered; it does not push a mounted grid sideways.
use super::view::{button, col, heading, row};
use super::*;
use crate::services::Appearance;
use gpui::{Div, FontWeight, Role, Stateful, div, px, rgb, svg};
use nuvio_core::settings::{DesktopNavigationLayout, NavBarStyle};
// Use the original release's default palette instead of substituting a similar-looking tint.
pub(super) fn palette() -> &'static nuvio_core::theme::ThemePalette {
    static WHITE: std::sync::OnceLock<nuvio_core::theme::ThemePalette> = std::sync::OnceLock::new();
    WHITE.get_or_init(|| {
        nuvio_core::theme::palette_for(nuvio_core::theme::AppTheme::White, &Default::default())
    })
}
pub(super) fn colors(a: &Desktop) -> &nuvio_core::theme::ThemePalette {
    a.data
        .as_ref()
        .map(|d| &d.theme.palette)
        .unwrap_or_else(|| palette())
}
const TABS: [(Section, &str); 4] = [
    (Section::Home, "nav-home"),
    (Section::Search, "nav-search"),
    (Section::Library, "nav-library"),
    (Section::Settings, "nav-settings"),
];
pub(super) fn main_tab(p: &Page) -> Option<Section> {
    match p {
        Page::Calendar(alerts) => Some(if *alerts {
            Section::Settings
        } else {
            Section::Library
        }),
        // These cover the window, with their own way back.
        Page::LibraryExtras(_) => None,
        Page::Setting(_) => Some(Section::Settings),
        Page::Section(s) => Some(match s {
            Section::History => Section::Library,
            Section::Addons => Section::Settings,
            s => *s,
        }),
        _ => None,
    }
}
pub(super) fn reserved(a: &Desktop) -> f32 {
    if a.appearance.style == NavBarStyle::Expanded {
        192.
    } else {
        68.
    }
}
fn icon(path: &'static str, edge: f32) -> gpui::Svg {
    svg().path(path).size(px(edge)).flex_none()
}
pub(super) fn sidebar(a: &Desktop, selected: Section, cx: &Context<Player>) -> Stateful<Div> {
    let expanded = a.appearance.style == NavBarStyle::Expanded
        || (a.appearance.style == NavBarStyle::Adaptive && a.nav_hovered);
    let width = if expanded { 192. } else { 68. };
    let mut bar = div()
        .id("side-navigation")
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(px(width))
        .flex()
        .flex_col()
        .justify_center()
        .occlude()
        .bg(rgb(if a.appearance.amoled {
            0
        } else {
            colors(a).background.to_rgb_u32()
        }))
        .on_hover(cx.listener(|v, hovered: &bool, _, cx| {
            v.app().nav_hovered = *hovered;
            cx.notify()
        }));
    let mut profile = row()
        .id("sidebar-profile")
        .absolute()
        .top(px(18.))
        .left_0()
        .h(px(56.))
        .w_full()
        .pl(px(18.))
        .gap(px(12.))
        .overflow_hidden()
        .child(
            div()
                .size(px(32.))
                .child(icon("nav-profile", 32.).text_color(rgb(a.local_profile_color.unwrap_or(0xf5f5f5)))),
        );
    if expanded {
        profile = profile.child(if a.profile_name.is_empty() {
            crate::locale::tr(cx, "compose_nav_profile", "Profile").to_owned()
        } else {
            a.profile_name.clone()
        })
    }
    if matches!(&a.host, Some(Host::Cloud(_))) {
        profile = profile
            .role(Role::Button)
            .aria_label(crate::locale::tr(
                cx,
                "compose_settings_root_switch_profile_title",
                "Switch profile",
            ))
            .tab_index(0)
            .cursor_pointer()
            .on_click(cx.listener(|v, _, _, cx| v.open_setting("Profiles", cx)))
    }
    bar = bar.child(profile);
    let mut rows = col().id("shell-nav-tabs").role(Role::TabList).gap_0();
    for (i, (tab, asset)) in TABS.into_iter().enumerate() {
        let active = selected == tab;
        let slot = div()
            .size(px(38.))
            .rounded(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .when(active, |s| {
                s.bg(rgb(colors(a).secondary.to_rgb_u32()))
                    .text_color(rgb(colors(a).on_secondary.to_rgb_u32()))
            })
            .child(icon(asset, 24.).text_color(rgb(if active {
                colors(a).on_secondary.to_rgb_u32()
            } else {
                0xbdbdbd
            })));
        let mut item = row()
            .id(("tab", i))
            .role(Role::Tab)
            .aria_selected(active)
            .aria_label(tab.caption(cx))
            .tab_index(0)
            .h(px(56.))
            .pl(px(15.))
            .gap(px(10.))
            .cursor_pointer()
            .overflow_hidden()
            .on_click(cx.listener(move |v, _, _, cx| v.tab_click(tab, cx)))
            .child(slot);
        if expanded {
            item = item.child(
                div()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(tab.caption(cx)),
            )
        }
        rows = rows.child(super::spatial::target(
            item,
            format!("nav:{i}"),
            a,
            cx,
            move |v, cx| v.tab_click(tab, cx),
        ))
    }
    bar.child(rows)
}
/// `NuvioScreenHeader` of a page that covers the tabs: back, its title and full screen. It stays
/// above the page's scroll.
pub(super) fn page_header(title: Option<String>, a: &Desktop, pad: f32, cx: &Context<Player>) -> Div {
    let text = 0xf5f7f8;
    let control = |id: &'static str, label: &'static str, icon: &'static str| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .flex_none()
            .size(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgba(text << 8 | 20)))
            .focus_visible(|s| s.border_2().border_color(rgb(text)))
            .child(svg().path(icon).size(px(24.)).text_color(rgb(text)))
    };
    let rtl = crate::locale::is_rtl(cx);
    let back = control(
        "page-back",
        crate::locale::tr(cx, "action_back", "Back"),
        if rtl { "settings-back-rtl" } else { "nav-back" },
    )
    .on_click(cx.listener(|v, _, _, cx| v.back_screen(cx)));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let back = library::tmdb_fixture_probe(back, "expanded-back");
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .when(rtl, |r| r.flex_row_reverse())
        .pt(px(32.))
        .px(px(pad))
        .pb(px(4.))
        .child(super::spatial::target(
            back,
            "page:back".into(),
            a,
            cx,
            |v, cx| v.back_screen(cx),
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(41.04))
                .line_height(px(45.36))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(text))
                .children(title),
        )
        .child(
            control(
                "page-fullscreen",
                crate::locale::tr(cx, "action_fullscreen", "Fullscreen"),
                "icon-fullscreen",
            )
            .on_click(|_, w, _| w.toggle_fullscreen()),
        )
}

pub(super) fn appearance(a: &Desktop, cx: &Context<Player>) -> Div {
    let mut p = col()
        .child(heading(crate::locale::tr(
            cx,
            "settings_appearance_title",
            "Appearance",
        )))
        .child(button(
            "app-language",
            crate::locale::tr(cx, "settings_appearance_app_language", "App language"),
            cx,
            |v, cx| v.open_setting("App language", cx),
        ))
        .child(button(
            "poster-style",
            crate::locale::tr(cx, "compose_settings_page_hover_preview", "Hover preview"),
            cx,
            |v, cx| v.open_setting("Hover preview", cx),
        ))
        .child(button(
            "poster-customization",
            crate::locale::tr(
                cx,
                "compose_settings_page_poster_customization",
                "Poster customization",
            ),
            cx,
            |v, cx| v.open_setting("Poster customization", cx),
        ))
        .child(super::settings::theme_picker(a, cx))
        .child("Navigation layout");
    for (i, layout) in DesktopNavigationLayout::ALL.into_iter().enumerate() {
        p = p.child(button(
            ("layout", i),
            format!(
                "{}{}",
                if a.appearance.layout == layout { "✓ " } else { "" },
                layout.label()
            ),
            cx,
            move |v, cx| v.set_appearance("desktop_navigation_layout", layout.name(), cx),
        ))
    }
    p = p.child("Navigation style");
    for (i, style) in NavBarStyle::DESKTOP.into_iter().enumerate() {
        p = p.child(button(
            ("nav-style", i),
            format!(
                "{}{}",
                if a.appearance.style == style { "✓ " } else { "" },
                style.label()
            ),
            cx,
            move |v, cx| v.set_appearance("nav_bar_style", style.key(), cx),
        ))
    }
    let on = a.appearance.amoled;
    p.child(button(
        "amoled",
        if on {
            "AMOLED black: On"
        } else {
            "AMOLED black: Off"
        },
        cx,
        move |v, cx| v.set_appearance("theme.amoled", if on { "false" } else { "true" }, cx),
    ))
}
impl Player {
    pub(super) fn set_appearance(&mut self, key: &'static str, val: &'static str, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move { d.set_appearance(key, val) },
            cx,
            |v, p: Appearance, _| v.app().appearance = p,
        )
    }
}
