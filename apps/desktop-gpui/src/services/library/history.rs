use super::*;
use nuvio_trackers::progress::is_series_like;
use nuvio_trackers::{WatchProgressEntry, WatchProgressState, WatchedItem, WatchedState};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub(crate) enum Record {
    Progress(Arc<WatchProgressEntry>),
    Watched(Arc<WatchedItem>),
}

impl Record {
    pub(crate) fn kind_and_id(&self) -> (&str, &str) {
        match self {
            Self::Progress(p) => (&p.parent_meta_type, &p.parent_meta_id),
            Self::Watched(w) => (&w.kind, &w.id),
        }
    }
    pub(crate) fn season_and_episode(&self) -> (Option<i32>, Option<i32>) {
        match self {
            Self::Progress(p) => (p.season_number, p.episode_number),
            Self::Watched(w) => (w.season, w.episode),
        }
    }
    pub(crate) fn title(&self) -> &str {
        match self {
            Self::Progress(p) => &p.title,
            Self::Watched(w) => &w.name,
        }
    }
    pub(crate) fn timestamp(&self) -> i64 {
        match self {
            Self::Progress(p) => p.last_updated_epoch_ms,
            Self::Watched(w) => {
                nuvio_trackers::watched::normalize_watched_marked_at_epoch_ms(w.marked_at_epoch_ms)
            }
        }
    }
    pub(crate) fn poster(&self) -> Option<&str> {
        match self {
            Self::Progress(p) => p.poster.as_deref(),
            Self::Watched(w) => w.poster.as_deref(),
        }
    }
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Progress(p) => format!("progress:{}", p.resolved_progress_key()),
            Self::Watched(w) => format!("watched:{}", w.key()),
        }
    }
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Progress(a), Self::Progress(b)) => Arc::ptr_eq(a, b),
            (Self::Watched(a), Self::Watched(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Data {
    /// This route selects the active profile's local ledger. Cached third-party history
    /// stays read-only in Settings > Tracking; no provider write is implied by this UI.
    pub(crate) fn local_history(&self) -> Result<Vec<Record>> {
        let watched = self.local_watched_state()?;
        let progress = self.progress()?;
        Ok(progress
            .entries()
            .into_iter()
            .map(|p| Record::Progress(Arc::new(p)))
            .chain(watched.items().into_iter().map(|w| Record::Watched(Arc::new(w))))
            .collect())
    }

    fn local_watched_state(&self) -> Result<WatchedState> {
        Ok(WatchedState::decode(
            self.db.watched_payload(self.profile).map_err(err)?.as_deref(),
        ))
    }

    pub(crate) fn library_watch_flags(
        &self,
        rows: &[nuvio_core::library::LibraryItem],
    ) -> Result<BTreeSet<String>> {
        let mut watched = self.local_watched_state()?;
        if let Ok(cache) = self.offline_tracking()
            && let Some(source) = cache
                .watched
                .filter(|s| s.status == crate::services::tracking_cache::CacheStatus::Cached)
        {
            let provider = source.provider.storage_id();
            let aliases = watched.provider_extra_watched_keys(provider);
            watched.apply_provider_snapshot(provider, &source.rows, None, aliases);
            watched.set_active_source(Some(provider));
        }
        Ok(rows
            .iter()
            .filter(|item| watched.is_poster_watched(&item.kind, &item.id))
            .map(|item| item.key())
            .collect())
    }

    pub(crate) fn remove_local_history(&self, record: &Record) -> Result<()> {
        let changed = match record {
            Record::Progress(selected) => self.db.update_watch_progress(self.profile, |raw| {
                let mut state = WatchProgressState::decode(raw);
                let changed = state.remove_confirmed_history_entry(selected);
                (changed.then(|| state.encode()), changed)
            }),
            Record::Watched(selected) => self.db.update_watched(self.profile, |raw| {
                let mut state = WatchedState::decode(raw);
                if !state.items().iter().any(|current| current == selected.as_ref()) {
                    return (None, false);
                }
                let removed = state.unmark(std::slice::from_ref(selected.as_ref())).0;
                if removed.is_empty() {
                    return (None, false);
                }
                if is_series_like(&selected.kind, true) {
                    state.set_fully_watched_series(&selected.kind, &selected.id, false);
                }
                (Some(state.encode()), true)
            }),
        }
        .map_err(err)?;
        if !changed {
            return Err("That local record changed since it was opened. Nothing was removed.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::library::LibraryItem;
    use nuvio_storage::Database;

    #[test]
    fn exact_local_history_removal_preserves_siblings_and_profiles() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let local = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 1).unwrap();
        let mut a = WatchProgressEntry::new("series", "show", "series", "same-video", "Series");
        a.season_number = Some(1);
        a.episode_number = Some(1);
        a.progress_key = Some("episode-1".into());
        a.duration_ms = 80_000;
        a.last_position_ms = 11_000;
        a.last_updated_epoch_ms = 1000;
        let mut b = a.clone();
        b.episode_number = Some(2);
        b.progress_key = Some("episode-2".into());
        let watched = WatchedItem::new("show", "series", "Series", Some(1), Some(1));
        for profile in [1, 2] {
            db.update_watch_progress(profile, |_| {
                let mut state = WatchProgressState::default();
                state.apply_external_progress(vec![a.clone(), b.clone()]);
                (Some(state.encode()), ())
            })
            .unwrap();
            db.update_watched(profile, |_| {
                let mut state = WatchedState::default();
                state.mark(std::slice::from_ref(&watched), 1000);
                state.set_fully_watched_series("series", "show", true);
                (Some(state.encode()), ())
            })
            .unwrap();
        }
        let rows = local.local_history().unwrap();
        let first = rows
            .iter()
            .find(|r| matches!(r,Record::Progress(p) if p.resolved_progress_key()=="episode-1"))
            .unwrap();
        let mut latest = a.clone();
        latest.last_updated_epoch_ms = 2000;
        db.update_watch_progress(1, |raw| {
            let mut state = WatchProgressState::decode(raw);
            state.apply_external_progress(vec![latest.clone()]);
            (Some(state.encode()), ())
        })
        .unwrap();
        assert!(
            local.remove_local_history(first).is_err(),
            "an exposed confirmation may not erase newer playback"
        );
        let rows = local.local_history().unwrap();
        let exact = rows
            .iter()
            .find(|r| matches!(r,Record::Progress(p) if p.resolved_progress_key()=="episode-1"))
            .unwrap();
        local.remove_local_history(exact).unwrap();
        assert!(
            local
                .local_history()
                .unwrap()
                .iter()
                .any(|r| matches!(r,Record::Progress(p) if p.resolved_progress_key()=="episode-2"))
        );
        assert_eq!(other.local_history().unwrap().len(), 3);
        let mark = rows.iter().find(|r| matches!(r, Record::Watched(_))).unwrap();
        let saved = LibraryItem {
            id: "show".into(),
            kind: "series".into(),
            name: "Series".into(),
            ..Default::default()
        };
        assert!(
            local
                .library_watch_flags(std::slice::from_ref(&saved))
                .unwrap()
                .contains(&saved.key())
        );
        local.remove_local_history(mark).unwrap();
        assert!(
            !local
                .library_watch_flags(std::slice::from_ref(&saved))
                .unwrap()
                .contains(&saved.key())
        );
        assert!(
            other
                .library_watch_flags(std::slice::from_ref(&saved))
                .unwrap()
                .contains(&saved.key())
        );
        assert_eq!(local.local_history().unwrap().len(), 1);
    }
}
