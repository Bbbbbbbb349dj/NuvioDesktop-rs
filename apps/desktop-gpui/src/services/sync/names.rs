//! The account keeps no titles or artwork with the progress, so the rows it sends get theirs from
//! the addons (`WatchProgressRepository.resolveRemoteMetadata`).
use super::{Data, Pulled};
use futures::StreamExt;
use nuvio_trackers::{
    WatchProgressEntry, WatchProgressState,
    continue_watching::{
        METADATA_FETCH_ATTEMPTS, METADATA_RESOLUTION_CONCURRENCY, METADATA_RETRY_BASE_DELAY_MS,
        MetadataEnrichment, metadata_provider_fingerprint, metadata_resolution_groups,
    },
    tracking::WatchProgressSource,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tokio::{sync::mpsc, task::AbortHandle};

/// The rows looked up in this run, by progress key, and whether an addon knew their title.
type Asked = Arc<Mutex<HashMap<String, bool>>>;

#[derive(Default)]
pub(super) struct Names {
    asked: Asked,
    work: Option<AbortHandle>,
    /// The addons that can name titles, as the last search found them.
    addons: Option<String>,
}
impl Drop for Names {
    fn drop(&mut self) {
        if let Some(work) = self.work.take() {
            work.abort();
        }
    }
}
impl Names {
    pub fn started(&self) -> bool {
        self.work.is_some()
    }
    /// Rows no addon answered for may be looked up again.
    pub fn retry(&self) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.retain(|_, known| *known);
    }
    /// Whether other addons can name titles than at the last search.
    pub fn has_new_addons(&self, data: &Data) -> bool {
        self.started() && addons(data).is_some_and(|now| self.addons.as_ref() != Some(&now))
    }
    /// Looks up what the stored rows miss, in place of a search that is still running.
    pub fn look_up(&mut self, data: &Data, events: &mpsc::UnboundedSender<Pulled>) {
        self.addons = addons(data);
        let work = tokio::spawn(resolve(data.clone(), self.asked.clone(), events.clone()));
        if let Some(previous) = self.work.replace(work.abort_handle()) {
            previous.abort();
        }
    }
}

fn addons(data: &Data) -> Option<String> {
    metadata_provider_fingerprint(&data.addon_list().ok()?)
}

async fn resolve(data: Data, asked: Asked, events: mpsc::UnboundedSender<Pulled>) {
    if !matches!(data.watch_progress_source(), Ok(WatchProgressSource::NuvioSync)) {
        return;
    }
    let Ok(state) = data.progress() else { return };
    let groups = {
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        metadata_resolution_groups(&state.entries(), |entry| {
            asked.contains_key(&entry.resolved_progress_key())
        })
    };
    let mut found = futures::stream::iter(groups)
        .map(|((id, kind), entries)| {
            let data = data.clone();
            async move { (details(&data, &kind, &id).await, entries) }
        })
        .buffer_unordered(METADATA_RESOLUTION_CONCURRENCY);
    while let Some((details, entries)) = found.next().await {
        let keys: Vec<_> = entries
            .iter()
            .map(WatchProgressEntry::resolved_progress_key)
            .collect();
        asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(keys.iter().map(|key| (key.clone(), details.is_some())));
        let Some(details) = details else { continue };
        let stored = data.db.update_watch_progress(data.profile, |raw| {
            let mut state = WatchProgressState::decode(raw);
            let changed = state.apply_metadata(&keys, &details) > 0;
            (changed.then(|| state.encode()), changed)
        });
        match stored {
            Ok(true) => {
                let _ = events.send(Pulled {
                    progress: true,
                    ..Pulled::default()
                });
            }
            Ok(false) => {}
            Err(_) => return,
        }
    }
}

async fn details(data: &Data, kind: &str, id: &str) -> Option<MetadataEnrichment> {
    for attempt in 0..METADATA_FETCH_ATTEMPTS {
        if attempt > 0 {
            let delay = METADATA_RETRY_BASE_DELAY_MS << (attempt - 1);
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        if let Ok(details) = data.meta(kind, id).await {
            return Some(MetadataEnrichment::from(&details));
        }
    }
    None
}
