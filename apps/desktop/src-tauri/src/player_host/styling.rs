pub(crate) mod fonts;
#[cfg(test)]
mod tests;

use super::{PlayerHost, lock};
use nuvio_core::subtitle_style::{
    BOTTOM_OFFSET_MAX, COLOR_SWATCHES as COLORS, FONT_SIZE_MAX_SP, FONT_SIZE_MIN_SP, SubtitleStyleState,
    with_alpha_percent,
};
use nuvio_core::{MpvTrack, SubtitleAppearance, SubtitleStyle};
use nuvio_player::{NativePlayer, PlayerBackend};
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
};
use tauri::{AppHandle, Manager};

/// `BuiltInSubtitleFonts` with their `subtitleFontLabel` resources.
const BUILTINS: [(&str, (&str, &str)); 4] = [
    ("default", ("subtitle_font_default", "Default")),
    ("sans", ("subtitle_font_sans", "Sans serif")),
    ("serif", ("subtitle_font_serif", "Serif")),
    ("mono", ("subtitle_font_mono", "Monospace")),
];

pub(super) enum Event {
    Delay(i32),
    Track(bool),
    Control(String, i32),
    Picked(Option<PathBuf>),
}

/// The HUD edits of the active style (`updateActiveSubtitleStyle`, `PlayerScreenRuntimeUi.kt`).
fn edit(style: &mut SubtitleStyleState, name: &str, value: i32, ass: bool) -> bool {
    let color = COLORS.get(value as usize);
    match name {
        "subtitleCustomStyleToggle" if ass => {
            style.appearance.customize_ass = !style.appearance.customize_ass
        }
        "subtitleFontSizeDelta" => {
            style.font_size_sp = style
                .font_size_sp
                .saturating_add(value)
                .clamp(FONT_SIZE_MIN_SP, FONT_SIZE_MAX_SP)
        }
        "subtitleBottomOffsetDelta" => {
            style.bottom_offset = style
                .bottom_offset
                .saturating_add(value)
                .clamp(0, BOTTOM_OFFSET_MAX)
        }
        "subtitleOutlineToggle" => style.outline_enabled = !style.outline_enabled,
        "subtitleBoldToggle" => style.bold = !style.bold,
        "subtitleShadowToggle" => style.appearance.shadow_enabled = !style.appearance.shadow_enabled,
        "subtitleShadowSizeDelta" => {
            style.appearance.shadow_size = style.appearance.shadow_size.saturating_add(value).clamp(1, 8)
        }
        "subtitleShadowOpacityDelta" => {
            style.appearance.shadow_opacity = style
                .appearance
                .shadow_opacity
                .saturating_add(value)
                .clamp(0, 100)
        }
        "subtitleTextOpacity" => style.text_color = with_alpha_percent(&style.text_color, value),
        "subtitleBackgroundOpacity" => {
            style.background_color = with_alpha_percent(&style.background_color, value)
        }
        "subtitleTextColor" if let Some(rgb) = color => style.text_color.replace_range(3.., &rgb[3..]),
        "subtitleBackgroundColor" if let Some(rgb) = color => {
            style.background_color.replace_range(3.., &rgb[3..])
        }
        "subtitleOutlineColor" if let Some(rgb) = color => style.outline_color = (*rgb).into(),
        // `resetAppearance()`: the subtitle flags live with the language rows.
        "subtitleStyleReset" => *style = SubtitleStyleState::default(),
        _ => return false,
    }
    true
}

fn native(style: &SubtitleStyleState) -> (SubtitleStyle, SubtitleAppearance) {
    nuvio_core::subtitle_style::mpv_style(style)
}

impl PlayerHost {
    pub(super) fn style_tracks(&self, tracks: &[MpvTrack]) {
        let ass = tracks.iter().any(|track| {
            track.selected && matches!(track.codec.to_ascii_lowercase().as_str(), "ass" | "ssa")
        });
        if let Some(sender) = lock(&self.styling).as_ref() {
            let _ = sender.send(Event::Track(ass));
        }
    }

    pub(super) fn start_styling(&self, app: &AppHandle, session: u64, player: &Arc<NativePlayer>) {
        let Some(root) = crate::app_data_dir(app).map(|path| path.join("subtitle-fonts")) else {
            return;
        };
        // `subtitleStyle.stripSdh` (Settings → Playback → Subtitles), read when playback starts.
        let strip_sdh = app
            .state::<crate::auth::Shell>()
            .active()
            .and_then(|api| crate::api::load_subtitle_settings(&api).ok())
            .is_some_and(|settings| settings.strip_sdh);
        // `PlayerSettingsRepository.subtitleStyle` / `assSubtitleStyle` (shared, synced keys).
        let store = crate::subtitle_style_settings::active_store(app);
        // `PlayerTrackPreferenceStorage.loadSubtitleDelayMs(videoId)` when the video starts
        // (`PlayerScreenRuntimeEffects.kt:251-257`); saved on every delay change below.
        let delay_storage = app.state::<crate::auth::Shell>().active().and_then(|api| {
            let video_id = super::progress_session(self, session)?.video_id;
            let key = subtitle_delay_key(&video_id)?;
            Some((
                api.database().clone(),
                nuvio_storage::profile_setting_key(&key, api.profile()),
            ))
        });
        let saved_delay = delay_storage
            .as_ref()
            .and_then(|(db, key)| db.get_setting(key).ok().flatten())
            .and_then(|raw| saved_subtitle_delay(&raw));
        let (sender, receiver) = mpsc::channel();
        if let Some(delay) = saved_delay {
            let _ = sender.send(Event::Delay(delay));
        }
        *lock(&self.styling) = Some(sender);
        self.style_tracks(&player.snapshot().subtitle_tracks);
        let app = app.clone();
        let weak = Arc::downgrade(player);
        std::thread::spawn(move || {
            let mut styles: [SubtitleStyleState; 2] = match &store {
                Some(store) => {
                    // RPLH-03: the legacy pair moves into the shared keys only when no settings
                    // pull of this run can still clear them (see `migrate_legacy_when_safe`).
                    let migrated = app.state::<crate::auth::Shell>().active().is_some_and(|api| {
                        tauri::async_runtime::block_on(
                            crate::subtitle_style_settings::migrate_legacy_when_safe(&app, &api),
                        )
                    });
                    let mapped = crate::subtitle_style_settings::map_legacy_font(&app, store);
                    if migrated || mapped {
                        notify_style_saved(&app);
                    }
                    [store.load_plain(), store.load_ass()]
                }
                None => Default::default(),
            };
            let mut installed = fonts::installed(&root).unwrap_or_default();
            let mut active = None;
            let mut delay = 0i32;
            let mut failed = false;
            let mut picking = false;
            let mut cached = None;
            let host = app.state::<PlayerHost>();
            for event in receiver {
                if host.session.load(Ordering::SeqCst) != session || weak.strong_count() == 0 {
                    break;
                }
                let mut save = true;
                let before = styles.clone();
                let index = usize::from(active.unwrap_or(false));
                match event {
                    Event::Delay(value) => {
                        delay = value.clamp(SUBTITLE_DELAY_MIN_MS, SUBTITLE_DELAY_MAX_MS);
                        if let Some(player) = weak.upgrade() {
                            player.set_subtitle_delay_ms(delay);
                        }
                        save_subtitle_delay(delay_storage.as_ref(), delay);
                        save = false;
                    }
                    Event::Track(ass) => {
                        if active == Some(ass) {
                            continue;
                        }
                        active = Some(ass);
                        save = false;
                    }
                    Event::Picked(path) => {
                        picking = false;
                        let Some(path) = path else { continue };
                        let result = fonts::import(&root, &path);
                        failed = result.is_err();
                        if let Ok(id) = result {
                            styles[index].appearance.font_id = id;
                            installed = fonts::installed(&root).unwrap_or_default();
                        }
                    }
                    Event::Control(name, value) => match name.as_str() {
                        "subtitleDelayDelta" | "subtitleDelayReset" => {
                            delay = if name == "subtitleDelayReset" {
                                0
                            } else {
                                delay
                                    .saturating_add(value)
                                    .clamp(SUBTITLE_DELAY_MIN_MS, SUBTITLE_DELAY_MAX_MS)
                            };
                            if let Some(player) = weak.upgrade() {
                                player.set_subtitle_delay_ms(delay);
                            }
                            // `setSubtitleDelay` saves the delay for the video
                            // (`PlayerScreenRuntimeSubtitleActions.kt:63-69`).
                            save_subtitle_delay(delay_storage.as_ref(), delay);
                            save = false;
                        }
                        "subtitleFontImport" if !picking => {
                            let Some(sender) = lock(&host.styling).clone() else {
                                break;
                            };
                            picking = true;
                            std::thread::spawn(move || {
                                let path = rfd::FileDialog::new()
                                    .add_filter("Fonts", &["ttf", "otf"])
                                    .pick_file();
                                let _ = sender.send(Event::Picked(path));
                            });
                            continue;
                        }
                        "subtitleFont" => {
                            let Some(id) = BUILTINS
                                .iter()
                                .map(|(id, _)| *id)
                                .chain(installed.iter().map(|font| font.id.as_str()))
                                .nth(value as usize)
                            else {
                                continue;
                            };
                            styles[index].appearance.font_id = id.into();
                        }
                        "subtitleFontRemove" => {
                            let Some(font) = installed.get((value as usize).wrapping_sub(BUILTINS.len()))
                            else {
                                continue;
                            };
                            if fonts::remove(&root, &font.id).is_err() {
                                continue;
                            }
                            for style in &mut styles {
                                if style.appearance.font_id == font.id {
                                    style.appearance.font_id = "default".into();
                                }
                            }
                            installed = fonts::installed(&root).unwrap_or_default();
                        }
                        _ => {
                            if !edit(&mut styles[index], &name, value, index == 1) {
                                continue;
                            }
                        }
                    },
                }
                // `setSubtitleStyle` / `setAssSubtitleStyle` for each style that changed.
                if save && let Some(store) = &store {
                    let plain_saved = styles[0] != before[0] && store.save_plain(&styles[0]);
                    let ass_saved = styles[1] != before[1] && store.save_ass(&styles[1]);
                    if plain_saved || ass_saved {
                        notify_style_saved(&app);
                    }
                }
                let ass = active.unwrap_or(false);
                let style = &styles[usize::from(ass)];
                let (mut native, mut appearance) = native(style);
                native.strip_sdh = strip_sdh;
                if !matches!(&cached,Some((id,_,_)) if id==&style.appearance.font_id) {
                    cached = installed
                        .iter()
                        .find(|font| font.id == style.appearance.font_id)
                        .and_then(|font| {
                            let bytes = std::fs::read(root.join(&font.id)).ok()?;
                            let family = fonts::family(&bytes).ok()?;
                            let dir = tempfile::tempdir_in(&root).ok()?;
                            std::fs::write(dir.path().join(format!("{}.ttf", font.id)), bytes).ok()?;
                            Some((font.id.clone(), family, dir))
                        });
                }
                if let Some((_, family, dir)) = &cached {
                    appearance.font = family.clone();
                    appearance.fonts_dir = dir.path().to_string_lossy().into_owned();
                }
                let Some(player) = weak.upgrade() else { break };
                player.apply_subtitle_style(&native);
                player.set_subtitle_appearance(&appearance);
                let texts = host.hud_texts();
                let fonts: Vec<_> = BUILTINS
                    .iter()
                    .map(|(id, label)| json!({"id":id,"label":texts.text(*label)}))
                    .chain(
                        installed
                            .iter()
                            .map(|font| json!({"id":font.id,"label":font.name})),
                    )
                    .collect();
                let fields = json!({"subtitleStyle":style.controls_json(),"subtitleDelayMs":delay,"showCustomSubtitleStyleToggle":ass,"customSubtitleStylingEnabled":style.appearance.customize_ass,"subtitleColorSwatches":COLORS,"subtitleFonts":fonts,"subtitleFontImportFailed":failed});
                let mut controls = lock(&host.controls);
                if host.session.load(Ordering::SeqCst) != session {
                    break;
                }
                controls.style_fields = fields.as_object().unwrap().clone();
                drop(controls);
                host.push_controls(false);
            }
        });
    }
}

/// A HUD edit saved the shared style: push it with the profile settings.
fn notify_style_saved(app: &AppHandle) {
    if let Some(api) = app.state::<crate::auth::Shell>().active() {
        api.notify(crate::api::Change::ProfileSettings);
    }
}

/// `SUBTITLE_DELAY_MIN_MS` / `SUBTITLE_DELAY_MAX_MS` (`SubtitleAudioModels.kt:64-65`).
const SUBTITLE_DELAY_MIN_MS: i32 = -60_000;
const SUBTITLE_DELAY_MAX_MS: i32 = 60_000;

/// `PlayerTrackPreferenceStorage.desktop` key of a video's subtitle delay:
/// `"subtitle_delay_ms|$videoId"`, scoped to the profile (`PlayerTrackPreferenceStorage.desktop.kt:
/// 19, 72-82, 115-119`); blank ids are not stored.
fn subtitle_delay_key(video_id: &str) -> Option<String> {
    let id = video_id.trim();
    (!id.is_empty()).then(|| format!("subtitle_delay_ms|{id}"))
}

/// A stored delay, clamped like `saveSubtitleDelayMs`.
fn saved_subtitle_delay(raw: &str) -> Option<i32> {
    raw.trim()
        .parse::<i32>()
        .ok()
        .map(|delay| delay.clamp(SUBTITLE_DELAY_MIN_MS, SUBTITLE_DELAY_MAX_MS))
}

/// `PlayerTrackPreferenceStorage.saveSubtitleDelayMs(videoId, delayMs)`.
fn save_subtitle_delay(storage: Option<&(std::sync::Arc<nuvio_storage::Database>, String)>, delay: i32) {
    if let Some((db, key)) = storage {
        let clamped = delay.clamp(SUBTITLE_DELAY_MIN_MS, SUBTITLE_DELAY_MAX_MS);
        if db.set_setting(key, &clamped.to_string()).is_err() {
            log::warn!("Could not save the subtitle delay");
        }
    }
}
