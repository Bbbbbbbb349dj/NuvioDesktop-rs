//! Opt-in native playback capture. Only explicit Settings action can send eligible movie events.
use super::{Data, Result, err, now};
use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_trackers::{
    WatchProgressPlaybackSession,
    player_scrobbles::PlayerScrobbles,
    progress::is_short_placeholder_duration,
    tracking_media::{self, TrackingMediaKind, TrackingScrobbleAction},
    trakt::{
        TraktAuthState, TraktClient, TraktCredentials, TraktExternalIds, TraktScrobbleAction,
        TraktScrobbleItem,
    },
};
use serde::{Deserialize, Serialize};
use tokio::{sync::mpsc, task::JoinHandle};
const KEY: &str = "gpui_playback_activity";
const AUTH_KEY: &str = "trakt_auth_state";
const MAX_PENDING: usize = 96;
const MAX_SEND_PER_CLICK: usize = 12;
const MAX_AGE_MS: i64 = 20 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Start,
    Pause,
    Stop,
}
impl Kind {
    fn trakt(self) -> TraktScrobbleAction {
        match self {
            Self::Start => TraktScrobbleAction::Start,
            Self::Pause => TraktScrobbleAction::Pause,
            Self::Stop => TraktScrobbleAction::Stop,
        }
    }
}
impl From<TrackingScrobbleAction> for Kind {
    fn from(value: TrackingScrobbleAction) -> Self {
        match value {
            TrackingScrobbleAction::Start => Self::Start,
            TrackingScrobbleAction::Pause => Self::Pause,
            TrackingScrobbleAction::Stop => Self::Stop,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Media {
    imdb: String,
    episode: Option<(i32, i32)>,
}
impl Media {
    fn from_session(session: &WatchProgressPlaybackSession) -> Option<Self> {
        let private = nuvio_core::library::is_server_item_id(Some(&session.parent_meta_id));
        let parent = if private {
            session.imdb_id.as_deref()?
        } else {
            &session.parent_meta_id
        };
        let media = tracking_media::build_tracking_media_reference(
            &session.content_type,
            parent,
            (!private).then_some(session.video_id.as_str()),
            None,
            None,
            session.season_number,
            session.episode_number,
            None,
        );
        let imdb = media.ids.imdb.or_else(|| session.imdb_id.clone())?;
        if !imdb
            .strip_prefix("tt")
            .is_some_and(|s| (7..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let episode = match media.kind {
            TrackingMediaKind::Movie => None,
            TrackingMediaKind::Show | TrackingMediaKind::Anime => {
                let episode = media.episode?;
                Some((
                    episode.season.filter(|s| *s >= 0)?,
                    (episode.number > 0).then_some(episode.number)?,
                ))
            }
        };
        Some(Self { imdb, episode })
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Event {
    id: String,
    kind: Kind,
    media: Media,
    percent: f32,
    at: i64,
    // Empty for local-only events; never a token, configuration value, or stream URL.
    trakt_account: Option<String>,
}
#[derive(Default, Deserialize, Serialize)]
struct Outbox {
    active: bool,
    epoch: String,
    rows: Vec<Event>,
}
impl Outbox {
    fn trim(&mut self, time: i64) {
        self.rows
            .retain(|e| e.at >= time.saturating_sub(MAX_AGE_MS) && e.at <= time);
        if self.rows.len() > MAX_PENDING {
            self.rows.drain(..self.rows.len() - MAX_PENDING);
        }
    }
    fn append(&mut self, epoch: &str, event: Event) {
        if self.active && self.epoch == epoch && !self.rows.iter().any(|e| e.id == event.id) {
            self.trim(event.at);
            self.rows.push(event);
            if self.rows.len() > MAX_PENDING {
                self.rows.remove(0);
            }
        }
    }
}

pub(crate) struct Status {
    pub enabled: bool,
    pub queued: usize,
    pub can_send: bool,
}
fn publisher() -> TraktCredentials {
    TraktCredentials {
        client_id: option_env!("TRAKT_CLIENT_ID").unwrap_or_default().into(),
        client_secret: option_env!("TRAKT_CLIENT_SECRET").unwrap_or_default().into(),
    }
}
fn account_slug(state: &TraktAuthState, time: i64) -> Option<&str> {
    let expires = state
        .created_at?
        .checked_add(state.expires_in?)?
        .checked_mul(1000)?;
    let owner = state.user_slug.as_deref()?;
    (state.is_authenticated()
        && expires > time.saturating_add(60_000)
        && (1..=128).contains(&owner.len())
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    .then_some(owner)
}
impl Data {
    fn playback_activity(&self) -> Result<Outbox> {
        let value = self
            .db
            .get_setting(&nuvio_storage::profile_setting_key(KEY, self.profile))
            .map_err(err)?;
        match value {
            Some(value) => {
                serde_json::from_str(&value).map_err(|_| "Playback activity data is unreadable.".into())
            }
            None => Ok(Outbox::default()),
        }
    }
    fn edit_activity<T>(&self, edit: impl FnOnce(&mut Outbox) -> T) -> Result<T> {
        self.db
            .update_native_playback_activity(self.profile, |state: &mut Outbox| Ok(edit(state)))
            .map_err(err)
    }
    fn scoped_trakt(&self) -> Result<TraktAuthState> {
        let raw = self
            .db
            .get_setting(&nuvio_storage::profile_setting_key(AUTH_KEY, self.profile))
            .map_err(err)?;
        Ok(raw
            .as_deref()
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default())
    }
    pub(crate) fn playback_activity_status(&self) -> Result<Status> {
        let mut state = self.playback_activity()?;
        state.trim(now());
        let can_send = if state.active && publisher().is_configured() {
            let auth = self.scoped_trakt()?;
            account_slug(&auth, now()).is_some_and(|owner| {
                state
                    .rows
                    .iter()
                    .any(|row| row.trakt_account.as_deref() == Some(owner))
            })
        } else {
            false
        };
        Ok(Status {
            enabled: state.active,
            queued: state.rows.len(),
            can_send,
        })
    }
    pub(crate) fn set_playback_activity(&self, active: bool) -> Result<Status> {
        self.edit_activity(|state| {
            state.active = active;
            state.rows.clear();
            state.epoch = uuid::Uuid::new_v4().to_string();
        })?;
        self.playback_activity_status()
    }
    pub(crate) fn clear_playback_activity(&self) -> Result<Status> {
        self.edit_activity(|state| {
            state.rows.clear();
            state.epoch = uuid::Uuid::new_v4().to_string();
        })?;
        self.playback_activity_status()
    }
    fn next_trakt_activity(&self, owner: &str, time: i64) -> Result<Option<Event>> {
        let mut state = self.playback_activity()?;
        state.trim(time);
        Ok(state.rows.into_iter().find(|row| {
            state.active && row.trakt_account.as_deref() == Some(owner) && row.media.episode.is_none()
        }))
    }
    fn acknowledge_activity(&self, event_id: &str) -> Result<()> {
        self.edit_activity(|state| state.rows.retain(|row| row.id != event_id))
    }
    pub(crate) async fn send_trakt_activity(&self) -> Result<usize> {
        let credentials = publisher();
        if !credentials.is_configured() {
            return Err("This build has no Trakt publisher configuration.".into());
        }
        let auth = self.scoped_trakt()?;
        let owner = account_slug(&auth, now())
            .ok_or("No usable same-profile Trakt connection. Reconnect in the existing desktop client.")?;
        let trakt = TraktClient::new(credentials);
        self.send_bound_activity(&trakt, &auth, owner).await
    }
    async fn send_bound_activity(
        &self,
        trakt: &TraktClient,
        auth: &TraktAuthState,
        owner: &str,
    ) -> Result<usize> {
        // A user click is the only caller. Re-check the revocable profile, consent and
        // saved account before each event; no refresh, device pairing or token mutation.
        let mut sent = 0;
        for _ in 0..MAX_SEND_PER_CLICK {
            let Some(event) = self.next_trakt_activity(owner, now())? else {
                break;
            };
            let current = self.scoped_trakt()?;
            if account_slug(&current, now()) != Some(owner) || current.access_token != auth.access_token {
                return Err("The Trakt connection changed. Unsent items remain queued.".into());
            }
            let token = current
                .access_token
                .as_deref()
                .ok_or("No usable Trakt connection.")?;
            let item = TraktScrobbleItem::Movie {
                title: None,
                year: None,
                ids: TraktExternalIds {
                    imdb: Some(event.media.imdb.clone()),
                    ..Default::default()
                },
            };
            // Use one bounded shared request per user action/row. If the reply is lost
            // this is at-least-once, not a claim of provider-level idempotency.
            match tokio::time::timeout(
                std::time::Duration::from_secs(8),
                trakt.send_scrobble_once(
                    self.client.http(),
                    token,
                    event.kind.trakt(),
                    &item,
                    event.percent,
                ),
            )
            .await
            {
                Ok(Ok(_)) => {
                    self.acknowledge_activity(&event.id)?;
                    sent += 1;
                }
                _ => {
                    return Err(format!(
                        "Trakt delivery stopped after {sent} item(s). Unsent activity remains queued."
                    ));
                }
            }
        }
        Ok(sent)
    }

    pub(crate) fn activity_capture(&self, session: &WatchProgressPlaybackSession) -> Option<Capture> {
        let media = Media::from_session(session)?;
        let state = self.playback_activity().ok()?;
        if !state.active || state.epoch.is_empty() || session.profile_id != self.profile {
            return None;
        }
        let trakt_account = if media.episode.is_none() && publisher().is_configured() {
            self.scoped_trakt()
                .ok()
                .and_then(|auth| account_slug(&auth, now()).map(str::to_owned))
        } else {
            None
        };
        Some(Capture::new(self.clone(), state.epoch, media, trakt_account))
    }
}

#[derive(Default)]
struct Lifecycle {
    scrobbles: PlayerScrobbles,
    playing: bool,
    finished: bool,
}
impl Lifecycle {
    fn observe(
        &mut self,
        p: &PlayerPlaybackSnapshot,
        real_frame: bool,
        closing: bool,
    ) -> Option<(Kind, f32)> {
        if !real_frame || self.finished || p.duration_ms <= 0 || is_short_placeholder_duration(p.duration_ms)
        {
            return None;
        }
        let progress = ((p.position_ms.max(0) as f64 / p.duration_ms as f64) * 100.).clamp(0., 100.) as f32;
        let scrobble = if closing || p.ended {
            self.finished = true;
            self.scrobbles.stop(progress, None)
        } else if p.loading {
            return None;
        } else if p.paused {
            self.playing = false;
            self.scrobbles.pause(progress, None)
        } else if !self.playing {
            self.playing = true;
            self.scrobbles.start(progress, true, now())
        } else {
            return None;
        }?;
        // A playback resumed past the completion bar only says "watching now". The queue holds
        // events that can record a viewing, and that viewing is already recorded.
        (!scrobble.sessionless).then(|| (scrobble.action.into(), progress))
    }
}

pub(crate) struct Capture {
    lifecycle: Lifecycle,
    media: Media,
    trakt_account: Option<String>,
    nonce: uuid::Uuid,
    seq: u64,
    sink: mpsc::Sender<Event>,
    writer: JoinHandle<()>,
}
impl Capture {
    fn new(data: Data, epoch: String, media: Media, trakt_account: Option<String>) -> Self {
        let (sink, mut rx) = mpsc::channel::<Event>(32);
        let writer = tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if data.edit_activity(|state| state.append(&epoch, event)).is_err() {
                    break;
                }
            }
        });
        Self {
            lifecycle: Lifecycle::default(),
            media,
            trakt_account,
            nonce: uuid::Uuid::new_v4(),
            seq: 0,
            sink,
            writer,
        }
    }
    pub(crate) fn observe(&mut self, p: &PlayerPlaybackSnapshot, frame: bool, closing: bool) {
        let Ok(permit) = self.sink.try_reserve() else {
            return;
        };
        let Some((kind, percent)) = self.lifecycle.observe(p, frame, closing) else {
            return;
        };
        self.seq += 1;
        permit.send(Event {
            id: format!("{}:{}", self.nonce, self.seq),
            kind,
            media: self.media.clone(),
            percent,
            at: now(),
            trakt_account: self.trakt_account.clone(),
        });
    }
    pub(crate) fn finish(self) -> JoinHandle<()> {
        drop(self.sink);
        self.writer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        sync::Arc,
        time::{Duration, Instant},
    };

    #[test]
    fn a_playback_resumed_past_the_completion_bar_is_not_queued_as_another_viewing() {
        let at = |position_ms, paused, ended| PlayerPlaybackSnapshot {
            position_ms,
            duration_ms: 1_000_000,
            paused,
            ended,
            loading: false,
            ..Default::default()
        };
        // Resumed at 90 %: it starts, pauses and ends without queueing anything.
        let mut resumed = Lifecycle::default();
        assert!(resumed.observe(&at(900_000, false, false), true, false).is_none());
        assert!(resumed.observe(&at(910_000, true, false), true, false).is_none());
        assert!(resumed.observe(&at(910_000, false, false), true, false).is_none());
        assert!(resumed.observe(&at(1_000_000, false, true), true, false).is_none());
        // From the beginning: one start, one pause per stop, one end.
        let mut whole = Lifecycle::default();
        let kinds: Vec<_> = [
            whole.observe(&at(10_000, false, false), true, false),
            whole.observe(&at(20_000, false, false), true, false),
            whole.observe(&at(300_000, true, false), true, false),
            whole.observe(&at(300_000, true, false), true, false),
            whole.observe(&at(300_000, false, false), true, false),
            whole.observe(&at(950_000, false, false), true, true),
            whole.observe(&at(950_000, false, false), true, true),
        ]
        .into_iter()
        .flatten()
        .map(|(kind, _)| kind)
        .collect();
        assert_eq!(kinds, [Kind::Start, Kind::Pause, Kind::Start, Kind::Stop]);
    }

    fn session(profile_id: i32) -> WatchProgressPlaybackSession {
        WatchProgressPlaybackSession {
            profile_id,
            content_type: "movie".into(),
            parent_meta_id: "tt1234567".into(),
            video_id: "tt1234567".into(),
            title: "Not retained".into(),
            ..Default::default()
        }
    }
    #[tokio::test]
    async fn activity_capture_is_opt_in_bounds_duplicates_and_respects_revocation() {
        let db = nuvio_storage::Database::open_in_memory().unwrap();
        let data = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 2).unwrap();
        let other = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 1).unwrap();
        assert!(data.activity_capture(&session(2)).is_none());
        data.set_playback_activity(true).unwrap();
        assert!(data.activity_capture(&session(1)).is_none());
        let mut capture = data.activity_capture(&session(2)).unwrap();
        let mut p = PlayerPlaybackSnapshot {
            duration_ms: 60_000,
            ..Default::default()
        };
        capture.observe(&p, true, false); // placeholder
        p.duration_ms = 600_000;
        capture.observe(&p, false, false); // not decoded
        p.loading = false;
        p.paused = false;
        capture.observe(&p, true, false);
        capture.observe(&p, true, false); // duplicate
        p.paused = true;
        p.position_ms = 180_000;
        capture.observe(&p, true, false);
        p.paused = false;
        capture.observe(&p, true, false);
        p.position_ms = 510_000;
        p.ended = true;
        capture.observe(&p, true, false);
        capture.observe(&p, true, true); // no double stop at EOF and close
        capture.finish().await.unwrap();
        let outbox = data.playback_activity().unwrap();
        assert_eq!(
            outbox.rows.iter().map(|e| e.kind).collect::<Vec<_>>(),
            [Kind::Start, Kind::Pause, Kind::Start, Kind::Stop]
        );
        assert_eq!(outbox.rows.last().unwrap().percent, 85.);
        assert!(other.playback_activity().unwrap().rows.is_empty());
        let raw = db
            .get_setting(&nuvio_storage::profile_setting_key(KEY, 2))
            .unwrap()
            .unwrap();
        assert!(!raw.contains("Not retained") && !raw.contains("http"));
        let event = outbox.rows[0].clone();
        data.edit_activity(|state| state.append(&outbox.epoch, event.clone()))
            .unwrap();
        assert_eq!(data.playback_activity().unwrap().rows.len(), 4);
        data.clear_playback_activity().unwrap();
        data.edit_activity(|state| state.append(&outbox.epoch, event))
            .unwrap();
        assert!(data.playback_activity().unwrap().rows.is_empty());
        db.replace_session("different", true).unwrap();
        assert!(data.playback_activity_status().is_err());
    }

    #[tokio::test]
    async fn explicit_trakt_delivery_keeps_failed_item_and_acks_only_same_profile() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (action, status) in [("start", 201), ("pause", 503), ("pause", 201), ("stop", 409)] {
                let deadline = Instant::now() + Duration::from_secs(8);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("missing loopback request: {e}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("POST /scrobble/{action} ")));
                let mut length = 0;
                let mut authorized = false;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(size) = lower.strip_prefix("content-length:") {
                        length = size.trim().parse().unwrap();
                    }
                    authorized |= lower.trim() == "authorization: bearer fixture-access";
                }
                assert!(authorized);
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["movie"]["ids"]["imdb"], "tt1234567");
                assert!(body["progress"].as_f64().unwrap() >= 0.);
                write!(stream, "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
            }
        });
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = crate::services::library::test_profile_data(db, 2).unwrap();
        data.set_playback_activity(true).unwrap();
        let auth = TraktAuthState {
            access_token: Some("fixture-access".into()),
            refresh_token: Some("fixture-refresh".into()),
            user_slug: Some("fixture-owner".into()),
            created_at: Some(now() / 1000),
            expires_in: Some(3600),
            ..Default::default()
        };
        data.db
            .set_setting(
                &nuvio_storage::profile_setting_key(AUTH_KEY, 2),
                &serde_json::to_string(&auth).unwrap(),
            )
            .unwrap();
        let epoch = data.playback_activity().unwrap().epoch;
        data.edit_activity(|state| {
            let time = now();
            for (i, kind) in [Kind::Start, Kind::Pause, Kind::Stop].into_iter().enumerate() {
                state.append(
                    &epoch,
                    Event {
                        id: i.to_string(),
                        kind,
                        media: Media::from_session(&session(2)).unwrap(),
                        percent: 30.,
                        at: time,
                        trakt_account: Some("fixture-owner".into()),
                    },
                );
            }
        })
        .unwrap();
        let client = TraktClient::with_base_url(
            base,
            TraktCredentials {
                client_id: "fixture".into(),
                client_secret: "fixture".into(),
            },
        );
        assert_eq!(
            data.send_bound_activity(&client, &auth, "wrong-owner")
                .await
                .unwrap(),
            0
        );
        assert!(
            data.send_bound_activity(&client, &auth, "fixture-owner")
                .await
                .is_err()
        );
        assert_eq!(data.playback_activity().unwrap().rows[0].kind, Kind::Pause);
        assert_eq!(
            data.send_bound_activity(&client, &auth, "fixture-owner")
                .await
                .unwrap(),
            2
        );
        assert!(data.playback_activity().unwrap().rows.is_empty());
        server.join().unwrap();
    }
}
