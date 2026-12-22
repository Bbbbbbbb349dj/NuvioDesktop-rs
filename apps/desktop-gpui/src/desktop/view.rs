//! Native GPUI screen tree. Labels, interactions and section order follow the desktop release.
use super::*;
use gpui::{ClickEvent, Div, ElementId, FontWeight, Role, SharedString, Stateful, div, px, rgb};
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center().gap_3()
}
pub(super) fn col() -> Div {
    div().flex().flex_col().gap_3()
}
pub(super) fn heading(t: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(30.))
        .font_weight(FontWeight::BOLD)
        .child(t.into())
}
pub(super) fn muted(t: impl Into<SharedString>) -> Div {
    div().text_color(rgb(0xbdbbc4)).child(t.into())
}
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    plain_button(id, label, cx, action).hover(|s| s.bg(rgb(0x35353d)))
}
/// A button whose own colors stay the same under the pointer.
pub(super) fn plain_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .px_4()
        .py_2()
        .rounded(px(12.))
        .bg(rgb(shell::palette().background_card.to_rgb_u32()))
        .focus_visible(|s| s.border_1().border_color(rgb(0xf5f2fb)))
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| action(v, cx)))
        .child(label)
}
pub(super) use super::text_field::input;
pub(super) fn card(
    id: impl Into<ElementId>,
    m: (&str, &str, &str, Option<&str>),
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    card_sized(id, m, 144., a, cx)
}
pub(super) fn preview_card(
    id: impl Into<ElementId>,
    m: &MetaPreview,
    edge: f32,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let home = matches!(a.page, Page::Section(Section::Home))
        || (matches!(a.page, Page::Section(Section::Search)) && !a.fields.search.trim().is_empty());
    let poster = a.data.as_ref().map(|d| &d.poster);
    let landscape = home && poster.is_some_and(|p| p.catalog_landscape_mode_enabled);
    let custom_landscape = m
        .landscape_poster
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .filter(|_| !poster.is_some_and(|p| p.always_show_landscape_clearlogo));
    let art = if landscape {
        custom_landscape.or(m.banner.as_deref()).or(m.poster.as_deref())
    } else {
        m.poster.as_deref()
    };
    let overlay = (landscape && custom_landscape.is_none()).then_some(LandscapeOverlay {
        logo: m.logo.as_deref().filter(|logo| !logo.trim().is_empty()),
        title: !poster.is_some_and(|p| p.hide_labels_enabled),
    });
    let height = home.then(|| (edge / if landscape { 1.77 } else { 0.675 }).round());
    let card = card_body(id, (&m.name, &m.kind, &m.id, art), edge, height, overlay, a, cx);
    super::poster_preview::attach(card, m, a, cx)
}
pub(super) fn card_sized(
    id: impl Into<ElementId>,
    m: (&str, &str, &str, Option<&str>),
    edge: f32,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    card_body(id, m, edge, None, None, a, cx)
}
struct LandscapeOverlay<'a> {
    logo: Option<&'a str>,
    title: bool,
}
fn card_body(
    id: impl Into<ElementId>,
    m: (&str, &str, &str, Option<&str>),
    edge: f32,
    home_height: Option<f32>,
    landscape_overlay: Option<LandscapeOverlay<'_>>,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let (name, kind, idmeta, poster) = m;
    let saved = matches!(
        a.page,
        Page::Section(Section::Home | Section::Search) | Page::Catalog(_)
    ) && a
        .data
        .as_ref()
        .is_some_and(|d| d.poster.show_library_badge && d.poster_in_library(&format!("{kind}:{idmeta}")));
    let (kind, idmeta) = (kind.to_owned(), idmeta.to_owned());
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let artwork_marker_id = idmeta.clone();
    let catalog = matches!(a.page, Page::Catalog(_));
    let height = home_height.unwrap_or_else(|| {
        if catalog {
            super::catalog::artwork_height(edge)
        } else {
            edge * 1.5
        }
    });
    let radius = a
        .data
        .as_ref()
        .map_or(12., |d| d.poster.corner_radius_dp.clamp(0, 32) as f32);
    let palette = shell::colors(a);
    let filler = if catalog && palette.background.to_rgb_u32() == 0x0d0d0d {
        0x1a1a1a
    } else {
        palette.background_card.to_rgb_u32()
    };

    let spatial_kind = kind.clone();
    let spatial_meta = idmeta.clone();
    let id: ElementId = id.into();
    let spatial_id = format!("card:{id:?}:{kind}:{idmeta}");
    let mut c = col()
        .id(id)
        .role(Role::Button)
        .aria_label(if saved {
            format!(
                "{} · {}",
                name,
                crate::locale::tr(cx, "cd_in_library", "In library")
            )
        } else {
            name.to_owned()
        })
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .w(px(edge))
        .gap_1()
        .when(home_height.is_none(), |s| s.hover(|s| s.opacity(0.86)))
        .on_click(cx.listener(move |v, _, _, cx| v.open_details(kind.clone(), idmeta.clone(), cx)));
    let mut tile = div()
        .relative()
        .w_full()
        .h(px(height))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(rgb(filler));
    if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.clone()).zip(poster) {
        tile = tile.child(a.artwork.panel(cache, url.to_owned(), 384, radius).size_full())
    } else if catalog {
        tile = tile.flex().items_center().justify_center().child(
            div()
                .font_family("DejaVu Sans")
                .text_size(px(14.))
                .text_color(rgb(0x969ca3))
                .text_center()
                .line_clamp(2)
                .px_2()
                .child(name.to_owned()),
        )
    }
    if let Some(overlay) = landscape_overlay {
        tile = tile.child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(height.min(76.)))
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(gpui::rgba(0), 0.),
                    gpui::linear_color_stop(gpui::rgba(0x000000b8), 1.),
                )),
        );
        if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.clone()).zip(overlay.logo) {
            let logo = div()
                .absolute()
                .left(px(10.))
                .bottom(px(8.))
                .w(px((edge * 0.58).clamp(64., 180.)))
                .h(px((height * 0.28).clamp(22., 64.)))
                .child(
                    a.artwork
                        .fitted(cache, url.to_owned(), 384, 0., gpui::ObjectFit::Contain)
                        .size_full(),
                );
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let logo = logo.child(super::poster_style::fixture::card_marker(
                "clearlogo",
                &artwork_marker_id,
            ));
            tile = tile.child(logo);
        } else if overlay.logo.is_none() && overlay.title {
            tile = tile.child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .bottom(px(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_clamp(1)
                    .child(name.to_owned()),
            );
        }
    }
    if saved {
        let marker = div()
            .absolute()
            .top(px(6.))
            .when(crate::locale::is_rtl(cx), |s| s.left(px(6.)))
            .when(!crate::locale::is_rtl(cx), |s| s.right(px(6.)))
            .size(px(20.))
            .rounded_full()
            .bg(rgb(palette.secondary.to_rgb_u32()))
            .flex()
            .items_center()
            .justify_center()
            .child(
                gpui::svg()
                    .path("poster-saved")
                    .text_color(rgb(palette.on_secondary.to_rgb_u32()))
                    .size(px(12.)),
            );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let marker = marker.child(super::poster_style::fixture::card_marker(
            "library-badge",
            &artwork_marker_id,
        ));
        tile = tile.child(marker);
    }
    let label = if catalog {
        div()
            .mt(px(3.))
            .font_family("DejaVu Sans")
            .text_size(px(16.))
            .line_height(px(20.))
            .text_color(rgb(0xf5f7f8))
            .truncate()
            .child(name.to_owned())
    } else if home_height.is_some() {
        div()
            .text_size(px(15.15))
            .line_height(px(20.))
            .truncate()
            .child(name.to_owned())
    } else {
        div().text_sm().truncate().child(name.to_owned())
    };
    c = c.child(tile).when(
        !a.data.as_ref().is_some_and(|d| d.poster.hide_labels_enabled),
        |q| q.child(label),
    );
    super::spatial::target(c, spatial_id, a, cx, move |v, cx| {
        v.open_details(spatial_kind.clone(), spatial_meta.clone(), cx)
    })
}
pub(super) fn home_shelf(
    id: impl Into<ElementId>,
    key: super::home_scroll::ShelfKey,
    contents: Div,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    a.home.shelf_scroll.shelf(id, key, contents, &a.home.scroll, cx.listener(|v, _, _, cx| {
        v.app().home.continue_hold = None;
        cx.notify();
    }))
}

/// `desktopCatalogShelfPosterBaseWidthDp`, and `landscapePosterWidth` for wide artwork.
pub(super) fn shelf_card_width(a: &Desktop) -> f32 {
    let style = a.data.as_ref().map(|d| &d.poster);
    let width = (style.map_or(126, |s| s.width_dp).clamp(64, 320) as f32 * 1.4).round();
    if style.is_some_and(|s| s.catalog_landscape_mode_enabled) {
        (width * 180. / 110.).round()
    } else {
        width
    }
}

pub(super) fn cards(rail: &Arc<Rail>, i: usize, a: &Desktop, cx: &Context<Player>) -> Div {
    let home = matches!(a.page, Page::Section(Section::Home));
    let search = matches!(a.page, Page::Section(Section::Search));
    let shelf_style = home || search;
    let edge = if shelf_style { shelf_card_width(a) } else { 144. };
    let mut items = row();
    for (j, m) in rail.items.iter().take(24).enumerate() {
        items = items.child(preview_card(("tile", i * 24 + j), m, edge, a, cx))
    }
    let items = if home {
        home_shelf(
            ("shelf", i),
            super::home_scroll::ShelfKey::Catalog {
                provider: rail.catalog.manifest.id.clone(),
                kind: rail.catalog.entry.kind.clone(),
                id: rail.catalog.entry.id.clone(),
            },
            items,
            a,
            cx,
        )
    } else {
        items.id(("shelf", i)).overflow_x_scroll()
    };
    // A render can repeat every frame. Listeners capture this immutable snapshot, not copies of all titles.
    let c = Arc::clone(rail);
    let label = if matches!(a.page, Page::Section(Section::Home)) {
        services::home::shelf_title(rail, &a.home.settings)
    } else if search {
        super::catalog::public_search_shelf_title(rail)
    } else {
        rail.catalog.entry.name.clone()
    };
    let expanded = c.more || c.items.len() > 24;
    let open = c.clone();
    let mut header = row().when(shelf_style, |r| r.h(px(32.)).gap(px(8.))).child(
        div()
            .id(("shelf-title", i))
            .role(Role::Button)
            .aria_label(format!("Open {label}"))
            .tab_index(0)
            .cursor_pointer()
            .when(!shelf_style, |d| d.text_xl())
            .when(shelf_style, |d| {
                d.text_size(px(19.45))
                    .line_height(px(24.))
                    .flex_1()
                    .min_w_0()
                    .truncate()
            })
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
            .on_click(cx.listener(move |v, _, _, cx| v.open_catalog(open.clone(), cx))),
    );
    if expanded {
        header = header.child(button(
            ("all", i),
            crate::locale::tr(cx, "home_view_all", "See all"),
            cx,
            move |v, cx| v.open_catalog(c.clone(), cx),
        ))
    }
    col()
        .when(shelf_style, |c| c.gap(px(10.)).pb(px(12.)))
        .child(header)
        .child(items)
}

fn addons_inline(width: f32, rail: f32) -> bool {
    width - rail >= 960.
}

#[cfg(test)]
mod addons_shell_tests {
    use super::addons_inline;

    #[test]
    fn inline_addons_uses_available_settings_width() {
        assert!(!addons_inline(1024., 68.));
        assert!(addons_inline(1028., 68.));
        assert!(!addons_inline(1151., 192.));
        assert!(addons_inline(1152., 192.));
        assert!(!addons_inline(959., 0.));
        assert!(addons_inline(960., 0.));
    }
}

fn addons_standalone(content: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let rtl = crate::locale::is_rtl(cx);
    let back = crate::locale::tr(cx, "action_back", "Back");
    let fullscreen = crate::locale::tr(cx, "action_fullscreen", "Fullscreen");
    let header = row()
        .h(px(68.))
        .px(px(16.))
        .flex_none()
        .justify_between()
        .when(rtl, |r| r.flex_row_reverse())
        .child(
            row()
                .gap(px(8.))
                .when(rtl, |r| r.flex_row_reverse())
                .child(
                    div()
                        .id("addon-back")
                        .role(Role::Button)
                        .aria_label(back)
                        .tab_index(0)
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded_full()
                        .hover(|r| r.bg(gpui::rgba(0xffffff16)))
                        .focus_visible(|r| r.border_1().border_color(rgb(0xf5f7f8)))
                        .child(
                            gpui::svg()
                                .path(if rtl { "settings-back-rtl" } else { "nav-back" })
                                .size(px(22.))
                                .text_color(rgb(0xf5f7f8)),
                        )
                        .on_click(cx.listener(|v, _, _, cx| super::settings::addons_back(v, cx)))
                        .on_key_down(cx.listener(|v, event, _, cx| {
                            if super::settings::activate_key(event) {
                                super::settings::addons_back(v, cx);
                                cx.stop_propagation();
                            }
                        })),
                )
                .child(
                    div()
                        .text_size(px(38.))
                        .line_height(px(48.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xf5f7f8))
                        .child(crate::locale::tr(cx, "addons_overview_addons", "Addons")),
                ),
        )
        .child(
            div()
                .id("addon-fullscreen")
                .role(Role::Button)
                .aria_label(fullscreen)
                .tab_index(0)
                .size(px(48.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded_full()
                .hover(|r| r.bg(gpui::rgba(0xffffff16)))
                .focus_visible(|r| r.border_1().border_color(rgb(0xf5f7f8)))
                .child(
                    gpui::svg()
                        .path("icon-fullscreen")
                        .size(px(24.))
                        .text_color(rgb(0xf5f7f8)),
                )
                .on_click(|_, window, _| window.toggle_fullscreen())
                .on_key_down(|event, window, cx| {
                    if super::settings::activate_key(event) {
                        window.toggle_fullscreen();
                        cx.stop_propagation();
                    }
                }),
        );
    let scroll = a.panes.handle("addons-standalone");
    let bar = super::scrollbar::vertical(
        "addons-standalone-scrollbar",
        &scroll,
        super::scrollbar::Tone::themed(a),
    );
    let list = div()
        .id("addons-standalone-scroll")
        .size_full()
        .px(px(16.))
        .pt(px(6.))
        .pb(px(24.))
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(content);
    col().size_full().min_h_0().gap_0().child(header).child(
        div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(bar),
    )
}

pub fn render(v: &mut Player, window: &mut Window, cx: &mut Context<Player>) -> Stateful<Div> {
    v.sync_home_preview(window, cx);
    super::controller::sync(v, window, cx);
    if !window.is_window_active() {
        v.cancel_saved_card_press(cx);
    }
    v.apply_saved_section_focus(window, cx);
    if v.saved_section_menu_open() {
        v.app().preview.clear();
    }
    v.apply_auth_blur(window, cx);
    let player_idle = v.commands.is_none();
    let state = v.desktop.as_mut().unwrap();
    state.input_focus = Some(v.focus.clone());
    if state.input_handles.is_none() {
        state.input_handles = Some(super::focus::Inputs::new(window, cx));
    }
    let a = v.desktop.as_ref().unwrap();
    a.spatial.begin(super::spatial::draw_scope(a), window);
    let width = f32::from(window.viewport_size().width);
    let height = f32::from(window.viewport_size().height);
    let narrow = width < 700.;
    let addon_page = matches!(a.page, Page::Section(Section::Addons));
    let inline_addons = addon_page
        && a.data.is_some()
        && addons_inline(
            width,
            if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                super::shell::reserved(a)
            } else {
                0.
            },
        );
    let standalone_addons = addon_page && !inline_addons;
    let mut root = div()
        .id("nuvio-desktop")
        .size_full()
        .flex()
        .flex_col()
        .bg(rgb(if a.appearance.amoled {
            0
        } else {
            shell::colors(a).background.to_rgb_u32()
        }))
        .text_color(rgb(0xf5f5f5))
        .font_family(crate::assets::ui_font_family())
        .tab_group()
        .tab_stop(false)
        .track_focus(&v.focus)
        .when(matches!(&a.page, Page::LibraryExtras(super::library::Screen::SavedSection(_))), |r| {
            use super::library::saved::SavedInput;
            r.on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| {
                v.move_saved_card_press(e.position, cx);
            }))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(|v, _, _, cx| {
                v.saved_card_up(None, SavedInput::Primary, cx);
            }))
            .on_mouse_up(gpui::MouseButton::Right, cx.listener(|v, _, _, cx| {
                v.saved_card_up(None, SavedInput::Secondary, cx);
            }))
            .on_scroll(cx.listener(|v, _, _, cx| v.cancel_saved_card_press(cx)))
        })
        .on_key_down(cx.listener(|v, event: &gpui::KeyDownEvent, window, cx| {
            if v.addon_removal_key(event, window, cx) {
                return;
            }
            if v.app().home.continue_actions.is_some() {
                if event.keystroke.key == "escape" {
                    v.app().home.continue_actions = None;
                    cx.notify();
                    cx.stop_propagation();
                }
                return;
            }
            if v.detail_trailer_key(event, cx) {
                return;
            }
            if v.resume_launch_escape(event, cx) {
                return;
            }
            if v.saved_section_action_key(event, cx) || v.saved_section_key(None, event, cx) {
                return;
            }
            let size = window.viewport_size();
            if !v.catalog_key(event, size.width.into(), size.height.into(), cx) {
                v.desktop_key(event, window, cx);
            }
        }));
    if let Some(sheet) = super::detail_trailer::sheet(a, width, height, cx) {
        let backdrop = match &a.page {
            Page::Details(m) => super::details::trailer_backdrop(m, a, height),
            _ => div(),
        };
        return root.relative().child(backdrop).child(sheet);
    }
    let person_page = matches!(&a.page, Page::People(p) if p.is_person());
    let mut page = match &a.page {
        Page::Calendar(alerts) => super::calendar::render(*alerts, a, width, height, cx),
        Page::Party => super::party::render(a, cx),
        Page::LibraryExtras(s) => super::library::view(s, a, width, height, cx),
        Page::Starting => super::startup::screen(a, cx),
        Page::Auth => super::auth::render(a, width, height, cx),
        Page::People(page) => super::people::render(page, a, width, window, cx),
        Page::MetadataPreferences => super::people::preferences(a, cx),
        Page::Profiles(s) => super::profile_picker::render(s, a, window, cx),
        Page::EditProfile(d) => super::account_view::profile(d, a, cx),
        Page::ConfirmDelete(i) => super::account_view::confirm_delete(*i, cx),
        Page::ConfirmLogout => super::account_view::confirm_signout(a, cx),
        Page::TrackingConsent(m, checked) => super::account_view::consent(m, *checked, cx),
        Page::Section(s) => {
            let mut p = col().child(heading(s.caption(cx)));
            match s {
                Section::Home => {
                    let is_home = *s == Section::Home;
                    let content_width = (width
                        - if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                            super::shell::reserved(a)
                        } else {
                            0.
                        })
                    .max(1.);
                    let pad = super::home::padding(content_width);
                    if is_home {
                        let hero = super::home::hero(
                            a,
                            content_width,
                            height,
                            window.is_window_active() && window.is_visible(),
                            cx,
                        );
                        p = col()
                            .when(hero.is_none(), |p| p.pt(px(10.)))
                            .gap(px(18.))
                            .when_some(hero, |p, hero| p.child(hero))
                    }

                    if is_home
                        && (!a.home.continue_rows.items.is_empty()
                            || !a.home.continue_rows.upcoming.is_empty())
                    {
                        p = p.child(super::continue_watching::shelf(a, content_width, pad, cx));
                    }
                    let initial = a.home.feed.loading && a.home.shelves.is_empty();
                    if is_home && let Some(empty) = super::home::empty_card(a, pad, cx) {
                        p = p.child(empty);
                    }
                    for shelf in &a.home.shelves {
                        match *shelf {
                            super::home_index::Shelf::Rail(i) => {
                                if let Some(rail) = a.rails.get(i) {
                                    p = p.child(cards(rail, i, a, cx).px(px(pad)));
                                }
                            }
                            super::home_index::Shelf::Collection(i) => {
                                if let Some(collection) = a.home_collections.get(i) {
                                    p = p.child(
                                        super::library::home_collection_row(collection, i, a, cx).px(px(pad)),
                                    );
                                }
                            }
                        }
                    }
                    if a.home.feed.loading {
                        for _ in 0..if initial { 3 } else { 1 } {
                            p = p.child(super::home::skeleton_row(a, content_width, pad, cx));
                        }
                    } else {
                        a.home.skeleton_since.set(None);
                    }
                    p
                }
                Section::Search => {
                    let rail =
                        if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                            super::shell::reserved(a)
                        } else {
                            0.
                        };
                    super::catalog::search_view(a, width - rail - 32., height, cx)
                }
                Section::Library => {
                    let rail =
                        if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                            super::shell::reserved(a)
                        } else {
                            0.
                        };
                    super::library::saved::render(a, width - rail - 32., narrow, cx)
                }
                Section::History => super::library::history::render(a, cx),
                Section::Addons => {
                    let content = super::addons::render_content(a, cx, inline_addons);
                    if inline_addons {
                        content
                    } else {
                        addons_standalone(content, a, cx)
                    }
                }
                Section::Settings => super::settings::root(
                    a,
                    width
                        - if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                            super::shell::reserved(a)
                        } else {
                            0.
                        },
                    cx,
                ),
            }
        }
        Page::Details(m) => super::details::screen(m, a, width, height, cx),
        Page::Streams { meta, video, rows } => {
            super::streams::screen(meta, video, rows, a, width, height, cx)
        }
        Page::Catalog(r) => super::catalog::screen(a, r, width, height, cx),
        Page::Setting(name) if name == "Poster customization" => super::poster_style::customization(a, cx),
        Page::Setting(name) if name == "Hover preview" => super::poster_style::screen(a, cx),
        Page::Setting(name) if name == "App language" => super::language::screen(cx),
        Page::Setting(name) if name == "Appearance" => super::shell::appearance(a, cx),
        Page::Setting(name) if super::settings::handles(name) => {
            let rail = if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar {
                super::shell::reserved(a)
            } else {
                0.
            };
            super::settings::render(name, a, width - rail, cx)
        }
        Page::Setting(name) => {
            let mut p = col().child(heading(super::settings::page_caption(name, cx).to_owned()));
            match name.as_str() {
                "Search history" => {
                    if let Some((_, value)) = a.settings.first() {
                        let enabled = value != "false";
                        p = p.child(button(
                            "recent-toggle",
                            if enabled {
                                "Recent searches: On"
                            } else {
                                "Recent searches: Off"
                            },
                            cx,
                            move |v, cx| v.toggle_recent(!enabled, cx),
                        ))
                    }
                    p = p.child(button("clear-recent", "Clear search history", cx, |v, cx| {
                        v.clear_recent(cx)
                    }))
                }
                "Player" => p = p.child(button("open-local", "Open local video", cx, |v, cx| v.pick(cx))),
                _ => {}
            }
            p
        }
    };
    let full_calendar = matches!(a.page, Page::Calendar(false));
    let full_editor = super::library::editor_full_window(&a.page);
    let downloads_own_header = super::library::downloads_own_header(&a.page) || full_calendar || full_editor;
    let main = a
        .data
        .as_ref()
        .and_then(|_| super::shell::main_tab(&a.page))
        .filter(|_| {
            !full_calendar
                && !full_editor
                && !standalone_addons
                && !super::library::downloads_full_window(&a.page)
        });
    let side =
        main.is_some() && a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::Sidebar;
    let settings = super::settings::is_settings_page(&a.page);
    if settings && !standalone_addons {
        page = super::settings::layout(
            page,
            a,
            width - if side { super::shell::reserved(a) } else { 0. },
            cx,
        );
    }
    let top = main.filter(|_| !side);
    if top.is_some()
        && !(top == Some(Section::Home) && super::home::shows_hero_slot(a))
    {
        root = root.child(div().h(px(super::topbar::CHROME)).flex_none());
    }
    let expanded_saved = matches!(a.page, Page::LibraryExtras(super::library::Screen::SavedSection(_)));
    if a.data.is_some() {
        if !a.back.is_empty()
            && !expanded_saved
            && !person_page
            && !settings
            && !downloads_own_header
            && !matches!(
                a.page,
                Page::Catalog(_)
                    | Page::Details(_)
                    | Page::Streams { .. }
                    | Page::EditProfile(_)
                    | Page::ConfirmLogout
            )
        {
            let title = super::library::page_title(&a.page, cx);
            let pad = super::home::padding(width);
            root = root.child(
                super::shell::page_header(title, a, pad, cx)
                    .when(side, |header| header.ml(px(super::shell::reserved(a)))),
            )
        }
        if !expanded_saved
            && !person_page
            && !settings
            && !downloads_own_header
            && !matches!(
                a.page,
                Page::Section(Section::Home | Section::Search | Section::Addons)
                    | Page::Catalog(_)
                    | Page::Details(_)
                    | Page::Streams { .. }
                    | Page::EditProfile(_)
                    | Page::ConfirmLogout
            )
        {
            page = if super::library::page_title(&a.page, cx).is_some() {
                page.px(px(super::home::padding(width))).pt(px(8.)).pb(px(18.))
            } else {
                page.p(px(if narrow { 16. } else { 32. }))
            };
        }
        if side && !settings {
            page = page.ml(px(super::shell::reserved(a)))
        }
    }
    let loaded_home = matches!(a.page, Page::Section(Section::Home))
        && (super::home::shows_hero_slot(a)
            || !a.rails.is_empty()
            || !a.home.slides.is_empty()
            || !a.home.continue_rows.items.is_empty()
            || !a.home.continue_rows.upcoming.is_empty());
    if a.loading
        && !(matches!(a.page, Page::Streams { .. })
            && (a.stream_fetch == super::streams::status::FetchState::Loading || a.stream_opening.is_some()))
        && !loaded_home
        && !full_calendar
        && !full_editor
        && !person_page
        && !matches!(a.page, Page::Starting | Page::Auth | Page::Catalog(_))
    {
        root = root.child(muted("Loading…").px_4())
    }
    if !matches!(a.page, Page::Auth)
        && !(matches!(a.page, Page::Profiles(_)) && a.selected_profile.is_some())
        && let Some(n) = &a.notice
    {
        root = root.child(div().px_4().py_2().bg(rgb(0x402a34)).child(n.clone()))
    }
    let root = root.when_some(
        matches!(a.page, Page::Section(Section::Home))
            .then(|| super::home::persistent_background(a))
            .flatten(),
        |r, backdrop| r.relative().child(backdrop),
    );
    let scrolls = !settings
        && (!full_calendar || width <= height)
        && !full_editor
        && !expanded_saved
        && !person_page
        && !matches!(a.page, Page::Catalog(_));
    let position = match &a.page {
        Page::Section(Section::Home) => &a.home.scroll,
        Page::Section(Section::Search) => &a.search_scroll,
        Page::Section(Section::Library) => &a.library_scroll,
        Page::Details(_) => &a.series_ui.page_scroll,
        Page::LibraryExtras(super::library::Screen::Folder(folder)) => &folder.scroll,
        _ => &a.page_scroll,
    };
    let locked = matches!(
        a.page,
        Page::Section(Section::Home)
            | Page::Details(_)
            | Page::LibraryExtras(super::library::Screen::Folder(_))
    );
    let scroller = div()
        .id("page-scroll")
        .size_full()
        .when(scrolls, |e| e.overflow_y_scroll().track_scroll(position))
        .when(scrolls && locked, |e| e.restrict_scroll_to_axis())
        .when(settings && side, |e| e.pl(px(super::shell::reserved(a))))
        .when(matches!(a.page, Page::Section(Section::Home)), |e| {
            e.on_scroll(cx.listener(|v, event, _, cx| {
                let home = &mut v.app().home;
                home.shelf_scroll.observe_page_scroll(event);
                home.continue_hold = None;
                cx.notify();
            }))
        })
        .child(page);
    // The streams list and the wide panes carry their own bar.
    let bar = (scrolls && !matches!(a.page, Page::Streams { .. })).then(|| {
        let tone = match &a.page {
            Page::Details(m) => super::details::scrollbar_tone(m, a),
            _ => None,
        };
        let tone = tone.unwrap_or_else(|| super::scrollbar::Tone::themed(a));
        super::scrollbar::vertical("page-scrollbar", position, tone)
    });
    let root = root.child(
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(scroller)
            .children(bar),
    );
    let root = root.when(matches!(a.page, Page::Details(_) | Page::Streams { .. }), |r| {
        r.relative()
            .child(super::details::overlay(matches!(a.page, Page::Details(_)), cx))
    });
    let root = root
        .when_some(main.filter(|_| side), |r, selected| {
            r.relative().child(super::shell::sidebar(a, selected, cx))
        })
        .when_some(top, |r, selected| {
            r.relative().child(super::topbar::render(a, selected, width, cx))
        });
    let root = root.when_some(super::series::menu(a, cx), |r, menu| r.relative().child(menu));
    let root = root.when_some(super::series::season_actions::menu(a, cx), |r, menu| {
        r.relative().child(menu)
    });
    let root = root
        .relative()
        .when_some(super::library::downloads_overlay(a, cx), |r, p| r.child(p));
    let root = root.when_some(super::comments::overlay(a, cx), |r, sheet| {
        r.relative().child(sheet)
    });
    root.relative()
        .when_some(super::poster_preview::overlay(a, width, height, cx), |r, p| {
            r.child(p)
        })
        .when_some(super::addons::removal_dialog(a, cx), |r, modal| r.child(modal))
        .when_some(super::streams::overlay(a, window, cx), |r, modal| r.child(modal))
        .when_some(super::resume_launch::overlay(a, player_idle, width, height, cx), |r, prompt| {
            r.child(prompt)
        })
        .when_some(super::continue_watching::actions(a, window, cx), |r, p| {
            r.child(div().absolute().inset_0().child(p))
        })
        .when_some(super::library::saved::expanded_actions_overlay(a, width, height, cx), |r, sheet| r.child(sheet))
}
