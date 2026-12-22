//! Home Layout's real desktop settings group, modeled on HomescreenSettingsPage.
use super::{
    view::{col, row},
    *,
};
use crate::{
    locale::resource,
    services::{poster::Edit, settings::HomeSetting},
};
use gpui::{Div, FontWeight, KeyDownEvent, Role, div, px, rgb};
use nuvio_core::{home_catalog::HomeCatalogSettings, meta_screen::MetaScreenBackgroundMode as Mode};

const MODES: [(Mode, &str, &str, &str, &str); 3] = [
    (
        Mode::Normal,
        "settings_meta_background_mode_normal",
        "Normal",
        "settings_meta_background_mode_normal_description",
        "Use the standard app background.",
    ),
    (
        Mode::Cinematic,
        "settings_meta_background_mode_cinematic",
        "Cinematic",
        "settings_meta_background_mode_cinematic_description",
        "Blur the hero art into the background.",
    ),
    (
        Mode::DominantColor,
        "settings_meta_background_mode_dominant",
        "Dominant Color",
        "settings_meta_background_mode_dominant_description",
        "Blend the artwork's dominant color into the background.",
    ),
];

pub(super) fn group(a: &Desktop, settings: &HomeCatalogSettings, wide: bool, cx: &Context<Player>) -> Div {
    let palette = super::shell::colors(a);
    let muted = rgb(nuvio_core::theme::TEXT_MUTED.to_rgb_u32());
    let primary = rgb(nuvio_core::theme::TEXT_PRIMARY.to_rgb_u32());
    let rtl = crate::locale::is_rtl(cx);
    let inset = px(if wide { 19. } else { 15. });
    let divider = || {
        div()
            .bg(rgb(0x252525))
            .h(px(1.))
            .flex_none()
            .when(rtl, |d| d.mr(px(if wide { 77. } else { 65. })))
            .when(!rtl, |d| d.ml(px(if wide { 77. } else { 65. })))
    };
    let switch =
        |id: &'static str, title: &'static str, desc: &'static str, on, change: fn(bool) -> HomeSetting| {
            let control = row()
                .id(id)
                .role(Role::Switch)
                .aria_label(title)
                .aria_description(desc)
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .tab_index(0)
                .cursor_pointer()
                .focus(|r| r.border_1().border_color(rgb(0xf5f5f5)))
                .flex_none()
                .min_h(px(if wide { 80. } else { 76. }))
                .px(inset)
                .py(px(if wide { 16. } else { 14. }))
                .when(rtl, |r| r.flex_row_reverse().text_align(gpui::TextAlign::Right))
                .justify_between()
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(24.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(14.5))
                                .line_height(px(20.))
                                .text_color(muted)
                                .child(desc),
                        ),
                )
                .child(
                    row()
                        .flex_none()
                        .w(px(52.))
                        .h(px(32.))
                        .gap_0()
                        .rounded_full()
                        .px(px(if on { 4. } else { 8. }))
                        .when(on != rtl, |r| r.justify_end())
                        .when(on == rtl, |r| r.justify_start())
                        .bg(rgb(if on {
                            palette.secondary.to_rgb_u32()
                        } else {
                            0x242829
                        }))
                        .child(
                            div()
                                .size(px(if on { 24. } else { 16. }))
                                .rounded_full()
                                .bg(if on {
                                    rgb(palette.on_secondary.to_rgb_u32())
                                } else {
                                    muted
                                }),
                        ),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.home_setting(change(!on), cx)))
                .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
                    if super::settings::activate_key(event) {
                        cx.stop_propagation();
                        v.home_setting(change(!on), cx);
                    }
                }));
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let control = control.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        super::settings::fixture::capture(&title.into(), bounds);
                        super::settings::fixture::capture(&id.into(), bounds);
                    },
                )
                .absolute()
                .inset_0(),
            );
            control
        };
    let mut surface = col()
        .w_full()
        .gap_0()
        .rounded(px(24.))
        .border_1()
        .border_color(rgb(0x252525))
        .overflow_hidden()
        .bg(rgb(palette.background_elevated.to_rgb_u32()))
        .child(switch(
            "home-hero",
            resource(cx, "settings_homescreen_show_hero", "Show Hero Section"),
            resource(
                cx,
                "settings_homescreen_show_hero_description",
                "Display hero carousel at top of home.",
            ),
            settings.hero_enabled,
            HomeSetting::HeroEnabled,
        ));
    if settings.hero_enabled
        && let Some(data) = a.data.as_ref()
    {
        let current = super::home::background_mode(&data.poster.home_background_mode);
        let mut chips = row().flex_wrap().gap_2().when(rtl, |r| r.flex_row_reverse());
        for (i, (mode, key, fallback, _, _)) in MODES.into_iter().enumerate() {
            let caption = resource(cx, key, fallback);
            let selected = mode == current;
            let chip = div()
                .id(("home-background", i))
                .role(Role::Button)
                .aria_label(caption)
                .aria_toggled(if selected {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .cursor_pointer()
                .tab_index(0)
                .flex_none()
                .h(px(34.))
                .px_3()
                .flex()
                .items_center()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if selected { primary } else { muted })
                .rounded(px(8.))
                .border_1()
                .border_color(rgb(if selected { 0xbdbdc0 } else { 0x3a4040 }))
                .when(selected, |c| c.bg(rgb(0x343434)))
                .focus(|c| c.border_color(rgb(0xf5f5f5)))
                .child(caption)
                .on_click(
                    cx.listener(move |v, _, _, cx| v.apply_poster_style(Edit::HomeBackground(mode), cx)),
                )
                .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
                    if super::settings::activate_key(e) {
                        cx.stop_propagation();
                        v.apply_poster_style(Edit::HomeBackground(mode), cx);
                    }
                }));
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let chip = chip.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        super::settings::fixture::capture(&caption.into(), bounds);
                    },
                )
                .absolute()
                .inset_0(),
            );
            chips = chips.child(chip);
        }
        let (_, _, _, desc, fallback) = MODES.into_iter().find(|row| row.0 == current).unwrap_or(MODES[0]);
        surface = surface.child(divider()).child(
            col()
                .px(inset)
                .py(px(if wide { 16. } else { 14. }))
                .gap(px(14.))
                .when(rtl, |r| r.text_align(gpui::TextAlign::Right))
                .child(
                    col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(20.))
                                .text_color(primary)
                                .font_weight(FontWeight::MEDIUM)
                                .child(resource(cx, "settings_meta_background_mode", "Background Mode")),
                        )
                        .child(
                            div()
                                .text_size(px(14.5))
                                .line_height(px(20.))
                                .text_color(muted)
                                .child(resource(
                                    cx,
                                    "settings_homescreen_background_mode_description",
                                    "Choose how the hero artwork blends into the Home background.",
                                )),
                        ),
                )
                .child(chips)
                .child(
                    div()
                        .text_size(px(13.5))
                        .line_height(px(20.))
                        .text_color(muted)
                        .child(resource(cx, desc, fallback)),
                ),
        );
    }
    surface = surface
        .child(divider())
        .child(switch(
            "home-type",
            resource(cx, "layout_catalog_type", "Show Catalog Type"),
            resource(
                cx,
                "layout_catalog_type_sub",
                "Show type suffix next to catalog name (Movie/Series).",
            ),
            settings.show_catalog_type,
            HomeSetting::ShowCatalogType,
        ))
        .child(divider())
        .child(switch(
            "home-released",
            resource(cx, "layout_hide_unreleased", "Hide Unreleased Content"),
            resource(
                cx,
                "layout_hide_unreleased_sub",
                "Hide movies and shows that haven't been released yet.",
            ),
            settings.hide_unreleased_content,
            HomeSetting::HideUnreleased,
        ));
    col()
        .gap(px(if wide { 12. } else { 10. }))
        .w_full()
        .child(
            div()
                .px(px(24.))
                .text_size(px(14.))
                .line_height(px(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(muted)
                .when(rtl, |r| r.text_align(gpui::TextAlign::Right))
                .child(resource(cx, "settings_homescreen_section_hero", "Home Layout").to_uppercase()),
        )
        .child(surface)
}
