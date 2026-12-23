use gpui::{App, AssetSource, Div, FontWeight, ObjectFit, SharedString, div, img, prelude::*, px, rgb};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let nav: Option<&'static [u8]> = match path {
            "episode-done-all" => Some(include_bytes!("../assets/series/done-all.svg")),
            "episode-playlist-check" => {
                Some(include_bytes!("../assets/series/playlist-add-check-circle.svg"))
            }
            // `TORBOX_CLOUD_LIBRARY_POSTER_DATA_URL`.
            "cloud-torbox" => Some(include_bytes!("../assets/cloud/torbox.svg")),
            "cw-icon-details" => Some(include_bytes!("../assets/continue/details.svg")),
            "cw-icon-manual" => Some(include_bytes!("../assets/continue/manual.svg")),
            "cw-icon-restart" => Some(include_bytes!("../assets/continue/restart.svg")),
            "cw-icon-watched" => Some(include_bytes!("../assets/continue/watched.svg")),
            "cw-icon-remove" => Some(include_bytes!("../assets/continue/remove.svg")),
            "addon-extension" => Some(include_bytes!("../assets/addons/extension.svg")),
            "addon-refresh" => Some(include_bytes!("../assets/addons/refresh.svg")),
            "addon-delete" => Some(include_bytes!("../assets/addons/delete.svg")),
            "addon-arrowBack" => Some(include_bytes!("../assets/addons/arrowBack.svg")),
            "top-home" => Some(include_bytes!("../assets/nav/top-home.svg")),
            "top-person" => Some(include_bytes!("../assets/nav/top-person.svg")),
            "dropdown-chevron" => Some(include_bytes!("../assets/nav/dropdown.svg")),
            "calendar-agenda-icon" => Some(include_bytes!("../assets/calendar/agenda.svg")),
            "calendar-month-icon" => Some(include_bytes!("../assets/calendar/month.svg")),
            "calendar-left" => Some(include_bytes!("../assets/calendar/left.svg")),
            "calendar-right" => Some(include_bytes!("../assets/calendar/right.svg")),
            "collection-fullscreen" => Some(include_bytes!("../assets/collections/fullscreen.svg")),
            "nav-home" => Some(include_bytes!("../assets/nav/home.svg")),
            "nav-close" => Some(include_bytes!("../assets/nav/close.svg")),
            "nav-search" => Some(include_bytes!("../assets/nav/search.svg")),
            "nav-library" => Some(include_bytes!("../assets/nav/library.svg")),
            "poster-saved" => Some(include_bytes!("../assets/settings/poster-saved.svg")),
            "nav-settings" => Some(include_bytes!("../assets/nav/settings.svg")),
            "nav-profile" => Some(include_bytes!("../assets/nav/profile.svg")),
            "settings-person" => Some(include_bytes!("../assets/settings/person.svg")),
            "settings-palette" => Some(include_bytes!("../assets/settings/palette.svg")),
            "settings-play" => Some(include_bytes!("../assets/settings/play.svg")),
            "settings-link" => Some(include_bytes!("../assets/settings/link.svg")),
            "settings-settings" => Some(include_bytes!("../assets/settings/settings.svg")),
            "settings-layout" => Some(include_bytes!("../assets/settings/layout.svg")),
            "settings-discover" => Some(include_bytes!("../assets/settings/discover.svg")),
            "auth-email" => Some(include_bytes!("../assets/auth/email.svg")),
            "auth-lock" => Some(include_bytes!("../assets/auth/lock.svg")),
            "auth-visibility" => Some(include_bytes!("../assets/auth/visibility.svg")),
            "auth-visibility-off" => Some(include_bytes!("../assets/auth/visibility-off.svg")),
            "nav-back" => Some(include_bytes!("../assets/nav/back.svg")),
            "saved-chevron-left" => Some(include_bytes!("../assets/nav/saved-chevron-left.svg")),
            "saved-chevron-right" => Some(include_bytes!("../assets/nav/saved-chevron-right.svg")),
            "settings-back-rtl" => Some(include_bytes!("../assets/settings/back-rtl.svg")),
            "settings-back" => Some(include_bytes!("../assets/settings/back.svg")),
            "hero-source-down" => Some(include_bytes!("../assets/settings/hero-source-down.svg")),
            "hero-source-up" => Some(include_bytes!("../assets/settings/hero-source-up.svg")),
            "stream-copy" => Some(include_bytes!("../assets/streams/copy.svg")),
            "details-more" => Some(include_bytes!("../assets/series/more.svg")),
            "nav-grid-view" => Some(include_bytes!("../assets/nav/grid-view.svg")),
            "nav-file" => Some(include_bytes!("../assets/nav/file.svg")),
            "nav-refresh" => Some(include_bytes!("../assets/nav/refresh.svg")),
            _ => None,
        };
        if let Some(svg) = nav {
            return Ok(Some(Cow::Borrowed(svg)));
        }
        if path == "brand-mark.png" {
            return Ok(Some(Cow::Borrowed(include_bytes!("../assets/brand-mark.png"))));
        }
        if let Some(logo) = path.strip_prefix("tracking/") {
            return Ok(tracking_logo(logo).map(Cow::Borrowed));
        }
        if let Some(logo) = path.strip_prefix("server-") {
            return Ok(server_logo(logo).map(Cow::Borrowed));
        }
        if let Some(logo) = path.strip_prefix("rating-") {
            return Ok(rating_logo(logo).map(Cow::Borrowed));
        }
        // `material:<name>` is the release's own Material icon of that name.
        if let Some(name) = path.strip_prefix("material:") {
            return Ok(material_icon(name).map(|svg| Cow::Owned(svg.into_bytes())));
        }
        // The mirrored HUD is the source of truth for the monochrome SVG paths.
        // Extract just the requested symbol. No HTML or JavaScript is executed.
        let symbols = include_str!("../../desktop/player-ui/controls.html");
        let symbol = symbols
            .split_once(&format!("<symbol id=\"{path}\" "))
            .and_then(|(_, body)| body.split_once("</symbol>"));
        Ok(symbol.map(|(body, _)| {
            Cow::Owned(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" {body}</svg>").into_bytes())
        }))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

// This is a local brand fallback, not the original wide wordmark. Keep the
// existing square app mark separate from readable system-font
// product text. No original font or wordmark artwork is needed.
pub fn brand_lockup(width: f32, height: f32) -> Div {
    let unit = height.min(width / 3.);
    div()
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(unit * 0.14))
        .child(
            img("brand-mark.png")
                .w(px(unit))
                .h(px(unit))
                .flex_none()
                .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .font_family(".SystemUIFont")
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xf5f7f8))
                .text_size(px(unit * 0.72))
                .line_height(px(unit))
                .whitespace_nowrap()
                .child("Nuvio"),
        )
}

// JetBrains Sans is not redistributed by this repository. GPUI resolves the
// reference family through the OS when present, then prefers an already installed
// Inter face, and otherwise leaves the system UI font unchanged.
static UI_FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

fn choose_ui_font(names: &[String]) -> &'static str {
    ["JetBrains Sans", "Inter"]
        .into_iter()
        .find(|candidate| names.iter().any(|name| name.eq_ignore_ascii_case(candidate)))
        .unwrap_or(".SystemUIFont")
}

/// `Icon.svelte`'s drawing of an icon in `icons.ts`, which is generated from the Material sources.
fn material_icon(name: &str) -> Option<String> {
    let icons = include_str!("../../desktop/ui/src/lib/icons.ts");
    let (_, paths) = icons.split_once("export const ICON_PATHS")?;
    let (_, entry) = paths.split_once(&format!("\n  {name}:"))?;
    let path = entry.split('"').nth(1)?;
    let rule = if name == "grid" { "evenodd" } else { "nonzero" };
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path fill=\"white\" fill-rule=\"{rule}\" d=\"{path}\"/></svg>"
    ))
}

/// The brands of the tracking services.
fn tracking_logo(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "trakt.svg" => include_bytes!("../../desktop/ui/public/images/trakt_tv_favicon.svg"),
        "trakt-word.svg" => include_bytes!("../../desktop/ui/public/images/trakt_logo_wordmark.svg"),
        "simkl.svg" => include_bytes!("../../desktop/ui/public/images/simkl_logo_glyph.svg"),
        "simkl-word.svg" => include_bytes!("../../desktop/ui/public/images/simkl_logo_wordmark.svg"),
        "mdblist.svg" => include_bytes!("../../desktop/ui/public/images/mdblist_logo.svg"),
        _ => return None,
    })
}

/// The logos of the media servers.
fn server_logo(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "jellyfin.png" => include_bytes!("../../desktop/ui/public/images/jellyfin_logo.png"),
        "emby.svg" => include_bytes!("../../desktop/ui/public/images/emby_logo.svg"),
        "plex.svg" => include_bytes!("../../desktop/ui/public/images/plex_logo.svg"),
        "silo.svg" => include_bytes!("../../desktop/ui/public/images/silo_logo.svg"),
        _ => return None,
    })
}

/// The logos of the services that rate titles.
fn rating_logo(name: &str) -> Option<&'static [u8]> {
    // The release's own, for four pixels to a dp (`drawable-xxxhdpi`).
    Some(match name {
        "imdb.png" => include_bytes!("../assets/ratings/imdb.png"),
        "tmdb.png" => include_bytes!("../assets/ratings/tmdb.png"),
        "trakt.png" => include_bytes!("../assets/ratings/trakt.png"),
        "letterboxd.png" => include_bytes!("../assets/ratings/letterboxd.png"),
        "metacritic.png" => include_bytes!("../assets/ratings/metacritic.png"),
        "mal.png" => include_bytes!("../assets/ratings/mal.png"),
        "tomatoes-fresh.png" => include_bytes!("../assets/ratings/tomatoes-fresh.png"),
        "tomatoes-certified.png" => include_bytes!("../assets/ratings/tomatoes-certified.png"),
        "tomatoes-rotten.png" => include_bytes!("../assets/ratings/tomatoes-rotten.png"),
        "audience-hot.png" => include_bytes!("../assets/ratings/audience-hot.png"),
        "audience-verified.png" => include_bytes!("../assets/ratings/audience-verified.png"),
        "audience-stale.png" => include_bytes!("../assets/ratings/audience-stale.png"),
        _ => return None,
    })
}

pub fn load_fonts(cx: &App) {
    UI_FONT.get_or_init(|| choose_ui_font(&cx.text_system().all_font_names()));
    UI_FONT_HEIGHT.get_or_init(|| {
        let system = cx.text_system();
        let font = system.resolve_font(&gpui::font(ui_font_family()));
        let size = gpui::px(100.);
        let height = f32::from(system.ascent(font, size)) + f32::from(system.descent(font, size)).abs();
        (height / 100.).clamp(1., 1.6)
    });
}

static UI_FONT_HEIGHT: std::sync::OnceLock<f32> = std::sync::OnceLock::new();

/// From the top to the bottom of a line of the app's font, as a share of its size.
pub fn ui_font_height() -> f32 {
    UI_FONT_HEIGHT.get().copied().unwrap_or(1.33)
}

pub fn ui_font_family() -> &'static str {
    UI_FONT.get().copied().unwrap_or(".SystemUIFont")
}

#[cfg(test)]
mod font_policy_tests {
    use super::{choose_ui_font, material_icon};

    #[test]
    fn a_material_icon_is_found_by_its_whole_name() {
        let check = material_icon("check").unwrap();
        assert!(check.contains(" d=\"M") && !check.contains('\n'));
        assert_ne!(check, material_icon("roundedCheck").unwrap());
        assert!(material_icon("chec").is_none());
    }

    #[test]
    fn selects_only_the_installed_reference_face_or_the_system_ui_family() {
        assert_eq!(choose_ui_font(&[]), ".SystemUIFont");
        assert_eq!(choose_ui_font(&["JetBrains Mono".into()]), ".SystemUIFont");
        assert_eq!(choose_ui_font(&["JetBrains Sans".into()]), "JetBrains Sans");
    }
}
