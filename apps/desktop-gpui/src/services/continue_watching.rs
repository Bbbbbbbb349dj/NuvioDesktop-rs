//! Native Home rows derived from the active profile; cache never grants playback authorization.
use super::{Data, Result, err};
use nuvio_core::meta::MetaDetails;
use nuvio_storage::profile_setting_key;
use nuvio_trackers::{
    ContinueWatchingItem,
    preferences::{self, ClickAction, ContinueWatchingPreferences, SectionStyle, SortMode},
    progress::is_series_like,
    tracking::{self, TrackingProviderId, WatchProgressSource},
};

#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) prefs: ContinueWatchingPreferences,
    pub(crate) poster: nuvio_core::PosterCardStyle,
    pub(crate) items: Vec<ContinueWatchingItem>,
    pub(crate) upcoming: Vec<ContinueWatchingItem>,
}

impl Rows {
    /// When the next of the episodes shown airs, which changes its card.
    pub(crate) fn next_release(&self, now: i64) -> Option<i64> {
        self.items
            .iter()
            .chain(&self.upcoming)
            .filter_map(|item| {
                nuvio_core::release_date::parse_episode_release_epoch_ms_in(
                    item.released.as_deref(),
                    &nuvio_core::release_date::SystemZone,
                )
            })
            .filter(|at| *at > now)
            .min()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Setting {
    Visible(bool),
    Style(SectionStyle),
    Thumbnails(bool),
    Spoilers(bool),
    Unaired(bool),
    Furthest(bool),
    Sort(SortMode),
    Click(ClickAction),
    ResumePrompt(bool),
}

impl Data {
    pub(crate) fn continue_preferences(&self) -> Result<ContinueWatchingPreferences> {
        let raw = self
            .db
            .get_setting(&profile_setting_key(preferences::STORAGE_KEY, self.profile))
            .map_err(err)?;
        Ok(ContinueWatchingPreferences::from_payload(raw.as_deref()))
    }

    pub(crate) fn set_continue_preference(&self, setting: Setting) -> Result<ContinueWatchingPreferences> {
        let key = profile_setting_key(preferences::STORAGE_KEY, self.profile);
        let raw = self.db.get_setting(&key).map_err(err)?;
        let mut values = raw
            .as_deref()
            .map(serde_json::from_str::<serde_json::Map<String, serde_json::Value>>)
            .transpose()
            .map_err(|_| "The saved Continue Watching preferences could not be read.")?
            .unwrap_or_default();
        let (field, value) = match setting {
            Setting::Visible(v) => ("isVisible", serde_json::json!(v)),
            Setting::Style(v) => ("style", serde_json::json!(v)),
            Setting::Thumbnails(v) => ("use_episode_thumbnails_in_cw", serde_json::json!(v)),
            Setting::Spoilers(v) => ("blur_continue_watching_next_up", serde_json::json!(v)),
            Setting::Unaired(v) => ("show_unaired_next_up", serde_json::json!(v)),
            Setting::Furthest(v) => ("upNextFromFurthestEpisode", serde_json::json!(v)),
            Setting::Sort(v) => ("sort_mode", serde_json::json!(v)),
            Setting::Click(v) => ("click_action", serde_json::json!(v)),
            Setting::ResumePrompt(v) => ("showResumePromptOnLaunch", serde_json::json!(v)),
        };
        values.insert(field.to_owned(), value);
        let raw = serde_json::Value::Object(values).to_string();
        self.db.set_setting(&key, &raw).map_err(err)?;
        Ok(ContinueWatchingPreferences::from_payload(Some(&raw)))
    }

    /// Where progress is kept: the chosen tracking service while it is connected, else this profile.
    pub(crate) fn watch_progress_source(&self) -> Result<WatchProgressSource> {
        let read = |key: &str| {
            self.db
                .get_setting(&profile_setting_key(key, self.profile))
                .map_err(err)
        };
        let raw = match read(tracking::TRAKT_SETTINGS_STORAGE_KEY)? {
            Some(raw) => raw,
            // A profile without saved settings has never chosen a service.
            None => match read("tracking_settings")? {
                Some(raw) => raw,
                None => return Ok(WatchProgressSource::NuvioSync),
            },
        };
        let requested = tracking::TrackingSettings::decode(Some(&raw)).watch_progress_source;
        let connected = self.saved_tracking_status()?;
        Ok(tracking::effective_watch_progress_source(
            requested,
            |provider| match provider {
                TrackingProviderId::Trakt => connected.trakt,
                TrackingProviderId::Simkl => connected.simkl,
                TrackingProviderId::MdbList => connected.mdblist,
            },
        ))
    }

    /// Whether the app picks the source of a title nobody has watched yet.
    pub(crate) fn chooses_sources(&self) -> bool {
        self.auto_play(&MetaDetails::default(), "").is_some()
    }

    /// Playing or marking a title again brings back its Next Up card.
    pub(crate) fn clear_next_up_dismissal(&self, id: &str) -> Result<()> {
        let mut prefs = self.continue_preferences()?;
        if prefs.remove_dismissed_for_content(id) {
            self.store_dismissals(&prefs)?;
        }
        Ok(())
    }

    /// Writes only the dismissals, so that settings this app does not know stay as they are.
    pub(super) fn store_dismissals(&self, prefs: &ContinueWatchingPreferences) -> Result<()> {
        let key = profile_setting_key(preferences::STORAGE_KEY, self.profile);
        let mut raw = self
            .db
            .get_setting(&key)
            .map_err(err)?
            .as_deref()
            .map(serde_json::from_str::<serde_json::Map<String, serde_json::Value>>)
            .transpose()
            .map_err(err)?
            .unwrap_or_default();
        raw.insert(
            "dismissedNextUpKeys".into(),
            serde_json::json!(prefs.dismissed_next_up_keys),
        );
        self.db
            .set_setting(&key, &serde_json::Value::Object(raw).to_string())
            .map_err(err)
    }

    /// The rows of the source that keeps this profile's progress. What they miss is looked up, and
    /// `Event::Changed` says when to read them again. `refresh` asks again for series that had no
    /// next episode.
    pub(crate) fn continue_watching(&self, refresh: bool) -> Result<Rows> {
        self.show_watched_posters(&self.shown_history()?);
        let prefs = self.continue_preferences()?;
        if !prefs.is_visible {
            return Ok(Rows {
                prefs,
                ..Rows::default()
            });
        }
        let style = self
            .db
            .get_setting(&profile_setting_key("poster_card_style", self.profile))
            .map_err(err)?;
        let rows = self.tracking().continue_watching(refresh);
        Ok(Rows {
            poster: nuvio_core::PosterCardStyle::decode(style.as_deref()),
            prefs,
            items: rows.items,
            upcoming: rows.upcoming,
        })
    }

    /// Whether a card is still one of the rows, so that its menu can act on it.
    pub(crate) fn has_card(&self, item: &ContinueWatchingItem) -> bool {
        self.continue_watching(false).is_ok_and(|rows| {
            rows.items
                .iter()
                .chain(&rows.upcoming)
                .any(|row| same_item(row, item))
        })
    }

    pub(crate) async fn mark_continue_watched(&self, item: &ContinueWatchingItem) -> Result<Rows> {
        let tracking = self.tracking();
        tracking
            .mark_card_watched(&item.parent_meta_id, &item.video_id)
            .await?;
        self.continue_watching(false)
    }

    /// The whole title goes, or another episode in progress would take its place.
    pub(crate) async fn remove_continue_item(&self, item: &ContinueWatchingItem) -> Result<Rows> {
        let tracking = self.tracking();
        tracking
            .remove_card(&item.parent_meta_id, item.is_next_up)
            .await?;
        self.continue_watching(false)
    }
}

pub(crate) fn same_item(a: &ContinueWatchingItem, b: &ContinueWatchingItem) -> bool {
    a.parent_meta_id == b.parent_meta_id
        && a.parent_meta_type == b.parent_meta_type
        && a.video_id == b.video_id
        && a.season_number == b.season_number
        && a.episode_number == b.episode_number
        && a.is_next_up == b.is_next_up
}

/// Prefer the stored ID, then match the exact season and episode when a current addon replaced
/// its episode IDs. Never fall through to a different or first episode.
pub(crate) fn target(meta: &MetaDetails, item: &ContinueWatchingItem) -> Result<String> {
    if !is_series_like(&item.parent_meta_type, true) {
        return Ok(if item.video_id.trim().is_empty() {
            meta.id.clone()
        } else {
            item.video_id.clone()
        });
    }
    meta.videos
        .iter()
        .find(|e| {
            !item.video_id.trim().is_empty()
                && e.id == item.video_id
                && item.season_number.is_none_or(|s| e.season == Some(s))
                && item.episode_number.is_none_or(|n| e.episode == Some(n))
        })
        .or_else(|| {
            let (season, number) = (item.season_number?, item.episode_number?);
            let mut matching = meta
                .videos
                .iter()
                .filter(|e| e.season == Some(season) && e.episode == Some(number) && !e.id.trim().is_empty());
            let found = matching.next()?;
            matching.next().is_none().then_some(found)
        })
        .map(|v| v.id.clone())
        .ok_or_else(|| "The exact saved episode is not available from this source.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::now;
    use futures::executor::block_on;
    use nuvio_core::meta::MetaVideo;
    use nuvio_trackers::WatchedState;
    use nuvio_trackers::{WatchProgressEntry, WatchProgressState};
    use std::sync::Arc;

    #[test]
    fn interrupted_launch_is_one_shot_scoped_and_respects_profile_preference() {
        use crate::services::resume_launch::Marker;
        use nuvio_trackers::WatchProgressPlaybackSession;
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let local = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 1).unwrap();
        let mut row = WatchProgressEntry::new("movie", "fixture-title", "movie", "fixture-video", "Fixture");
        row.last_position_ms = 25_000;
        row.duration_ms = 120_000;
        row.last_updated_epoch_ms = now();
        for profile in [1, 2] {
            db.update_watch_progress(profile, |_| {
                let mut state = WatchProgressState::default();
                state.apply_external_progress(vec![row.clone()]);
                (Some(state.encode()), ())
            })
            .unwrap();
        }
        let session = WatchProgressPlaybackSession {
            profile_id: 1,
            parent_meta_type: "movie".into(),
            parent_meta_id: "fixture-title".into(),
            video_id: "fixture-video".into(),
            poster: Some("https://fixture.invalid/private-poster.png".into()),
            provider_name: Some("Synthetic non-identity".into()),
            ..Default::default()
        };
        assert!(local.consume_interrupted_playback().unwrap().is_none());
        let marker_key = profile_setting_key("gpui_resume_launch", 1);
        assert!(db.get_setting(&marker_key).unwrap().is_none());
        let older = Marker::from_session(&session).unwrap();
        let current = Marker::from_session(&session).unwrap();
        assert!(local.mark_interrupted_playback(&older).unwrap());
        assert!(local.mark_interrupted_playback(&current).unwrap());
        let serialized = db
            .get_setting(&profile_setting_key("gpui_resume_launch", 1))
            .unwrap()
            .unwrap();
        let marker: serde_json::Value = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            marker.as_object().unwrap().keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["profile", "token", "kind", "parent", "video", "season", "episode"])
        );
        assert!(!serialized.contains("private-poster"));
        assert!(!serialized.contains("Synthetic non-identity"));
        local.clear_interrupted_playback(&older).unwrap();
        assert!(other.consume_interrupted_playback().unwrap().is_none());
        assert!(other.mark_interrupted_playback(&current).is_err());
        local.set_continue_preference(Setting::ResumePrompt(false)).unwrap();
        assert!(local.consume_interrupted_playback().unwrap().is_none());
        local.set_continue_preference(Setting::ResumePrompt(true)).unwrap();
        assert_eq!(
            local.consume_interrupted_playback().unwrap().unwrap().item.video_id,
            "fixture-video"
        );
        assert!(local.consume_interrupted_playback().unwrap().is_none());
        assert!(db.get_setting(&marker_key).unwrap().is_none());
        local.mark_interrupted_playback(&current).unwrap();
        local.clear_interrupted_playback(&current).unwrap();
        assert!(local.consume_interrupted_playback().unwrap().is_none());
        assert_eq!(other.progress().unwrap().entries().len(), 1);
    }

    #[test]
    fn confirmed_continue_removal_drops_the_whole_title_of_this_profile_only() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let local = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let make = |episode: i32| {
            let video = format!("fixture-series:1:{episode}");
            let mut item = WatchProgressEntry::new("series", "fixture-series", "series", &video, "Fixture");
            item.last_position_ms = 25_000;
            item.duration_ms = 120_000;
            item.last_updated_epoch_ms = now();
            item.season_number = Some(1);
            item.episode_number = Some(episode);
            item
        };
        let one = make(1);
        let two = make(2);
        for profile in [1, 2] {
            db.update_watch_progress(profile, |_| {
                let mut state = WatchProgressState::default();
                state.apply_external_progress(vec![one.clone(), two.clone()]);
                (Some(state.encode()), ())
            })
            .unwrap();
        }
        let card = local
            .continue_watching(false)
            .unwrap()
            .items
            .into_iter()
            .next()
            .unwrap();
        assert!(local.has_card(&card));
        assert_eq!(local.progress().unwrap().entries().len(), 2);
        block_on(local.remove_continue_item(&card)).unwrap();
        assert!(local.progress().unwrap().entries().is_empty());
        assert_eq!(other.progress().unwrap().entries().len(), 2);
        assert!(!local.has_card(&card) && other.has_card(&card));
    }

    #[test]
    fn continue_mark_watched_preserves_episode_identity_and_profile_scope() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let local = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let make = |episode: i32| {
            let video = format!("fixture-series:1:{episode}");
            let mut item = WatchProgressEntry::new("series", "fixture-series", "series", &video, "Fixture");
            item.last_position_ms = 25_000;
            item.duration_ms = 120_000;
            item.last_updated_epoch_ms = now();
            item.season_number = Some(1);
            item.episode_number = Some(episode);
            item.episode_title = Some(format!("Fixture episode {episode}"));
            item.background = Some("https://fixture.invalid/poster.png".into());
            item
        };
        let one = make(1);
        let two = make(2);
        for profile in [1, 2] {
            db.update_watch_progress(profile, |_| {
                let mut state = WatchProgressState::default();
                state.apply_external_progress(vec![one.clone(), two.clone()]);
                (Some(state.encode()), ())
            })
            .unwrap();
        }
        let card = local
            .continue_watching(false)
            .unwrap()
            .items
            .into_iter()
            .next()
            .unwrap();
        assert!(local.has_card(&card));
        assert_eq!(local.progress().unwrap().entries().len(), 2);
        block_on(local.mark_continue_watched(&card)).unwrap();
        let episode = card.episode_number.unwrap();
        let sibling = if episode == 1 { 2 } else { 1 };
        let marks = WatchedState::decode(db.watched_payload(1).unwrap().as_deref());
        assert!(marks.is_watched("fixture-series", "series", Some(1), Some(episode)));
        assert!(!marks.is_watched("fixture-series", "series", Some(1), Some(sibling)));
        assert!(
            WatchedState::decode(db.watched_payload(2).unwrap().as_deref())
                .items()
                .is_empty()
        );
        let items = marks.items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, format!("Fixture episode {episode}"));
        assert_eq!(items[0].video_id.as_deref(), Some(card.video_id.as_str()));
        assert_eq!(
            items[0].poster.as_deref(),
            Some("https://fixture.invalid/poster.png")
        );
        let remaining = local.progress().unwrap().entries();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].episode_number, Some(sibling));
        assert_eq!(other.progress().unwrap().entries().len(), 2);
    }

    #[test]
    fn exact_episode_prevents_wrong_season_and_ambiguous_fallback() {
        let series = WatchProgressEntry::new("series", "tt1", "series", "reused-id", "Series");
        let mut item = series.to_continue_watching_item();
        item.season_number = Some(2);
        item.episode_number = Some(1);
        let mut meta = MetaDetails {
            kind: "series".into(),
            id: "tt1".into(),
            videos: vec![
                MetaVideo {
                    id: "reused-id".into(),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                },
                MetaVideo {
                    id: "new-id".into(),
                    season: Some(2),
                    episode: Some(1),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(target(&meta, &item).unwrap(), "new-id");
        let mut duplicate = meta.videos[1].clone();
        duplicate.id = "another".into();
        meta.videos.push(duplicate);
        assert!(target(&meta, &item).is_err());
    }

    #[test]
    fn the_style_belongs_to_the_profile_and_other_fields_stay() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db.clone(), 1, 1).unwrap();
        let b = Data::new(db.clone(), 2, 1).unwrap();
        let key = profile_setting_key(preferences::STORAGE_KEY, 1);
        db.set_setting(
            &key,
            r#"{"dismissedNextUpKeys":["tt-dismissed"],"future":{"retain":true}}"#,
        )
        .unwrap();
        let pref = a
            .set_continue_preference(Setting::Style(SectionStyle::Poster))
            .unwrap();
        assert_eq!(pref.style, SectionStyle::Poster);
        assert!(pref.is_dismissed("tt-dismissed"));
        assert_eq!(b.continue_preferences().unwrap().style, SectionStyle::Card);
        assert!(db.get_setting(&key).unwrap().unwrap().contains("retain"));
    }

    #[test]
    fn the_rows_know_when_their_next_episode_airs() {
        let card = |released: &str| {
            let mut item = WatchProgressEntry::new("series", "tt1", "series", "tt1:1:2", "Fixture")
                .to_continue_watching_item();
            item.released = Some(released.into());
            item
        };
        let rows = Rows {
            items: vec![card("2020-01-01T10:00:00Z"), card("2020-01-03T10:00:00Z")],
            upcoming: vec![card("2020-01-02T10:00:00Z")],
            ..Default::default()
        };
        assert_eq!(rows.next_release(1_577_880_000_000), Some(1_577_959_200_000));
        assert_eq!(rows.next_release(1_700_000_000_000), None);
    }
}
