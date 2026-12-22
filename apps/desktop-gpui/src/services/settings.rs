//! Typed controls over the shipping profile keys. Only keys presented by a native
//! control may be written here; desktop preferences owned by another feature stay untouched.
use super::{Catalog, Data, Result, err};
use nuvio_core::{
    DecoderPriority,
    home_catalog::{HomeCatalogPreference, HomeCatalogSettings},
};
use nuvio_player::{
    languages::{self, audio_option, subtitle_option},
    next_episode::{NextEpisodeThresholdMode, UpNextSettings},
};
use nuvio_storage::profile_setting_key;
use nuvio_sync::{Accounts, User};
use std::time::Duration;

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
    pub plain_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState,
    pub ass_subtitle_style: nuvio_core::subtitle_style::SubtitleStyleState,
    pub subtitle_strip_sdh: bool,
    pub subtitle_use_forced: bool,
    pub subtitle_show_preferred: bool,
    pub external_local_enabled: bool,
    pub external_players: Vec<super::external_player::Kind>,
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

    pub(crate) fn can_filter_captions(&self) -> bool {
        self.caption_filter_targets()
            .iter()
            .any(|target| target != subtitle_option::FORCED)
    }
}
#[derive(Clone)]
pub enum PlaybackSetting {
    Decoder(DecoderPriority),
    PrimaryAudio(&'static str),
    SecondaryAudio(Option<&'static str>),
    Subtitle(&'static str),
    SecondarySubtitle(Option<&'static str>),
    LoadingOverlay(bool),
    LoadingStatus(bool),
    PauseOverlay(bool),
    ChapterTitle(bool),
    HoldSpeedEnabled(bool),
    HoldSpeed(f32),
    SubtitleStripSdh(bool),
    SubtitleFontSize(i32),
    SubtitleBold(bool),
    SubtitleBottomOffset(i32),
    SubtitleUseForced(bool),
    SubtitleShowPreferred(bool),
    SkipIntro(bool),
    IntroDbLookup(bool),
    Chapters(bool),
    UpNextAuto(bool),
    StillWatching(bool),
    StillWatchingThreshold(i32),
    ExternalLocal(bool),
    UpNextMode(NextEpisodeThresholdMode),
    UpNextPercent(f32),
    UpNextMinutes(f32),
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

const LOADING_OVERLAY: &str = "show_loading_overlay";
const LOADING_STATUS: &str = "show_player_loading_status";
const PAUSE_OVERLAY: &str = "pause_overlay_enabled";
const CHAPTER_TITLE: &str = "chapter_title_enabled";
const HOLD_ENABLED: &str = "hold_to_speed_enabled";
const HOLD_VALUE: &str = "hold_to_speed_value";

const AUDIO: &str = "preferred_audio_language";
const AUDIO_SECONDARY: &str = "secondary_preferred_audio_language";
const SUBTITLE_STRIP_SDH: &str = "subtitle_strip_sdh";
const SUBTITLE_USE_FORCED: &str = "subtitle_use_forced_subtitles";
const SUBTITLE_SHOW_PREFERRED: &str = "subtitle_show_only_preferred_languages";
const SUBTITLE: &str = "preferred_subtitle_language";
const SUBTITLE_SECONDARY: &str = "secondary_preferred_subtitle_language";
pub(crate) const INTRODB_LOOKUP: &str = "gpui_introdb_public_lookup";
const SKIP_INTRO: &str = "skip_intro_enabled";
const CHAPTERS: &str = "android_exo_chapters_enabled";
const STILL_WATCHING: &str = "still_watching_enabled";
const STILL_WATCHING_THRESHOLD: &str = "still_watching_episode_threshold";
const UP_NEXT_AUTO: &str = "stream_auto_play_next_episode_enabled";
const UP_NEXT_FALLBACK: &str = "stream_auto_play_next_episode_fallback_enabled";
const UP_NEXT_MODE: &str = "next_episode_threshold_mode";
const UP_NEXT_PERCENT: &str = "next_episode_threshold_percent_v2";
const UP_NEXT_MINUTES: &str = "next_episode_threshold_minutes_before_end_v2";
const HOME_CATALOG: &str = "home_catalog_settings";

fn language(word: &str, options: &[&str]) -> Option<String> {
    let v = word.trim().to_ascii_lowercase();
    if options.contains(&v.as_str()) {
        Some(v)
    } else {
        languages::normalize_language_code(&v)
    }
}
fn secondary_subtitle_language(code: &str) -> Option<String> {
    languages::normalize_language_code(code)
        .filter(|value| !SUBTITLE_OPTIONS.contains(&value.as_str()) && value != audio_option::DEFAULT)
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
    CatalogEnabled(String, bool),
    FollowAddons(bool),
    HeroEnabled(bool),
    HeroSource(String, bool),
    ShowCatalogType(bool),
    HideUnreleased(bool),
    MoveCatalog(String, bool),
    CatalogDisplayName(String, String),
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
        let defaults = UpNextSettings::default();
        let flag = |key, fallback| {
            Ok::<_, String>(
                self.preference(key)?
                    .and_then(|v| v.trim().parse::<bool>().ok())
                    .unwrap_or(fallback),
            )
        };
        let allow_external = self.external_players_enabled()?;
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
            external_local_enabled: allow_external,
            external_players: if allow_external {
                super::external_player::available()
            } else {
                vec![]
            },
            decoder_priority: self
                .preference("decoder_priority")?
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
                .and_then(|v| language(v, AUDIO_OPTIONS))
                .unwrap_or_else(|| audio_option::DEVICE.into()),
            secondary_audio: self
                .preference(AUDIO_SECONDARY)?
                .as_deref()
                .and_then(|v| language(v, AUDIO_OPTIONS)),
            primary_subtitle: self
                .preference(SUBTITLE)?
                .as_deref()
                .and_then(|v| language(v, SUBTITLE_OPTIONS))
                .unwrap_or_else(|| subtitle_option::NONE.into()),
            secondary_subtitle: self
                .preference(SUBTITLE_SECONDARY)?
                .as_deref()
                .and_then(secondary_subtitle_language),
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
            threshold: UpNextSettings {
                auto_play_next_episode_enabled: flag(UP_NEXT_AUTO, false)?,
                auto_play_next_episode_fallback_enabled: flag(UP_NEXT_FALLBACK, true)?,

                threshold_mode: self
                    .preference(UP_NEXT_MODE)?
                    .as_deref()
                    .map(NextEpisodeThresholdMode::parse)
                    .unwrap_or_default(),
                threshold_percent: number(self.preference(UP_NEXT_PERCENT)?, defaults.threshold_percent),
                threshold_minutes_before_end: number(
                    self.preference(UP_NEXT_MINUTES)?,
                    defaults.threshold_minutes_before_end,
                ),
                still_watching_enabled: flag(STILL_WATCHING, defaults.still_watching_enabled)?,
                still_watching_episode_threshold: self
                    .preference(STILL_WATCHING_THRESHOLD)?
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(defaults.still_watching_episode_threshold),
                preload_next_episode_sources: defaults.preload_next_episode_sources,
            }
            .clamped(),
        })
    }

    pub fn set_native_playback(&self, change: PlaybackSetting) -> Result<PlaybackPreferences> {
        let (key, value) = match change {
            PlaybackSetting::Decoder(d) => ("decoder_priority", Some(d.as_i32().to_string())),
            PlaybackSetting::PrimaryAudio(x) => (
                AUDIO,
                Some(language(x, AUDIO_OPTIONS).ok_or("Unknown language.")?),
            ),
            PlaybackSetting::SecondaryAudio(x) => (
                AUDIO_SECONDARY,
                x.map(|v| language(v, AUDIO_OPTIONS).ok_or("Unknown language."))
                    .transpose()?,
            ),
            PlaybackSetting::Subtitle(x) => (
                SUBTITLE,
                Some(language(x, SUBTITLE_OPTIONS).ok_or("Unknown language.")?),
            ),
            PlaybackSetting::SecondarySubtitle(value) => (
                SUBTITLE_SECONDARY,
                value
                    .map(|code| secondary_subtitle_language(code).ok_or("Unknown subtitle language."))
                    .transpose()?,
            ),
            PlaybackSetting::LoadingOverlay(on) => (LOADING_OVERLAY, Some(on.to_string())),
            PlaybackSetting::LoadingStatus(on) => (LOADING_STATUS, Some(on.to_string())),
            PlaybackSetting::PauseOverlay(on) => (PAUSE_OVERLAY, Some(on.to_string())),
            PlaybackSetting::ChapterTitle(on) => (CHAPTER_TITLE, Some(on.to_string())),
            PlaybackSetting::HoldSpeedEnabled(on) => (HOLD_ENABLED, Some(on.to_string())),
            PlaybackSetting::HoldSpeed(speed) if HOLD_SPEED_OPTIONS.contains(&speed) => {
                (HOLD_VALUE, Some(speed.to_string()))
            }
            PlaybackSetting::SubtitleFontSize(value) => (
                nuvio_core::subtitle_style::FONT_SIZE_SP_KEY,
                Some(
                    value
                        .clamp(
                            nuvio_core::subtitle_style::FONT_SIZE_MIN_SP,
                            nuvio_core::subtitle_style::FONT_SIZE_MAX_SP,
                        )
                        .to_string(),
                ),
            ),
            PlaybackSetting::SubtitleBold(value) => {
                (nuvio_core::subtitle_style::BOLD_KEY, Some(value.to_string()))
            }
            PlaybackSetting::SubtitleBottomOffset(value) => (
                nuvio_core::subtitle_style::BOTTOM_OFFSET_KEY,
                Some(
                    value
                        .clamp(0, nuvio_core::subtitle_style::BOTTOM_OFFSET_MAX)
                        .to_string(),
                ),
            ),
            PlaybackSetting::SubtitleStripSdh(x) => (SUBTITLE_STRIP_SDH, Some(x.to_string())),
            PlaybackSetting::SubtitleUseForced(x) => (SUBTITLE_USE_FORCED, Some(x.to_string())),
            PlaybackSetting::SubtitleShowPreferred(x) => (SUBTITLE_SHOW_PREFERRED, Some(x.to_string())),
            PlaybackSetting::IntroDbLookup(x) => (INTRODB_LOOKUP, Some(x.to_string())),
            PlaybackSetting::SkipIntro(x) => (SKIP_INTRO, Some(x.to_string())),
            PlaybackSetting::Chapters(x) => (CHAPTERS, Some(x.to_string())),
            PlaybackSetting::ExternalLocal(on) => (super::external_player::ENABLED_KEY, Some(on.to_string())),
            PlaybackSetting::StillWatching(on) => (STILL_WATCHING, Some(on.to_string())),
            PlaybackSetting::StillWatchingThreshold(n) => (
                STILL_WATCHING_THRESHOLD,
                Some(
                    UpNextSettings {
                        still_watching_episode_threshold: n,
                        ..Default::default()
                    }
                    .clamped()
                    .still_watching_episode_threshold
                    .to_string(),
                ),
            ),
            PlaybackSetting::UpNextAuto(on) => (UP_NEXT_AUTO, Some(on.to_string())),
            PlaybackSetting::UpNextMode(x) => (UP_NEXT_MODE, Some(x.as_str().into())),
            PlaybackSetting::UpNextPercent(x) if x.is_finite() => (
                UP_NEXT_PERCENT,
                Some(
                    UpNextSettings {
                        threshold_percent: x,
                        ..Default::default()
                    }
                    .clamped()
                    .threshold_percent
                    .to_string(),
                ),
            ),
            PlaybackSetting::UpNextMinutes(x) if x.is_finite() => (
                UP_NEXT_MINUTES,
                Some(
                    UpNextSettings {
                        threshold_minutes_before_end: x,
                        ..Default::default()
                    }
                    .clamped()
                    .threshold_minutes_before_end
                    .to_string(),
                ),
            ),
            PlaybackSetting::HoldSpeed(_) => return Err("Choose a supported hold speed.".into()),
            _ => return Err("Invalid Up Next duration.".into()),
        };
        self.put_preference(key, value.as_deref())?;
        self.native_playback_settings()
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
        let mut settings = self.native_home_settings()?;
        match change {
            HomeSetting::FollowAddons(value) => settings.follow_addons_order = value,
            HomeSetting::HeroEnabled(value) => settings.hero_enabled = value,
            HomeSetting::HeroSource(key, enabled) => return self.set_native_hero_source(&key, enabled),
            HomeSetting::ShowCatalogType(value) => settings.show_catalog_type = value,
            HomeSetting::HideUnreleased(value) => settings.hide_unreleased_content = value,
            HomeSetting::MoveCatalog(key, earlier) => {
                if settings.follow_addons_order {
                    return Err("Turn off Follow addon order before moving catalogs.".into());
                }
                let mut catalogs = self.catalogs()?;
                catalogs.retain(|c| !c.entry.has_required_extra());
                order_catalogs(&settings, &mut catalogs);
                let keys: Vec<_> = catalogs.iter().map(catalog_key).collect();
                let index = keys
                    .iter()
                    .position(|k| k == &key)
                    .ok_or("This catalog is no longer available on Home.")?;
                let swap = if earlier {
                    index.checked_sub(1)
                } else {
                    (index + 1 < keys.len()).then_some(index + 1)
                };
                if let Some(swap) = swap {
                    for key in &keys {
                        if !settings.items.iter().any(|p| &p.key == key) {
                            settings.items.push(HomeCatalogPreference {
                                key: key.clone(),
                                hero_source_enabled: false,
                                ..Default::default()
                            });
                        }
                    }
                    let one = settings
                        .items
                        .iter()
                        .position(|p| p.key == key)
                        .expect("catalog preference added");
                    let two = settings
                        .items
                        .iter()
                        .position(|p| p.key == keys[swap])
                        .expect("adjacent catalog preference added");
                    settings.items.swap(one, two);
                    for (i, p) in settings.items.iter_mut().enumerate() {
                        p.order = i32::try_from(i).unwrap_or(i32::MAX);
                    }
                }
            }
            HomeSetting::CatalogDisplayName(key, name) => {
                let name = name.trim();
                if name.chars().count() > 80 || name.chars().any(char::is_control) {
                    return Err("Use a display name of up to 80 characters without line breaks.".into());
                }
                if !self
                    .catalogs()?
                    .iter()
                    .any(|c| catalog_key(c) == key && !c.entry.has_required_extra())
                {
                    return Err("This catalog is no longer available on Home.".into());
                }
                if let Some(item) = settings.items.iter_mut().find(|p| p.key == key) {
                    item.custom_title = name.into();
                } else if !name.is_empty() {
                    let order = settings
                        .items
                        .iter()
                        .map(|p| p.order)
                        .max()
                        .unwrap_or(-1)
                        .saturating_add(1);
                    settings.items.push(HomeCatalogPreference {
                        key,
                        order,
                        custom_title: name.into(),
                        hero_source_enabled: false,
                        ..Default::default()
                    });
                }
            }
            HomeSetting::CatalogEnabled(key, enabled) => {
                if !self
                    .catalogs()?
                    .iter()
                    .any(|c| catalog_key(c) == key && !c.entry.has_required_extra())
                {
                    return Err("This catalog is no longer available on Home.".into());
                }
                if let Some(item) = settings.items.iter_mut().find(|x| x.key == key) {
                    item.enabled = enabled;
                } else {
                    let order = settings
                        .items
                        .iter()
                        .map(|p| p.order)
                        .max()
                        .unwrap_or(-1)
                        .saturating_add(1);
                    settings.items.push(HomeCatalogPreference {
                        key,
                        enabled,
                        order,
                        hero_source_enabled: false,
                        ..Default::default()
                    });
                }
            }
        }
        self.put_preference(HOME_CATALOG, Some(&settings.encode()))?;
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

    pub async fn download_playback_preferences(
        &self,
        account: &Accounts,
        user: &User,
    ) -> Result<Option<usize>> {
        if user.is_anonymous || account.current_user().await.as_ref() != Some(user) {
            return Err("Sign in to a registered account before downloading preferences.".into());
        }
        // Check the revocable DB before touching the network and again in the final write.
        self.db.library_sync_state(self.profile).map_err(err)?;
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            account.pull_profile_settings_for(user, self.profile),
        )
        .await;
        match result {
            Ok(Ok(Some(blob))) => self.merge_cloud_playback_preferences(&blob).map(Some),
            Ok(Ok(None)) => Ok(None),
            Ok(Err(nuvio_sync::AuthError::Expired)) => {
                Err("Sign in again before downloading preferences.".into())
            }
            Ok(Err(_)) => Err("Couldn’t download profile preferences. Nothing was changed.".into()),
            Err(_) => Err("The download timed out. Nothing was changed.".into()),
        }
    }

    fn merge_cloud_playback_preferences(&self, blob: &serde_json::Value) -> Result<usize> {
        // Only native-presented playback switches and languages. Never import credentials,
        // paths, server URL data, notification preferences or opaque feature payloads.
        let mut accepted = Vec::new();
        for key in [
            AUDIO,
            AUDIO_SECONDARY,
            SUBTITLE,
            SUBTITLE_SECONDARY,
            SUBTITLE_STRIP_SDH,
            SUBTITLE_USE_FORCED,
            SUBTITLE_SHOW_PREFERRED,
            SKIP_INTRO,
            CHAPTERS,
        ] {
            let Some(raw) = nuvio_sync::settings_blob::decode_owned_preference(blob, key)
                .filter(|value| value.len() <= 64)
            else {
                continue;
            };
            let value = match key {
                AUDIO | AUDIO_SECONDARY => language(&raw, AUDIO_OPTIONS),
                SUBTITLE => language(&raw, SUBTITLE_OPTIONS),
                SUBTITLE_SECONDARY => secondary_subtitle_language(&raw),
                _ => Some(raw),
            };
            if let Some(value) = value {
                accepted.push((key, value));
            }
        }
        self.db
            .merge_profile_preferences(self.profile, &accepted)
            .map_err(err)
    }

    /// The caller holds the session-scoped profile handle obtained after profile/PIN selection.
    /// Use the same backend methods, pending marks and cursor logic as the shipped client.
    pub async fn sync_library_now(&self, account: &Accounts, user: &User) -> Result<()> {
        if user.is_anonymous || account.current_user().await.as_ref() != Some(user) {
            return Err("Sign in to a registered account before syncing.".into());
        }
        // A revoked handle must not reach an RPC, even if a different account is signed in now.
        self.db.library_sync_state(self.profile).map_err(err)?;
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            account.sync_library_for(&self.db, self.profile, user),
        )
        .await;
        match result {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(nuvio_sync::AuthError::Expired)) => Err("Sign in again before syncing.".into()),
            Ok(Err(_)) => Err("Library sync could not finish. You can try again.".into()),
            Err(_) => Err("Library sync timed out. You can try again.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn cloud_playback_merge_updates_only_supported_present_keys_and_rejects_retired_profile() {
        let db = nuvio_storage::Database::open_in_memory().unwrap();
        let data = Data::new(Arc::new(db.session_handle()), 2, 1).unwrap();
        let other = Data::new(Arc::new(db.session_handle()), 1, 1).unwrap();
        data.set_native_playback(PlaybackSetting::Subtitle("en")).unwrap();
        data.set_native_playback(PlaybackSetting::SecondarySubtitle(Some("de")))
            .unwrap();
        other
            .set_native_playback(PlaybackSetting::Subtitle("nl"))
            .unwrap();
        db.set_setting(
            &profile_setting_key("gpui_physical_controller_enabled", 2),
            "false",
        )
        .unwrap();
        let blob = serde_json::json!({"features": {
            "player_settings": {
                "preferred_subtitle_language":{"type":"string","value":"fra"},
                "preferred_audio_language":{"type":"float","value":2},
                "subtitle_strip_sdh":{"type":"boolean","value":true},
                "gpui_physical_controller_enabled":{"type":"boolean","value":true},
                "external_player_enabled":{"type":"boolean","value":true},
                "introdb_api_key":{"type":"string","value":"synthetic"}
            }
        }});
        assert_eq!(data.merge_cloud_playback_preferences(&blob).unwrap(), 2);
        assert_eq!(data.merge_cloud_playback_preferences(&blob).unwrap(), 0);
        let playback = data.native_playback_settings().unwrap();
        assert_eq!(playback.primary_subtitle, "fr");
        assert_eq!(playback.secondary_subtitle.as_deref(), Some("de"));
        assert_eq!(playback.primary_audio, audio_option::DEVICE);
        assert!(playback.subtitle_strip_sdh);
        assert_eq!(other.native_playback_settings().unwrap().primary_subtitle, "nl");
        assert_eq!(
            db.get_setting(&profile_setting_key("gpui_physical_controller_enabled", 2))
                .unwrap()
                .as_deref(),
            Some("false")
        );
        assert!(
            db.get_setting(&profile_setting_key("introdb_api_key", 2))
                .unwrap()
                .is_none()
        );
        assert!(
            db.get_setting(&profile_setting_key("external_player_enabled", 2))
                .unwrap()
                .is_none()
        );
        db.replace_session("different", true).unwrap();
        assert!(data.merge_cloud_playback_preferences(&blob).is_err());
        assert!(
            db.get_setting(&profile_setting_key("preferred_subtitle_language", 2))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn stored_playback_values_match_fallback_and_stay_profile_scoped() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db.clone(), 1, 1).unwrap();
        let b = Data::new(db.clone(), 2, 1).unwrap();
        a.set_native_playback(PlaybackSetting::Decoder(DecoderPriority::Software))
            .unwrap();
        let after = a
            .set_native_playback(PlaybackSetting::PrimaryAudio("eng"))
            .unwrap();
        assert_eq!(after.primary_audio, "en");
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
        let max = a
            .set_native_playback(PlaybackSetting::UpNextPercent(200.))
            .unwrap()
            .threshold
            .threshold_percent;
        assert!(max < 200.);
        assert!(
            a.set_native_playback(PlaybackSetting::UpNextPercent(f32::NAN))
                .is_err()
        );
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
        let read = a.set_native_home(HomeSetting::FollowAddons(true)).unwrap();
        assert!(read.follow_addons_order);
        assert!(!read.hero_enabled);
        assert!(!read.show_catalog_type);
        assert!(
            a.set_native_home(HomeSetting::CatalogEnabled("missing".into(), false))
                .is_err()
        );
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
        stored.items.push(HomeCatalogPreference {
            key: "offline:addon:keep".into(),
            custom_title: "Preserve".into(),
            hero_source_enabled: true,
            order: 0,
            ..Default::default()
        });
        main.put_preference(HOME_CATALOG, Some(&stored.encode())).unwrap();
        main.set_native_home(HomeSetting::MoveCatalog("test.catalogs:movie:three".into(), true))
            .unwrap();
        assert_eq!(home_ids(&main), ["one", "three", "two"]);
        main.set_native_home(HomeSetting::CatalogEnabled(
            "test.catalogs:movie:one".into(),
            false,
        ))
        .unwrap();
        assert_eq!(home_ids(&main), ["three", "two"]);
        assert_eq!(home_ids(&other), ["one", "two", "three"]);
        let row_key = "test.catalogs:movie:three";
        let rename =
            |name: &str| main.set_native_home(HomeSetting::CatalogDisplayName(row_key.into(), name.into()));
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
        let snapshots = main.set_native_home(HomeSetting::FollowAddons(true)).unwrap();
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

impl Data {
    pub(crate) async fn download_watch_progress(&self, account: &Accounts, user: &User) -> Result<usize> {
        if user.is_anonymous || account.current_user().await.as_ref() != Some(user) {
            return Err("Sign in to a registered account before downloading playback progress.".into());
        }
        let baseline = self.db.watch_progress_payload(self.profile).map_err(err)?;
        let rows = tokio::time::timeout(
            Duration::from_secs(30),
            account.pull_watch_progress_for(user, self.profile),
        )
        .await
        .map_err(|_| "The download timed out. Nothing was changed.")?
        .map_err(|_| "Playback progress could not be downloaded. Nothing was changed.")?;
        account
            .with_account_data(user, |_| {
                self.add_cloud_watch_progress(baseline.as_deref(), &rows)
            })
            .await
            .map_err(|_| "Your account changed. Nothing was added.")?
    }

    fn add_cloud_watch_progress(
        &self,
        baseline: Option<&str>,
        rows: &[nuvio_core::watch_progress::ProgressSyncRecord],
    ) -> Result<usize> {
        use nuvio_trackers::state::{WatchProgressState, record_to_entry};
        self.db
            .update_watch_progress(self.profile, |current| {
                if current != baseline {
                    return (
                        None,
                        Err("Playback progress changed during the download. Try again.".into()),
                    );
                }
                if current.is_some_and(|raw| serde_json::from_str::<serde_json::Value>(raw).is_err()) {
                    return (
                        None,
                        Err("The existing playback history could not be read. Nothing was added.".into()),
                    );
                }
                let mut state = WatchProgressState::decode(current);
                let mut identities = std::collections::BTreeSet::new();
                let mut videos = std::collections::BTreeSet::new();
                for entry in state.entries() {
                    identities.insert((entry.parent_meta_id, entry.season_number, entry.episode_number));
                    videos.insert(entry.video_id);
                }
                let mut supported: Vec<_> = rows.iter().filter(|row| public_progress(row)).collect();
                supported.sort_by_key(|row| std::cmp::Reverse(row.last_watched));
                let candidates = supported
                    .into_iter()
                    .filter(|row| {
                        state.entry(&row.resolved_progress_key()).is_none()
                            && !state.is_dirty(&row.resolved_progress_key())
                            && !videos.contains(&row.video_id)
                            && identities.insert((row.content_id.clone(), row.season, row.episode))
                    })
                    .map(|row| record_to_entry(row, None))
                    .collect::<Vec<_>>();
                let previous_count = state.entries().len();
                let mut added = 0;
                // Resolve against actual local aliases before accepting a new record;
                // the shared external-progress method alone could overwrite an existing local row.
                for entry in candidates {
                    let entry = state.resolve_identity(entry);
                    if state.entry(&entry.resolved_progress_key()).is_none()
                        && state.apply_external_progress(vec![entry])
                    {
                        added += 1;
                    }
                }
                if state.entries().len() != previous_count + added {
                    return (
                        None,
                        Err(
                            "The imported playback entries conflicted with local history. Nothing was added."
                                .into(),
                        ),
                    );
                }
                ((added > 0).then(|| state.encode()), Ok(added))
            })
            .map_err(err)?
    }
}

fn public_progress(record: &nuvio_core::watch_progress::ProgressSyncRecord) -> bool {
    use nuvio_core::watch_progress::build_watch_progress_key;
    let Some(digits) = record.content_id.strip_prefix("tt") else {
        return false;
    };
    (7..=12).contains(&digits.len())
        && digits.bytes().all(|c| c.is_ascii_digit())
        && record.position > 0
        && record.duration >= record.position
        && record.duration <= 7 * 24 * 60 * 60 * 1000
        && (1..=4_102_444_800_000).contains(&record.last_watched)
        && match (record.content_type.as_str(), record.season, record.episode) {
            ("movie", None, None) => record.video_id == record.content_id,
            ("series", Some(s), Some(e)) if (0..=999).contains(&s) && (1..=9999).contains(&e) => {
                record.video_id == format!("{}:{s}:{e}", record.content_id)
            }
            _ => false,
        }
        && record.resolved_progress_key()
            == build_watch_progress_key(&record.content_id, record.season, record.episode)
}

#[cfg(test)]
mod manual_progress_download_tests {
    use nuvio_core::watch_progress::ProgressSyncRecord;
    use nuvio_storage::Database;
    use nuvio_trackers::state::{WatchProgressState, record_to_entry};
    use std::sync::Arc;

    fn movie(id: &str, position: i64) -> ProgressSyncRecord {
        ProgressSyncRecord {
            content_id: id.into(),
            content_type: "movie".into(),
            video_id: id.into(),
            duration: 300_000,
            position,
            last_watched: 1_730_000_000_000,
            ..Default::default()
        }
    }

    #[test]
    fn manual_cloud_progress_is_additive_stale_safe_and_profile_scoped() {
        let db = Database::open_in_memory().unwrap();
        let data = super::super::library::test_profile_data(Arc::new(db.session_handle()), 2).unwrap();
        let sibling = super::super::library::test_profile_data(Arc::new(db.session_handle()), 3).unwrap();
        let saved = movie("tt1234567", 12_000);
        let mut state = WatchProgressState::default();
        state.apply_playback(record_to_entry(&saved, None), false);
        db.update_watch_progress(2, |_| (Some(state.encode()), ()))
            .unwrap();
        let mut newer = saved;
        newer.last_watched += 1;
        newer.position *= 2;
        let mut private = movie("tt9999999", 20_000);
        private.video_id = "https://private.invalid/video?token=fixture".into();
        let mut opaque = movie("tt9999998", 20_000);
        opaque.progress_key = "private-key".into();
        let new = movie("tt1234568", 35_000);
        let rows = [newer, new.clone(), new, private, opaque];
        assert!(data.add_cloud_watch_progress(None, &rows).is_err());
        let baseline = db.watch_progress_payload(2).unwrap();
        assert_eq!(
            data.add_cloud_watch_progress(baseline.as_deref(), &rows).unwrap(),
            1
        );
        assert!(sibling.progress().unwrap().entries().is_empty());
        let actual = data.progress().unwrap();
        assert_eq!(actual.entry("tt1234567").unwrap().last_position_ms, 12_000);
        assert_eq!(actual.entry("tt1234568").unwrap().last_position_ms, 35_000);
        assert_eq!(actual.dirty_keys(), state.dirty_keys());
        let next = db.watch_progress_payload(2).unwrap();
        assert_eq!(data.add_cloud_watch_progress(next.as_deref(), &rows).unwrap(), 0);
        assert_eq!(next, db.watch_progress_payload(2).unwrap());
        db.replace_session("{}", true).unwrap();
        assert!(data.add_cloud_watch_progress(None, &rows).is_err());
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
    for catalog in catalogs.iter().filter(|cat| !cat.entry.has_required_extra()) {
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
        let keys = eligible_hero_catalogs(&self.catalogs()?);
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
