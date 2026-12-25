use gpui::{App, AssetSource, Img, ObjectFit, SharedString, img, prelude::*, px};
use nuvio_core::AppTheme;
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let nav: Option<&'static [u8]> = match path {
            "episode-done-all" => Some(include_bytes!("../assets/series/done-all.svg")),
            "episode-playlist-check" => {
                Some(include_bytes!("../assets/series/playlist-add-check-circle.svg"))
            }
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
            "nav-refresh" => Some(include_bytes!("../assets/nav/refresh.svg")),
            _ => None,
        };
        if let Some(svg) = nav {
            return Ok(Some(Cow::Borrowed(svg)));
        }
        if let Some(key) = path
            .strip_prefix("wordmark/")
            .and_then(|p| p.strip_suffix(".png"))
        {
            return Ok(WORDMARKS
                .iter()
                .find(|m| m.key == key)
                .map(|m| Cow::Borrowed(m.png)));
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

// Share the original Nuvio Desktop PNGs with the Tauri client. Only bundled
// keys can be selected by app_icon.json, including its legacy platform names.
struct Wordmark {
    key: &'static str,
    platform: &'static str,
    png: &'static [u8],
}

macro_rules! wordmark {
    ($key:literal, $platform:literal) => {
        Wordmark {
            key: $key,
            platform: $platform,
            png: include_bytes!(concat!("../../desktop/ui/public/images/wordmark/", $key, ".png")),
        }
    };
}

const WORDMARKS: &[Wordmark] = &[
    wordmark!("original", ""),
    wordmark!("gold", "AppIconGold"),
    wordmark!("arctic_blue", "AppIconArcticBlue"),
    wordmark!("emerald", "AppIconEmerald"),
    wordmark!("rose_gold", "AppIconRoseGold"),
    wordmark!("copper", "AppIconCopper"),
    wordmark!("graphite", "AppIconGraphite"),
];

struct SelectedIcon(&'static str);
impl gpui::Global for SelectedIcon {}

fn selected_icon(bytes: &[u8]) -> Option<&'static str> {
    let saved: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let key = saved["selectedIconKey"].as_str().map(str::trim);
    let platform = saved["selectedIcon"].as_str().map(str::trim);
    WORDMARKS
        .iter()
        .find(|m| Some(m.key) == key)
        .or_else(|| WORDMARKS.iter().find(|m| Some(m.platform) == platform))
        .map(|m| m.key)
}

pub fn load_branding(cx: &mut App) {
    let key = crate::services::app_data_root()
        .ok()
        .and_then(|root| std::fs::read(root.join("app_icon.json")).ok())
        .and_then(|bytes| selected_icon(&bytes))
        .unwrap_or("original");
    cx.set_global(SelectedIcon(key));
}

// AppIconResources.kt gives these five themes priority over the selected app icon.
fn wordmark_key(theme: AppTheme, selected: &'static str) -> &'static str {
    match theme {
        AppTheme::Gold => "gold",
        AppTheme::Jade => "emerald",
        AppTheme::RoseGold => "rose_gold",
        AppTheme::ArcticBlue => "arctic_blue",
        AppTheme::Graphite => "graphite",
        _ => selected,
    }
}

pub fn wordmark(cx: &App, theme: AppTheme, height: f32) -> Img {
    let selected = cx.try_global::<SelectedIcon>().map_or("original", |icon| icon.0);
    let key = wordmark_key(theme, selected);
    img(SharedString::from(format!("wordmark/{key}.png")))
        .w(px((height * 1085. / 344.).round()))
        .h(px(height))
        .flex_none()
        .object_fit(ObjectFit::Contain)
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

pub fn load_fonts(cx: &App) {
    UI_FONT.get_or_init(|| choose_ui_font(&cx.text_system().all_font_names()));
}

pub fn ui_font_family() -> &'static str {
    UI_FONT.get().copied().unwrap_or(".SystemUIFont")
}

#[cfg(test)]
mod font_policy_tests {
    use super::choose_ui_font;

    #[test]
    fn selects_only_the_installed_reference_face_or_the_system_ui_family() {
        assert_eq!(choose_ui_font(&[]), ".SystemUIFont");
        assert_eq!(choose_ui_font(&["JetBrains Mono".into()]), ".SystemUIFont");
        assert_eq!(choose_ui_font(&["JetBrains Sans".into()]), "JetBrains Sans");
    }
}

#[cfg(test)]
mod wordmark_tests {
    use super::*;

    #[test]
    fn brand_themes_override_the_saved_icon_and_preserve_standard_themes() {
        for (theme, expected) in [
            (AppTheme::Gold, "gold"),
            (AppTheme::Jade, "emerald"),
            (AppTheme::ArcticBlue, "arctic_blue"),
            (AppTheme::Graphite, "graphite"),
            (AppTheme::RoseGold, "rose_gold"),
            (AppTheme::Emerald, "copper"),
            (AppTheme::White, "copper"),
            (AppTheme::Custom, "copper"),
        ] {
            assert_eq!(wordmark_key(theme, "copper"), expected);
        }
        assert_eq!(
            selected_icon(br#"{"selectedIconKey":"copper","selectedIcon":"AppIconGold"}"#),
            Some("copper")
        );
        assert_eq!(
            selected_icon(br#"{"selectedIcon":"AppIconRoseGold"}"#),
            Some("rose_gold")
        );
        assert_eq!(selected_icon(br#"{"selectedIconKey":"unknown"}"#), None);
        assert_eq!(selected_icon(b"invalid"), None);
    }

    #[test]
    fn every_bundled_wordmark_decodes_at_the_release_aspect_ratio() {
        for key in [
            "original",
            "gold",
            "emerald",
            "arctic_blue",
            "graphite",
            "rose_gold",
            "copper",
        ] {
            let bytes = Assets.load(&format!("wordmark/{key}.png")).unwrap().unwrap();
            let image = image::load_from_memory(&bytes).unwrap();
            assert_eq!((image.width(), image.height()), (1085, 344), "{key}");
        }
    }
}
