//! Application-owned Watch Party lifetime around the shared RPC and realtime repository.
//! Account/profile changes revoke the token and cancel the actor before a new room can publish.
use super::{Data, Result};
use nuvio_core::meta::MetaDetails;
use nuvio_party::{
    ActiveParty, PartyChatMessage, PartyError, PartyIdentity, PartyMedia, PartyPreview, PartyRepository,
    PartyRepositoryConfig, PartyTimings, SupabasePartyRealtime, SupabasePartyRpc, is_valid_party_code,
    normalize_party_code, party_error_of,
};
use nuvio_party::{
    PARTY_TICK_MS, PartyMemberStatus, PlayerSyncAction, PlayerSyncInput, PlayerSyncLoop, PlayerSyncSnapshot,
};
use nuvio_sync::{Accounts, User, installation_id};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Duration, MissedTickBehavior};

const UNAVAILABLE: &str = "Watch Party is unavailable on this server.";
const SIGN_IN: &str = "Sign in with an account to use Watch Party.";

type Token = Arc<Mutex<Option<String>>>;

#[derive(Clone, Default, PartialEq)]
pub struct View {
    pub room: Option<ActiveParty>,
    pub preview: Option<PartyPreview>,
    preview_code: Option<String>,
    pub messages: Vec<PartyChatMessage>,
    pub unread: usize,
    pub busy: bool,
    pub unavailable: bool,
    pub error: Option<&'static str>,
}

impl View {
    pub fn preview_for(&self, raw: &str) -> Option<&PartyPreview> {
        (self.preview_code.as_deref() == Some(normalize_party_code(raw).as_str()))
            .then_some(self.preview.as_ref())
            .flatten()
    }
}

pub enum Action {
    Preview(String),
    Join(String),
    Create(Box<PartyMedia>),
    Send(String),
    SendTo {
        room: String,
        member: String,
        body: String,
    },
    Retry(String),
    MarkChatRead {
        room: String,
        member: String,
    },
    HostOnly(bool),
    RemoveMember {
        room: String,
        host: String,
        target: String,
    },
    Leave,
    End,
    Timeline(TimelineControl),
    ReplaceMedia {
        room: String,
        member: String,
        previous: String,
        local: MediaScope,
        target: Box<PartyMedia>,
    },
}

pub struct TimelineControl {
    room_id: String,
    member_id: String,
    scope: MediaScope,
    command: Control,
}

impl Action {
    pub fn timeline(room: &ActiveParty, scope: MediaScope, command: Control) -> Self {
        Self::Timeline(TimelineControl {
            room_id: room.id.clone(),
            member_id: room.member_id.clone(),
            scope,
            command,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct MediaScope {
    pub key: String,
    pub generation: u64,
}

#[derive(Clone)]
pub struct LocalPlayback {
    pub scope: MediaScope,
    pub snapshot: PlayerSyncSnapshot,
    pub error: bool,
    pub scrubbing: bool,
}

#[derive(Clone, Copy)]
pub enum Control {
    Toggle,
    Pause(bool),
    SeekBy(i64),
    SeekTo(i64),
    Speed(f32),
}

pub struct Correction {
    pub scope: MediaScope,
    pub room_id: String,
    pub control_member: Option<String>,
    pub effects: Vec<PlayerSyncAction>,
}

struct Timeline {
    samples: watch::Receiver<Option<LocalPlayback>>,
    corrections: mpsc::Sender<Correction>,
    loop_state: Option<(String, MediaScope, bool, PlayerSyncLoop)>,
    browsing: bool,
    start: std::time::Instant,
}
impl Timeline {
    async fn update(&mut self, repository: &Arc<PartyRepository>) {
        let snapshot = repository.snapshot().await;
        let Some(room) = snapshot.state.party else {
            self.loop_state = None;
            self.browsing = false;
            return;
        };
        if !room.connected {
            self.loop_state = None;
            self.browsing = false;
            return;
        }
        let local = self
            .samples
            .borrow()
            .clone()
            .filter(|local| local.scope.key == room.media.key() && room.connected);
        let Some(local) = local else {
            self.loop_state = None;
            if !self.browsing {
                repository
                    .set_local_status(PartyMemberStatus::Browsing, None, None)
                    .await;
                self.browsing = true;
            }
            return;
        };
        self.browsing = false;
        // A newly opened decoder publishes a zero-duration, paused/loading snapshot before
        // mpv completes loading. Do not initialize the room's play intent from that placeholder.
        let ready = !local.error && local.snapshot.duration_ms > 0 && !local.snapshot.loading;
        if self
            .loop_state
            .as_ref()
            .is_none_or(|(id, scope, initialized, _)| {
                id != &room.id || scope != &local.scope || ready && !initialized
            })
        {
            self.loop_state = Some((
                room.id.clone(),
                local.scope.clone(),
                ready,
                PlayerSyncLoop::new(local.scope.key.clone(), local.snapshot.is_playing()),
            ));
        }
        let (_, _, initialized, player) = self.loop_state.as_mut().expect("checked above");
        let actions = player.tick(&PlayerSyncInput {
            party: &room,
            playback: snapshot.playback.as_ref(),
            initial_load_completed: *initialized,
            snapshot: local.snapshot,
            now_ms: repository.now_ms(),
            mono_ms: self.start.elapsed().as_millis() as i64,
            away_from_playback: false,
            error: local.error,
            is_scrubbing: local.scrubbing,
            party_key: &local.scope.key,
        });
        let mut effects = Vec::new();
        for action in actions {
            match action {
                PlayerSyncAction::SetLocalStatus {
                    status,
                    media_key,
                    behind_ms,
                } => {
                    repository
                        .set_local_status(status, Some(media_key), behind_ms)
                        .await;
                }
                PlayerSyncAction::PublishPlayback {
                    paused,
                    position_ms,
                    rate,
                } => {
                    let _ = repository
                        .publish_playback_for(&room, paused, position_ms, rate)
                        .await;
                }
                PlayerSyncAction::SeekTo(_)
                | PlayerSyncAction::SetPaused(_)
                | PlayerSyncAction::SetSpeed(_) => effects.push(action),
                PlayerSyncAction::Message(_) => {}
            }
        }
        if !effects.is_empty()
            && self
                .corrections
                .try_send(Correction {
                    scope: local.scope,
                    room_id: room.id,
                    control_member: None,
                    effects,
                })
                .is_err()
        {
            // UI is back-pressured. Retry from authoritative state, never grow a command queue.
            self.loop_state = None;
        }
    }

    async fn control(&mut self, repository: &Arc<PartyRepository>, request: TimelineControl) -> bool {
        let TimelineControl {
            room_id,
            member_id,
            scope,
            command,
        } = request;
        let local = self.samples.borrow().clone();
        let snapshot = repository.snapshot().await;
        let (Some(local), Some(room)) = (local, snapshot.state.party) else {
            return false;
        };
        if !room.can_control()
            || !room.connected
            || room.id != room_id
            || room.member_id != member_id
            || room.media.key() != scope.key
            || local.scope != scope
            || local.error
            || local.snapshot.duration_ms <= 0
        {
            return false;
        }
        let latest = snapshot
            .playback
            .as_ref()
            .filter(|state| state.media_key.as_deref() == Some(scope.key.as_str()));
        let mut position = latest.map_or(local.snapshot.position_ms, |state| {
            nuvio_party::PartySync::expected_position_ms(
                state,
                repository.now_ms(),
                local.snapshot.duration_ms,
            )
        });
        let mut paused = latest.map_or(local.snapshot.paused, |state| state.paused);
        let mut rate = latest.map_or(local.snapshot.speed, |state| state.rate);
        let mut effects = Vec::with_capacity(2);
        match command {
            Control::Toggle => {
                if local.snapshot.ended {
                    position = 0;
                    effects.push(PlayerSyncAction::SeekTo(0));
                    paused = false
                } else {
                    paused = !paused
                }
                effects.push(PlayerSyncAction::SetPaused(paused));
            }
            Control::Pause(value) => {
                if paused == value {
                    return true;
                }
                paused = value;
                effects.push(PlayerSyncAction::SetPaused(paused));
            }
            Control::SeekBy(delta) => {
                position = position
                    .saturating_add(delta)
                    .clamp(0, local.snapshot.duration_ms);
                effects.push(PlayerSyncAction::SeekTo(position));
            }
            Control::SeekTo(target) => {
                position = target.clamp(0, local.snapshot.duration_ms);
                effects.push(PlayerSyncAction::SeekTo(position));
            }
            Control::Speed(speed) if speed.is_finite() => {
                rate = speed.clamp(0.25, 4.);
                effects.push(PlayerSyncAction::SetSpeed(rate));
            }
            Control::Speed(_) => return false,
        }
        let Ok(delivery) = self.corrections.try_reserve() else {
            return false;
        };
        if !repository
            .publish_playback_for(&room, paused, position, rate)
            .await
        {
            return false;
        }
        delivery.send(Correction {
            scope,
            room_id: room.id,
            control_member: Some(room.member_id),
            effects,
        });
        true
    }
}

pub struct Session {
    tx: mpsc::Sender<Action>,
    view: watch::Receiver<View>,
    cancel: Option<oneshot::Sender<()>>,
    token: Token,
    sample: watch::Sender<Option<LocalPlayback>>,
    corrections: Option<mpsc::Receiver<Correction>>,
    pub custom_server: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        *self
            .token
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}

impl Session {
    pub fn subscribe(&self) -> watch::Receiver<View> {
        self.view.clone()
    }

    pub fn sample(&self, value: Option<LocalPlayback>) {
        self.sample.send_replace(value);
    }

    pub fn corrections(&mut self) -> Option<mpsc::Receiver<Correction>> {
        self.corrections.take()
    }

    pub fn send(&self, action: Action) -> Result<()> {
        self.tx.try_send(action).map_err(|error| {
            if matches!(error, mpsc::error::TrySendError::Full(_)) {
                "A Watch Party request is already in progress. Try again."
            } else {
                "Open Watch Party again to reconnect."
            }
            .into()
        })
    }

    pub async fn open(accounts: Arc<Accounts>, data: Data) -> Result<Self> {
        let (origin, key) = accounts.watch_party_endpoint().ok_or(UNAVAILABLE)?;
        // Do not expose a bearer token over an insecure custom endpoint. Test transports are
        // injected below this boundary, so production never special-cases loopback.
        if !url::Url::parse(origin).is_ok_and(|url| {
            url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        }) {
            return Err("Watch Party requires a secure HTTPS account server.".into());
        }
        let user = accounts
            .current_user()
            .await
            .filter(|user| !user.is_anonymous)
            .ok_or(SIGN_IN)?;
        let profile = accounts
            .profile_state()
            .await
            .ok()
            .and_then(|state| state.active_profile)
            .filter(|p| p.profile_index == data.profile)
            .ok_or("Select an unlocked profile to use Watch Party.")?;
        let initial_token = fresh_token(&accounts, &user, data.profile).await.ok_or(SIGN_IN)?;
        let device_id = accounts
            .with_account_data(&user, installation_id)
            .await
            .map_err(|_| SIGN_IN)?
            .map_err(|_| "Could not read the app installation identity.")?;
        let token = Arc::new(Mutex::new(Some(initial_token)));
        let holder = token.clone();
        let provider = Arc::new(move || {
            holder
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        });
        let rpc = SupabasePartyRpc::new(origin, key, provider.clone()).map_err(|_| UNAVAILABLE)?;
        let realtime = SupabasePartyRealtime::new(origin, key, provider).map_err(|_| UNAVAILABLE)?;
        let custom_server =
            option_env!("SUPABASE_URL").is_none_or(|official| official.trim_end_matches('/') != origin);
        let repository = PartyRepository::new(
            Arc::new(rpc),
            Arc::new(realtime),
            PartyRepositoryConfig {
                device_id: device_id.clone(),
                // Local/signed avatar links can carry credentials, so share name and color only.
                identity: PartyIdentity::from_profile(
                    device_id,
                    Some(&profile.name),
                    None,
                    Some(&profile.avatar_color_hex),
                    Some(profile.profile_index),
                ),
                signed_in_non_anonymous: true,
                server_supports_watch_party: true,
                timings: PartyTimings::default(),
            },
        );
        let index = data.profile;
        let refresh: Refresh = Arc::new(move || {
            let (accounts, user) = (accounts.clone(), user.clone());
            Box::pin(async move { fresh_token(&accounts, &user, index).await })
        });
        Ok(Self::launch(repository, token, refresh, custom_server))
    }

    fn launch(repository: Arc<PartyRepository>, token: Token, refresh: Refresh, custom_server: bool) -> Self {
        repository.require_authoritative_catalog_media();
        let (tx, rx) = mpsc::channel(1);
        let (view_tx, view) = watch::channel(View {
            busy: true,
            ..Default::default()
        });
        let (sample, samples) = watch::channel(None);
        let (correction_tx, corrections) = mpsc::channel(8);
        let timeline = Timeline {
            samples,
            corrections: correction_tx,
            loop_state: None,
            browsing: false,
            start: std::time::Instant::now(),
        };
        let (cancel, stop) = oneshot::channel();
        let actor_token = token.clone();
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = stop => {},
                _ = run(&repository, &actor_token, refresh, rx, view_tx.clone(), timeline) => {},
            }
            *actor_token
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            repository.stop().await;
            view_tx.send_replace(View {
                unavailable: true,
                error: Some("Watch Party disconnected."),
                ..Default::default()
            });
        });
        Self {
            tx,
            view,
            cancel: Some(cancel),
            token,
            sample,
            corrections: Some(corrections),
            custom_server,
        }
    }
}

type Refresh = Arc<
    dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>> + Send + Sync,
>;

async fn fresh_token(accounts: &Accounts, owner: &User, index: i32) -> Option<String> {
    let user = accounts.refresh_if_due().await.ok()??;
    if user.is_anonymous || user.id != owner.id {
        return None;
    }
    let active = accounts.profile_state().await.ok()?.active_profile?;
    if active.profile_index != index {
        return None;
    }
    accounts.access_token().await
}

async fn publish(repository: &PartyRepository, view: &mut View, out: &watch::Sender<View>) {
    let snapshot = repository.snapshot().await;
    view.room = snapshot.state.party;
    let chat = repository.chat().snapshot().await;
    view.messages = chat.messages;
    view.unread = chat.unread;
    out.send_if_modified(|old| {
        if old == view {
            false
        } else {
            *old = view.clone();
            true
        }
    });
}

async fn run(
    repository: &Arc<PartyRepository>,
    token: &Token,
    refresh: Refresh,
    mut rx: mpsc::Receiver<Action>,
    out: watch::Sender<View>,
    mut timeline: Timeline,
) {
    let mut repo_events = repository.subscribe();
    let mut chat_events = repository.chat().subscribe();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    tick.tick().await;
    let mut playback_tick = tokio::time::interval(Duration::from_millis(PARTY_TICK_MS));
    playback_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let enabled = repository.refresh_enabled().await;
    let mut view = View {
        unavailable: enabled != Some(true),
        error: match enabled {
            None => Some("Could not check whether Watch Party is enabled. Reopen Watch Party to retry."),
            Some(false) => Some(UNAVAILABLE),
            Some(true) => None,
        },
        ..Default::default()
    };
    publish(repository, &mut view, &out).await;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let Some(next) = refresh().await else { return };
                let changed = {
                    let mut current = token.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if current.is_none() { return }
                    if current.as_ref() == Some(&next) { false } else { *current = Some(next.clone()); true }
                };
                if changed { repository.update_auth(Some(next)).await }
            }
            event = repo_events.recv() => {
                if let Ok(nuvio_party::PartyRepositoryEvent::Event(event)) = event {
                    view.error = match event {
                        nuvio_party::PartyEvent::Ended => Some(error_text(PartyError::Ended)),
                        nuvio_party::PartyEvent::Removed => Some(error_text(PartyError::Removed)),
                        _ => view.error,
                    };
                }
                publish(repository, &mut view, &out).await
            },
            _ = chat_events.recv() => publish(repository, &mut view, &out).await,
            _ = playback_tick.tick(), if view.room.is_some() => timeline.update(repository).await,
            Some(action) = rx.recv(), if !view.unavailable => {
                if let Action::Timeline(request) = action {
                    let before = view.error;
                    view.error = (!timeline.control(repository,request).await)
                        .then_some("Party playback changed or controls are not available.");
                    if before != view.error {
                        publish(repository, &mut view, &out).await;
                    }
                    continue;
                }
                if let Action::MarkChatRead { room, member } = action {
                    if repository.snapshot().await.state.party.as_ref()
                        .is_some_and(|p| p.id == room && p.member_id == member)
                    {
                        repository.chat().mark_read().await;
                        publish(repository, &mut view, &out).await;
                    }
                    continue;
                }
                view.busy = true;
                view.error = None;
                publish(repository, &mut view, &out).await;
                view.error = if let Action::ReplaceMedia { room, member, previous, local, target } = action {
                    let confirmed = async {
                        let snapshot = repository.snapshot().await;
                        let current = snapshot.state.party.filter(|p| p.connected && p.is_host() && p.can_control()
                            && p.id == room && p.member_id == member && p.media.key() == previous)?;
                        let sample = timeline.samples.borrow().clone().filter(|sample|
                            sample.scope == local && !sample.error && !sample.snapshot.loading
                                && !sample.snapshot.ended && sample.snapshot.duration_ms > 0)?;
                        if target.key() != local.key || !catalog_replacement(&target) { return None; }
                        repository.publish_catalog_media(&current, *target, sample.snapshot.paused,
                            sample.snapshot.position_ms.clamp(0, sample.snapshot.duration_ms)).await.then_some(())
                    }.await;
                    confirmed.is_none().then_some("The room or playback changed. Try switching again.")
                } else {
                    apply(repository, &mut view, action).await.map(error_text)
                };
                view.busy = false;
                if repository.snapshot().await.state.party.is_some() {
                    view.preview = None;
                    view.preview_code = None;
                }
                publish(repository, &mut view, &out).await;
            }
        }
    }
}

async fn apply(repository: &Arc<PartyRepository>, view: &mut View, action: Action) -> Option<PartyError> {
    match action {
        Action::Preview(raw) if view.room.is_none() && is_valid_party_code(&raw) => {
            let code = normalize_party_code(&raw);
            let preview = repository.preview(&code).await;
            let error = party_error_of(preview.error.as_deref());
            view.preview_code = Some(code);
            view.preview = Some(preview);
            error
        }
        Action::Join(raw) if view.room.is_none() && view.preview_for(&raw).is_some() => {
            if view.preview.as_ref().is_some_and(PartyPreview::is_full) {
                Some(PartyError::Full)
            } else if let Some(error) = view
                .preview
                .as_ref()
                .and_then(|p| party_error_of(p.error.as_deref()))
            {
                Some(error)
            } else {
                repository.join(&raw).await
            }
        }
        Action::Create(media) if view.room.is_none() => repository.create(*media).await,
        Action::Send(text) if view.room.is_some() => {
            repository.chat().send(&text).await;
            None
        }
        Action::SendTo { room, member, body }
            if view
                .room
                .as_ref()
                .is_some_and(|p| p.connected && p.id == room && p.member_id == member) =>
        {
            (!repository.chat().send_for(&room, &member, &body).await).then_some(PartyError::Unavailable)
        }
        Action::Retry(key) if view.room.is_some() => {
            repository.chat().retry(&key).await;
            None
        }
        Action::Leave if view.room.is_some() => {
            repository.leave().await;
            None
        }
        Action::End if view.room.as_ref().is_some_and(ActiveParty::is_host) => {
            repository.end().await;
            repository
                .snapshot()
                .await
                .state
                .party
                .is_some()
                .then_some(PartyError::Network)
        }
        Action::RemoveMember { room, host, target } => {
            repository.remove_member_for(&room, &host, &target).await.err()
        }
        Action::HostOnly(enabled) if view.room.as_ref().is_some_and(ActiveParty::is_host) => {
            repository.set_host_only(enabled).await;
            repository
                .snapshot()
                .await
                .state
                .party
                .is_some_and(|p| p.host_only != enabled)
                .then_some(PartyError::Network)
        }
        _ => Some(PartyError::Unavailable),
    }
}

fn error_text(error: PartyError) -> &'static str {
    match error {
        PartyError::NotFound => "No Watch Party has that code.",
        PartyError::Full => "This party is full.",
        PartyError::Removed => "You were removed from the party.",
        PartyError::Ended => "This party has ended.",
        PartyError::RateLimited => "Too many requests. Wait and try again.",
        PartyError::SignInRequired => SIGN_IN,
        PartyError::Unavailable => UNAVAILABLE,
        PartyError::Network => "Could not reach Watch Party. Try again.",
    }
}

/// Send the selected title/episode identity, never provider URLs, source details or headers.
/// Each viewer resolves the content using their own installed addons.
pub(crate) fn public_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id.starts_with("srv1:")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-' | b'.'))
}

pub(crate) fn catalog_replacement(target: &PartyMedia) -> bool {
    public_id(&target.meta_id)
        && match target.meta_type.as_str() {
            "movie" => target.video_id.is_none() && target.season.is_none() && target.episode.is_none(),
            "series" => {
                target.video_id.as_ref().is_some_and(|id| public_id(id))
                    && target.season.is_some_and(|n| n >= 0)
                    && target.episode.is_some_and(|n| n > 0)
            }
            _ => false,
        }
        && target.source.is_none()
        && target.poster.is_none()
        && target.logo.is_none()
        && target.background.is_none()
        && target.description.is_none()
        && target.title == public_label(&target.title)
        && target
            .episode_title
            .as_ref()
            .is_none_or(|title| *title == public_label(title))
}

fn public_label(text: &str) -> String {
    let folded = text.to_ascii_lowercase();
    if text.contains(['/', '\\'])
        || folded.contains("%2f")
        || folded.contains("%5c")
        || ["token=", "signature=", "password=", "authorization:"]
            .iter()
            .any(|key| folded.contains(key))
    {
        return "Title".into();
    }
    text.chars().filter(|ch| !ch.is_control()).take(150).collect()
}

pub fn media(meta: &MetaDetails, video: Option<&str>) -> Option<PartyMedia> {
    // A server id contains private connection and item identities, not a catalog identifier
    // other members can resolve. Never upload that identity to a room.
    if !public_id(&meta.id) || video.is_some_and(|id| !public_id(id)) {
        return None;
    }

    let episode = match meta.kind.as_str() {
        // Providers may supply a default playable video inside a movie's
        // metadata. It is not a TV episode or part of the shared movie identity.
        "movie" => None,
        "series" => Some(
            meta.videos
                .iter()
                .find(|item| Some(item.id.as_str()) == video && item.available)?,
        ),
        _ => return None,
    };
    Some(PartyMedia {
        kind: if episode.is_some() {
            "episode".into()
        } else {
            "movie".into()
        },
        meta_id: meta.id.clone(),
        meta_type: meta.kind.clone(),
        title: public_label(&meta.name),
        episode_title: episode.map(|e| public_label(&e.title)),
        video_id: episode.map(|e| e.id.clone()),
        season: episode.and_then(|e| e.season),
        episode: episode.and_then(|e| e.episode),
        ..Default::default()
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nuvio_party::{
        PartyRealtime, PartyRealtimeCommand, PartyRealtimeEvent, PartyRealtimeHandle, PartyTransportError,
    };
    use serde_json::{Value, json};
    use std::{
        future::Future,
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        pin::Pin,
    };
    use tokio::time::timeout;

    #[test]
    fn catalog_party_movie_identity_ignores_embedded_video_but_rejects_private_selection() {
        use nuvio_core::meta::MetaVideo;
        let movie = MetaDetails {
            kind: "movie".into(),
            id: "tt0133093".into(),
            name: "Synthetic movie".into(),
            videos: vec![MetaVideo {
                id: "tt0133093".into(),
                title: "Default video".into(),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let playing = media(&movie, Some(&movie.id)).unwrap();
        assert_eq!(playing, media(&movie, None).unwrap());
        assert_eq!(playing.kind, "movie");
        assert_eq!(playing.video_id, None);
        assert!(catalog_replacement(&playing));
        assert!(media(&movie, Some("srv1:private")).is_none());
        let private = MetaDetails {
            id: "srv1:private".into(),
            ..movie
        };
        assert!(media(&private, Some("tt0133093")).is_none());
    }

    #[test]
    fn catalog_party_series_identity_keeps_the_exact_available_episode() {
        use nuvio_core::meta::MetaVideo;
        let episode = |id: &str, number, available| MetaVideo {
            id: id.into(),
            title: format!("Synthetic episode {number}"),
            season: Some(2),
            episode: Some(number),
            available,
            ..Default::default()
        };
        let series = MetaDetails {
            kind: "series".into(),
            id: "tt0000123".into(),
            videos: vec![
                episode("tt0000123:2:1", 1, true),
                episode("tt0000123:2:2", 2, true),
                episode("tt0000123:2:3", 3, false),
                episode("srv1:private", 4, true),
            ],
            ..Default::default()
        };
        let target = media(&series, Some("tt0000123:2:2")).unwrap();
        assert_eq!(target.kind, "episode");
        assert_eq!(target.video_id.as_deref(), Some("tt0000123:2:2"));
        assert_eq!(target.season.zip(target.episode), Some((2, 2)));
        assert_eq!(target.key(), "series|tt0000123|2|2");
        assert!(catalog_replacement(&target));
        for id in ["tt0000123:2:3", "tt0000123:1:2", "srv1:private"] {
            assert!(media(&series, Some(id)).is_none());
        }
    }

    struct Realtime;
    impl PartyRealtime for Realtime {
        fn open<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: bool,
        ) -> Pin<
            Box<
                dyn Future<Output = std::result::Result<PartyRealtimeHandle, PartyTransportError>>
                    + Send
                    + 'a,
            >,
        > {
            Box::pin(async {
                let (events_tx, events) = mpsc::unbounded_channel();
                let (commands, mut rx) = mpsc::unbounded_channel();
                let _ = events_tx.send(PartyRealtimeEvent::Connected(true));
                tokio::spawn(async move {
                    while let Some(command) = rx.recv().await {
                        if matches!(command, PartyRealtimeCommand::Close) {
                            break;
                        }
                    }
                    drop(events_tx);
                });
                Ok(PartyRealtimeHandle { events, commands })
            })
        }
    }

    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    #[derive(Default, Clone)]
    pub(crate) struct TwoRoom(Arc<Mutex<Bus>>);

    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    #[derive(Default)]
    struct Bus {
        peers: std::collections::BTreeMap<String, (bool, mpsc::UnboundedSender<PartyRealtimeEvent>)>,
        state: Vec<(String, Value)>,
    }

    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    impl TwoRoom {
        pub(crate) fn connection(&self, member: &str, connected: bool) {
            let mut bus = self.0.lock().unwrap();
            let peer = bus.peers.get_mut(member).expect("fixture member did not connect");
            peer.0 = connected;
            peer.1.send(PartyRealtimeEvent::Connected(connected)).unwrap();
        }

        pub(crate) fn playback_states(&self) -> Vec<(String, Value)> {
            self.0.lock().unwrap().state.clone()
        }

        pub(crate) fn joined(&self, member: &str) -> bool {
            self.0.lock().unwrap().peers.contains_key(member)
        }
    }

    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    impl PartyRealtime for TwoRoom {
        fn open<'a>(
            &'a self,
            room: &'a str,
            member: &'a str,
            _: bool,
        ) -> Pin<
            Box<
                dyn Future<Output = std::result::Result<PartyRealtimeHandle, PartyTransportError>>
                    + Send
                    + 'a,
            >,
        > {
            Box::pin(async move {
                assert_eq!(room, "fixture-room", "fixture cannot route another room");
                let bus = self.clone();
                let sender = member.to_owned();
                let (events_tx, events) = mpsc::unbounded_channel();
                let (commands, mut receive) = mpsc::unbounded_channel();
                events_tx.send(PartyRealtimeEvent::Connected(true)).unwrap();
                bus.0
                    .lock()
                    .unwrap()
                    .peers
                    .insert(sender.clone(), (true, events_tx));
                tokio::spawn(async move {
                    while let Some(command) = receive.recv().await {
                        let Some(event) = (match command {
                            PartyRealtimeCommand::Close => break,
                            PartyRealtimeCommand::Send { event, payload } => Some((event, payload)),
                            _ => None,
                        }) else {
                            continue;
                        };
                        let mut inner = bus.0.lock().unwrap();
                        let (name, payload) = event;
                        // Never route streams from a fixture; status and native playback only.
                        assert_ne!(name, "stream");
                        if name == "state" {
                            inner.state.push((sender.clone(), payload.clone()));
                        }
                        if !inner.peers.get(&sender).is_some_and(|peer| peer.0) {
                            continue;
                        }
                        for (recipient, (online, peer)) in &inner.peers {
                            if *online && recipient != &sender {
                                let _ = peer.send(PartyRealtimeEvent::Message {
                                    event: name.clone(),
                                    payload: payload.clone(),
                                });
                            }
                        }
                    }
                    bus.0.lock().unwrap().peers.remove(&sender);
                });
                Ok(PartyRealtimeHandle { events, commands })
            })
        }
    }

    type RoomNotice = Box<dyn Fn(&str, Value) + Send>;

    fn server(two_clients: bool) -> (String, mpsc::UnboundedReceiver<(String, Value)>) {
        media_server(two_clients, None)
    }

    fn media_server(
        two_clients: bool,
        notice: Option<RoomNotice>,
    ) -> (String, mpsc::UnboundedReceiver<(String, Value)>) {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let (seen, requests) = mpsc::unbounded_channel();
        std::thread::spawn(move || {
            let mut selected: Option<Value> = None;
            let mut follower_removed = false;
            while !seen.is_closed() {
                let Ok((mut stream, _)) = socket.accept() else {
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or_default() == 0 {
                    continue;
                }
                let op = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .trim_start_matches("/rest/v1/rpc/watch_party_")
                    .to_owned();
                let mut length = 0;
                let mut authorized = false;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or_default() == 0 || line.trim().is_empty() {
                        break;
                    }
                    if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = size.trim().parse::<usize>().unwrap();
                    }
                    if line
                        .trim()
                        .eq_ignore_ascii_case("authorization: Bearer synthetic")
                    {
                        authorized = true;
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let params: Value = serde_json::from_slice(&body).unwrap();
                let _ = seen.send((op.clone(), params.clone()));
                let title =
                    json!({"type":"movie","title":"Fixture Movie","meta_type":"movie","meta_id":"tt1"});
                let member = json!({"id":"fixture-host","display_name":"Fixture Host"});
                let room = |locked| json!({"party":{"id":"fixture-room","code":"ABC234","host_member_id":"fixture-host","media":title,"max_members":5,"host_only":locked},"members":[member],"member_id":"fixture-host"});
                let response = match op.as_str() {
                    "create" | "join" | "heartbeat" | "update" if two_clients => {
                        if op == "update" && params["p_media"].is_object()
                            && authorized && params["p_device_id"] == "fixture-host-device"
                        {
                            let new = json!({"media":params["p_media"],"playback":params["p_playback"]});
                            if let Some(notice) = &notice { notice("media", new.clone()); }
                            selected = Some(new);
                        }
                        let mut result = room(true);
                        if let Some(selected) = &selected {
                            result["party"]["media"] = selected["media"].clone();
                            result["party"]["playback"] = selected["playback"].clone();
                        }
                        if params["p_device_id"] == "fixture-follower-device" {
                            result["member_id"] = json!("fixture-follower");
                        }
                        if !follower_removed {
                            result["members"].as_array_mut().unwrap().push(
                                json!({"id":"fixture-follower","display_name":"Fixture Follower"}),
                            );
                        }
                        if let Some(playback) = params.get("p_playback") {
                            result["playback"] = playback.clone();
                        }
                        result
                    }
                    "remove_member" if two_clients && authorized
                        && params["p_party_id"] == "fixture-room"
                        && params["p_device_id"] == "fixture-host-device"
                        && params["p_member_id"] == "fixture-follower" => {
                        follower_removed = true;
                        if let Some(notice) = &notice {
                            notice("member_left", json!({
                                "member_id":"fixture-follower","reason":"removed","host_member_id":"fixture-host"
                            }));
                        }
                        json!({"ok":true})
                    }
                    "enabled" => json!(true),
                    "preview" => json!({"media":title,"host":member,"members":1,"max_members":5}),
                    "join" if params["p_code"] == "GUE234" => {
                        let mut locked = room(true);
                        locked["member_id"] = json!("fixture-viewer");
                        locked["party"]["code"] = json!("GUE234");
                        locked
                    }
                    "create" | "join" | "heartbeat" => room(false),
                    "set_host_only" => room(true),
                    "clock" => json!(1_000),
                    "send_message" if two_clients && authorized
                        && params["p_party_id"] == "fixture-room"
                        && matches!(params["p_device_id"].as_str(), Some("fixture-host-device" | "fixture-follower-device")) => {
                        let (id, member, name) = if params["p_device_id"] == "fixture-host-device" {
                            (101, "fixture-host", "Fixture Host")
                        } else {
                            (102, "fixture-follower", "Fixture Follower")
                        };
                        let message = json!({"id":id,"member_id":member,"name":name,
                            "body":params["p_body"],"client_id":params["p_client_id"],"sent_at":id * 10});
                        if let Some(notice) = &notice { notice("chat", message.clone()); }
                        json!({"message":message})
                    }
                    "send_message" => json!({"message":{"id":1,"member_id":"fixture-host","body":params["p_body"],"client_id":params["p_client_id"],"sent_at":1_000}}),
                    "list_messages" => json!({"messages":[]}),
                    "end" | "leave" => json!({"ok":true}),
                    _ => json!({"error":"unsupported_test_operation"}),
                }.to_string();
                let status = if authorized { "200 OK" } else { "401 Unauthorized" };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                );
            }
        });
        (base, requests)
    }

    async fn wait(view: &mut watch::Receiver<View>, check: impl Fn(&View) -> bool) {
        timeout(Duration::from_secs(4), view.wait_for(check))
            .await
            .unwrap()
            .unwrap();
    }

    pub(crate) fn fixture() -> (
        Session,
        Arc<PartyRepository>,
        Token,
        mpsc::UnboundedReceiver<(String, Value)>,
    ) {
        let (server, seen) = server(false);
        let token = Arc::new(Mutex::new(Some("synthetic".into())));
        let slot = token.clone();
        let rpc =
            SupabasePartyRpc::new(server, "fixture", Arc::new(move || slot.lock().unwrap().clone())).unwrap();
        let repo = PartyRepository::new(
            Arc::new(rpc),
            Arc::new(Realtime),
            PartyRepositoryConfig {
                device_id: "fixture-device".into(),
                identity: PartyIdentity::from_profile(
                    "fixture-device",
                    Some("Fixture Host"),
                    None,
                    None,
                    Some(2),
                ),
                signed_in_non_anonymous: true,
                server_supports_watch_party: true,
                timings: PartyTimings {
                    clock_samples: 0,
                    ..Default::default()
                },
            },
        );
        let session = Session::launch(
            repo.clone(),
            token.clone(),
            Arc::new(|| Box::pin(async { Some("synthetic".into()) })),
            true,
        );
        (session, repo, token, seen)
    }

    #[cfg(all(feature = "offscreen-fixtures", target_os = "linux"))]
    pub(crate) fn two_player_fixture() -> (
        Session,
        Session,
        TwoRoom,
        mpsc::UnboundedReceiver<(String, Value)>,
    ) {
        let bus = TwoRoom::default();
        let notice = bus.clone();
        let (origin, requests) = media_server(
            true,
            Some(Box::new(move |name, payload| {
                let peers = notice.0.lock().unwrap();
                for (online, peer) in peers.peers.values() {
                    if *online {
                        let _ = peer.send(PartyRealtimeEvent::Message {
                            event: name.into(),
                            payload: payload.clone(),
                        });
                    }
                }
            })),
        );
        let launch = |device: &str| {
            let token = Arc::new(Mutex::new(Some("synthetic".into())));
            let slot = token.clone();
            let rpc =
                SupabasePartyRpc::new(&origin, "fixture", Arc::new(move || slot.lock().unwrap().clone()))
                    .unwrap();
            let repo = PartyRepository::new(
                Arc::new(rpc),
                Arc::new(bus.clone()),
                PartyRepositoryConfig {
                    device_id: device.into(),
                    identity: PartyIdentity::from_profile(
                        device,
                        Some("Local synthetic fixture"),
                        None,
                        None,
                        Some(1),
                    ),
                    signed_in_non_anonymous: true,
                    server_supports_watch_party: true,
                    timings: PartyTimings {
                        clock_samples: 0,
                        coordinator_tick: Duration::from_secs(30),
                        ..Default::default()
                    },
                },
            );
            Session::launch(
                repo,
                token,
                Arc::new(|| Box::pin(async { Some("synthetic".into()) })),
                true,
            )
        };
        (
            launch("fixture-host-device"),
            launch("fixture-follower-device"),
            bus,
            requests,
        )
    }

    #[test]
    fn refuses_opaque_and_url_shaped_player_identity() {
        for id in [
            "srv1:opaque:foreign",
            "https://server/clips?token=hidden",
            "tmdb:17?token=secret",
            "bad/id",
        ] {
            let meta = MetaDetails {
                kind: "movie".into(),
                id: id.into(),
                name: "Synthetic".into(),
                ..Default::default()
            };
            assert!(media(&meta, None).is_none());
        }
        let title = MetaDetails {
            kind: "movie".into(),
            id: "tt000001".into(),
            name: "https://example.invalid/title?token=secret".into(),
            ..Default::default()
        };
        assert_eq!(media(&title, None).unwrap().title, "Title");
    }

    #[tokio::test]
    async fn loading_host_does_not_publish_a_false_pause() {
        let (session, repo, _token, _requests) = fixture();
        let mut view = session.subscribe();
        wait(&mut view, |v| !v.busy).await;
        session
            .send(Action::Create(Box::new(PartyMedia {
                kind: "movie".into(),
                meta_type: "movie".into(),
                meta_id: "tt1".into(),
                title: "Synthetic".into(),
                ..Default::default()
            })))
            .unwrap();
        wait(&mut view, |v| v.room.as_ref().is_some_and(|room| room.connected)).await;
        let mut local = LocalPlayback {
            scope: MediaScope {
                key: "movie|tt1||".into(),
                generation: 1,
            },
            snapshot: PlayerSyncSnapshot {
                position_ms: 0,
                duration_ms: 0,
                paused: true,
                loading: true,
                ended: false,
                speed: 1.,
            },
            error: false,
            scrubbing: false,
        };
        session.sample(Some(local.clone()));
        tokio::time::sleep(Duration::from_millis(PARTY_TICK_MS + 50)).await;
        assert!(repo.snapshot().await.playback.is_none());
        local.snapshot.duration_ms = 80_000;
        local.snapshot.position_ms = 250;
        local.snapshot.paused = false;
        local.snapshot.loading = false;
        session.sample(Some(local));
        let next = timeout(Duration::from_secs(3), async {
            loop {
                if let Some(state) = repo.snapshot().await.playback {
                    break state;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!next.paused);
        assert_eq!(next.position_ms, 250);
    }

    #[tokio::test]
    async fn disposable_http_room_preview_join_chat_end_and_token_revocation() {
        let (mut session, repo, token, mut seen) = fixture();
        let mut view = session.subscribe();
        let mut corrections = session.corrections().unwrap();
        wait(&mut view, |v| !v.busy && !v.unavailable).await;
        session.send(Action::Preview("abc 234".into())).unwrap();
        wait(&mut view, |v| v.preview_for("ABC234").is_some()).await;
        assert!(view.borrow().preview_for("DEF567").is_none());
        session.send(Action::Join("ABC234".into())).unwrap();
        wait(&mut view, |v| {
            !v.busy && v.room.as_ref().is_some_and(|p| p.connected)
        })
        .await;
        let scope = MediaScope {
            key: "movie|tt1||".into(),
            generation: 1,
        };
        session.sample(Some(LocalPlayback {
            scope: scope.clone(),
            snapshot: PlayerSyncSnapshot {
                duration_ms: 120_000,
                position_ms: 1_000,
                paused: false,
                loading: false,
                ended: false,
                speed: 1.0,
            },
            error: false,
            scrubbing: false,
        }));
        // Invalid generation cannot steer the previous or different media.
        session
            .send(Action::timeline(
                view.borrow().room.as_ref().unwrap(),
                MediaScope {
                    key: scope.key.clone(),
                    generation: 0,
                },
                Control::SeekTo(30_000),
            ))
            .unwrap();
        wait(&mut view, |v| v.error.is_some()).await;
        assert!(
            repo.snapshot()
                .await
                .playback
                .is_none_or(|p| p.position_ms != 30_000)
        );
        session
            .send(Action::timeline(
                view.borrow().room.as_ref().unwrap(),
                scope.clone(),
                Control::SeekTo(8_000),
            ))
            .unwrap();
        timeout(Duration::from_secs(3), async {
            while let Some(correction) = corrections.recv().await {
                if correction.effects.contains(&PlayerSyncAction::SeekTo(8_000)) {
                    assert!(correction.scope == scope);
                    assert_eq!(correction.room_id, "fixture-room");
                    break;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(repo.snapshot().await.playback.unwrap().position_ms, 8_000);
        session.sample(None);
        session.send(Action::Send(" hello fixture ".into())).unwrap();
        wait(&mut view, |v| {
            v.messages
                .iter()
                .any(|m| m.is_sent() && m.body == "hello fixture")
        })
        .await;
        session.send(Action::End).unwrap();
        wait(&mut view, |v| v.room.is_none() && v.messages.is_empty()).await;
        session
            .send(Action::Create(Box::new(PartyMedia {
                kind: "movie".into(),
                meta_type: "movie".into(),
                meta_id: "tt1".into(),
                title: "Fixture Movie".into(),
                ..Default::default()
            })))
            .unwrap();
        wait(&mut view, |v| !v.busy && v.room.is_some()).await;
        drop(session);
        assert!(token.lock().unwrap().is_none());
        wait(&mut view, |v| v.room.is_none() && v.unavailable).await;
        assert!(repo.snapshot().await.state.party.is_none());
        let requests: Vec<_> = std::iter::from_fn(|| seen.try_recv().ok()).collect();
        assert!(
            requests
                .iter()
                .any(|(op, body)| op == "join" && body["p_profile_index"] == 2 && body["p_code"] == "ABC234")
        );
        assert!(requests.iter().any(|(op, body)| op == "create"
            && body["p_media"]["meta_id"] == "tt1"
            && body["p_media"]["source"].is_null()));
        assert!(
            requests
                .iter()
                .any(|(op, body)| op == "send_message" && body["p_body"] == "hello fixture")
        );
    }
    #[tokio::test]
    async fn a_locked_guest_cannot_publish_or_end_the_room() {
        let (session, repo, _, mut seen) = fixture();
        let mut view = session.subscribe();
        wait(&mut view, |v| !v.busy && !v.unavailable).await;
        session.send(Action::Preview("GUE234".into())).unwrap();
        wait(&mut view, |v| v.preview_for("GUE234").is_some()).await;
        session.send(Action::Join("GUE234".into())).unwrap();
        wait(&mut view, |v| {
            !v.busy && v.room.as_ref().is_some_and(|p| p.connected && !p.can_control())
        })
        .await;
        let scope = MediaScope {
            key: "movie|tt1||".into(),
            generation: 1,
        };
        session.sample(Some(LocalPlayback {
            scope: scope.clone(),
            snapshot: PlayerSyncSnapshot {
                duration_ms: 120_000,
                position_ms: 1_000,
                paused: false,
                loading: false,
                ended: false,
                speed: 1.0,
            },
            error: false,
            scrubbing: false,
        }));
        session
            .send(Action::timeline(
                view.borrow().room.as_ref().unwrap(),
                scope,
                Control::SeekTo(50_000),
            ))
            .unwrap();
        wait(&mut view, |v| v.error.is_some()).await;
        assert!(repo.snapshot().await.playback.is_none());
        session.send(Action::End).unwrap();
        wait(&mut view, |v| v.error == Some(UNAVAILABLE)).await;
        assert!(repo.snapshot().await.state.party.is_some());
        session.send(Action::Leave).unwrap();
        wait(&mut view, |v| v.room.is_none()).await;
        let requests: Vec<_> = std::iter::from_fn(|| seen.try_recv().ok()).collect();
        assert!(requests.iter().any(|(op, _)| op == "leave"));
        assert!(!requests.iter().any(|(op, _)| op == "end" || op == "update"));
    }
}
