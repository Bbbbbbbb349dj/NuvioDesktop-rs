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
    // `--nuvio-overlay-hover` over the card color.
    plain_button(id, label, cx, action).hover(|s| s.bg(rgb(0x313131)))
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
        .focus_visible(|s| s.border_2().border_color(rgb(0xf5f7f8)))
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| action(v, cx)))
        .child(label)
}
pub(super) use super::text_field::input;
pub(super) fn home_shelf(
    id: impl Into<ElementId>,
    key: super::home_scroll::ShelfKey,
    contents: Div,
    pad: f32,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let surface = shell::colors(a).background_card.to_rgb_u32();
    a.home.shelf_scroll.shelf(
        id,
        key,
        contents,
        &a.home.scroll,
        pad,
        surface,
        cx.listener(|v, _, _, cx| {
            v.app().hold = None;
            cx.notify();
        }),
    )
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
    super::toast::sync(v, cx);
    if v.app().zoom.is_none()
        && let Some(focus) = v.app().focus_return.take()
    {
        focus.focus(window, cx);
    }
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
            if v.switcher_key(event, cx) {
                cx.stop_propagation();
                return;
            }
            if v.app().zoom.is_some() {
                if event.keystroke.key == "escape" {
                    v.close_zoom_menu(cx);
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
            if !v.catalog_key(event, size.width.into(), cx) {
                v.desktop_key(event, window, cx);
            }
        }));
    if let Some(sheet) = super::detail_trailer::sheet(a, width, height, cx) {
        let backdrop = match &a.page {
            Page::Details(m) => super::details::backdrop(m, a, (width, height), window, cx),
            _ => div(),
        };
        return root.relative().child(backdrop).child(sheet);
    }
    let person_page = matches!(a.page, Page::People(_));
    let mut page = match &a.page {
        Page::Calendar(alerts) => super::calendar::render(*alerts, a, width, height, cx),
        Page::Party => super::party::render(a, cx),
        Page::LibraryExtras(s) => super::library::view(s, a, width, height, cx),
        Page::Starting => super::startup::screen(a, cx),
        Page::Auth => super::auth::render(a, width, height, cx),
        Page::People(page) => super::people::render(page, a, (width, height), window, cx),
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
                            (width - content_width).max(0.),
                            height,
                            window,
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
                                    let title = super::home::row_title(rail, &a.home.settings, cx);
                                    let room = super::poster_shelf::Room {
                                        width: content_width,
                                        pad,
                                        scrolls: &a.home.shelf_scroll,
                                        page: &a.home.scroll,
                                    };
                                    p = p.child(super::poster_shelf::rail(rail, i, title, room, a, cx));
                                }
                            }
                            super::home_index::Shelf::Collection(i) => {
                                if let Some(collection) = a.home_collections.get(i) {
                                    p = p.child(super::library::home_collection_row(
                                        collection, i, pad, a, cx,
                                    ));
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
                    super::catalog::search_view(a, width - rail, window, cx)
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
        Page::Details(m) => super::details::screen(m, a, width, window, cx),
        Page::Opening(opening) => super::details::open::screen(opening, a, height, cx),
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
                    | Page::Opening(_)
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
                    | Page::Opening(_)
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
    let root = root.when_some(
        matches!(a.page, Page::Section(Section::Home))
            .then(|| super::home::persistent_background(a))
            .flatten(),
        |r, backdrop| r.relative().child(backdrop),
    );
    let root = match &a.page {
        Page::Details(m) => {
            root.relative()
                .child(super::details::backdrop(m, a, (width, height), window, cx))
        }
        _ => root,
    };
    let scrolls = !settings
        && (!full_calendar || width <= height)
        && !full_editor
        && !expanded_saved
        && !person_page
        && !matches!(a.page, Page::Catalog(_) | Page::Section(Section::Search));
    let position = match &a.page {
        Page::Section(Section::Home) => &a.home.scroll,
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
    let drags = matches!(
        a.page,
        Page::Section(Section::Home | Section::Library)
            | Page::Details(_)
            | Page::LibraryExtras(super::library::Screen::Folder(_))
    );
    let player = cx.weak_entity();
    let stretch = match &a.page {
        Page::Section(Section::Home) if super::home::shows_hero_slot(a) => Some(&a.home.stretch),
        Page::Details(_) => Some(&a.details_ui.stretch),
        _ => None,
    };
    let stretch = stretch.cloned();
    let wheel = stretch.as_ref().map(|stretch| stretch.area(position));
    let drag = (scrolls && drags).then(|| {
        a.page_mover
            .area_under(position, gpui::Axis::Vertical, stretch, move |_, cx| {
                let _ = player.update(cx, |v, cx| {
                    v.app().hold = None;
                    v.app().preview.clear();
                    cx.notify();
                });
            })
    });
    let root = root.child(
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .children(drag)
            .children(wheel)
            .child(scroller)
            .children(bar),
    );
    let back = match &a.page {
        Page::Details(_) | Page::Opening(_) => Some(super::home::padding(width)),
        Page::Streams { .. } => Some(28.),
        _ => None,
    };
    let root = root.children(back.map(|pad| super::details::overlay(pad, cx)));
    let root = root
        .when_some(main.filter(|_| side), |r, selected| {
            r.relative().child(super::shell::sidebar(a, selected, height, cx))
        })
        .when_some(top, |r, selected| {
            r.relative().child(super::topbar::render(a, selected, width, cx))
        });
    let root = root.when_some(super::series::season_actions::menu(a, cx), |r, menu| {
        r.relative().child(menu)
    });
    let root = root
        .relative()
        .when_some(super::library::downloads_overlay(a, cx), |r, p| r.child(p));
    let root = root.when_some(super::comments::overlay(a, height, cx), |r, sheet| {
        r.relative().child(sheet)
    });
    let root = root.children(super::shuffle::overlay(a, height, window, cx));
    root.relative()
        .when_some(super::poster_preview::overlay(a, width, height, cx), |r, p| {
            r.child(p)
        })
        .when_some(super::addons::removal_dialog(a, cx), |r, modal| r.child(modal))
        .when_some(super::streams::overlay(a, window, cx), |r, modal| r.child(modal))
        .children(super::settings::trackers::overlay(a, window, cx))
        .children(super::rating_sheet::overlay(a, cx))
        .children(super::library_lists::overlay(a, window, cx))
        .when_some(super::resume_launch::overlay(a, player_idle, width, height, cx), |r, prompt| {
            r.child(prompt)
        })
        .children(super::zoom_menu::overlay(a, window, cx))
        .when_some(super::library::saved::expanded_actions_overlay(a, width, height, cx), |r, sheet| r.child(sheet))
        .children(super::profile_switcher::popup(a, width, height, cx))
        .children(super::toast::busy(a))
        .children(super::toast::overlay(a))
}
