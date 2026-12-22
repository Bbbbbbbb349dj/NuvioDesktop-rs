//! Profile-scoped calendar cache and explicitly refreshed addon schedules.
//! Provider writes and system notifications are intentionally not performed here.
use super::{Data, Result, err, now};
use futures::{StreamExt, stream};
use nuvio_storage::profile_setting_key;
use nuvio_trackers::{
    WatchedState,
    calendar::{
        self, CalendarArtwork, CalendarSnapshot, CalendarTarget, CalendarUiState, CalendarViewMode,
        CalendarWatched, EpisodeScheduleResult,
    },
};

const PAYLOAD: &str = "calendar_payload";
const VIEW_MODE: &str = "calendar_view_mode";
const IN_APP_ALERTS: &str = "gpui_in_app_release_alerts";
const SYSTEM_ALERTS: &str = "episode_release_alerts_enabled";

pub struct CalendarData {
    pub state: CalendarUiState,
    pub mode: CalendarViewMode,
    pub targets: usize,
    pub failures: usize,
    pub checked: bool,
    pub in_app_alerts: bool,
    pub saved_device_alerts: bool,
}

impl Data {
    fn calendar_read(&self, key: &str) -> Result<Option<String>> {
        self.db
            .get_setting(&profile_setting_key(key, self.profile))
            .map_err(err)
    }
    fn calendar_write(&self, key: &str, value: &str) -> Result<()> {
        self.db
            .set_setting(&profile_setting_key(key, self.profile), value)
            .map_err(err)
    }
    fn calendar_payload(&self) -> Result<CalendarSnapshot> {
        let v = self.calendar_read(PAYLOAD)?;
        match v {
            Some(data) => {
                serde_json::from_str(&data).map_err(|_| "The stored calendar cache could not be read.".into())
            }
            None => Ok(CalendarSnapshot::default()),
        }
    }
    fn calendar_targets(&self) -> Result<(Vec<CalendarTarget>, CalendarWatched)> {
        let progress = self.progress()?.entries();
        let watched = WatchedState::decode(self.db.watched_payload(self.profile).map_err(err)?.as_deref());
        let targets = calendar::calendar_targets(
            &self.library()?,
            &progress,
            now(),
            |_| false,
            &watched.items(),
            &Default::default(),
            &Default::default(),
            calendar::CALENDAR_MAX_TARGETS,
        );
        Ok((
            targets,
            CalendarWatched {
                watched_keys: watched.watched_keys().into_iter().collect(),
                completed_episodes: calendar::completed_calendar_episodes(&progress),
            },
        ))
    }
    fn calendar_projection(
        &self,
        data: &CalendarSnapshot,
        targets: &[CalendarTarget],
        watched: &CalendarWatched,
        checked: bool,
        failures: usize,
    ) -> Result<CalendarData> {
        let tracked: std::collections::HashSet<_> = targets.iter().map(|t| t.content_id.as_str()).collect();
        let cached: Vec<_> = data
            .series
            .iter()
            .filter(|s| tracked.contains(s.content_id.as_str()))
            .cloned()
            .collect();
        let checked = checked || !cached.is_empty();
        let flags = |key| {
            self.calendar_read(key)
                .map(|v| v.as_deref().is_some_and(|s| s.trim() == "true"))
        };
        let state = calendar::build_calendar_ui_state(
            &cached,
            calendar::calendar_today(now()),
            false,
            checked,
            &CalendarArtwork {
                blur_unwatched_episodes: true,
                use_episode_thumbnails: false,
            },
            |entry| watched.contains(entry),
        );
        Ok(CalendarData {
            state,
            mode: CalendarViewMode::parse(self.calendar_read(VIEW_MODE)?.as_deref().unwrap_or_default()),
            targets: targets.len(),
            failures,
            checked,
            in_app_alerts: flags(IN_APP_ALERTS)?,
            saved_device_alerts: flags(SYSTEM_ALERTS)?,
        })
    }
    pub fn native_calendar(&self) -> Result<CalendarData> {
        let payload = self.calendar_payload()?;
        let (targets, watched) = self.calendar_targets()?;
        let failures = targets
            .iter()
            .filter(|t| payload.retries.contains_key(&t.content_id))
            .count();
        self.calendar_projection(&payload, &targets, &watched, false, failures)
    }
    pub fn set_calendar_mode(&self, mode: CalendarViewMode) -> Result<()> {
        self.calendar_write(VIEW_MODE, mode.as_str())
    }
    pub fn set_in_app_alerts(&self, enabled: bool) -> Result<bool> {
        self.calendar_write(IN_APP_ALERTS, if enabled { "true" } else { "false" })?;
        Ok(enabled)
    }
    pub async fn refresh_native_calendar(&self) -> Result<CalendarData> {
        let (targets, watched) = self.calendar_targets()?;
        let data = self.clone();
        let requests = stream::iter(targets.clone().into_iter().map(move |target| {
            let d = data.clone();
            async move {
                let item = tokio::time::timeout(
                    std::time::Duration::from_secs(8),
                    d.meta(&target.content_type, &target.content_id),
                )
                .await;
                let response = match item {
                    Ok(Ok(meta)) => EpisodeScheduleResult::Found(calendar::meta_to_episode_schedule(&meta)),
                    _ => EpisodeScheduleResult::Failed,
                };
                (target, response)
            }
        }))
        .buffer_unordered(3);
        tokio::pin!(requests);
        let mut results = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(35);
        while let Ok(Some(row)) = tokio::time::timeout_at(deadline, requests.next()).await {
            results.push(row);
        }
        let failures = targets.len().saturating_sub(results.len())
            + results
                .iter()
                .filter(|(_, r)| matches!(r, EpisodeScheduleResult::Failed))
                .count();
        // Re-read the shared-format cache immediately before saving, retaining other clients'
        // unmodified fields, dirty markers and schedules not refreshed by this action.
        let previous = self.calendar_read(PAYLOAD)?;
        let mut value = match previous {
            Some(raw) => serde_json::from_str::<serde_json::Value>(&raw).map_err(err)?,
            None => serde_json::json!({}),
        };
        let latest: CalendarSnapshot = serde_json::from_value(value.clone()).map_err(err)?;
        let next = calendar::calendar_snapshot_with_results(&latest, &results, now());
        let mut fields = serde_json::to_value(&next).map_err(err)?;
        // Merge a live store only where this adapter actually owns the result and leave
        // opaque per-series fields for newer desktop clients intact.
        if let Some(rows) = fields.get_mut("series").and_then(serde_json::Value::as_array_mut)
            && let Some(old) = value.get("series").and_then(serde_json::Value::as_array)
        {
            for new in rows {
                let id = new.get("content_id").and_then(serde_json::Value::as_str);
                let Some(prior) = old
                    .iter()
                    .find(|r| r.get("content_id").and_then(serde_json::Value::as_str) == id)
                else {
                    continue;
                };
                let updated = results.iter().any(|(target, result)| {
                    id == Some(&target.content_id) && matches!(result, EpisodeScheduleResult::Found(_))
                });
                if updated {
                    if let (Some(mut stored), Some(fields)) = (prior.as_object().cloned(), new.as_object()) {
                        stored.extend(fields.clone());
                        *new = serde_json::Value::Object(stored);
                    }
                } else {
                    *new = prior.clone();
                }
            }
        }
        value
            .as_object_mut()
            .ok_or("Invalid calendar cache.")?
            .extend(fields.as_object().ok_or("Could not encode calendar.")?.clone());
        if !results.is_empty() {
            self.calendar_write(PAYLOAD, &serde_json::to_string(&value).map_err(err)?)?;
        }
        self.calendar_projection(&next, &targets, &watched, true, failures)
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::Arc,
    };
    pub(crate) fn seed(data: &Data) -> Result<()> {
        data.db
            .upsert_library_item(
                data.profile,
                &nuvio_core::library::LibraryItem {
                    id: "tt1200001".into(),
                    kind: "series".into(),
                    name: "Fixture series".into(),
                    ..Default::default()
                },
            )
            .map_err(err)
    }
    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    pub(crate) fn reference(data: &Data, is_empty: bool) -> Result<CalendarData> {
        let today = nuvio_core::release_date::iso_epoch_day("2026-12-20").unwrap();
        let cache: CalendarSnapshot = if is_empty {
            CalendarSnapshot::default()
        } else {
            serde_json::from_value(serde_json::json!({"series":[{
                "content_id":"tt1200001", "content_type":"series", "name":"Fixture series",
                "fetched_at":0,"next_refresh_at":0,"episodes":[{
                    "video_id":"tt1200001:1:2","title":"A new episode","season":1,"episode":2,
                    "released":"2026-12-21T12:00:00Z"
                }]
            }]}))
            .map_err(err)?
        };
        let mut projection = data.native_calendar()?;
        projection.state = calendar::build_calendar_ui_state(
            &cache.series,
            today,
            false,
            true,
            &CalendarArtwork {
                blur_unwatched_episodes: true,
                use_episode_thumbnails: false,
            },
            |_| false,
        );
        projection.checked = true;
        Ok(projection)
    }
    pub(crate) fn provider(data: &Data) -> std::thread::JoinHandle<()> {
        let sock = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", sock.local_addr().unwrap());
        let release = calendar::iso_utc_timestamp(now() + 24 * 60 * 60 * 1000);
        let manifest=nuvio_addons::parse_manifest(&format!("{base}/manifest.json"),r#"{"id":"fixture.series","name":"Fixture schedules","version":"1.0.0","types":["series"],"resources":["meta"]}"#).unwrap();
        data.addons().install_inspected(manifest, true).unwrap();
        std::thread::spawn(move || {
            let (mut client, _) = sock.accept().unwrap();
            client
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&client);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET /meta/series/tt1200001.json"), "{line}");
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let response=serde_json::json!({"meta":{"id":"tt1200001","type":"series","name":"Fixture series","videos":[{"id":"tt1200001:1:2","title":"A new episode","season":1,"episode":2,"released":release}]}}).to_string();
            write!(client,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
        })
    }

    #[tokio::test]
    async fn scoped_calendar_follows_saved_series_and_preserves_device_alert_settings() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let a = Data::new(db.clone(), 1, 1).unwrap();
        let b = Data::new(db, 2, 1).unwrap();
        seed(&a).unwrap();
        a.calendar_write(PAYLOAD, r#"{"series":[{"content_id":"tt9999999","content_type":"series","fetched_at":0,"next_refresh_at":0,"futureSeriesField":"keep too"}],"futureClientField":"do not erase"}"#)
            .unwrap();
        a.calendar_write(SYSTEM_ALERTS, "true").unwrap();
        assert_eq!(a.native_calendar().unwrap().targets, 1);
        assert!(!a.native_calendar().unwrap().checked);
        assert_eq!(b.native_calendar().unwrap().targets, 0);
        let provider = provider(&a);
        let ready = a.refresh_native_calendar().await.unwrap();
        provider.join().unwrap();
        assert!(ready.checked);
        assert_eq!(ready.failures, 0);
        assert_eq!(
            ready
                .state
                .days
                .iter()
                .flat_map(|d| &d.entries)
                .next()
                .unwrap()
                .episode
                .title
                .as_deref(),
            Some("A new episode")
        );
        assert!(
            a.calendar_read(PAYLOAD)
                .unwrap()
                .unwrap()
                .contains("futureClientField")
        );
        assert!(
            a.calendar_read(PAYLOAD)
                .unwrap()
                .unwrap()
                .contains("futureSeriesField")
        );
        assert!(a.set_in_app_alerts(true).unwrap());
        a.set_calendar_mode(CalendarViewMode::Agenda).unwrap();
        let cached = a.native_calendar().unwrap();
        assert!(cached.in_app_alerts && cached.saved_device_alerts);
        assert_eq!(cached.mode, CalendarViewMode::Agenda);
        let untouched = b.native_calendar().unwrap();
        assert!(
            !untouched.in_app_alerts && !untouched.saved_device_alerts && untouched.state.days.is_empty()
        );
    }
}
