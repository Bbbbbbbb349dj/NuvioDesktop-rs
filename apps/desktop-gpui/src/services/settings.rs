//! Typed controls over the shipping profile keys. Only keys presented by a native
//! control may be written here; desktop preferences owned by another feature stay untouched.
use super::{Catalog, Data, Result, err};
use nuvio_core::{
    DecoderPriority,
    home_catalog::HomeCatalogSettings,
};
use nuvio_player::{
    languages::{self, audio_option, subtitle_option},
    next_episode::{NextEpisodeThresholdMode, UpNextSettings},
    skip_intro::{AutoSkipSegmentType, SkipSegmentsSettings},
};
use nuvio_storage::profile_setting_key;

pub(crate) const HOLD_SPEED_OPTIONS: [f32; 6] = [1.25, 1.5, 1.75, 2., 2.5, 3.];

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlaybackInterface {
    pub loading_overlay: bool,
    pub loading_status: bool,
    pub pause_overlay: bool,
    pub chapter_title: bool,
    pub hold_speed_enabled: bool,
    pub hold_speed: f32,
}
impl Default for PlaybackInterface {
    fn default() -> Self {
        let defaults = nuvio_core::player_settings::PlayerSettings::default();
        Self {
            loading_overlay: defaults.show_loading_overlay,
            loading_status: defaults.show_player_loading_status,
            pause_overlay: defaults.pause_overlay_enabled,
            chapter_title: defaults.chapter_title_enabled,
            hold_speed_enabled: defaults.hold_to_speed_enabled,
            hold_speed: defaults.hold_to_speed_value,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlaybackPreferences {
    pub(crate) interface: PlaybackInterface,
    pub decoder_priority: DecoderPriority,
    pub resize_mode: nuvio_core::ResizeMode,
    pub primary_audio: String,
    pub secondary_audio: Option<String>,
    pub primary_subtitle: String,
    pub secondary_subtitle: Option<String>,
    pub skip_intro: bool,
    pub(crate) introdb: bool,
    pub chapters: bool,
    pub threshold: UpNextSettings,
    /// `streamAutoPlayTimeoutSeconds`.
    pub search_seconds: i32,
    pub plain_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState,
    pub ass_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState,
    pub subtitle_strip_sdh: bool,
    pub subtitle_use_forced: bool,
    pub subtitle_show_preferred: bool,
}
pub(crate) fn device_caption_languages() -> Vec<String> {
    sys_locale::get_locales()
        .take(16)
        .filter_map(|s| languages::normalize_language_code(&s))
        .filter(|s| s != "c" && s != "posix")
        .collect()
}
impl PlaybackPreferences {
    pub(crate) fn caption_filter_targets(&self) -> Vec<String> {
        languages::preferred_subtitle_targets(
            &self.primary_subtitle,
            self.secondary_subtitle.as_deref(),
            &device_caption_languages(),
        )
    }
}
pub use nuvio_core::badges::StreamBadgePlacement;

#[derive(Clone, Copy)]
pub struct StreamAppearance {
    pub sizes: bool,
    pub logos: bool,
    pub placement: StreamBadgePlacement,
}

impl Default for StreamAppearance {
    fn default() -> Self {
        let defaults = nuvio_core::badges::StreamBadgeSettings::default();
        Self {
            sizes: defaults.show_file_size_badges,
            logos: defaults.show_addon_logo,
            placement: defaults.badge_placement,
        }
    }
}

#[derive(Clone, Copy)]
pub enum StreamAppearanceChange {
    Sizes(bool),
    Logos(bool),
    Placement(StreamBadgePlacement),
    Reset,
}

const STREAM_SIZES: &str = "show_file_size_badges";
const STREAM_LOGOS: &str = "show_addon_logo";
const STREAM_PLACEMENT: &str = "stream_badge_placement";

impl Data {
    /// The imported badge packs (`stream_badge_rules`), or the ones kept under the key debrid
    /// results used before.
    pub(super) fn stream_badge_rules(&self) -> nuvio_core::badges::StreamBadgeRules {
        ["stream_badge_rules", "debrid_stream_badge_rules"]
            .into_iter()
            .find_map(|key| {
                let raw = self.preference(key).ok().flatten()?;
                nuvio_core::badges::parse_stream_badge_rules(&raw)
            })
            .unwrap_or_default()
    }

    pub fn stream_appearance(&self) -> Result<StreamAppearance> {
        let defaults = StreamAppearance::default();
        let flag = |key, fallback| -> Result<_> {
            Ok(self
                .preference(key)?
                .map_or(fallback, |v| v.trim().eq_ignore_ascii_case("true")))
        };
        Ok(StreamAppearance {
            sizes: flag(STREAM_SIZES, defaults.sizes)?,
            logos: flag(STREAM_LOGOS, defaults.logos)?,
            placement: StreamBadgePlacement::parse_storage(self.preference(STREAM_PLACEMENT)?.as_deref()),
        })
    }

    pub fn set_stream_appearance(&self, change: StreamAppearanceChange) -> Result<StreamAppearance> {
        match change {
            StreamAppearanceChange::Sizes(value) => {
                self.put_preference(STREAM_SIZES, Some(if value { "true" } else { "false" }))?
            }
            StreamAppearanceChange::Logos(value) => {
                self.put_preference(STREAM_LOGOS, Some(if value { "true" } else { "false" }))?
            }
            StreamAppearanceChange::Placement(value) => {
                self.put_preference(STREAM_PLACEMENT, Some(value.storage_value()))?
            }
            StreamAppearanceChange::Reset => {
                for key in [STREAM_SIZES, STREAM_LOGOS, STREAM_PLACEMENT] {
                    self.put_preference(key, None)?;
                }
            }
        }
        self.stream_appearance()
    }
}

pub(crate) const LOADING_OVERLAY: &str = "show_loading_overlay";
pub(crate) const LOADING_STATUS: &str = "show_player_loading_status";
pub(crate) const PAUSE_OVERLAY: &str = "pause_overlay_enabled";
pub(crate) const CHAPTER_TITLE: &str = "chapter_title_enabled";
pub(crate) const HOLD_ENABLED: &str = "hold_to_speed_enabled";
pub(crate) const HOLD_VALUE: &str = "hold_to_speed_value";

pub(crate) const AUDIO: &str = "preferred_audio_language";
pub(crate) const AUDIO_SECONDARY: &str = "secondary_preferred_audio_language";
pub(crate) const SUBTITLE_STRIP_SDH: &str = "subtitle_strip_sdh";
pub(crate) const SUBTITLE_USE_FORCED: &str = "subtitle_use_forced_subtitles";
pub(crate) const SUBTITLE_SHOW_PREFERRED: &str = "subtitle_show_only_preferred_languages";
pub(crate) const SUBTITLE: &str = "preferred_subtitle_language";
pub(crate) const SUBTITLE_SECONDARY: &str = "secondary_preferred_subtitle_language";
pub(crate) const INTRODB_LOOKUP: &str = "gpui_introdb_public_lookup";
pub(crate) const SKIP_INTRO: &str = "skip_intro_enabled";
pub(crate) const AUTO_SKIP: &str = "auto_skip_segment_types";
/// The switch there was before each kind of segment got its own.
pub(crate) const AUTO_SKIP_CREDITS: &str = "auto_skip_movie_credits";
pub(crate) const DECODER: &str = "decoder_priority";
pub(crate) const CHAPTERS: &str = "android_exo_chapters_enabled";
pub(crate) const STILL_WATCHING: &str = "still_watching_enabled";
pub(crate) const STILL_WATCHING_THRESHOLD: &str = "still_watching_episode_threshold";
pub(crate) const UP_NEXT_AUTO: &str = "stream_auto_play_next_episode_enabled";
pub(crate) const UP_NEXT_FALLBACK: &str = "stream_auto_play_next_episode_fallback_enabled";
pub(crate) const UP_NEXT_PRELOAD: &str = "preload_next_episode_sources";
pub(crate) const UP_NEXT_MODE: &str = "next_episode_threshold_mode";
pub(crate) const UP_NEXT_PERCENT: &str = "next_episode_threshold_percent_v2";
pub(crate) const UP_NEXT_MINUTES: &str = "next_episode_threshold_minutes_before_end_v2";
pub(crate) const HOME_CATALOG: &str = "home_catalog_settings";

fn language(word: &str, options: &[&str]) -> Option<String> {
    let v = word.trim().to_ascii_lowercase();
    if options.contains(&v.as_str()) {
        Some(v)
    } else {
        languages::normalize_language_code(&v)
    }
}
/// `normalizeLanguageCode` of a saved choice; the choices that are not a language stay as they are.
pub(crate) fn audio_language(code: &str) -> Option<String> {
    language(code, AUDIO_OPTIONS)
}
pub(crate) fn subtitle_language(code: &str) -> Option<String> {
    language(code, SUBTITLE_OPTIONS)
}
/// `autoSkipSegmentTypes`: what is skipped without asking.
pub(crate) fn auto_skipped(read: impl Fn(&str) -> Option<String>) -> Vec<AutoSkipSegmentType> {
    match read(AUTO_SKIP) {
        Some(saved) => SkipSegmentsSettings::decode_auto_skip_csv(Some(&saved)),
        None if read(AUTO_SKIP_CREDITS).is_some_and(|on| on.trim() == "true") => {
            vec![AutoSkipSegmentType::MovieCredits]
        }
        None => Vec::new(),
    }
}
/// The "Up next" choices, within their limits.
pub(crate) fn up_next(read: impl Fn(&str) -> Option<String>) -> UpNextSettings {
    let defaults = UpNextSettings::default();
    let flag = |key, unset| read(key).and_then(|v| v.trim().parse().ok()).unwrap_or(unset);
    UpNextSettings {
        auto_play_next_episode_enabled: flag(UP_NEXT_AUTO, defaults.auto_play_next_episode_enabled),
        auto_play_next_episode_fallback_enabled: flag(
            UP_NEXT_FALLBACK,
            defaults.auto_play_next_episode_fallback_enabled,
        ),
        threshold_mode: read(UP_NEXT_MODE)
            .as_deref()
            .map(NextEpisodeThresholdMode::parse)
            .unwrap_or_default(),
        threshold_percent: number(read(UP_NEXT_PERCENT), defaults.threshold_percent),
        threshold_minutes_before_end: number(read(UP_NEXT_MINUTES), defaults.threshold_minutes_before_end),
        still_watching_enabled: flag(STILL_WATCHING, defaults.still_watching_enabled),
        still_watching_episode_threshold: read(STILL_WATCHING_THRESHOLD)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(defaults.still_watching_episode_threshold),
        preload_next_episode_sources: flag(UP_NEXT_PRELOAD, defaults.preload_next_episode_sources),
    }
    .clamped()
}
const AUDIO_OPTIONS: &[&str] = &[
    audio_option::DEFAULT,
    audio_option::DEVICE,
    audio_option::ORIGINAL,
];
const SUBTITLE_OPTIONS: &[&str] = &[
    subtitle_option::NONE,
    subtitle_option::DEVICE,
    subtitle_option::FORCED,
];
fn number(input: Option<String>, default: f32) -> f32 {
    input
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}
#[derive(Clone)]
pub enum HomeSetting {
    HeroEnabled(bool),
    HeroSource(String, bool),
    ShowCatalogType(bool),
    HideUnreleased(bool),
}

pub fn catalog_key(c: &Catalog) -> String {
    format!("{}:{}:{}", c.manifest.id, c.entry.kind, c.entry.id)
}

pub fn order_catalogs(settings: &HomeCatalogSettings, catalogs: &mut [Catalog]) {
    if !settings.follow_addons_order {
        let places: std::collections::HashMap<&str, i32> =
            settings.items.iter().map(|p| (p.key.as_str(), p.order)).collect();
        catalogs.sort_by_cached_key(|c| places.get(catalog_key(c).as_str()).copied().unwrap_or(i32::MAX));
    }
}

/// Scoped appearance as used by the shipping desktop client. An unverified GPUI session only
/// receives shared standard palettes and the permitted solid custom palette.
#[derive(Clone, Debug)]
pub struct ThemeProfile {
    pub palette: nuvio_core::theme::ThemePalette,
    pub selected: nuvio_core::theme::AppTheme,
    pub options: Vec<nuvio_core::theme::AppTheme>,
    custom: nuvio_core::theme::CustomThemeColors,
}
impl ThemeProfile {
    pub fn load(db: &nuvio_storage::Database, profile: i32) -> Result<Self> {
        use nuvio_core::theme::{AppTheme, CustomThemeColors, palette_for};
        use nuvio_sync::membership::{
            MemberAccess, available_app_themes, resolve_app_theme, resolve_custom_theme_colors,
        };
        let get = |key| db.get_setting(&profile_setting_key(key, profile)).map_err(err);
        let selected = get("theme.key")?.as_deref().and_then(AppTheme::from_key);
        let custom = CustomThemeColors::decode(get("theme.custom")?.as_deref());
        // Do not trust a cached palette or saved identity as proof of supporter entitlements.
        let access = MemberAccess::none();
        let selected = resolve_app_theme(selected, &access);
        let palette = palette_for(selected, &resolve_custom_theme_colors(custom, access.tier));
        Ok(Self {
            selected,
            palette,
            options: available_app_themes(&access),
            custom,
        })
    }
    pub fn custom_color(&self) -> u32 {
        self.custom.second
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostics {
    pub library: usize,
    pub addons: usize,
    pub artwork_bytes: u64,
    pub artwork_entries: usize,
    pub artwork_path: Option<std::path::PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackingStatus {
    pub trakt: bool,
    pub simkl: bool,
    pub mdblist: bool,
}

impl Data {
    pub(super) fn preference(&self, key: &str) -> Result<Option<String>> {
        self.db
            .get_setting(&profile_setting_key(key, self.profile))
            .map_err(err)
    }
    pub(super) fn put_preference(&self, key: &str, val: Option<&str>) -> Result<()> {
        let key = profile_setting_key(key, self.profile);
        match val {
            Some(val) => self.db.set_setting(&key, val).map_err(err),
            None => self.db.remove_setting(&key).map_err(err),
        }
    }

    /// `setSubtitleStyle` / `setAssSubtitleStyle`.
    pub(crate) fn save_caption_look(
        &self,
        ass: bool,
        look: &crate::hud::caption_style::CaptionLook,
    ) -> Result<()> {
        use nuvio_core::subtitle_style::ASS_STYLE_KEY;
        if ass {
            return self.put_preference(ASS_STYLE_KEY, Some(&look.ass.normalized().encode_ass()));
        }
        for (key, value) in look.plain.normalized().storage_values() {
            self.put_preference(key, Some(&value))?;
        }
        Ok(())
    }

    pub(crate) fn save_native_resize_mode(&self, mode: nuvio_core::ResizeMode) -> Result<()> {
        self.put_preference("resize_mode", Some(mode.supported_on_desktop().storage_name()))
    }

    pub(crate) fn introdb_allowed(&self) -> Result<bool> {
        Ok(self.preference(INTRODB_LOOKUP)?.as_deref() == Some("true")
            && self
                .preference(SKIP_INTRO)?
                .as_deref()
                .is_none_or(|v| v != "false"))
    }

    pub fn native_playback_settings(&self) -> Result<PlaybackPreferences> {
        let flag = |key, fallback| {
            Ok::<_, String>(
                self.preference(key)?
                    .and_then(|v| v.trim().parse::<bool>().ok())
                    .unwrap_or(fallback),
            )
        };
        let interface = PlaybackInterface::default();
        Ok(PlaybackPreferences {
            interface: PlaybackInterface {
                loading_overlay: flag(LOADING_OVERLAY, interface.loading_overlay)?,
                loading_status: flag(LOADING_STATUS, interface.loading_status)?,
                pause_overlay: flag(PAUSE_OVERLAY, interface.pause_overlay)?,
                chapter_title: flag(CHAPTER_TITLE, interface.chapter_title)?,
                hold_speed_enabled: flag(HOLD_ENABLED, interface.hold_speed_enabled)?,
                hold_speed: number(self.preference(HOLD_VALUE)?, interface.hold_speed).clamp(1., 4.),
            },
            decoder_priority: self
                .preference(DECODER)?
                .and_then(|v| v.trim().parse().ok())
                .map(DecoderPriority::from_i32)
                .unwrap_or_default(),
            resize_mode: self
                .preference("resize_mode")?
                .as_deref()
                .map(str::trim)
                .and_then(nuvio_core::ResizeMode::from_storage_name)
                .unwrap_or_default()
                .supported_on_desktop(),
            primary_audio: self
                .preference(AUDIO)?
                .as_deref()
                .and_then(audio_language)
                .unwrap_or_else(|| audio_option::DEVICE.into()),
            secondary_audio: self
                .preference(AUDIO_SECONDARY)?
                .as_deref()
                .and_then(audio_language),
            primary_subtitle: self
                .preference(SUBTITLE)?
                .as_deref()
                .and_then(subtitle_language)
                .unwrap_or_else(|| subtitle_option::NONE.into()),
            secondary_subtitle: self
                .preference(SUBTITLE_SECONDARY)?
                .as_deref()
                .and_then(subtitle_language),
            skip_intro: flag(SKIP_INTRO, true)?,
            introdb: flag(INTRODB_LOOKUP, false)?,
            chapters: flag(CHAPTERS, true)?,
            plain_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState::load(|k| {
                self.preference(k).ok().flatten()
            }),
            ass_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState::decode_ass(
                self.preference(nuvio_core::subtitle_style::ASS_STYLE_KEY)?
                    .as_deref(),
            ),
            subtitle_strip_sdh: flag(SUBTITLE_STRIP_SDH, false)?,
            subtitle_use_forced: flag(SUBTITLE_USE_FORCED, true)?,
            subtitle_show_preferred: flag(SUBTITLE_SHOW_PREFERRED, false)?,
            search_seconds: self.stream_policy()?.timeout_seconds,
            threshold: up_next(|key| self.preference(key).ok().flatten()),
        })
    }

    pub fn native_home_settings(&self) -> Result<HomeCatalogSettings> {
        Ok(HomeCatalogSettings::decode(
            self.preference(HOME_CATALOG)?.as_deref(),
        ))
    }

    pub fn home_catalogs(&self, mut catalogs: Vec<Catalog>) -> Result<Vec<Catalog>> {
        let settings = self.native_home_settings()?;
        let hidden: std::collections::HashSet<&str> = settings
            .items
            .iter()
            .filter(|p| !p.enabled)
            .map(|p| p.key.as_str())
            .collect();
        catalogs.retain(|c| !hidden.contains(catalog_key(c).as_str()));
        order_catalogs(&settings, &mut catalogs);
        Ok(catalogs)
    }

    pub fn set_native_home(&self, change: HomeSetting) -> Result<HomeCatalogSettings> {
        use nuvio_storage::StorageError;
        use serde_json::json;
        let (field, value) = match change {
            HomeSetting::HeroSource(key, enabled) => return self.set_native_hero_source(&key, enabled),
            HomeSetting::HeroEnabled(value) => ("heroEnabled", value),
            HomeSetting::ShowCatalogType(value) => ("showCatalogType", value),
            HomeSetting::HideUnreleased(value) => ("hideUnreleasedContent", value),
        };
        // Home Layout and Catalogs share one profile payload. Never overwrite another
        // screen's newly committed order/title (or unknown future fields) for a flag.
        self.db
            .update_native_home_catalog_payload(self.profile, |raw| {
                if raw.is_null() {
                    *raw = json!({});
                } else if raw.is_array() {
                    let items = std::mem::take(raw);
                    *raw = json!({ "items": items });
                }
                let object = raw
                    .as_object_mut()
                    .ok_or_else(|| StorageError::Serde("Invalid Home layout.".into()))?;
                object.insert(field.to_owned(), json!(value));
                Ok(())
            })
            .map_err(err)?;
        self.native_home_settings()
    }

    pub fn set_native_theme(&self, theme: nuvio_core::theme::AppTheme) -> Result<ThemeProfile> {
        if !ThemeProfile::load(&self.db, self.profile)?
            .options
            .contains(&theme)
        {
            return Err("This theme is not available for the current profile.".into());
        }
        self.put_preference("theme.key", Some(theme.key()))?;
        ThemeProfile::load(&self.db, self.profile)
    }

    pub fn set_native_custom_theme(&self, color: u32) -> Result<ThemeProfile> {
        use nuvio_core::theme::{AppTheme, CustomThemeColors};
        if color > 0xffffff {
            return Err("Use a six-digit RGB color.".into());
        }
        let current = ThemeProfile::load(&self.db, self.profile)?;
        // Preserve the other clients' untouched gradient stops. The solid middle-stop policy
        // is applied at read/render time, not by erasing out-of-scope stored values.
        let custom = CustomThemeColors {
            second: color,
            ..current.custom
        };
        self.put_preference("theme.custom", Some(&custom.encode()))?;
        self.set_native_theme(AppTheme::Custom)
    }

    pub fn native_diagnostics(&self) -> Result<Diagnostics> {
        let (artwork_bytes, artwork_entries) = self
            .images
            .as_ref()
            .map(nuvio_net::ImageCache::stats)
            .unwrap_or_default();
        Ok(Diagnostics {
            library: self.library()?.len(),
            addons: self.addon_list()?.len(),
            artwork_bytes,
            artwork_entries,
            artwork_path: self.images.as_ref().map(|cache| cache.dir().to_owned()),
        })
    }

    pub fn trim_artwork_cache(&self) -> Result<Diagnostics> {
        if let Some(cache) = &self.images {
            cache.evict_to_budget();
        }
        self.native_diagnostics()
    }

    /// The filter of the existing provider credential records is boolean-only; no token, slug,
    /// active-network validity, or pending OAuth information leaves the profile service.
    pub fn saved_tracking_status(&self) -> Result<TrackingStatus> {
        let trakt = self
            .preference("trakt_auth_state")?
            .and_then(|raw| serde_json::from_str::<nuvio_trackers::trakt::TraktAuthState>(&raw).ok())
            .is_some_and(|state| state.is_authenticated());
        let simkl = self
            .preference("simkl_access_token")?
            .is_some_and(|t| !t.trim().is_empty());
        let mdblist = self
            .preference("mdblist_auth_payload")?
            .as_deref()
            .is_some_and(nuvio_trackers::mdblist::auth::has_saved_connection);
        Ok(TrackingStatus {
            trakt,
            simkl,
            mdblist,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn stored_playback_values_match_fallback_and_stay_profile_scoped() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db.clone(), 1, 1).unwrap();
        let b = Data::new(db.clone(), 2, 1).unwrap();
        a.set(DECODER, DecoderPriority::Software.as_i32());
        a.set(AUDIO, "eng");
        a.set(UP_NEXT_PERCENT, 200.);
        let after = a.native_playback_settings().unwrap();
        assert_eq!(after.primary_audio, "en");
        assert_eq!(after.decoder_priority, DecoderPriority::Software);
        assert!(after.threshold.threshold_percent < 200.);
        a.set(UP_NEXT_PERCENT, f32::NAN);
        let after = a.native_playback_settings().unwrap();
        assert!(after.threshold.threshold_percent.is_finite());
        assert_eq!(
            db.get_setting(&profile_setting_key("decoder_priority", 1))
                .unwrap()
                .as_deref(),
            Some("2")
        );
        assert_eq!(
            b.native_playback_settings().unwrap().decoder_priority,
            DecoderPriority::Auto
        );
    }
    #[test]
    fn the_old_credits_switch_counts_until_a_kind_is_chosen() {
        let saved = |list: Option<&'static str>| {
            auto_skipped(move |key| match key {
                AUTO_SKIP => list.map(str::to_owned),
                AUTO_SKIP_CREDITS => Some("true".into()),
                _ => None,
            })
        };
        assert_eq!(saved(None), [AutoSkipSegmentType::MovieCredits]);
        assert_eq!(saved(Some("")), []);
        assert_eq!(saved(Some("INTRO")).len(), 1);
    }
    #[test]
    fn toggling_catalog_order_does_not_replace_other_supported_home_settings() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db, 2, 1).unwrap();
        let initial = HomeCatalogSettings {
            hero_enabled: false,
            show_catalog_type: false,
            ..Default::default()
        };
        a.put_preference(HOME_CATALOG, Some(&initial.encode())).unwrap();
        use crate::services::catalog_settings::Edit;
        let snapshot = a.native_catalog_settings().unwrap();
        let followed = a.edit_native_catalog_settings(&snapshot, Edit::Follow(true)).unwrap();
        let read = a.native_home_settings().unwrap();
        assert!(read.follow_addons_order);
        assert!(!read.hero_enabled);
        assert!(!read.show_catalog_type);
        assert!(
            a.edit_native_catalog_settings(&followed, Edit::Enabled("missing".into(), false))
                .is_err()
        );
    }
    #[test]
    fn home_layout_flags_keep_unknown_and_catalog_fields_in_the_shared_payload() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db, 2, 1).unwrap();
        let items = serde_json::json!([{"key":"sample:movie:one","customTitle":"Kept","futureRow":17}]);
        let raw = serde_json::json!({"items":items.clone(),"futureRoot":{"keep":true}});
        data.put_preference(HOME_CATALOG, Some(&raw.to_string())).unwrap();
        data.set_native_home(HomeSetting::HeroEnabled(false)).unwrap();
        let after: serde_json::Value =
            serde_json::from_str(&data.preference(HOME_CATALOG).unwrap().unwrap()).unwrap();
        assert_eq!(after["items"], items);
        assert_eq!(after["futureRoot"], raw["futureRoot"]);
        assert_eq!(after["heroEnabled"], false);
        assert!(other.preference(HOME_CATALOG).unwrap().is_none());
    }

    #[test]
    fn catalog_edits_apply_order_and_visibility_only_for_the_active_profile() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let main = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db, 2, 1).unwrap();
        let manifest=nuvio_addons::parse_manifest("https://fixture.invalid/manifest.json",
              r#"{"id":"test.catalogs","name":"Fixture","version":"1.0.0","resources":["catalog"],"types":["movie"],"catalogs":[{"type":"movie","id":"one","name":"One"},{"type":"movie","id":"two","name":"Two"},{"type":"movie","id":"three","name":"Three"}]}"#)
            .unwrap();
        main.addons().install_inspected(manifest, true).unwrap();
        let home_ids = |profile: &Data| {
            profile
                .home_catalogs(profile.catalogs().unwrap())
                .unwrap()
                .into_iter()
                .map(|c| c.entry.id)
                .collect::<Vec<_>>()
        };
        let mut stored = main.native_home_settings().unwrap();
        stored.items.push(nuvio_core::home_catalog::HomeCatalogPreference {
            key: "offline:addon:keep".into(),
            custom_title: "Preserve".into(),
            hero_source_enabled: true,
            order: 0,
            ..Default::default()
        });
        main.put_preference(HOME_CATALOG, Some(&stored.encode())).unwrap();
        use crate::services::catalog_settings::Edit;
        let edit = |change| {
            let expected = main.native_catalog_settings()?;
            main.edit_native_catalog_settings(&expected, change)
        };
        edit(Edit::Step {
            source: "test.catalogs:movie:three".into(),
            earlier: true,
        })
        .unwrap();
        assert_eq!(home_ids(&main), ["one", "three", "two"]);
        edit(Edit::Enabled("test.catalogs:movie:one".into(), false)).unwrap();
        assert_eq!(home_ids(&main), ["three", "two"]);
        assert_eq!(home_ids(&other), ["one", "two", "three"]);
        let row_key = "test.catalogs:movie:three";
        let rename = |name: &str| edit(Edit::Title(row_key.into(), name.into()));
        assert!(rename("invalid\nname").is_err());
        assert!(rename(&"x".repeat(81)).is_err());
        rename("  Local title  ").unwrap();
        let scoped = |profile: &Data| {
            profile
                .native_home_settings()
                .unwrap()
                .items
                .into_iter()
                .find(|row| row.key == row_key)
                .map(|row| row.custom_title)
        };
        assert_eq!(scoped(&main).as_deref(), Some("Local title"));
        assert_eq!(scoped(&other), None);
        rename("").unwrap();
        assert_eq!(scoped(&main).as_deref(), Some(""));
        edit(Edit::Follow(true)).unwrap();
        let snapshots = main.native_home_settings().unwrap();
        assert_eq!(home_ids(&main), ["two", "three"]);
        let missing = snapshots
            .items
            .into_iter()
            .find(|p| p.key == "offline:addon:keep")
            .unwrap();
        assert_eq!(missing.custom_title, "Preserve");
        assert!(missing.hero_source_enabled);
    }
    #[test]
    fn tracking_status_reports_only_complete_connections_from_the_current_profile() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db.clone(), 1, 1).unwrap();
        let b = Data::new(db, 2, 1).unwrap();
        a.put_preference(
            "trakt_auth_state",
            Some(r#"{"accessToken":"fixture-token","refreshToken":"fixture-refresh"}"#),
        )
        .unwrap();
        b.put_preference(
            "trakt_auth_state",
            Some(r#"{"pendingDeviceCode":"fixture-pending"}"#),
        )
        .unwrap();
        b.put_preference("simkl_access_token", Some("fixture-token"))
            .unwrap();
        b.put_preference(
            "mdblist_auth_payload",
            Some(r#"{"deviceCode":"fixture-pending"}"#),
        )
        .unwrap();
        assert_eq!(
            a.saved_tracking_status().unwrap(),
            TrackingStatus {
                trakt: true,
                ..Default::default()
            }
        );
        assert_eq!(
            b.saved_tracking_status().unwrap(),
            TrackingStatus {
                simkl: true,
                ..Default::default()
            }
        );
    }
    #[test]
    fn unverified_theme_access_uses_standard_palettes_without_overwriting_supporter_settings() {
        use nuvio_core::theme::{AppTheme, CustomThemeColors};
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let local = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db, 2, 1).unwrap();
        local.put_preference("theme.key", Some("GOLD")).unwrap();
        let fallback = ThemeProfile::load(&local.db, 1).unwrap();
        assert_eq!(fallback.selected, AppTheme::White);
        assert!(local.set_native_theme(AppTheme::Gold).is_err());
        assert_eq!(local.preference("theme.key").unwrap().as_deref(), Some("GOLD"));
        let custom = CustomThemeColors {
            first: 0x001122,
            second: 0x334455,
            third: 0x667788,
        };
        other
            .put_preference("theme.custom", Some(&custom.encode()))
            .unwrap();
        let new = other.set_native_custom_theme(0xa1b2c3).unwrap();
        assert_eq!(new.selected, AppTheme::Custom);
        assert_eq!(new.custom.first, custom.first);
        assert_eq!(new.custom.third, custom.third);
        assert!(
            new.palette
                .accent_gradient
                .iter()
                .all(|c| c.to_rgb_u32() == 0xa1b2c3)
        );
        assert_eq!(
            ThemeProfile::load(&local.db, 1).unwrap().selected,
            AppTheme::White
        );
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct LocalProfileIdentity {
    pub name: String,
    color: Option<String>,
}

impl LocalProfileIdentity {
    pub(crate) fn color_rgb(&self) -> Option<u32> {
        self.color
            .as_deref()
            .and_then(|color| u32::from_str_radix(color.trim_start_matches('#'), 16).ok())
    }

    pub(crate) fn editor_color(&self) -> String {
        self.color
            .clone()
            .unwrap_or_else(|| nuvio_sync::PROFILE_COLORS[0].into())
    }
}

const LOCAL_IDENTITY: &str = "native_standalone_profile_identity";

impl Data {
    pub(crate) fn local_profile_identity(&self) -> Result<LocalProfileIdentity> {
        if self.profile != 1 {
            return Err("Only the standalone primary profile can use this identity.".into());
        }
        let current = self.preference(LOCAL_IDENTITY)?;
        Ok(current
            .as_deref()
            .and_then(|raw| serde_json::from_str::<LocalProfileIdentity>(raw).ok())
            .filter(|identity| {
                valid_local_name(&identity.name)
                    && identity
                        .color
                        .as_ref()
                        .is_none_or(|c| nuvio_sync::PROFILE_COLORS.contains(&c.as_str()))
            })
            .unwrap_or(LocalProfileIdentity {
                name: "Local".into(),
                color: None,
            }))
    }

    pub(crate) fn save_local_profile_identity(
        &self,
        name: &str,
        color: &str,
    ) -> Result<LocalProfileIdentity> {
        let name = name.trim();
        if self.profile != 1 || !valid_local_name(name) {
            return Err("Enter a profile name with 1 to 50 characters.".into());
        }
        let color = nuvio_sync::PROFILE_COLORS
            .iter()
            .find(|c| c.eq_ignore_ascii_case(color))
            .ok_or("Choose a profile color from the palette.")?;
        let identity = LocalProfileIdentity {
            name: name.into(),
            color: Some((*color).into()),
        };
        let payload = serde_json::to_string(&identity).map_err(err)?;
        self.db
            .set_setting(&profile_setting_key(LOCAL_IDENTITY, self.profile), &payload)
            .map_err(err)?;
        Ok(identity)
    }
}

fn valid_local_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 50 && !name.chars().any(char::is_control)
}

fn home_hero_preferences(raw: serde_json::Value) -> Result<HomeCatalogSettings> {
    let raw = match raw {
        serde_json::Value::Null => return Ok(HomeCatalogSettings::default()),
        serde_json::Value::Array(items) => serde_json::json!({ "items": items }),
        other => other,
    };
    serde_json::from_value(raw).map_err(err)
}

fn eligible_hero_catalogs(catalogs: &[Catalog]) -> Vec<String> {
    let mut counts = std::collections::BTreeMap::new();
    let mut keys = Vec::new();
    for catalog in catalogs.iter().filter(|cat| cat.entry.shows_on_home()) {
        let key = catalog_key(catalog);
        *counts.entry(key.clone()).or_insert(0_u32) += 1;
        keys.push(key);
    }
    keys.retain(|key| counts[key] == 1 && !key.starts_with("collection_"));
    keys
}

/// Match release normalization: explicit persisted order before current catalog order,
/// missing keys default selected until the limit, and undiscoverable keys never count.
fn selected_hero_keys(settings: &HomeCatalogSettings, keys: &[String]) -> Vec<String> {
    let saved: std::collections::HashMap<_, _> = settings
        .items
        .iter()
        .map(|preference| (preference.key.as_str(), preference))
        .collect();
    let mut ordered: Vec<_> = keys.iter().collect();
    ordered.sort_by_cached_key(|key| {
        let saved = saved.get(key.as_str());
        (saved.is_none(), saved.map_or(0, |p| p.order))
    });
    ordered
        .into_iter()
        .filter(|key| saved.get(key.as_str()).is_none_or(|p| p.hero_source_enabled))
        .take(nuvio_core::home_catalog::HERO_SOURCE_SELECTION_LIMIT)
        .cloned()
        .collect()
}

impl Data {
    pub(crate) fn native_home_hero_sources(&self, catalogs: &[Catalog]) -> Result<Vec<String>> {
        let raw = self
            .preference(HOME_CATALOG)?
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let settings = home_hero_preferences(raw).unwrap_or_default();
        Ok(selected_hero_keys(&settings, &eligible_hero_catalogs(catalogs)))
    }

    fn set_native_hero_source(&self, key: &str, enabled: bool) -> Result<HomeCatalogSettings> {
        use nuvio_core::home_catalog::HERO_SOURCE_SELECTION_LIMIT;
        use nuvio_storage::StorageError;
        use serde_json::{Value, json};
        let keys = eligible_hero_catalogs(&self.home_sources()?);
        if !keys.iter().any(|id| id == key) {
            return Err("This catalog is not available as a Home hero source.".into());
        }
        self.db
            .update_native_home_catalog_payload(self.profile, |raw| {
                let settings = home_hero_preferences(raw.clone()).map_err(StorageError::Serde)?;
                let mut selected = selected_hero_keys(&settings, &keys);
                if enabled && !selected.iter().any(|id| id == key) {
                    if selected.len() >= HERO_SOURCE_SELECTION_LIMIT {
                        return Err(StorageError::Io(
                            "Remove a hero source before choosing another.".into(),
                        ));
                    }
                    selected.push(key.into());
                } else if !enabled {
                    selected.retain(|id| id != key);
                }
                if raw.is_null() {
                    *raw = json!({});
                }
                if raw.is_array() {
                    let items = std::mem::take(raw);
                    *raw = json!({ "items": items });
                }
                let items = raw
                    .as_object_mut()
                    .ok_or_else(|| StorageError::Serde("Invalid Home layout.".into()))?
                    .entry("items")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| StorageError::Serde("Invalid Home catalog list.".into()))?;
                let mut next = settings
                    .items
                    .iter()
                    .map(|p| p.order)
                    .max()
                    .unwrap_or(-1)
                    .saturating_add(1);
                // Materialize known defaults on the first edit so explicit 0/2 does
                // not re-add default selections. Never alter dormant or unknown rows.
                for id in &keys {
                    let flag = Value::Bool(selected.contains(id));
                    if let Some(item) = items
                        .iter_mut()
                        .rev()
                        .find(|row| row.get("key").and_then(Value::as_str) == Some(id.as_str()))
                    {
                        item.as_object_mut()
                            .expect("key implies object")
                            .insert("heroSourceEnabled".into(), flag);
                    } else {
                        items.push(json!({"key":id,"order":next,"heroSourceEnabled":flag}));
                        next = next.saturating_add(1);
                    }
                }
                Ok(())
            })
            .map_err(err)?;
        self.native_home_settings()
    }
}

#[cfg(test)]
mod native_home_hero_tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn native_home_hero_preferences_cap_order_clear_and_keep_opaque_sibling_fields() {
        let db = nuvio_storage::Database::open_in_memory().unwrap();
        let data = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 1).unwrap();
        let sibling = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 2).unwrap();
        let manifest = nuvio_addons::parse_manifest("http://127.0.0.1:12345/manifest.json",
            r#"{"id":"fixture.hero","name":"Hero fixture","version":"1.0.0","types":["movie"],"resources":["catalog"],"catalogs":[{"type":"movie","id":"first","name":"First catalog"},{"type":"movie","id":"second","name":"Second catalog"},{"type":"movie","id":"third","name":"Third catalog"},{"type":"movie","id":"required","name":"Not a Home source","extra":[{"name":"genre","isRequired":true}]}]}"#).unwrap();
        data.addons().install_inspected(manifest, true).unwrap();
        let owned = data.catalogs().unwrap();
        let raw = r#"{"showCatalogType":false,"future":{"value":true},"items":[{"key":"dormant:movie:old","heroSourceEnabled":true,"order":0,"unknown":7},{"key":"fixture.hero:movie:second","heroSourceEnabled":true,"enabled":false,"order":1,"opaque":{"v":3}},{"key":"fixture.hero:movie:first","heroSourceEnabled":true,"order":2}]}"#;
        data.put_preference(HOME_CATALOG, Some(raw)).unwrap();
        let key = |id: &str| format!("fixture.hero:movie:{id}");
        let (first, second, third) = (key("first"), key("second"), key("third"));
        assert_eq!(
            data.native_home_hero_sources(&owned).unwrap(),
            [second.clone(), first.clone()]
        );
        assert!(
            data.set_native_home(HomeSetting::HeroSource(third.clone(), true))
                .is_err()
        );
        assert!(
            data.set_native_home(HomeSetting::HeroSource(key("required"), true))
                .is_err()
        );
        assert!(
            sibling
                .set_native_home(HomeSetting::HeroSource(first.clone(), false))
                .is_err()
        );
        assert_eq!(data.preference(HOME_CATALOG).unwrap().as_deref(), Some(raw));
        data.set_native_home(HomeSetting::HeroSource(first.clone(), false))
            .unwrap();
        data.set_native_home(HomeSetting::HeroSource(third.clone(), true))
            .unwrap();
        assert_eq!(
            data.native_home_hero_sources(&owned).unwrap(),
            [second.clone(), third.clone()]
        );
        data.set_native_home(HomeSetting::HeroSource(third, false))
            .unwrap();
        data.set_native_home(HomeSetting::HeroSource(second, false))
            .unwrap();
        assert!(data.native_home_hero_sources(&owned).unwrap().is_empty());
        let final_raw: serde_json::Value =
            serde_json::from_str(&data.preference(HOME_CATALOG).unwrap().unwrap()).unwrap();
        assert_eq!(final_raw["future"]["value"], true);
        assert_eq!(final_raw["showCatalogType"], false);
        assert_eq!(final_raw["items"][0]["unknown"], 7);
        assert_eq!(final_raw["items"][0]["heroSourceEnabled"], true);
        assert_eq!(final_raw["items"][1]["opaque"]["v"], 3);
        assert_eq!(final_raw["items"][1]["enabled"], false);
        assert!(sibling.preference(HOME_CATALOG).unwrap().is_none());
        db.replace_session("{}", true).unwrap();
        assert!(
            data.set_native_home(HomeSetting::HeroSource(first, true))
                .is_err()
        );
    }
}
