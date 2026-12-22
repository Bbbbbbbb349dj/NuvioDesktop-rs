use super::{
    view::{button, col, heading, muted, row},
    *,
};
use gpui::Div;
use services::poster::Edit;
impl Player {
    pub(super) fn apply_poster_style(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(async move { d.edit_poster(edit) }, cx, |v, style, _| {
            let a = v.app();
            if !style.hover_preview_enabled {
                a.preview.clear()
            }
            if let Some(d) = &mut a.data {
                d.poster = style;
            }
        })
    }
}
pub(super) fn screen(a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(d) = a.data.as_ref() else { return col() };
    let style = &d.poster;
    let title = crate::locale::tr(cx, "compose_settings_page_hover_preview", "Hover preview");
    let c = col().child(heading(title));
    let mut section = col().child(muted("Preview"));
    let hover = style.hover_preview_enabled;
    section = section.child(button(
        "preview-enabled",
        format!(
            "{}: {}",
            crate::locale::tr(cx, "settings_hover_preview_enabled", "Poster previews"),
            if hover { "On" } else { "Off" }
        ),
        cx,
        move |v, cx| v.apply_poster_style(Edit::Hover(!hover), cx),
    ));
    if hover {
        section = section.child(muted(crate::locale::tr(
            cx,
            "settings_hover_preview_delay",
            "Open delay",
        )));
        let mut options = row().flex_wrap();
        for (i, ms) in (500..=5000).step_by(500).enumerate() {
            options = options.child(button(
                ("preview-delay", i),
                format!(
                    "{}{} s",
                    if ms == style.hover_preview_open_delay_millis {
                        "✓ "
                    } else {
                        ""
                    },
                    ms as f32 / 1000.
                ),
                cx,
                move |v, cx| v.apply_poster_style(Edit::Delay(ms), cx),
            ));
        }
        section = section.child(options);
    }
    c.child(section)
}
const WIDTHS: [(i32, &str, &str); 6] = [
    (104, "settings_poster_width_compact", "Compact"),
    (112, "settings_poster_width_dense", "Dense"),
    (120, "settings_poster_width_standard", "Standard"),
    (126, "settings_poster_width_balanced", "Balanced"),
    (134, "settings_poster_width_comfort", "Comfort"),
    (140, "settings_poster_width_large", "Large"),
];
pub(super) fn customization(a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(d) = a.data.as_ref() else { return col() };
    let style = &d.poster;
    let labels = !style.hide_labels_enabled;
    let tr = |key, fallback| crate::locale::tr(cx, key, fallback);
    let mut c = col().child(heading(tr(
        "compose_settings_page_poster_customization",
        "Poster customization",
    )));
    let chosen = WIDTHS
        .iter()
        .find(|(w, _, _)| *w == style.width_dp)
        .map(|(_, k, f)| tr(k, f))
        .unwrap_or("Custom");
    c = c.child(button(
        "poster-width",
        format!("{}: {chosen}", tr("settings_poster_card_width", "Poster width")),
        cx,
        |v, cx| {
            let a = v.app();
            a.poster_width_options = !a.poster_width_options;
            cx.notify();
        },
    ));
    if a.poster_width_options {
        let mut options = col();
        for (dp, key, fallback) in WIDTHS {
            options = options.child(button(
                ("poster-width-value", dp as usize),
                tr(key, fallback),
                cx,
                move |v, cx| {
                    v.app().poster_width_options = false;
                    v.apply_poster_style(Edit::Width(dp), cx);
                },
            ));
        }
        c = c.child(options);
    }
    let landscape = style.catalog_landscape_mode_enabled;
    c = c.child(button(
        "poster-landscape",
        format!(
            "{}: {}",
            tr("settings_poster_landscape_mode", "Landscape mode"),
            if landscape { "On" } else { "Off" }
        ),
        cx,
        move |v, cx| v.apply_poster_style(Edit::Landscape(!landscape), cx),
    ));
    let mut cards = col()
        .child(button(
            "poster-labels",
            if labels { "Titles: Shown" } else { "Titles: Hidden" },
            cx,
            move |v, cx| v.apply_poster_style(Edit::Labels(!labels), cx),
        ))
        .child(muted("Corner radius"));
    let mut radii = row().flex_wrap();
    for (i, r) in [0, 4, 8, 12, 16, 20, 24, 28, 32].into_iter().enumerate() {
        radii = radii.child(button(
            ("poster-radius", i),
            format!("{}{r} dp", if r == style.corner_radius_dp { "✓ " } else { "" }),
            cx,
            move |v, cx| v.apply_poster_style(Edit::Radius(r), cx),
        ));
    }
    for (id, key, fallback, enabled, change) in [
        (
            "poster-landscape-logo",
            "settings_poster_always_show_landscape_clearlogo",
            "Always show clearlogo on landscape cards",
            style.always_show_landscape_clearlogo,
            Edit::LandscapeLogo as fn(bool) -> Edit,
        ),
        (
            "poster-library-badge",
            "settings_poster_show_library_badge",
            "Show library badge",
            style.show_library_badge,
            Edit::LibraryBadge as fn(bool) -> Edit,
        ),
    ] {
        let control = super::settings::settings_row(
            id,
            tr(key, fallback),
            "",
            tr(
                if enabled {
                    "compose_action_on"
                } else {
                    "compose_action_off"
                },
                if enabled { "On" } else { "Off" },
            ),
            cx,
            move |v, cx| v.apply_poster_style(change(!enabled), cx),
        )
        .role(gpui::Role::Switch)
        .aria_toggled(if enabled {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let control = control.relative().child(fixture::marker(id.to_owned()));
        cards = cards.child(control);
    }
    cards = cards.child(radii);
    c.child(cards)
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
#[path = "poster_badge_fixture.rs"]
pub(super) mod fixture;
