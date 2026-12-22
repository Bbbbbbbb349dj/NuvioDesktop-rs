#![allow(dead_code)] // UI track/fallback controls arrive in the player slice

//! `ServerPlayback.kt`: prepared server playback sessions, event queues, fallback and
//! audio/subtitle restarts.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use nuvio_core::streams::{StreamItem, StreamProxyHeaders, StreamSubtitle};
use nuvio_engines::servers::models::{
    ServerError, ServerItemRef, ServerPlayMethod, ServerPlaybackEvent, ServerPlaybackEventType,
    ServerPlaybackRequest, ServerPlaybackSession, ServerPlaybackTarget, ServerPlayerCapabilities,
    ServerSession, ServerTrack,
};
use nuvio_engines::servers::provider::ServerProvider;

use crate::api::ApiState;
use crate::servers::{call, call_for_playback};

const PROGRESS_INTERVAL_MS: i64 = 10_000;
const SEEK_THRESHOLD_MS: i64 = 5_000;
const REPORT_TIMEOUT_MS: u64 = 10_000;
const RESUME_TIMEOUT_MS: u64 = 2_000;

fn active() -> &'static Mutex<HashMap<String, Arc<ActivePlayback>>> {
    static ACTIVE: OnceLock<Mutex<HashMap<String, Arc<ActivePlayback>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[derive(Clone)]
struct QueuedEvent {
    sequence: u64,
    event: ServerPlaybackEvent,
}

struct Channels {
    control: tokio::sync::mpsc::UnboundedSender<QueuedEvent>,
    progress: tokio::sync::broadcast::Sender<QueuedEvent>,
}

struct PlayState {
    started: bool,
    last_position_ms: i64,
    paused: bool,
    last_report_position_ms: i64,
    last_report_at_ms: i64,
    sequence: u64,
}

struct ActivePlayback {
    provider: Arc<dyn ServerProvider>,
    session: ServerSession,
    playback: ServerPlaybackSession,
    state: Mutex<PlayState>,
    channels: Mutex<Option<Channels>>,
    stopped: Arc<AtomicBool>,
}

enum Received {
    Control(Option<QueuedEvent>),
    Progress(Result<QueuedEvent, tokio::sync::broadcast::error::RecvError>),
}

impl ActivePlayback {
    fn new(
        api: &Arc<ApiState>,
        provider: Arc<dyn ServerProvider>,
        session: ServerSession,
        playback: ServerPlaybackSession,
    ) -> Arc<Self> {
        let label = format!("{} item {}", provider.id(), playback.target.item.item_id);
        log::info!(
            "Prepared {label} as {} {:?}",
            playback.play_method.wire_name(),
            playback.transcode_reasons
        );
        let (control, mut control_rx) = tokio::sync::mpsc::unbounded_channel::<QueuedEvent>();
        let (progress, _) = tokio::sync::broadcast::channel::<QueuedEvent>(8);
        let mut progress_rx = progress.subscribe();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stopped = Arc::clone(&stopped);
        let active = Arc::new(Self {
            provider: Arc::clone(&provider),
            session: session.clone(),
            playback: playback.clone(),
            state: Mutex::new(PlayState {
                started: false,
                last_position_ms: 0,
                paused: false,
                last_report_position_ms: 0,
                last_report_at_ms: 0,
                sequence: 0,
            }),
            channels: Mutex::new(Some(Channels { control, progress })),
            stopped,
        });
        let worker_api = Arc::clone(api);
        let worker_provider = provider;
        let worker_session = session;
        let worker_playback = playback;
        tokio::spawn(async move {
            let mut last_control_sequence: Option<u64> = None;
            let mut control_open = true;
            let mut progress_open = true;
            while control_open || progress_open {
                let received = tokio::select! {
                    biased;
                    message = control_rx.recv(), if control_open => Received::Control(message),
                    message = progress_rx.recv(), if progress_open => Received::Progress(message),
                };
                let queued = match received {
                    Received::Control(Some(queued)) => queued,
                    Received::Control(None) => {
                        control_open = false;
                        continue;
                    }
                    Received::Progress(Ok(queued)) => {
                        if worker_stopped.load(Ordering::SeqCst) {
                            continue;
                        }
                        if last_control_sequence.is_some_and(|last| queued.sequence < last) {
                            continue;
                        }
                        queued
                    }
                    Received::Progress(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {
                        continue;
                    }
                    Received::Progress(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                        progress_open = false;
                        continue;
                    }
                };
                let event = queued.event;
                if event.event_type != ServerPlaybackEventType::Progress {
                    last_control_sequence = Some(queued.sequence);
                }
                let report_provider = Arc::clone(&worker_provider);
                let report_playback = worker_playback.clone();
                let sent = tokio::time::timeout(
                    Duration::from_millis(REPORT_TIMEOUT_MS),
                    call_for_playback(&worker_api, &worker_session, |_provider, session| {
                        let provider = Arc::clone(&report_provider);
                        let playback = report_playback.clone();
                        async move { provider.report(&session, &playback, event).await }
                    }),
                )
                .await;
                match sent {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        log::warn!(
                            "Playback report {:?} for {label} failed: {}",
                            event.event_type,
                            error.failure()
                        );
                    }
                    Err(_) => {
                        log::warn!("Playback report {:?} for {label} timed out", event.event_type);
                    }
                }
                if event.event_type == ServerPlaybackEventType::Stop {
                    break;
                }
            }
        });
        active
    }

    fn send(&self, event_type: ServerPlaybackEventType, position_ms: i64, is_paused: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_ms();
        state.last_report_at_ms = now;
        state.last_report_position_ms = position_ms;
        let queued = QueuedEvent {
            sequence: state.sequence,
            event: ServerPlaybackEvent {
                event_type,
                position_ms,
                is_paused,
            },
        };
        state.sequence += 1;
        if let Some(channels) = self.channels.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            if event_type == ServerPlaybackEventType::Progress {
                if !self.stopped.load(Ordering::SeqCst) {
                    let _ = channels.progress.send(queued);
                }
            } else {
                let _ = channels.control.send(queued);
            }
        }
    }

    fn on_snapshot(&self, position_ms: i64, is_playing: bool, is_loading: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_position_ms = position_ms;
        if !state.started {
            if is_playing && !is_loading {
                state.started = true;
                drop(state);
                self.send(ServerPlaybackEventType::Start, position_ms, false);
            }
            return;
        }
        if is_loading {
            return;
        }
        let now = now_ms();
        let elapsed = now - state.last_report_at_ms;
        let expected = state.last_report_position_ms + if state.paused { 0 } else { elapsed };
        if state.paused == is_playing {
            state.paused = !is_playing;
            let paused = state.paused;
            drop(state);
            self.send(
                if paused {
                    ServerPlaybackEventType::Pause
                } else {
                    ServerPlaybackEventType::Resume
                },
                position_ms,
                paused,
            );
        } else if (position_ms - expected).abs() > SEEK_THRESHOLD_MS
            || (is_playing && elapsed >= PROGRESS_INTERVAL_MS)
        {
            let paused = state.paused;
            drop(state);
            self.send(ServerPlaybackEventType::Progress, position_ms, paused);
        }
    }

    fn stop(&self) {
        let last_position = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_position_ms;
        self.stopped.store(true, Ordering::SeqCst);
        self.send(ServerPlaybackEventType::Stop, last_position, true);
        if let Some(channels) = self.channels.lock().unwrap_or_else(|e| e.into_inner()).take() {
            drop(channels.progress);
            drop(channels.control);
        }
    }
}

fn map_prepared_stream(mut stream: StreamItem, playback: &ServerPlaybackSession) -> StreamItem {
    stream.url = Some(playback.url.clone());
    if !playback.headers.is_empty() {
        let mut headers = BTreeMap::new();
        for (name, value) in &playback.headers {
            headers.insert(name.clone(), value.clone());
        }
        stream.behavior_hints.proxy_headers = Some(StreamProxyHeaders {
            request: Some(headers),
            response: None,
        });
    } else {
        stream.behavior_hints.proxy_headers = None;
    }
    let mut subtitles: Vec<StreamSubtitle> = playback.subtitles.clone();
    subtitles.extend(stream.external_subtitles);
    stream.external_subtitles = subtitles;
    stream
}

/// `ServerPlayback.prepare`.
pub(crate) async fn prepare(api: &Arc<ApiState>, stream: StreamItem) -> Result<StreamItem, ServerError> {
    let Some(server_target) = stream.server_target.clone() else {
        return Ok(stream);
    };
    let connection_id = server_target.item.connection_id.clone();
    let target = ServerPlaybackTarget {
        item: ServerItemRef {
            connection_id: server_target.item.connection_id.clone(),
            item_id: server_target.item.item_id.clone(),
        },
        media_source_id: server_target.media_source_id.clone(),
    };
    let (provider, session, playback) = call(api, &connection_id, |provider, session| {
        let target = target.clone();
        async move {
            let capabilities = ServerPlayerCapabilities {
                direct_play_all: false,
                allow_direct_play: true,
            };
            let playback = provider
                .prepare_playback(
                    &session,
                    ServerPlaybackRequest {
                        target,
                        capabilities,
                        audio_stream_index: None,
                        subtitle_stream_index: None,
                    },
                )
                .await?;
            Ok((provider, session, playback))
        }
    })
    .await?;
    let orphans: Vec<Arc<ActivePlayback>> = {
        let mut active = active().lock().unwrap_or_else(|e| e.into_inner());
        let unstarted: Vec<String> = active
            .iter()
            .filter(|(_, entry)| !entry.state.lock().unwrap_or_else(|e| e.into_inner()).started)
            .map(|(url, _)| url.clone())
            .collect();
        let new_active = ActivePlayback::new(api, provider, session, playback.clone());
        active.insert(playback.url.clone(), new_active);
        unstarted
            .into_iter()
            .filter_map(|url| active.remove(&url))
            .collect()
    };
    for orphan in orphans {
        orphan.stop();
    }
    Ok(map_prepared_stream(stream, &playback))
}

/// `ServerStreams.prepareDownload`: media-server streams download the server's original file.
pub(crate) async fn prepare_download(
    api: &Arc<ApiState>,
    mut stream: StreamItem,
) -> Result<StreamItem, ServerError> {
    let Some(server_target) = stream.server_target.clone() else {
        return Ok(stream);
    };
    let connection_id = server_target.item.connection_id.clone();
    let target = ServerPlaybackTarget {
        item: ServerItemRef {
            connection_id: server_target.item.connection_id.clone(),
            item_id: server_target.item.item_id.clone(),
        },
        media_source_id: server_target.media_source_id.clone(),
    };
    let (_, _, download) = call(api, &connection_id, |provider, session| {
        let target = target.clone();
        async move {
            let download = provider.download(&session, target).await?;
            Ok((provider, session, download))
        }
    })
    .await?;
    stream.url = Some(download.url);
    if !download.headers.is_empty() {
        let request: BTreeMap<String, String> = download.headers.into_iter().collect();
        stream.behavior_hints.proxy_headers = Some(StreamProxyHeaders {
            request: Some(request),
            response: None,
        });
    } else {
        stream.behavior_hints.proxy_headers = None;
    }
    let mut subtitles = download.subtitles;
    subtitles.extend(stream.external_subtitles);
    stream.external_subtitles = subtitles;
    Ok(stream)
}

fn session_for(url: &str) -> Option<Arc<ActivePlayback>> {
    active()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(url)
        .cloned()
}

/// `readableTranscodeReason`: split camelCase words and capitalise the first letter.
fn readable_transcode_reason(reason: &str) -> String {
    let mut spaced = String::with_capacity(reason.len() + 4);
    let mut previous: Option<char> = None;
    for ch in reason.chars() {
        if previous.is_some_and(|previous| previous.is_ascii_lowercase()) && ch.is_ascii_uppercase() {
            spaced.push(' ');
        }
        spaced.push(ch);
        previous = Some(ch);
    }
    let lowered = spaced.to_lowercase();
    let mut chars = lowered.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn summarize_playback_with(
    play_method: ServerPlayMethod,
    transcode_reasons: &[String],
    label: impl Fn(&str) -> Option<String>,
) -> String {
    let (key, fallback) = match play_method {
        ServerPlayMethod::DirectPlay => ("servers_play_method_direct_play", "Direct play"),
        ServerPlayMethod::DirectStream => ("servers_play_method_direct_stream", "Direct stream"),
        ServerPlayMethod::Transcode => ("servers_play_method_transcode", "Transcoding"),
    };
    let method = label(key)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string());
    let reasons: Vec<String> = transcode_reasons
        .iter()
        .map(|reason| readable_transcode_reason(reason))
        .filter(|reason| !reason.is_empty())
        .collect();
    if reasons.is_empty() {
        method
    } else {
        format!("{method} · {}", reasons.join(", "))
    }
}

pub(crate) fn summarize_playback(play_method: ServerPlayMethod, transcode_reasons: &[String]) -> String {
    summarize_playback_with(play_method, transcode_reasons, |_| None)
}

/// `PlayerScreenRuntime.serverPlaybackSummary`: the method and readable reasons of the active
/// media-server playback.
pub(crate) fn playback_summary(url: Option<&str>) -> Option<String> {
    let playback = playback_session(url)?;
    Some(summarize_playback(
        playback.play_method,
        &playback.transcode_reasons,
    ))
}

pub(crate) fn playback_session(url: Option<&str>) -> Option<ServerPlaybackSession> {
    session_for(url?).map(|active| active.playback.clone())
}

pub(crate) fn audio_tracks(url: Option<&str>) -> Vec<ServerTrack> {
    let Some(playback) = playback_session(url) else {
        return Vec::new();
    };
    if playback.play_method == ServerPlayMethod::DirectPlay || playback.audio_tracks.len() < 2 {
        return Vec::new();
    }
    playback.audio_tracks
}

pub(crate) fn burn_in_subtitles(url: Option<&str>) -> Vec<ServerTrack> {
    let Some(playback) = playback_session(url) else {
        return Vec::new();
    };
    if playback.play_method == ServerPlayMethod::DirectPlay {
        return Vec::new();
    }
    playback.burn_in_subtitles
}

pub(crate) fn is_server_source(url: Option<&str>) -> bool {
    url.is_some_and(|url| session_for(url).is_some())
}

pub(crate) fn on_playback_snapshot(
    url: Option<&str>,
    position_ms: i64,
    is_playing: bool,
    is_loading: bool,
    is_ended: bool,
) {
    let Some(active) = url.and_then(session_for) else {
        return;
    };
    if is_ended {
        active
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_position_ms = position_ms;
        stop(url);
        return;
    }
    active.on_snapshot(position_ms, is_playing, is_loading);
}

pub(crate) fn stop(url: Option<&str>) {
    let Some(active) = url.and_then(|url| active().lock().unwrap_or_else(|e| e.into_inner()).remove(url))
    else {
        return;
    };
    active.stop();
}

fn selected_index(tracks: &[ServerTrack]) -> Option<i32> {
    tracks
        .iter()
        .find(|track| track.selected)
        .map(|track| track.index)
}

async fn restart(
    api: &Arc<ApiState>,
    url: &str,
    current: Arc<ActivePlayback>,
    audio_stream_index: Option<i32>,
    subtitle_stream_index: Option<i32>,
) -> Option<ServerPlaybackSession> {
    let target = current.playback.target.clone();
    let playback = call_for_playback(api, &current.session, |_provider, session| {
        let provider = Arc::clone(&current.provider);
        let target = target.clone();
        async move {
            provider
                .prepare_playback(
                    &session,
                    ServerPlaybackRequest {
                        target,
                        capabilities: ServerPlayerCapabilities {
                            direct_play_all: false,
                            allow_direct_play: false,
                        },
                        audio_stream_index,
                        subtitle_stream_index,
                    },
                )
                .await
        }
    })
    .await;
    let playback = match playback {
        Ok(playback) => playback,
        Err(ServerError::Cancelled) => return None,
        Err(error) => {
            log::warn!(
                "Playback restart for {} item {} failed: {}",
                current.provider.id(),
                current.playback.target.item.item_id,
                error.failure()
            );
            return None;
        }
    };
    stop(Some(url));
    let new_active = ActivePlayback::new(
        api,
        Arc::clone(&current.provider),
        current.session.clone(),
        playback.clone(),
    );
    active()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(playback.url.clone(), new_active);
    Some(playback)
}

pub(crate) async fn fallback(api: &Arc<ApiState>, url: &str) -> Option<ServerPlaybackSession> {
    let current = session_for(url)?;
    if current.playback.play_method != ServerPlayMethod::DirectPlay {
        return None;
    }
    restart(api, url, current, None, None).await
}

pub(crate) async fn switch_audio(
    api: &Arc<ApiState>,
    url: &str,
    audio_stream_index: i32,
) -> Option<ServerPlaybackSession> {
    let current = session_for(url)?;
    if current.playback.play_method == ServerPlayMethod::DirectPlay {
        return None;
    }
    let subtitle = selected_index(&current.playback.burn_in_subtitles);
    restart(api, url, current, Some(audio_stream_index), subtitle).await
}

pub(crate) async fn switch_subtitle(
    api: &Arc<ApiState>,
    url: &str,
    subtitle_stream_index: Option<i32>,
) -> Option<ServerPlaybackSession> {
    let current = session_for(url)?;
    if current.playback.play_method == ServerPlayMethod::DirectPlay {
        return None;
    }
    let audio = selected_index(&current.playback.audio_tracks);
    restart(api, url, current, audio, subtitle_stream_index).await
}

pub(crate) async fn newer_resume_position_ms(
    api: &Arc<ApiState>,
    url: Option<&str>,
    saved_at_epoch_ms: Option<i64>,
) -> Option<i64> {
    let current = url.and_then(session_for)?;
    let item_id = current.playback.target.item.item_id.clone();
    let details = match tokio::time::timeout(
        Duration::from_millis(RESUME_TIMEOUT_MS),
        call_for_playback(api, &current.session, |provider, session| {
            let item_id = item_id.clone();
            async move { provider.details(&session, &item_id).await }
        }),
    )
    .await
    {
        Ok(Ok(details)) => details,
        Ok(Err(ServerError::Cancelled)) => return None,
        Ok(Err(error)) => {
            log::warn!(
                "Reading resume position for {} item {} failed: {}",
                current.provider.id(),
                current.playback.target.item.item_id,
                error.failure()
            );
            return None;
        }
        Err(_) => {
            log::warn!(
                "Reading resume position for {} item {} timed out",
                current.provider.id(),
                current.playback.target.item.item_id
            );
            return None;
        }
    };
    let state = details.user_states.into_iter().next()?;
    let last_played = state
        .last_played_epoch_ms
        .filter(|_| !state.played && state.position_ms > 0 && state.duration_ms > 0)?;
    if saved_at_epoch_ms.is_some_and(|saved| saved >= last_played) {
        return None;
    }
    log::info!(
        "Resuming {} item {} from the server at {}ms",
        current.provider.id(),
        current.playback.target.item.item_id,
        state.position_ms
    );
    Some(state.position_ms)
}

/// `ServerPlayback.newerResumePositionMs` for the Streams screen.
#[tauri::command]
pub async fn servers_newer_resume_position(
    api: crate::auth::ActiveApi,
    url: String,
    saved_at_epoch_ms: Option<i64>,
) -> Option<i64> {
    newer_resume_position_ms(&api.shared(), Some(&url), saved_at_epoch_ms).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_playback_matches() {
        assert_eq!(
            summarize_playback(ServerPlayMethod::DirectPlay, &[]),
            "Direct play"
        );
        assert_eq!(
            summarize_playback(ServerPlayMethod::DirectStream, &[]),
            "Direct stream"
        );
        assert_eq!(
            summarize_playback(
                ServerPlayMethod::Transcode,
                &[
                    "videoCodecNotSupported".into(),
                    "subtitleCodecNotSupported".into()
                ]
            ),
            "Transcoding · Video codec not supported, Subtitle codec not supported"
        );
        assert_eq!(
            readable_transcode_reason("video_codecNotSupported"),
            "Video_codec not supported"
        );
        assert_eq!(readable_transcode_reason("HEVC"), "Hevc");
        assert_eq!(readable_transcode_reason("Audio codec"), "Audio codec");
        assert_eq!(readable_transcode_reason(""), "");
    }
}
