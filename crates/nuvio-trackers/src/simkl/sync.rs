//! `SimklSyncRemote.kt`, `SimklSyncEngine.kt` and `SimklPlaybackMerge.kt` at `upstream/Dev` @
//! `3bc13a527`: the first full download, the incremental sync driven by `/sync/activities`, the
//! removal reconciliation and the playback merge that keeps the app's own newer rows.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::Value;

use super::api::{SimklApiClient, SimklApiError, SimklApiRequest, SimklHttpEngine, SimklHttpMethod};
use super::models::{
    SimklActivities, SimklActivityDomain, SimklAllItemsResponse, SimklAnimeIdPreference, SimklLibraryEntry,
    SimklMediaType, SimklPlaybackSession, SimklSyncSnapshot,
};
use super::projections::parse_simkl_utc_epoch_ms;

/// A sync failure: an API error, an undecodable body, or a changed account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimklSyncError {
    Api(SimklApiError),
    Decoding(String),
}

impl SimklSyncError {
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Api(error) if error.is_cancelled())
    }
}

impl std::fmt::Display for SimklSyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Api(error) => write!(f, "{error}"),
            Self::Decoding(message) => f.write_str(message),
        }
    }
}

impl From<SimklApiError> for SimklSyncError {
    fn from(error: SimklApiError) -> Self {
        Self::Api(error)
    }
}

/// `SimklAllItemsRequest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimklAllItemsRequest {
    Bootstrap(SimklMediaType),
    Changes { date_from: String },
    CurrentIds,
}

/// `SimklSyncRemote`.
pub trait SimklSyncRemote: Send + Sync {
    fn fetch_activities(&self) -> impl Future<Output = Result<SimklActivities, SimklSyncError>> + Send;
    fn fetch_all_items(
        &self,
        request: SimklAllItemsRequest,
    ) -> impl Future<Output = Result<SimklAllItemsResponse, SimklSyncError>> + Send;
    fn fetch_playback(
        &self,
    ) -> impl Future<Output = Result<Vec<SimklPlaybackSession>, SimklSyncError>> + Send;
}

fn decode<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, SimklSyncError> {
    serde_json::from_str(body).map_err(|error| SimklSyncError::Decoding(error.to_string()))
}

/// `decodeAllItems`: `null` and `[]` are an empty answer.
pub fn decode_all_items(body: &str) -> Result<SimklAllItemsResponse, SimklSyncError> {
    let element: Value = decode(body)?;
    match &element {
        Value::Null => Ok(SimklAllItemsResponse::default()),
        Value::Array(items) if items.is_empty() => Ok(SimklAllItemsResponse::default()),
        _ => serde_json::from_value(element).map_err(|error| SimklSyncError::Decoding(error.to_string())),
    }
}

/// `SimklApiSyncRemote`.
pub struct SimklApiSyncRemote<E> {
    client: Arc<SimklApiClient<E>>,
}

impl<E> SimklApiSyncRemote<E> {
    pub fn new(client: Arc<SimklApiClient<E>>) -> Self {
        Self { client }
    }
}

const FULL_QUERY: [(&str, &str); 5] = [
    ("extended", "full_anime_seasons"),
    ("episode_watched_at", "yes"),
    ("episode_tvdb_id", "yes"),
    ("include_all_episodes", "yes"),
    ("language", "en"),
];

impl<E: SimklHttpEngine> SimklSyncRemote for SimklApiSyncRemote<E> {
    async fn fetch_activities(&self) -> Result<SimklActivities, SimklSyncError> {
        let response = self
            .client
            .execute(&SimklApiRequest::new(SimklHttpMethod::Get, "/sync/activities"))
            .await?;
        decode(&response.body)
    }

    async fn fetch_all_items(
        &self,
        request: SimklAllItemsRequest,
    ) -> Result<SimklAllItemsResponse, SimklSyncError> {
        let path = match &request {
            SimklAllItemsRequest::Bootstrap(kind) => format!("/sync/all-items/{}", kind.api_value()),
            _ => "/sync/all-items".to_string(),
        };
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect()
        };
        let query = match &request {
            SimklAllItemsRequest::Bootstrap(_) => pairs(&FULL_QUERY),
            SimklAllItemsRequest::Changes { date_from } => {
                let mut query = vec![("date_from".to_string(), date_from.clone())];
                query.extend(pairs(&FULL_QUERY));
                query
            }
            SimklAllItemsRequest::CurrentIds => pairs(&[("extended", "simkl_ids_only")]),
        };
        let mut api_request = SimklApiRequest::new(SimklHttpMethod::Get, path);
        api_request.query = query;
        let response = self.client.execute(&api_request).await?;
        decode_all_items(&response.body)
    }

    async fn fetch_playback(&self) -> Result<Vec<SimklPlaybackSession>, SimklSyncError> {
        let response = self
            .client
            .execute(&SimklApiRequest::new(SimklHttpMethod::Get, "/sync/playback"))
            .await?;
        decode(&response.body)
    }
}

/// `SimklSyncEngine.synchronize`.
pub async fn synchronize<R: SimklSyncRemote>(
    remote: &R,
    current: &SimklSyncSnapshot,
    preference: SimklAnimeIdPreference,
    now: &(dyn Fn() -> i64 + Send + Sync),
) -> Result<SimklSyncSnapshot, SimklSyncError> {
    if !current.is_initialized {
        return initial_sync(remote, preference, now).await;
    }
    let activities = remote.fetch_activities().await?;
    if activities.all == current.watermark {
        return Ok(SimklSyncSnapshot {
            activities: Some(activities),
            last_checked_at_epoch_ms: Some(now()),
            ..current.clone()
        });
    }
    let Some(watermark) = current.watermark.clone() else {
        return initial_sync(remote, preference, now).await;
    };
    let mut entries = current.entries.clone();
    if has_all_items_activity_changed(current.activities.as_ref(), &activities) {
        let delta = remote
            .fetch_all_items(SimklAllItemsRequest::Changes { date_from: watermark })
            .await?;
        entries = merge_delta(&entries, &delta);
    }
    if has_removal_activity_changed(current.activities.as_ref(), &activities) {
        let authoritative = remote.fetch_all_items(SimklAllItemsRequest::CurrentIds).await?;
        entries = reconcile_removed_entries(&entries, &authoritative);
    }
    let playback = if has_playback_activity_changed(current.activities.as_ref(), &activities) {
        merge_fetched_playback(remote.fetch_playback().await?, &current.playback)
    } else {
        current.playback.clone()
    };
    let now = now();
    Ok(SimklSyncSnapshot {
        watermark: activities.all.clone(),
        activities: Some(activities),
        entries,
        playback,
        last_synced_at_epoch_ms: Some(now),
        last_checked_at_epoch_ms: Some(now),
        ..current.clone()
    }
    .reconcile_watched_playback(preference))
}

/// `initialSync`: every type, then playback, then the watermark.
async fn initial_sync<R: SimklSyncRemote>(
    remote: &R,
    preference: SimklAnimeIdPreference,
    now: &(dyn Fn() -> i64 + Send + Sync),
) -> Result<SimklSyncSnapshot, SimklSyncError> {
    let mut entries: Vec<SimklLibraryEntry> = Vec::new();
    for kind in SimklMediaType::ALL {
        entries.extend(
            remote
                .fetch_all_items(SimklAllItemsRequest::Bootstrap(kind))
                .await?
                .entries_for(kind),
        );
    }
    let playback = remote.fetch_playback().await?;
    let activities = remote.fetch_activities().await?;
    let now = now();
    // `distinctBy(stableKey)`: the first of each key; all entries without a key count as one.
    let mut seen: HashSet<Option<String>> = HashSet::new();
    entries.retain(|entry| seen.insert(entry.stable_key()));
    Ok(SimklSyncSnapshot {
        is_initialized: true,
        watermark: activities.all.clone(),
        activities: Some(activities),
        entries,
        playback,
        last_synced_at_epoch_ms: Some(now),
        last_checked_at_epoch_ms: Some(now),
        ..SimklSyncSnapshot::default()
    }
    .reconcile_watched_playback(preference))
}

/// `simklEntryComparator`: type, lowercase title, stable key.
fn compare_entries(left: &SimklLibraryEntry, right: &SimklLibraryEntry) -> Ordering {
    let title = |entry: &SimklLibraryEntry| {
        entry
            .media()
            .and_then(|media| media.title.clone())
            .unwrap_or_default()
            .to_lowercase()
    };
    left.media_type
        .cmp(&right.media_type)
        .then_with(|| title(left).cmp(&title(right)))
        .then_with(|| {
            left.stable_key()
                .unwrap_or_default()
                .cmp(&right.stable_key().unwrap_or_default())
        })
}

/// `mergeDelta`: the delta replaces entries by stable key; entries without one are dropped.
pub fn merge_delta(current: &[SimklLibraryEntry], delta: &SimklAllItemsResponse) -> Vec<SimklLibraryEntry> {
    let mut merged: IndexMap<String, SimklLibraryEntry> = current
        .iter()
        .filter_map(|entry| entry.stable_key().map(|key| (key, entry.clone())))
        .collect();
    for kind in delta.present_types() {
        for entry in delta.entries_for(kind) {
            if let Some(key) = entry.stable_key() {
                merged.insert(key, entry);
            }
        }
    }
    let mut entries: Vec<SimklLibraryEntry> = merged.into_values().collect();
    entries.sort_by(compare_entries);
    entries
}

/// `reconcileRemovedEntries`: only entries Simkl still lists stay.
pub fn reconcile_removed_entries(
    current: &[SimklLibraryEntry],
    authoritative: &SimklAllItemsResponse,
) -> Vec<SimklLibraryEntry> {
    let allowed: HashSet<String> = SimklMediaType::ALL
        .into_iter()
        .flat_map(|kind| authoritative.entries_for(kind))
        .filter_map(|entry| entry.stable_key())
        .collect();
    let mut entries: Vec<SimklLibraryEntry> = current
        .iter()
        .filter(|entry| entry.stable_key().is_some_and(|key| allowed.contains(&key)))
        .cloned()
        .collect();
    entries.sort_by(compare_entries);
    entries
}

fn domain_changed(previous: &SimklActivityDomain, current: &SimklActivityDomain) -> bool {
    current.rated_at != previous.rated_at
        || current.plantowatch != previous.plantowatch
        || current.watching != previous.watching
        || current.completed != previous.completed
        || current.hold != previous.hold
        || current.dropped != previous.dropped
}

fn has_all_items_activity_changed(previous: Option<&SimklActivities>, current: &SimklActivities) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    SimklMediaType::ALL
        .into_iter()
        .any(|kind| domain_changed(previous.domain(kind), current.domain(kind)))
}

fn has_removal_activity_changed(previous: Option<&SimklActivities>, current: &SimklActivities) -> bool {
    previous.is_none_or(|previous| {
        SimklMediaType::ALL
            .into_iter()
            .any(|kind| previous.domain(kind).removed_from_list != current.domain(kind).removed_from_list)
    })
}

fn has_playback_activity_changed(previous: Option<&SimklActivities>, current: &SimklActivities) -> bool {
    previous.is_none_or(|previous| {
        SimklMediaType::ALL
            .into_iter()
            .any(|kind| previous.domain(kind).playback != current.domain(kind).playback)
    })
}

/// `playbackKey`: the title plus the episode.
fn playback_key(session: &SimklPlaybackSession) -> Option<String> {
    let media = session.media()?;
    let content_id = media
        .simkl_id_value()
        .or_else(|| media.id_value("imdb"))
        .or_else(|| media.id_value("tvdb"))
        .or_else(|| media.title.clone())?;
    let episode = session.episode.as_ref();
    let season = episode
        .and_then(|episode| episode.tvdb_season.or(episode.season))
        .unwrap_or(-1);
    let number = episode
        .and_then(|episode| episode.tvdb_number.or(episode.number))
        .unwrap_or(-1);
    Some(format!("{content_id}|{season}|{number}"))
}

fn played_at_epoch_ms(session: &SimklPlaybackSession) -> Option<i64> {
    parse_simkl_utc_epoch_ms(session.paused_at.as_deref().or(session.watched_at.as_deref()))
}

/// `mergeFetchedPlayback`: Simkl publishes a new position a moment after it answers a write, so
/// a held row newer than the fetched row of the same playback is kept; Simkl stays
/// authoritative for everything else.
pub fn merge_fetched_playback(
    fetched: Vec<SimklPlaybackSession>,
    held: &[SimklPlaybackSession],
) -> Vec<SimklPlaybackSession> {
    if held.is_empty() {
        return fetched;
    }
    let mut fetched_by_key: HashMap<String, &SimklPlaybackSession> = HashMap::new();
    for session in &fetched {
        if let Some(key) = playback_key(session) {
            fetched_by_key.insert(key, session);
        }
    }
    let kept: Vec<SimklPlaybackSession> = held
        .iter()
        .filter(|local| {
            let Some(incoming) = playback_key(local).and_then(|key| fetched_by_key.get(&key).copied()) else {
                return false;
            };
            played_at_epoch_ms(local).unwrap_or(0) > played_at_epoch_ms(incoming).unwrap_or(0)
        })
        .cloned()
        .collect();
    if kept.is_empty() {
        return fetched;
    }
    let kept_keys: HashSet<String> = kept.iter().filter_map(playback_key).collect();
    let mut merged: Vec<SimklPlaybackSession> = fetched
        .into_iter()
        .filter(|session| playback_key(session).is_none_or(|key| !kept_keys.contains(&key)))
        .collect();
    merged.extend(kept);
    merged
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::sync::Mutex;

    /// Queued answers per call; the requests are recorded.
    #[derive(Default)]
    pub struct TestRemote {
        pub activities: Mutex<Vec<SimklActivities>>,
        pub all_items: Mutex<Vec<SimklAllItemsResponse>>,
        pub playback: Mutex<Vec<Vec<SimklPlaybackSession>>>,
        pub requests: Mutex<Vec<String>>,
        pub fail: Mutex<bool>,
    }

    impl TestRemote {
        fn record(&self, request: String) -> Result<(), SimklSyncError> {
            self.requests.lock().unwrap().push(request);
            if *self.fail.lock().unwrap() {
                return Err(SimklSyncError::Api(SimklApiError::Api {
                    status: Some(503),
                    error_code: None,
                    message: "Simkl request failed with HTTP 503".into(),
                }));
            }
            Ok(())
        }
    }

    impl SimklSyncRemote for TestRemote {
        async fn fetch_activities(&self) -> Result<SimklActivities, SimklSyncError> {
            self.record("activities".into())?;
            Ok(self.activities.lock().unwrap().remove(0))
        }

        async fn fetch_all_items(
            &self,
            request: SimklAllItemsRequest,
        ) -> Result<SimklAllItemsResponse, SimklSyncError> {
            self.record(format!("{request:?}"))?;
            let mut queue = self.all_items.lock().unwrap();
            Ok(if queue.is_empty() {
                SimklAllItemsResponse::default()
            } else {
                queue.remove(0)
            })
        }

        async fn fetch_playback(&self) -> Result<Vec<SimklPlaybackSession>, SimklSyncError> {
            self.record("playback".into())?;
            let mut queue = self.playback.lock().unwrap();
            Ok(if queue.is_empty() {
                Vec::new()
            } else {
                queue.remove(0)
            })
        }
    }

    pub fn activities(
        all: &str,
        playback: Option<&str>,
        removed: Option<&str>,
        watching: Option<&str>,
    ) -> SimklActivities {
        let mut activities = SimklActivities {
            all: Some(all.into()),
            ..SimklActivities::default()
        };
        activities.tv_shows.playback = playback.map(str::to_string);
        activities.tv_shows.removed_from_list = removed.map(str::to_string);
        activities.tv_shows.watching = watching.map(str::to_string);
        activities
    }
}

#[cfg(test)]
mod tests {
    use super::super::models::SimklListStatus;
    use super::super::projections::test_support::{entry, media};
    use super::test_support::*;
    use super::*;
    use serde_json::json;

    const IMDB: SimklAnimeIdPreference = SimklAnimeIdPreference::Imdb;

    fn now() -> i64 {
        5_000
    }

    fn all_items(json: serde_json::Value) -> SimklAllItemsResponse {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn empty_answers_decode_as_nothing() {
        assert_eq!(
            decode_all_items("null").unwrap(),
            SimklAllItemsResponse::default()
        );
        assert_eq!(decode_all_items("[]").unwrap(), SimklAllItemsResponse::default());
        assert!(decode_all_items("{\"shows\":5}").is_err());
    }

    #[tokio::test]
    async fn the_first_sync_downloads_every_type() {
        let remote = TestRemote::default();
        remote.all_items.lock().unwrap().extend([
            all_items(json!({"shows": [{"show": {"title": "B", "ids": {"simkl": 2}}}]})),
            all_items(json!({"movies": [{"movie": {"title": "A", "ids": {"simkl": 1}}}]})),
            all_items(json!({"anime": [{"show": {"title": "B", "ids": {"simkl": 2}}}]})),
        ]);
        remote
            .activities
            .lock()
            .unwrap()
            .push(activities("w1", None, None, None));
        let snapshot = synchronize(&remote, &SimklSyncSnapshot::default(), IMDB, &now)
            .await
            .unwrap();
        assert!(snapshot.is_initialized);
        assert_eq!(snapshot.watermark.as_deref(), Some("w1"));
        assert_eq!(snapshot.entries.len(), 3);
        assert_eq!(snapshot.last_synced_at_epoch_ms, Some(5_000));
        assert_eq!(
            remote.requests.lock().unwrap().clone(),
            vec![
                "Bootstrap(Shows)",
                "Bootstrap(Movies)",
                "Bootstrap(Anime)",
                "playback",
                "activities"
            ]
        );
    }

    #[tokio::test]
    async fn an_unchanged_watermark_only_records_the_check() {
        let remote = TestRemote::default();
        remote
            .activities
            .lock()
            .unwrap()
            .push(activities("w1", None, None, None));
        let current = SimklSyncSnapshot {
            is_initialized: true,
            watermark: Some("w1".into()),
            last_synced_at_epoch_ms: Some(1),
            ..SimklSyncSnapshot::default()
        };
        let snapshot = synchronize(&remote, &current, IMDB, &now).await.unwrap();
        assert_eq!(snapshot.last_checked_at_epoch_ms, Some(5_000));
        assert_eq!(snapshot.last_synced_at_epoch_ms, Some(1));
        assert_eq!(remote.requests.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn changes_fetch_only_the_changed_buckets() {
        let remote = TestRemote::default();
        remote
            .activities
            .lock()
            .unwrap()
            .push(activities("w2", Some("p1"), Some("r2"), Some("x2")));
        remote.all_items.lock().unwrap().extend([
            all_items(
                json!({"shows": [{"status": "watching", "show": {"title": "New", "ids": {"simkl": 3}}}]}),
            ),
            all_items(json!({"shows": [{"show": {"ids": {"simkl": 3}}}]})),
        ]);
        let current = SimklSyncSnapshot {
            is_initialized: true,
            watermark: Some("w1".into()),
            activities: Some(activities("w1", Some("p1"), Some("r1"), Some("x1"))),
            entries: vec![entry(
                SimklMediaType::Shows,
                media("Old", json!({"simkl": 4})),
                Some(SimklListStatus::Watching),
            )],
            ..SimklSyncSnapshot::default()
        };
        let snapshot = synchronize(&remote, &current, IMDB, &now).await.unwrap();
        assert_eq!(snapshot.watermark.as_deref(), Some("w2"));
        assert_eq!(snapshot.entries.len(), 1);
        assert_eq!(snapshot.entries[0].stable_key().as_deref(), Some("shows:simkl:3"));
        assert_eq!(
            remote.requests.lock().unwrap().clone(),
            vec!["activities", "Changes { date_from: \"w1\" }", "CurrentIds"]
        );
    }

    #[test]
    fn delta_merges_by_stable_key_in_comparator_order() {
        let current = vec![
            entry(SimklMediaType::Movies, media("Zed", json!({"simkl": 1})), None),
            entry(SimklMediaType::Shows, media("beta", json!({"simkl": 2})), None),
        ];
        let delta = all_items(
            json!({"shows": [{"status": "completed", "show": {"title": "Alpha", "ids": {"simkl": 2}}}]}),
        );
        let merged = merge_delta(&current, &delta);
        let titles: Vec<&str> = merged
            .iter()
            .map(|entry| entry.media().unwrap().title.as_deref().unwrap())
            .collect();
        assert_eq!(titles, vec!["Alpha", "Zed"]);
        assert_eq!(merged[0].status, Some(SimklListStatus::Completed));
    }

    #[test]
    fn held_playback_wins_only_when_newer() {
        let session = |progress: f64, paused_at: &str| -> SimklPlaybackSession {
            serde_json::from_value(json!({
                "progress": progress,
                "paused_at": paused_at,
                "episode": {"season": 1, "number": 2},
                "show": {"ids": {"simkl": 9}}
            }))
            .unwrap()
        };
        let fetched = vec![session(88.0, "2024-01-01T00:00:00Z")];
        let held = vec![session(83.0, "2024-01-02T00:00:00Z")];
        let merged = merge_fetched_playback(fetched.clone(), &held);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].progress, 83.0);
        let older = vec![session(70.0, "2023-12-31T00:00:00Z")];
        assert_eq!(merge_fetched_playback(fetched.clone(), &older), fetched);
        assert!(merge_fetched_playback(Vec::new(), &held).is_empty());
    }
}
