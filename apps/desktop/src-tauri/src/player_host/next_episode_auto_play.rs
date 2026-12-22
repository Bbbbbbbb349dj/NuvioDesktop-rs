//! `launchPlayerNextEpisodeAutoPlay` (`PlayerNextEpisodeAutoPlay.kt`): searches the next
//! episode's sources through the same pipeline as the Streams screen, picks one with the stream
//! auto-play rules (`NextEpisodeStreamSelectionCoordinator`), resolves Debrid links with the
//! source fallback (`resolveWithSourceFallback`), counts down and plays it. Without a pick the
//! next episode opens in the Streams screen with manual selection.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Duration;

use nuvio_core::stream_auto_play::next_episode::{
    NEXT_EPISODE_HARD_TIMEOUT_MS, NextEpisodePlan, SelectionDecision, fallback_active,
    next_source_fallback_candidate, player_source_identity_key,
};
use nuvio_core::stream_auto_play::{StreamAutoPlayMode, cache};
use nuvio_core::streams::StreamItem;
use nuvio_engines::debrid::direct_resolver::DirectDebridPlayableResult;
use nuvio_player::next_episode::NextEpisodeInfo;
use nuvio_trackers::WatchProgressPlaybackSession;
use serde_json::Value;
use tauri::{AppHandle, Manager};

/// The `3 downTo 1` countdown of `launchPlayerNextEpisodeAutoPlay`.
const AUTO_PLAY_COUNTDOWN_SECONDS: i32 = 3;
use super::sources::Group;
use super::{PlayerHost, PlayerOpenRequest, lock};

/// What a run needs from the playing item.
pub(super) struct AutoPlayTarget {
    pub session: u64,
    pub generation: u64,
    pub info: NextEpisodeInfo,
    /// The next episode (`switchToEpisodeStream(stream, episode)`).
    pub video: nuvio_core::meta::MetaVideo,
    pub parent_meta_id: String,
    pub parent_meta_type: String,
    pub series_title: String,
    pub current_binge_group: Option<String>,
    pub next_episode_enabled: bool,
    pub next_episode_fallback_enabled: bool,
    pub automatic: bool,
}

/// `restartSourceFallback(url, autoSelection)` for the episode the auto-play opens.
#[derive(Debug, PartialEq)]
struct AutoSelection {
    auto_selected: bool,
    tried: Vec<String>,
    attempts: i32,
}

impl AutoSelection {
    /// `switchToEpisodeStream(..., autoSelection = tried)`: auto source selection picked the
    /// stream, so it falls back from the sources tried before it. A P2P torrent never does:
    /// `switchToP2pEpisodeStream` passes `autoSelection = null`
    /// (`PlayerScreenRuntimeSourceActions.kt:323-324`), so neither an error nor the source startup
    /// timeout replaces it.
    fn for_episode(is_torrent: bool, tried: HashSet<String>, attempts: i32) -> Self {
        if is_torrent {
            Self {
                auto_selected: false,
                tried: Vec::new(),
                attempts: 0,
            }
        } else {
            let mut tried: Vec<String> = tried.into_iter().collect();
            tried.sort();
            Self {
                auto_selected: true,
                tried,
                attempts,
            }
        }
    }
}

/// The streams of the episode's groups, in their `orderAddonStreams` order.
fn flat_streams(groups: &[Group]) -> Vec<StreamItem> {
    groups
        .iter()
        .flat_map(|group| group.streams.iter().cloned())
        .collect()
}

impl PlayerHost {
    /// Theme overrides of the current player session (`current_open_request`), carried into
    /// next-episode opens because `open()` rebuilds controls overrides from the request.
    fn inherited_open_request_theme(&self, session: u64) -> Option<HashMap<String, Value>> {
        self.current_open_request(session)
            .and_then(|request| request.theme)
    }

    fn auto_play_current(&self, target: &AutoPlayTarget) -> bool {
        self.session.load(Ordering::SeqCst) == target.session
            && lock(&self.next_episode).auto_play_generation() == target.generation
    }

    fn set_auto_play_status(
        &self,
        target: &AutoPlayTarget,
        searching: bool,
        source: Option<String>,
        countdown: Option<i32>,
    ) -> bool {
        if !self.auto_play_current(target) {
            return false;
        }
        self.update_auto_play_status(searching, source, countdown);
        true
    }
}

/// `onManualSelectionRequired`: the card hides and the Episodes panel opens on the next
/// episode's sources.
fn require_manual_selection(app: &AppHandle, target: &AutoPlayTarget) {
    require_manual_selection_after(app, target, false);
}

/// `onManualSelectionRequired`; with `refresh_search`, the episode's sources are searched again
/// first (`loadEpisodeStreams(forceRefresh = true)` after a Debrid failure).
fn require_manual_selection_after(app: &AppHandle, target: &AutoPlayTarget, refresh_search: bool) {
    let host = app.state::<PlayerHost>();
    if !host.set_auto_play_status(target, false, None, None) {
        return;
    }
    host.hide_next_episode_card();
    host.load_episodes_then(app, Some((target.info.video_id.clone(), refresh_search)));
}

pub(super) fn spawn(app: AppHandle, target: AutoPlayTarget) {
    tauri::async_runtime::spawn(async move { run(app, target).await });
}

async fn run(app: AppHandle, target: AutoPlayTarget) {
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return;
    };
    // `playbackSession` carries on: the next episode keeps the player's profile, title, artwork and
    // ids and takes the episode's own fields (`applyEpisodeStreamMetadata`).
    let Some(current) = super::progress_session(&app.state::<PlayerHost>(), target.session) else {
        return;
    };
    let inherited_theme = {
        let host = app.state::<PlayerHost>();
        host.inherited_open_request_theme(target.session)
    };
    let active_api = crate::auth::ActiveApi::from_shared(std::sync::Arc::clone(&api));
    let transition_video_id = target.info.video_id.clone();
    if let Some((item, local_uri, subtitles)) = crate::downloads::find_playable_for_transition(
        &app,
        &active_api,
        &target.parent_meta_id,
        target.info.season,
        target.info.episode,
        &transition_video_id,
    ) {
        // `switchToDownloadedEpisode(downloadItem, episode)`.
        let resolved_video_id = super::episodes::resolved_downloaded_video_id(&current, &target.video);
        let next_progress = super::episodes::downloaded_episode_progress(
            &current,
            &item,
            &target.video,
            &resolved_video_id,
            &local_uri,
        );
        // `switchToDownloadedEpisode`: the episode's saved, unfinished row.
        let resume = nuvio_trackers::progress::resolve_episode_resume(
            super::episodes::saved_episode_progress(
                &app,
                &api,
                &current.parent_meta_id,
                &resolved_video_id,
                target.video.season,
                target.video.episode,
            )
            .as_ref(),
        );
        let request = PlayerOpenRequest {
            behavior_hints: Default::default(),
            external_subtitles: subtitles,
            source: local_uri,
            // The series name, as `PlayerScreenArgs.title` (TST-04).
            title: Some(target.series_title.clone()),
            headers: Vec::new(),
            decoder_priority: Default::default(),
            rtx_super_resolution: false,
            rtx_hdr: false,
            start_position_ms: resume.position_ms.unwrap_or(0),
            start_progress_fraction: resume.progress_fraction,
            progress: Some(next_progress),
            is_auto_play: target.automatic,
            torrent: None,
            stream: None,
            source_auto_selected: false,
            source_from_link_cache: false,
            source_audio_url: None,
            source_fallback_tried: Vec::new(),
            source_fallback_attempts: 0,
            is_server_restart: false,
            stream_info_labels: None,
            pip_label: None,
            lock_label: None,
            unlock_label: None,
            pip_window_title: None,
            theme: inherited_theme.clone(),
            reopen: Some(super::lifecycle::Reopen::replacing(target.session)),
        };
        let open_app = app.clone();
        std::thread::spawn(move || {
            let host = open_app.state::<PlayerHost>();
            if let Err(error) = host.open(&open_app, request) {
                log::warn!("auto-play downloaded next episode failed: {error}");
            }
        });
        return;
    }
    let Ok(settings) = crate::api::load_stream_auto_play_settings(&api) else {
        return;
    };
    let plan = NextEpisodePlan::new(
        &settings,
        target.next_episode_enabled,
        target.next_episode_fallback_enabled,
        target.current_binge_group.as_deref(),
    );
    if plan.mode == StreamAutoPlayMode::Manual {
        require_manual_selection(&app, &target);
        return;
    }
    // `contentType ?: parentMetaType`, the type the preload searched with.
    let kind = if current.content_type.trim().is_empty() {
        target.parent_meta_type.clone()
    } else {
        current.content_type.clone()
    };
    let video_id = target.info.video_id.clone();
    let is_native_server = nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&video_id));
    let debrid_settings = crate::debrid::load_settings(&api);
    let debrid_enabled = debrid_settings.can_resolve_playable_links();
    let active_resolver = debrid_settings.active_resolver_provider_id();
    let debrid = app.state::<crate::debrid::DebridShell>();
    let apis = debrid.apis();
    let resolver = debrid.resolver();

    // `PlayerStreamsRepository.loadEpisodeStreams`: the episode's shared search, joined when the
    // preload (or the Episodes panel) already started it.
    let targets = crate::stream_search::build_targets(
        &app,
        &api,
        &kind,
        &video_id,
        Some(target.info.season),
        Some(target.info.episode),
        Some(&target.parent_meta_id),
    )
    .await;
    let installed = targets.installed_order();
    let (mut merge, mut groups) = crate::stream_search::SearchMerge::new(&targets);
    let badge_rules = crate::api::load_stream_badge_settings(&api).rules;
    let badges =
        crate::api::new_player_stream_badges(&app, "next_episode", &kind, &video_id, &badge_rules, true);
    let mut search = (!targets.is_empty()).then(|| crate::stream_search::search(&api, apis, targets, false));

    let timeout_seconds = settings.timeout_seconds;
    let bounded = (1..=30).contains(&timeout_seconds);
    let start = tokio::time::Instant::now();
    let delay_deadline = start + Duration::from_secs(if bounded { timeout_seconds as u64 } else { 0 });
    let hard_deadline = delay_deadline + Duration::from_millis(NEXT_EPISODE_HARD_TIMEOUT_MS);
    let mut delay_elapsed = !bounded;
    let mut selected: Option<StreamItem> = None;
    let mut settled = false;

    let decide = |groups: &[Group], delay_elapsed: bool| {
        plan.decide(
            &flat_streams(groups),
            groups.iter().any(|group| group.loading),
            delay_elapsed,
            &installed,
            debrid_enabled,
            active_resolver,
        )
    };
    // With the timeout bounded, picks wait for it unless the binge group is found first.
    if !bounded {
        match decide(&groups, true) {
            SelectionDecision::Selected(stream) => {
                selected = Some(*stream);
                settled = true;
            }
            SelectionDecision::ManualSelection => settled = true,
            SelectionDecision::Waiting => {}
        }
    }
    while !settled {
        if !app.state::<PlayerHost>().auto_play_current(&target) {
            return;
        }
        let deadline = if delay_elapsed {
            hard_deadline
        } else {
            delay_deadline
        };
        let next = match search.as_mut() {
            Some(search) => tokio::time::timeout_at(deadline, search.next()).await.ok(),
            None => {
                tokio::time::sleep_until(deadline).await;
                None
            }
        };
        match next {
            Some(Some(completion)) => {
                let completion = crate::stream_search::presented(&completion, |streams| {
                    crate::stream_search::present_streams(streams, &badges, &debrid_settings)
                });
                merge.apply(&mut groups, completion);
            }
            // The search ended: whatever it did not report stops loading.
            Some(None) => {
                crate::stream_search::settle_pending(&mut groups);
                search = None;
            }
            None if !delay_elapsed => delay_elapsed = true,
            None => {
                // The hard timeout: whatever has arrived.
                let streams = flat_streams(&groups);
                selected = plan.select(&streams, &installed, debrid_enabled, active_resolver);
                break;
            }
        }
        match decide(&groups, delay_elapsed) {
            SelectionDecision::Selected(stream) => {
                selected = Some(*stream);
                settled = true;
            }
            SelectionDecision::ManualSelection => settled = true,
            SelectionDecision::Waiting => {}
        }
    }
    let all_streams = flat_streams(&groups);

    // `resolveWithSourceFallback`: a Debrid result that cannot play gives way to the next source
    // auto selection would pick, while falling back is on.
    let external_player_enabled =
        crate::api::load_player_settings(&api).is_ok_and(|player| player.external_player_enabled);
    let max_sources = if fallback_active(&settings, external_player_enabled) {
        settings.fallback_max_sources
    } else {
        0
    };
    let mut resolved: Option<StreamItem> = None;
    let mut resolve_failed = false;
    let mut tried: HashSet<String> = HashSet::new();
    let mut attempts = 0;
    if let Some(first) = selected {
        let mut candidate = first;
        loop {
            if !app.state::<PlayerHost>().auto_play_current(&target) {
                return;
            }
            let result = if is_native_server || candidate.server_target.is_some() {
                DirectDebridPlayableResult::Success {
                    stream: Box::new(candidate.clone()),
                }
            } else {
                resolver
                    .resolve_to_playable_stream(
                        &debrid_settings,
                        &candidate,
                        Some(target.info.season),
                        Some(target.info.episode),
                        false,
                    )
                    .await
            };
            if let Some(key) = player_source_identity_key(&candidate) {
                tried.insert(key);
            }
            match result {
                DirectDebridPlayableResult::Success { stream } => {
                    resolved = Some(*stream);
                    break;
                }
                failure => {
                    let next = (attempts < max_sources)
                        .then(|| {
                            next_source_fallback_candidate(
                                &all_streams,
                                &settings,
                                &tried,
                                Some(&candidate.addon_id),
                                candidate.p2p_info_hash().as_deref(),
                                &installed,
                                debrid_enabled,
                                active_resolver,
                            )
                        })
                        .flatten();
                    match next {
                        Some(next) => {
                            attempts += 1;
                            candidate = next;
                        }
                        None => {
                            // `resolveRun.failure`: only the last failure is shown, then the
                            // episode is searched again (`PlayerNextEpisodeAutoPlay.kt:313-323`).
                            if let Some(key) = failure.toast_message_key() {
                                crate::servers::emit_server_toast(&app, key);
                            }
                            resolve_failed = true;
                            break;
                        }
                    }
                }
            }
        }
    }

    let host = app.state::<PlayerHost>();
    let Some(stream) = resolved else {
        require_manual_selection_after(&app, &target, resolve_failed);
        return;
    };
    // `switchToEpisodeStream` → `prepareUsenetForPlayer`: a Usenet release opens in the engine
    // first, falling back over the episode's shown releases while Automatic Usenet fallback is on.
    let stream = if stream.is_usenet() {
        match crate::usenet_platform::prepare_for_player(
            &app,
            api.clone(),
            stream,
            &all_streams,
            Some(target.info.season),
            Some(target.info.episode),
        )
        .await
        {
            Some(prepared) => prepared,
            None => {
                require_manual_selection(&app, &target);
                return;
            }
        }
    } else {
        stream
    };
    let stream = if stream.server_target.is_some() && stream.playable_direct_url().is_none() {
        match crate::servers_streams::prepare_stream(&api, stream).await {
            Ok(prepared) => prepared,
            Err(nuvio_engines::servers::ServerError::Cancelled) => return,
            Err(error) => {
                crate::servers::emit_server_toast(
                    &app,
                    crate::servers::playback_failure_message_key(error.failure()),
                );
                require_manual_selection(&app, &target);
                return;
            }
        }
    } else {
        stream
    };
    let server_resume_ms = if stream.server_target.is_some() {
        let entries = crate::watch_progress::current_entries(&app, &api);
        let saved_at = nuvio_trackers::progress::progress_for_video(
            &entries,
            &target.info.video_id,
            Some(&target.parent_meta_id),
            Some(target.info.season),
            Some(target.info.episode),
        )
        .map(|entry| entry.last_updated_epoch_ms);
        crate::servers_playback::newer_resume_position_ms(&api, stream.playable_direct_url(), saved_at).await
    } else {
        None
    };
    // The source plays from a direct URL, or from P2P for a local torrent.
    let (source, torrent) = if let Some(url) = stream.playable_direct_url() {
        (url.to_owned(), None)
    } else if stream.needs_local_debrid_resolve()
        && let Some(info_hash) = stream.p2p_info_hash()
    {
        let file_idx = stream.p2p_file_idx();
        let sentinel = format!(
            "torrent://{info_hash}{}",
            file_idx
                .map(|index| format!("?index={index}"))
                .unwrap_or_default()
        );
        let request = nuvio_engines::p2p::P2pStreamRequest {
            info_hash,
            file_idx: file_idx.and_then(|index| u32::try_from(index).ok()),
            filename: stream.behavior_hints.filename.clone(),
            trackers: stream.p2p_trackers(),
        };
        (sentinel, Some(request))
    } else {
        require_manual_selection(&app, &target);
        return;
    };
    let source_name = stream
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(&stream.addon_name)
        .trim()
        .to_owned();
    for remaining in (1..=AUTO_PLAY_COUNTDOWN_SECONDS).rev() {
        if !host.set_auto_play_status(&target, false, Some(source_name.clone()), Some(remaining)) {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    if !host.auto_play_current(&target) {
        return;
    }
    // `switchToP2pEpisodeStream`: with P2P off the torrent waits for the consent in the player.
    if torrent.is_some() && !host.p2p_switch_allowed(&app, target.session, true).await {
        return;
    }
    // Reuse Last Link keeps the episode's source (`playReplacementSource`), not media servers.
    // An engine link ends with its session, so it is never kept.
    if settings.reuse_last_link_enabled
        && !stream.addon_id.starts_with("server:")
        && !nuvio_engines::usenet::engine_urls::is_session(&source)
    {
        let key = cache::stream_link_key(&cache::content_key(
            &target.parent_meta_type,
            &target.info.video_id,
            Some(&target.parent_meta_id),
            Some(target.info.season),
            Some(target.info.episode),
        ));
        let entry = cache::CachedStreamLink {
            url: if torrent.is_some() {
                String::new()
            } else {
                source.clone()
            },
            stream_name: stream.label().to_owned(),
            addon_name: stream.addon_name.clone(),
            addon_id: stream.addon_id.clone(),
            cached_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as i64)
                .unwrap_or(0),
            request_headers: stream
                .behavior_hints
                .proxy_headers
                .as_ref()
                .and_then(|headers| headers.request.clone())
                .unwrap_or_default(),
            response_headers: stream
                .behavior_hints
                .proxy_headers
                .as_ref()
                .and_then(|headers| headers.response.clone())
                .unwrap_or_default(),
            filename: stream.behavior_hints.filename.clone(),
            video_hash: stream.behavior_hints.video_hash.clone(),
            video_size: stream.behavior_hints.video_size,
            info_hash: stream.p2p_info_hash(),
            file_idx: stream.p2p_file_idx(),
            sources: if torrent.is_some() {
                stream.sources.clone()
            } else {
                Vec::new()
            },
            binge_group: stream.behavior_hints.binge_group.clone(),
            addon_logo: stream.addon_logo.clone(),
            stream_description: stream.description.clone(),
            stream_type: stream.stream_type.clone(),
            content_language: crate::stream_auto_play::launch_content_language(
                &api,
                &target.parent_meta_type,
                &target.parent_meta_id,
            ),
            clear_keys: stream.behavior_hints.clear_keys.clone(),
            ..Default::default()
        };
        if let Ok(payload) = entry.to_storage_json() {
            let _ = api.set_setting(&key, &payload);
        }
    }
    let headers = if torrent.is_some() {
        Vec::new()
    } else {
        stream
            .behavior_hints
            .proxy_headers
            .as_ref()
            .and_then(|proxy| proxy.request.as_ref())
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    };
    let next_progress = WatchProgressPlaybackSession {
        provider_name: Some(stream.addon_name.clone()),
        provider_addon_id: Some(stream.addon_id.clone()),
        last_stream_title: Some(stream.label().to_owned()),
        last_stream_subtitle: stream.description.clone(),
        last_source_url: Some(source.clone()),
        ..current.for_episode(&target.info.video_id, &target.video)
    };
    // `serverResumeMs ?: resolveEpisodeResume(...)` (`PlayerScreenRuntimeSourceActions.kt:485`).
    let episode_resume = match server_resume_ms {
        Some(position) => nuvio_trackers::StreamResumeState {
            position_ms: Some(position),
            progress_fraction: None,
        },
        None => nuvio_trackers::progress::resolve_episode_resume(
            super::episodes::saved_episode_progress(
                &app,
                &api,
                &target.parent_meta_id,
                &target.info.video_id,
                Some(target.info.season),
                Some(target.info.episode),
            )
            .as_ref(),
        ),
    };
    let player_settings = crate::api::load_player_settings(&api).unwrap_or_default();
    let selection = AutoSelection::for_episode(torrent.is_some(), tried, attempts);
    let request = PlayerOpenRequest {
        behavior_hints: stream.behavior_hints.clone(),
        external_subtitles: stream.external_subtitles.clone(),
        source,
        // The series name, as `PlayerScreenArgs.title` (TST-04).
        title: Some(target.series_title.clone()),
        headers,
        decoder_priority: player_settings.decoder_priority,
        rtx_super_resolution: player_settings.nvidia_rtx_super_resolution_enabled,
        rtx_hdr: player_settings.nvidia_rtx_hdr_enabled,
        start_position_ms: episode_resume.position_ms.unwrap_or(0),
        start_progress_fraction: episode_resume.progress_fraction,
        progress: Some(next_progress),
        is_auto_play: target.automatic,
        torrent,
        stream: Some(stream.clone()),
        source_auto_selected: selection.auto_selected,
        source_from_link_cache: false,
        source_audio_url: None,
        source_fallback_tried: selection.tried,
        source_fallback_attempts: selection.attempts,
        is_server_restart: false,
        stream_info_labels: None,
        pip_label: None,
        lock_label: None,
        unlock_label: None,
        pip_window_title: None,
        theme: inherited_theme,
        reopen: Some(super::lifecycle::Reopen::replacing(target.session)),
    };
    host.update_auto_play_status(false, None, None);
    let open_app = app.clone();
    std::thread::spawn(move || {
        let host = open_app.state::<PlayerHost>();
        if let Err(error) = host.open(&open_app, request) {
            log::warn!("auto-play next episode failed: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_episode_requests_inherit_the_current_player_theme() {
        let host = PlayerHost::new(crate::natives::NativeLocator::discover(None));
        let request: PlayerOpenRequest =
            serde_json::from_str(r##"{"source":"C:/episode.mkv","theme":{"themeAccentColor":"#F5F5F5"}}"##)
                .unwrap();
        host.begin_source_fallback_session(7, &request);
        let inherited = host.inherited_open_request_theme(7).unwrap();
        assert_eq!(
            inherited.get("themeAccentColor"),
            Some(&Value::String("#F5F5F5".into()))
        );
        assert!(host.inherited_open_request_theme(8).is_none());
    }

    fn stream(name: &str, direct_debrid: bool) -> StreamItem {
        StreamItem {
            name: Some(name.into()),
            addon_id: "addon:x".into(),
            client_resolve: direct_debrid.then(|| nuvio_core::streams::StreamClientResolve {
                kind: Some("debrid".into()),
                service: Some("svc".into()),
                is_cached: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    // RSTR-01: a torrent episode is never an auto-selected source (`switchToP2pEpisodeStream`,
    // `restartSourceFallback(activeSourceUrl, autoSelection = null)`), so the source startup
    // timeout and an error never replace it; a direct link keeps the sources tried before it.
    #[test]
    fn torrent_episode_is_not_an_auto_selected_source() {
        let tried = HashSet::from(["b".to_string(), "a".to_string()]);
        assert_eq!(
            AutoSelection::for_episode(true, tried.clone(), 2),
            AutoSelection {
                auto_selected: false,
                tried: Vec::new(),
                attempts: 0,
            }
        );
        assert_eq!(
            AutoSelection::for_episode(false, tried, 2),
            AutoSelection {
                auto_selected: true,
                tried: vec!["a".to_string(), "b".to_string()],
                attempts: 2,
            }
        );
    }

    #[test]
    fn direct_debrid_groups_come_first() {
        let group = |id: &str, streams: Vec<StreamItem>| Group {
            streams,
            loading: false,
            ..Group::loading(id, id)
        };
        let groups = nuvio_core::stream_auto_play::order_addon_streams(
            vec![
                group("addon:plain", vec![stream("plain", false)]),
                group("addon:empty", Vec::new()),
                group("addon:instant", vec![stream("instant", true)]),
            ],
            &[],
            &std::collections::HashSet::new(),
        );
        let names: Vec<_> = flat_streams(&groups)
            .into_iter()
            .map(|stream| stream.name.unwrap())
            .collect();
        assert_eq!(names, ["instant", "plain"]);
    }
}
