//! Native Home rows derived from the active profile; cache never grants playback authorization.
use super::{Data, Result, err, now, tracking_cache::CacheStatus};
use futures::StreamExt;
use nuvio_core::meta::MetaDetails;
use nuvio_storage::profile_setting_key;
use nuvio_trackers::{
    ContinueWatchingItem, WatchedState,
    continue_watching::{HOME_MAX_RECENT_PROGRESS_ITEMS, merge_home_items_with_cache},
    next_up::{NextUpCache, Seed, has_usable_next_up_metadata, retry_delay_ms, seeds},
    preferences::{self, ClickAction, ContinueWatchingPreferences, SectionStyle, SortMode},
    progress::is_series_like,
    tracking::{self, TrackingProviderId, WatchProgressSource},
};
use std::{sync::Mutex, time::Duration};
use tokio::sync::mpsc::Sender;

/// Cards that were found show after this long at the latest, while others are still looked up.
const FOUND: Duration = Duration::from_millis(400);
const LOOKUPS_AT_ONCE: usize = 4;
/// One change of the saved Next Up cards at a time, as each reads all of them and writes them back.
static CARDS: Mutex<()> = Mutex::new(());
const MOST_CACHED: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) local: bool,
    pub(crate) prefs: ContinueWatchingPreferences,
    pub(crate) poster: nuvio_core::PosterCardStyle,
    pub(crate) items: Vec<ContinueWatchingItem>,
    pub(crate) upcoming: Vec<ContinueWatchingItem>,
    pub(crate) lookup: Option<Lookup>,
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

/// Series in progress, some of which have no card for their next episode yet.
#[derive(Clone)]
pub(crate) struct Lookup {
    source: &'static str,
    candidates: Vec<Seed>,
    show_unaired: bool,
    pending: Vec<Seed>,
}
impl Lookup {
    /// Whether this asks for what `other` asked for already.
    pub(crate) fn repeats(&self, other: &Self) -> bool {
        self.source == other.source
            && self.show_unaired == other.show_unaired
            && self.candidates == other.candidates
    }
    pub(crate) fn is_done(&self) -> bool {
        self.pending.is_empty()
    }
}

/// What a series' details say comes next: a card, or nothing.
type Found = (Seed, Option<(i64, ContinueWatchingItem)>);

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

    /// Update the native local Next Up cache from verified metadata already used to play this
    /// series. No new addon request, provider credentials or stream URL is persisted here.
    pub(crate) fn remember_completed_series(&self, meta: &MetaDetails, video: &str) -> Result<bool> {
        if !is_series_like(&meta.kind, true) {
            return Ok(false);
        }
        let entries = self.progress()?.entries();
        if !entries.iter().any(|entry| {
            entry.parent_meta_id == meta.id
                && entry.video_id == video
                && entry.should_use_as_completed_seed_for_continue_watching()
        }) {
            return Ok(false);
        }
        if !self.watch_progress_source()?.owns_completed_history_projection() {
            self.note_finished_series(meta)?;
        }
        let watched =
            WatchedState::decode(self.db.watched_payload(self.profile).map_err(err)?.as_deref()).items();
        let prefs = self.continue_preferences()?;
        let candidates = seeds(&entries, &watched, prefs.up_next_from_furthest_episode);
        let Some(seed) = candidates
            .iter()
            .find(|seed| seed.id == meta.id && seed.kind == meta.kind)
        else {
            return Ok(false);
        };
        let _alone = CARDS.lock().unwrap_or_else(|broken| broken.into_inner());
        let key = profile_setting_key("cw_enrichment_cache_nuvio_sync", self.profile);
        let old = self.db.get_setting(&key).map_err(err)?;
        let mut cache: NextUpCache = match old.as_deref() {
            Some(data) if data.len() <= MOST_CACHED => {
                serde_json::from_str(data).map_err(|_| "The saved Next Up cache could not be read.")?
            }
            Some(_) => return Err("The saved Next Up cache is too large.".into()),
            None => NextUpCache::default(),
        };
        let timestamp = now();
        let restored = cache.fallback_item(seed, timestamp, true);
        let Ok(next) = seed.resolve_candidate(
            meta,
            &nuvio_core::release_date::today_iso_date(),
            timestamp,
            true,
            restored.as_ref(),
        ) else {
            return Ok(false);
        };
        let mut previous = cache.restore(&candidates, timestamp, true, false, |_| false);
        previous.retain(|(_, item)| item.parent_meta_id != meta.id || item.parent_meta_type != meta.kind);
        previous.extend(next);
        if cache.replace(&candidates, &previous, timestamp) {
            let raw = serde_json::to_string(&cache).map_err(err)?;
            self.db.set_setting(&key, &raw).map_err(err)?;
        }
        Ok(true)
    }

    pub(crate) fn continue_watching(&self) -> Result<Rows> {
        let history = WatchedState::decode(self.db.watched_payload(self.profile).map_err(err)?.as_deref());
        self.show_watched_posters(&history);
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
        let poster = nuvio_core::PosterCardStyle::decode(style.as_deref());
        let mut entries = self.progress()?.entries();
        let mut watched = history.items();
        let mut source = "nuvio_sync";
        // Never reconstruct a provider's active progress set from a stale enrichment cache.
        if let Ok(offline) = self.offline_tracking()
            && let Some(progress) = offline.progress.filter(|p| p.status == CacheStatus::Cached)
        {
            source = progress.provider.storage_id();
            entries = progress.rows;
            watched = offline
                .watched
                .filter(|p| p.provider == progress.provider && p.status == CacheStatus::Cached)
                .map(|w| w.rows)
                .unwrap_or_default();
        }
        let raw = self
            .db
            .get_setting(&profile_setting_key(
                &format!("cw_enrichment_cache_{source}"),
                self.profile,
            ))
            .map_err(err)?;
        let cache: NextUpCache = raw
            .as_deref()
            .filter(|raw| raw.len() <= MOST_CACHED)
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();
        let timestamp = now();
        let mut candidates = seeds(&entries, &watched, prefs.up_next_from_furthest_episode);
        candidates.retain(|seed| !prefs.is_dismissed(&seed.id));
        let next = cache.restore(&candidates, timestamp, prefs.show_unaired_next_up, true, |id| {
            prefs.is_dismissed(id)
        });
        let merged = merge_home_items_with_cache(&entries, &cache.in_progress_by_key(), &next);
        // A service that numbers episodes its own way needs its own tracker for this.
        let lookup = matches!(source, "nuvio_sync" | "simkl").then(|| Lookup {
            source,
            show_unaired: prefs.show_unaired_next_up,
            pending: candidates
                .iter()
                .filter(|seed| {
                    !next
                        .iter()
                        .any(|(_, item)| item.parent_meta_id == seed.id && has_usable_next_up_metadata(item))
                })
                .cloned()
                .collect(),
            candidates,
        });
        let sorted = preferences::sort_items(merged, prefs.sort_mode, timestamp);
        let (items, upcoming) = preferences::split_upcoming(sorted, prefs.sort_mode, timestamp);
        Ok(Rows {
            local: source == "nuvio_sync",
            prefs,
            poster,
            items,
            upcoming,
            lookup,
        })
    }

    /// Finds the next episode of every series that has no card for it (`resolveNextUp`), and says so
    /// through `tx` whenever there are new ones.
    pub(crate) async fn look_up_next(self, lookup: Lookup, tx: Sender<()>) {
        let mut pending = lookup.pending.clone();
        for attempt in 0.. {
            pending = self.look_up_batch(&lookup, pending, &tx).await;
            if pending.is_empty() {
                break;
            }
            let Some(delay) = retry_delay_ms(attempt, true) else {
                break;
            };
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
    }

    /// Returns the series whose details did not arrive. The release also marks a series without a next
    /// episode as watched here. That mark would go to the account without anyone asking for it, so
    /// only watching or marking an episode makes it.
    async fn look_up_batch(&self, lookup: &Lookup, pending: Vec<Seed>, tx: &Sender<()>) -> Vec<Seed> {
        let mut answers = futures::stream::iter(pending)
            .map(|seed| async move { (self.meta(&seed.kind, &seed.id).await, seed) })
            .buffer_unordered(LOOKUPS_AT_ONCE);
        let (mut found, mut failed) = (Vec::new(), Vec::new());
        let mut deadline = tokio::time::Instant::now() + FOUND;
        loop {
            let answer = if found.is_empty() {
                answers.next().await
            } else {
                match tokio::time::timeout_at(deadline, answers.next()).await {
                    Ok(answer) => answer,
                    Err(_) => {
                        self.publish_next(lookup, &mut found, tx).await;
                        continue;
                    }
                }
            };
            let Some((meta, seed)) = answer else { break };
            let Ok(meta) = meta else {
                failed.push(seed);
                continue;
            };
            let next = seed.resolve_candidate(
                &meta,
                &nuvio_core::release_date::today_iso_date(),
                now(),
                lookup.show_unaired,
                None,
            );
            match next {
                Ok(next) => {
                    if found.is_empty() {
                        deadline = tokio::time::Instant::now() + FOUND;
                    }
                    found.push((seed, next));
                }
                Err(_) => failed.push(seed),
            }
        }
        self.publish_next(lookup, &mut found, tx).await;
        failed
    }

    async fn publish_next(&self, lookup: &Lookup, found: &mut Vec<Found>, tx: &Sender<()>) {
        let found = std::mem::take(found);
        if self.store_next(lookup, found).unwrap_or(false) {
            let _ = tx.send(()).await;
        }
    }

    /// Adds cards to the saved ones. Returns whether that changed any.
    fn store_next(&self, lookup: &Lookup, found: Vec<Found>) -> Result<bool> {
        if found.is_empty() {
            return Ok(false);
        }
        let _alone = CARDS.lock().unwrap_or_else(|broken| broken.into_inner());
        let key = profile_setting_key(&format!("cw_enrichment_cache_{}", lookup.source), self.profile);
        let mut cache: NextUpCache = self
            .db
            .get_setting(&key)
            .map_err(err)?
            .filter(|raw| raw.len() <= MOST_CACHED)
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let stamp = now();
        let mut cards = cache.restore(&lookup.candidates, stamp, lookup.show_unaired, true, |_| false);
        for (seed, next) in found {
            cards.retain(|(_, card)| card.parent_meta_id != seed.id);
            cards.extend(next.filter(|_| cards.len() < HOME_MAX_RECENT_PROGRESS_ITEMS));
        }
        let changed = cache.replace(&lookup.candidates, &cards, stamp);
        if changed {
            let raw = serde_json::to_string(&cache).map_err(err)?;
            self.db.set_setting(&key, &raw).map_err(err)?;
        }
        Ok(changed)
    }
}

#[derive(Clone)]
pub(crate) enum Removal {
    Progress(Box<nuvio_trackers::WatchProgressEntry>),
    NextUp,
}

pub(crate) fn same_item(a: &ContinueWatchingItem, b: &ContinueWatchingItem) -> bool {
    a.parent_meta_id == b.parent_meta_id
        && a.parent_meta_type == b.parent_meta_type
        && a.video_id == b.video_id
        && a.season_number == b.season_number
        && a.episode_number == b.episode_number
        && a.is_next_up == b.is_next_up
}

impl Data {
    pub(crate) fn continue_removal(&self, item: &ContinueWatchingItem) -> Result<Option<Removal>> {
        let rows = self.continue_watching()?;
        if !rows.local
            || !rows
                .items
                .iter()
                .chain(&rows.upcoming)
                .any(|p| same_item(p, item))
        {
            return Ok(None);
        }
        if item.is_next_up {
            return Ok(Some(Removal::NextUp));
        }
        let entries = self.progress()?.entries();
        let mut exact = entries.into_iter().filter(|e| {
            e.is_in_progress_for_continue_watching() && same_item(&e.to_continue_watching_item(), item)
        });
        let found = exact.next();
        Ok(found
            .filter(|_| exact.next().is_none())
            .map(|e| Removal::Progress(Box::new(e))))
    }

    pub(crate) fn mark_continue_watched(
        &self,
        item: &ContinueWatchingItem,
        selected: &Removal,
    ) -> Result<Rows> {
        let stale = || String::from("This Continue Watching item changed. Open its actions again.");
        let current = self.continue_removal(item)?.ok_or_else(stale)?;
        if preferences::is_upcoming(item, now())
            || item.is_watched
            || !matches!(
                (selected, &current),
                (Removal::Progress(_), Removal::Progress(_)) | (Removal::NextUp, Removal::NextUp)
            )
            || is_series_like(&item.parent_meta_type, true)
                && item.season_number.zip(item.episode_number).is_none()
        {
            return Err(stale());
        }
        let watched_item = nuvio_trackers::watched::continue_watching_watched_item(item);
        let updated = self
            .db
            .update_watched_with_progress(self.profile, |w, p| {
                let mut watched = WatchedState::decode(w);
                let mut progress = nuvio_trackers::WatchProgressState::decode(p);
                let updated_progress = match selected {
                    Removal::Progress(exact) if progress.remove_confirmed_history_entry(exact) => {
                        Some(progress.encode())
                    }
                    Removal::Progress(_) => return (None, None, false),
                    Removal::NextUp => None,
                };
                watched.mark(std::slice::from_ref(&watched_item), now());
                (Some(watched.encode()), updated_progress, true)
            })
            .map_err(err)?;
        if !updated {
            return Err(stale());
        }
        self.continue_watching()
    }

    pub(crate) fn remove_continue_item(
        &self,
        item: &ContinueWatchingItem,
        selected: &Removal,
    ) -> Result<Rows> {
        let stale = || String::from("This Continue Watching item changed. Open its actions again.");
        let current = self.continue_removal(item)?.ok_or_else(stale)?;
        match (selected, current) {
            (Removal::Progress(exact), Removal::Progress(_)) => {
                let changed = self
                    .db
                    .update_watch_progress(self.profile, |raw| {
                        let mut state = nuvio_trackers::WatchProgressState::decode(raw);
                        // The whole title goes, or another episode in progress would take its place.
                        let removed = state.entries().contains(exact)
                            && !state
                                .remove_progress(&exact.parent_meta_id, None, None)
                                .is_empty();
                        (removed.then(|| state.encode()), removed)
                    })
                    .map_err(err)?;
                if !changed {
                    return Err(stale());
                }
            }
            (Removal::NextUp, Removal::NextUp) => {
                let mut prefs = self.continue_preferences()?;
                if !prefs.add_dismissed(&item.parent_meta_id) {
                    return Err(stale());
                }
                self.store_dismissals(&prefs)?;
            }
            _ => return Err(stale()),
        }
        self.continue_watching()
    }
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
    use nuvio_core::meta::MetaVideo;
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
            .continue_watching()
            .unwrap()
            .items
            .into_iter()
            .next()
            .unwrap();
        let selected = local.continue_removal(&card).unwrap().unwrap();
        assert_eq!(local.progress().unwrap().entries().len(), 2);
        local.remove_continue_item(&card, &selected).unwrap();
        assert!(local.progress().unwrap().entries().is_empty());
        assert_eq!(other.progress().unwrap().entries().len(), 2);
        assert!(local.remove_continue_item(&card, &selected).is_err());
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
            .continue_watching()
            .unwrap()
            .items
            .into_iter()
            .next()
            .unwrap();
        let selected = local.continue_removal(&card).unwrap().unwrap();
        assert_eq!(local.progress().unwrap().entries().len(), 2);
        local.mark_continue_watched(&card, &selected).unwrap();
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
    fn profile_scoped_styles_and_real_cache_restore_for_matching_seed_only() {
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

        let mut row = WatchProgressEntry::new("series", "tt1", "series", "ep1", "Fixture series");
        row.season_number = Some(1);
        row.episode_number = Some(1);
        row.duration_ms = 80_000;
        row.last_position_ms = 80_000;
        row.is_completed = true;
        row.last_updated_epoch_ms = now() - 3_600_000;
        let mut state = WatchProgressState::default();
        state.apply_playback(row.clone(), false);
        db.update_watch_progress(1, |_| (Some(state.encode()), ()))
            .unwrap();
        let meta = MetaDetails {
            kind: "series".into(),
            id: "tt1".into(),
            name: "Fixture series".into(),
            background: Some("https://synthetic.invalid/series.png".into()),
            videos: vec![
                MetaVideo {
                    id: "ep1".into(),
                    title: "Episode 1".into(),
                    season: Some(1),
                    episode: Some(1),
                    available: true,
                    ..Default::default()
                },
                MetaVideo {
                    id: "ep2".into(),
                    title: "Episode 2".into(),
                    season: Some(1),
                    episode: Some(2),
                    available: true,
                    released: Some("2099-12-01T12:00:00Z".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(!b.remember_completed_series(&meta, "ep1").unwrap());
        assert!(a.remember_completed_series(&meta, "ep1").unwrap());
        let raw = db
            .get_setting(&profile_setting_key("cw_enrichment_cache_nuvio_sync", 1))
            .unwrap()
            .unwrap();
        db.set_setting(&profile_setting_key("cw_enrichment_cache_nuvio_sync", 2), &raw)
            .unwrap();
        a.set_continue_preference(Setting::Sort(SortMode::SplitUpcoming))
            .unwrap();
        let rows = a.continue_watching().unwrap();
        assert!(rows.items.is_empty());
        assert_eq!(rows.upcoming[0].video_id, "ep2");
        assert!(b.continue_watching().unwrap().upcoming.is_empty());
        a.set_continue_preference(Setting::Unaired(false)).unwrap();
        assert!(a.continue_watching().unwrap().upcoming.is_empty());
    }

    #[test]
    fn a_series_watched_elsewhere_gets_its_next_episode_from_its_details() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = Data::new(db.clone(), 1, 1).unwrap();
        let mut seen = WatchProgressEntry::new("series", "tt1", "series", "tt1:1:1", "Fixture");
        (seen.season_number, seen.episode_number) = (Some(1), Some(1));
        (seen.last_position_ms, seen.duration_ms) = (100_000, 100_000);
        (seen.last_updated_epoch_ms, seen.is_completed) = (now(), true);
        db.update_watch_progress(1, |_| {
            let mut state = WatchProgressState::default();
            state.apply_external_progress(vec![seen.clone()]);
            (Some(state.encode()), ())
        })
        .unwrap();
        let rows = data.continue_watching().unwrap();
        assert!(rows.items.is_empty());
        let lookup = rows.lookup.unwrap();
        assert!(!lookup.is_done() && lookup.repeats(&lookup.clone()));

        let episode = |number, released: &str| MetaVideo {
            id: format!("tt1:1:{number}"),
            title: format!("Episode {number}"),
            season: Some(1),
            episode: Some(number),
            released: Some(released.into()),
            ..Default::default()
        };
        let meta = MetaDetails {
            id: "tt1".into(),
            kind: "series".into(),
            name: "Fixture".into(),
            poster: Some("poster".into()),
            videos: vec![episode(1, "2020-01-01"), episode(2, "2020-01-08")],
            ..Default::default()
        };
        let seed = lookup.pending[0].clone();
        let next = seed
            .resolve_candidate(&meta, "2026-01-01", now(), lookup.show_unaired, None)
            .unwrap();
        assert!(
            data.store_next(&lookup, vec![(seed.clone(), next.clone())])
                .unwrap()
        );
        assert!(!data.store_next(&lookup, vec![(seed, next)]).unwrap());
        let rows = data.continue_watching().unwrap();
        assert_eq!(rows.items.len(), 1);
        assert_eq!(rows.items[0].video_id, "tt1:1:2");
        assert!(rows.items[0].is_next_up);
        // The card is known now, and the question is the same one.
        assert!(rows.lookup.as_ref().unwrap().is_done());
        assert!(rows.lookup.unwrap().repeats(&lookup));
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
