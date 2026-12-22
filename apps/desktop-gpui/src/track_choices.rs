//! Stored per-profile, per catalog title, matching the original desktop key/shape.
//! No route URLs, external captions, device-global state, or automatic writes.
use super::{Arc, MpvSession, Ordering};
use nuvio_core::MpvTrack;
use nuvio_player::{
    languages::normalize_language_code,
    track_selection::{
        Track,
        persisted::{
            PersistedSubtitleType, PersistedTrackPreference, find_persisted_audio_track,
            find_persisted_subtitle_track, infer_forced_subtitle_track,
        },
    },
};
use nuvio_storage::{Database, StorageError, profile_setting_key};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

pub(super) struct Store {
    db: Arc<Database>,
    profile: i32,
    title: String,
    pub(super) active: Arc<AtomicBool>,
}

fn language(raw: &str) -> Option<String> {
    normalize_language_code(raw).filter(|name| {
        name.len() <= 24
            && !matches!(
                name.as_str(),
                "none" | "forced" | "device" | "unknown" | "und" | "default"
            )
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn label(raw: &str) -> Option<String> {
    let name = raw.trim();
    (!name.is_empty()
        && name.len() <= 96
        && name.chars().all(|ch| {
            ch.is_alphanumeric() || matches!(ch, ' ' | '(' | ')' | '[' | ']' | '_' | '-' | '.' | '+')
        }))
    .then(|| name.to_owned())
}

fn display_track(track: &MpvTrack) -> Track {
    let name = label(&track.label);
    let lang = language(&track.language);
    Track {
        id: track.id.clone(),
        forced: infer_forced_subtitle_track(name.as_deref(), lang.as_deref(), None, track.forced),
        label: name,
        language: lang,
    }
}

fn scoped_candidates(
    tracks: &[Track],
    saved_lang: Option<&str>,
    saved_label: Option<&str>,
    forced: Option<bool>,
) -> Vec<Track> {
    let lang = saved_lang.and_then(language);
    let name = saved_label.and_then(label);
    let eligible = |track: &&Track| {
        forced.is_none_or(|v| track.forced == v)
            && lang.as_ref().is_none_or(|expected| {
                nuvio_player::subtitle_matching::matches_language_code(track.language.as_deref(), expected)
            })
    };
    if let Some(name) = name.as_ref() {
        let exact: Vec<_> = tracks
            .iter()
            .filter(eligible)
            .filter(|t| {
                t.label
                    .as_deref()
                    .is_some_and(|other| other.eq_ignore_ascii_case(name))
            })
            .cloned()
            .collect();
        if !exact.is_empty() {
            return if exact.len() == 1 { exact } else { Vec::new() };
        }
    }
    if lang.is_some() {
        let same_language: Vec<_> = tracks.iter().filter(eligible).cloned().collect();
        if same_language.len() == 1 {
            return same_language;
        }
    }
    // A session-local numeric ID alone is not a stable track identity.
    Vec::new()
}

pub(super) fn restore_audio(tracks: &[Track], pref: &PersistedTrackPreference) -> Option<i32> {
    let candidates = scoped_candidates(
        tracks,
        pref.audio_language.as_deref(),
        pref.audio_name.as_deref(),
        None,
    );
    let index = find_persisted_audio_track(&candidates, pref)?;
    candidates[index].id.parse::<i32>().ok().filter(|n| *n > 0)
}
pub(super) fn restore_subtitle(tracks: &[Track], pref: &PersistedTrackPreference) -> Option<i32> {
    match pref.subtitle_type? {
        PersistedSubtitleType::Disabled => Some(-1),
        PersistedSubtitleType::Addon => None,
        PersistedSubtitleType::Internal => {
            let wants_forced = pref.subtitle_is_forced.unwrap_or_else(|| {
                infer_forced_subtitle_track(
                    pref.subtitle_name.as_deref(),
                    pref.subtitle_language.as_deref(),
                    None,
                    false,
                )
            });
            let candidates = scoped_candidates(
                tracks,
                pref.subtitle_language.as_deref(),
                pref.subtitle_name.as_deref(),
                Some(wants_forced),
            );
            let index = find_persisted_subtitle_track(&candidates, pref)?;
            candidates[index].id.parse::<i32>().ok().filter(|n| *n > 0)
        }
    }
}

impl Store {
    pub(super) fn new(db: Arc<Database>, profile: i32, title: &str) -> Option<Self> {
        (profile > 0 && nuvio_storage::valid_player_track_title_id(title)).then(|| Self {
            db,
            profile,
            title: title.into(),
            active: Arc::new(AtomicBool::new(true)),
        })
    }

    pub(super) fn read(&self) -> Option<PersistedTrackPreference> {
        let setting = profile_setting_key(&format!("player_track_preference|{}", self.title), self.profile);
        let raw = self.db.get_setting(&setting).ok().flatten()?;
        if raw.len() > 16 * 1024 {
            return None;
        }
        serde_json::from_str::<PersistedTrackPreference>(&raw)
            .ok()
            .filter(|pref| !pref.is_empty())
    }

    fn edit(&self, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        if !self.active.load(Ordering::Acquire) {
            return;
        }
        let _ = self
            .db
            .update_player_track_choice(self.profile, &self.title, |object| {
                if !self.active.load(Ordering::Acquire) {
                    return Err(StorageError::SessionClosed);
                }
                edit(object);
                Ok(())
            });
    }

    pub(super) fn remember_audio(&self, session: &MpvSession, id: i32) {
        if id <= 0 || session.string_or("aid", "").parse::<i32>() != Ok(id) {
            return;
        }
        let Some(track) = session
            .tracks("audio")
            .into_iter()
            .find(|t| !t.external && t.id.parse::<i32>() == Ok(id))
        else {
            return;
        };
        let track = display_track(&track);
        if track.label.is_none() && track.language.is_none() {
            return;
        }
        self.edit(|object| {
            object.insert("audioLanguage".into(), json!(track.language));
            object.insert("audioName".into(), json!(track.label));
            object.insert("audioTrackId".into(), json!(track.id));
        });
    }

    pub(super) fn remember_subtitle(&self, session: &MpvSession, id: i32) {
        let track = if id == -1 && session.string_or("sid", "") == "no" {
            None
        } else if id > 0 && session.string_or("sid", "").parse::<i32>() == Ok(id) {
            let Some(track) = session
                .tracks("sub")
                .into_iter()
                .find(|t| !t.external && t.id.parse::<i32>() == Ok(id))
            else {
                return;
            };
            let track = display_track(&track);
            if track.label.is_none() && track.language.is_none() {
                return;
            }
            Some(track)
        } else {
            return;
        };
        self.edit(|object| {
            for field in [
                "addonSubtitleId",
                "addonSubtitleUrl",
                "addonSubtitleItemId",
                "addonSubtitleAddonName",
            ] {
                object.remove(field);
            }
            let kind = if track.is_some() {
                PersistedSubtitleType::Internal
            } else {
                PersistedSubtitleType::Disabled
            };
            object.insert("subtitleType".into(), json!(kind));
            object.insert(
                "subtitleLanguage".into(),
                json!(track.as_ref().and_then(|t| t.language.clone())),
            );
            object.insert(
                "subtitleName".into(),
                json!(track.as_ref().and_then(|t| t.label.clone())),
            );
            object.insert("subtitleTrackId".into(), json!(track.as_ref().map(|t| &t.id)));
            object.insert("subtitleIsForced".into(), json!(track.as_ref().map(|t| t.forced)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reordering_uses_language_and_forced_identity_not_recycled_position() {
        let t = |id: &str, language: &str, forced| Track {
            id: id.into(),
            language: Some(language.into()),
            forced,
            label: None,
        };
        let pref = PersistedTrackPreference {
            audio_language: Some("fr".into()),
            audio_track_id: Some("1".into()),
            subtitle_language: Some("fr".into()),
            subtitle_track_id: Some("1".into()),
            subtitle_type: Some(PersistedSubtitleType::Internal),
            subtitle_is_forced: Some(false),
            ..Default::default()
        };
        assert_eq!(
            restore_audio(&[t("1", "en", false), t("2", "fr", false)], &pref),
            Some(2)
        );
        assert_eq!(
            restore_subtitle(&[t("1", "fr", true), t("3", "fr", false)], &pref),
            Some(3)
        );
        assert_eq!(restore_subtitle(&[t("1", "fr", true)], &pref), None);
        assert_eq!(
            restore_subtitle(&[t("1", "fr", false), t("2", "fr", false)], &pref),
            None
        );
        let mut off = pref;
        off.subtitle_type = Some(PersistedSubtitleType::Disabled);
        assert_eq!(restore_subtitle(&[], &off), Some(-1));
        off.subtitle_type = Some(PersistedSubtitleType::Addon);
        off.addon_subtitle_url = Some("https://unused.invalid/caption".into());
        assert_eq!(restore_subtitle(&[], &off), None);
    }

    #[test]
    fn title_profiles_and_retired_writers_do_not_alias() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        assert!(Store::new(db.clone(), 1, "movie_2").is_none());
        assert!(Store::new(db.clone(), 1, "https://unused.invalid/movie").is_none());
        let store = Store::new(db.clone(), 1, "movie").unwrap();
        let other = Store::new(db, 2, "movie").unwrap();
        store.edit(|record| {
            record.insert("audioLanguage".into(), json!("fr"));
            record.insert("preservedUnknown".into(), json!(true));
        });
        store.active.store(false, Ordering::Release);
        store.edit(|record| {
            record.insert("audioLanguage".into(), json!("es"));
        });
        assert_eq!(store.read().unwrap().audio_language.as_deref(), Some("fr"));
        assert!(other.read().is_none());
    }
}
