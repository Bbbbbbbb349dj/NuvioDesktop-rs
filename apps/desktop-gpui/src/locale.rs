//! Native labels are keyed by the same resources as the shipping desktop. Request-specific
//! provider names, titles, queries and credentials are never passed to a translation lookup.
use gpui::{App, AppContext, Global};
use std::path::PathBuf;
include!(concat!(env!("OUT_DIR"), "/locale.rs"));
#[path = "locale_codes.rs"]
mod codes;
pub(crate) use codes::OPTIONS;
#[derive(Clone)]
pub(crate) struct Locale {
    path: PathBuf,
    device: String,
    pub(crate) selected: &'static str,
    effective: &'static str,
}
impl Global for Locale {}
fn option(code: &str) -> Option<&'static str> {
    OPTIONS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(code))
        .map(|(k, _)| *k)
}
fn effective(device: &str) -> &'static str {
    let normalized = device.replace('_', "-").to_ascii_lowercase();
    let mut parts = normalized.split('-');
    match parts.next().unwrap_or("") {
        "zh" if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) => "zh-Hant",
        "pt" if parts.any(|p| p == "br") => "pt-BR",
        lang => option(lang).filter(|k| *k != "device").unwrap_or("en"),
    }
}
fn lookup(code: &str, key: &str) -> Option<&'static str> {
    MESSAGES
        .binary_search_by(|(c, k, _)| (*c, *k).cmp(&(code, key)))
        .ok()
        .map(|i| MESSAGES[i].2)
}
impl Locale {
    pub(crate) fn load(path: PathBuf, device: String) -> Self {
        let selected = nuvio_storage::app_language::load(&path)
            .as_deref()
            .and_then(option)
            .unwrap_or("device");
        Self {
            path,
            selected,
            effective: if selected == "device" {
                effective(&device)
            } else {
                selected
            },
            device,
        }
    }
    pub(crate) fn save(&self, which: &str) -> Result<Self, String> {
        let selected = option(which).ok_or("Unsupported app language.")?;
        nuvio_storage::app_language::save(&self.path, selected)
            .map_err(|_| "Could not save your app language.".to_string())?;
        let mut next = self.clone();
        next.selected = selected;
        next.effective = if selected == "device" {
            effective(&self.device)
        } else {
            selected
        };
        Ok(next)
    }
    fn text(&self, key: &str) -> Option<&'static str> {
        lookup(self.effective, key)
            .or_else(|| match self.effective {
                "pt-BR" => lookup("pt", key),
                "zh-Hant" => lookup("zh", key),
                _ => None,
            })
            .or_else(|| lookup("en", key))
    }
}
/// The shipped AppLanguage direction set. Device mode uses the already resolved
/// supported locale; unsupported device languages retain the English LTR fallback.
fn is_rtl_language(code: &str) -> bool {
    matches!(code, "ar" | "he" | "ur")
}

pub(crate) fn is_rtl(cx: &App) -> bool {
    cx.try_global::<Locale>()
        .is_some_and(|locale| is_rtl_language(locale.effective))
}

/// The language the interface is shown in.
pub(crate) fn code(cx: &App) -> &'static str {
    cx.try_global::<Locale>().map_or("en", |locale| locale.effective)
}

pub(crate) fn tr(cx: &App, key: &str, fallback: &'static str) -> &'static str {
    cx.try_global::<Locale>()
        .and_then(|l| l.text(key))
        .unwrap_or(fallback)
}
/// Release resource, also available before the profile's locale has loaded.
pub(crate) fn resource(cx: &App, key: &str, fallback: &'static str) -> &'static str {
    cx.try_global::<Locale>()
        .and_then(|l| l.text(key))
        .or_else(|| lookup("en", key))
        .unwrap_or(fallback)
}
pub(crate) fn initialize(cx: &mut App) {
    let loading = cx.background_spawn(async {
        crate::services::app_data_root().ok().map(|r| {
            Locale::load(
                r.join(nuvio_storage::app_language::FILE_NAME),
                sys_locale::get_locale().unwrap_or_else(|| "en".into()),
            )
        })
    });
    cx.spawn(async move |cx| {
        if let Some(language) = loading.await {
            cx.update(|cx| {
                if cx.try_global::<Locale>().is_none() {
                    cx.set_global(language);
                    cx.refresh_windows();
                }
            });
        }
    })
    .detach();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_rtl_languages_and_device_do_not_guess_unsupported_direction() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(nuvio_storage::app_language::FILE_NAME);
        for code in ["ar", "he", "ur"] {
            let device = Locale::load(path.clone(), format!("{code}-test"));
            assert!(is_rtl_language(device.effective));
            assert_ne!(
                device.text("compose_nav_search"),
                lookup("en", "compose_nav_search")
            );
        }
        let base = Locale::load(path.clone(), "en-US".into());
        base.save("ar").unwrap();
        assert!(is_rtl_language(
            Locale::load(path.clone(), "en-US".into()).effective
        ));
        base.save("device").unwrap();
        assert!(!is_rtl_language(Locale::load(path, "fa-IR".into()).effective));
    }

    #[test]
    fn release_dictionaries_and_device_fallback_are_real() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(nuvio_storage::app_language::FILE_NAME);
        let s = Locale::load(p.clone(), "zh_TW".into());
        assert_eq!(s.effective, "zh-Hant");
        assert_eq!(s.selected, "device");
        let s = s.save("nl").unwrap();
        assert_eq!(s.text("compose_nav_search"), Some("Zoeken"));
        assert_eq!(Locale::load(p, "de-DE".into()).selected, "nl");
        assert_eq!(s.save("device").unwrap().effective, "zh-Hant");
        assert!(s.save("xx").is_err());
        assert_eq!(effective("pt-BR"), "pt-BR");
        assert_eq!(effective("fr-FR"), "fr");
        assert_eq!(effective("x-fake"), "en");
        assert!(OPTIONS.len() >= 30 && lookup("en", "lang_dutch").is_some());
    }
}
