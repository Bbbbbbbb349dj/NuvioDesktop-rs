//! The player's Sources panel: `PlayerStreamsRepository.loadSources`,
//! `buildPlayerControlFilters`, `buildPlayerControlSourceItems`,
//! `isCurrentPlayerControlStream` and `switchToSource`.

use std::sync::atomic::Ordering;

use nuvio_core::stream_auto_play::cache;
use nuvio_core::stream_auto_play::next_episode::player_source_identity_key;
use nuvio_core::streams::StreamItem;
use nuvio_engines::debrid::direct_resolver::{DirectDebridPlayableResult, DirectDebridPlaybackResolver};
use nuvio_player::PlayerBackend;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use super::{PlayerHost, PlayerOpenRequest, lock};

/// `AddonStreamGroup` of the panel: one shared search's group (`StreamSearchSessions`).
pub(super) type Group = crate::stream_search::SearchGroup;

#[derive(Default)]
pub(super) struct State {
    session: u64,
    /// Bumped by each search, so answers of a replaced one are dropped.
    generation: u64,
    groups: Vec<Group>,
    loaded: bool,
    /// The current source, to mark it in the list.
    current_key: Option<String>,
    current_url: String,
    current_info_hash: Option<String>,
    show_sources: bool,
    empty_search_ready: bool,
}

impl State {
    pub(super) fn merge_badges(
        &mut self,
        matched: &std::collections::HashMap<String, Vec<nuvio_core::badges::StreamBadge>>,
    ) -> bool {
        let mut changed = false;
        for group in &mut self.groups {
            for stream in &mut group.streams {
                if let Some(badges) = matched.get(&nuvio_core::badges::match_key(stream)) {
                    let updated = nuvio_core::badges::with_badges(stream.clone(), badges);
                    if updated.badges != stream.badges {
                        *stream = updated;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub(super) fn memory_stats(&self) -> (usize, usize) {
        let stream_count: usize = self.groups.iter().map(|group| group.streams.len()).sum();
        let bytes = self
            .groups
            .iter()
            .map(|group| {
                64 + group.addon_id.len()
                    + group.addon_name.len()
                    + group
                        .streams
                        .iter()
                        .map(|stream| serde_json::to_vec(stream).map(|value| value.len()).unwrap_or(0))
                        .sum::<usize>()
            })
            .sum::<usize>()
            + self.current_url.len()
            + self.current_key.as_ref().map_or(0, String::len)
            + self.current_info_hash.as_ref().map_or(0, String::len);
        (stream_count, bytes)
    }

    pub(super) fn streams_snapshot(&self) -> Vec<StreamItem> {
        self.groups
            .iter()
            .flat_map(|group| group.streams.iter().cloned())
            .collect()
    }

    /// Matches the upstream poll stop condition: a result, an empty state, or every group
    /// finished loading with at least one group.
    pub(super) fn search_finished(&self) -> bool {
        if self.groups.is_empty() {
            return self.empty_search_ready;
        }
        !self.groups.iter().any(|group| group.loading)
    }
}

/// `formatStreamVideoSize`: `SIZE` + GiB to one decimal from 1 GiB, whole MiB below.
fn format_stream_video_size(bytes: Option<i64>) -> String {
    let Some(bytes) = bytes.filter(|bytes| *bytes > 0) else {
        return String::new();
    };
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let label = if gib >= 1.0 {
        format!("{:.1} GB", (gib * 10.0).round() / 10.0)
    } else {
        format!("{} MB", (bytes as f64 / (1024.0 * 1024.0)).round() as i64)
    };
    format!("SIZE {label}")
}

/// `buildPlayerControlFilters`: "All" and one chip per addon, when there is more than one.
pub(super) fn group_filters(groups: &[Group]) -> Vec<Value> {
    if groups.len() <= 1 {
        return Vec::new();
    }
    std::iter::once(
        json!({ "id": "", "label": "All", "isSelected": true, "isLoading": false, "hasError": false }),
    )
    .chain(groups.iter().map(|group| {
        json!({
            "id": group.addon_id,
            "label": group.addon_name,
            "isSelected": false,
            "isLoading": group.loading,
            "hasError": group.error.is_some(),
        })
    }))
    .collect()
}

/// `buildPlayerControlSourceItems` / `buildPlayerControlEpisodeStreamItems`.
pub(super) fn group_items(
    groups: &[Group],
    can_resolve_debrid: bool,
    badge_settings: &nuvio_core::badges::StreamBadgeSettings,
    texts: &super::hud_labels::HudTexts,
    is_current: impl Fn(&StreamItem) -> bool,
) -> Vec<Value> {
    let usenet_supported = crate::usenet::is_supported();
    groups
        .iter()
        .flat_map(|group| group.streams.iter().map(move |stream| (&group.addon_id, stream)))
        .enumerate()
        .map(|(index, (filter_id, stream))| {
            // `isSelectableForPlayback`: a Usenet release opens in the engine where it runs.
            let enabled = stream.playable_direct_url().is_some()
                || (stream.is_usenet() && usenet_supported)
                || (stream.needs_local_debrid_resolve() && stream.p2p_info_hash().is_some())
                || (can_resolve_debrid && stream.is_addon_debrid_candidate());
            // Built-in Usenet results carry their wording as `ui_text` markers.
            json!({
                "index": index,
                "filterId": filter_id,
                "label": texts.localize_markers(stream.label()),
                "subtitle": texts.localize_markers(stream.description.as_deref().unwrap_or_default()),
                "addonName": stream.addon_name,
                "addonLogo": stream.addon_logo.clone().unwrap_or_default(),
                "showAddonLogo": badge_settings.show_addon_logo,
                "isCurrent": is_current(stream),
                "isEnabled": enabled,
                "formattedSize": if badge_settings.show_file_size_badges {
                    format_stream_video_size(stream.behavior_hints.video_size)
                } else {
                    String::new()
                },
                "badgePlacement": badge_settings.badge_placement.storage_value(),
                "badges": stream.badges.iter().map(|badge| json!({
                    "name": badge.name,
                    "imageURL": badge.image_url,
                    "tagColor": badge.tag_color,
                    "tagStyle": badge.tag_style,
                    "borderColor": badge.border_color,
                })).collect::<Vec<_>>(),
            })
        })
        .collect()
}

impl State {
    fn is_current(&self, stream: &StreamItem) -> bool {
        if let Some(active) = &self.current_key {
            return player_source_identity_key(stream).as_ref() == Some(active);
        }
        if stream
            .playable_direct_url()
            .is_some_and(|url| url == self.current_url)
        {
            return true;
        }
        stream.p2p_info_hash().is_some() && stream.p2p_info_hash() == self.current_info_hash
    }

    fn fields(
        &self,
        can_resolve_debrid: bool,
        badge_settings: &nuvio_core::badges::StreamBadgeSettings,
        texts: &super::hud_labels::HudTexts,
    ) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("showSources".into(), self.show_sources.into());
        fields.insert(
            "sourceIsLoading".into(),
            self.groups.iter().any(|group| group.loading).into(),
        );
        fields.insert("sourceFilters".into(), Value::Array(group_filters(&self.groups)));
        fields.insert(
            "sourceItems".into(),
            Value::Array(group_items(
                &self.groups,
                can_resolve_debrid,
                badge_settings,
                texts,
                |stream| self.is_current(stream),
            )),
        );
        fields
    }
}

impl PlayerHost {
    /// A new session: no list yet, and the Sources button while a video id is known.
    pub(super) fn init_sources(&self, session: u64, request: &PlayerOpenRequest) {
        {
            let mut state = lock(&self.sources);
            *state = State {
                session,
                generation: state.generation + 1,
                current_key: request.stream.as_ref().and_then(player_source_identity_key),
                current_url: request.source.clone(),
                current_info_hash: request.torrent.as_ref().map(|torrent| torrent.info_hash.clone()),
                show_sources: request.progress.is_some(),
                ..State::default()
            };
            lock(&self.controls).source_fields = state.fields(
                false,
                &nuvio_core::badges::StreamBadgeSettings::default(),
                &super::hud_labels::HudTexts::default(),
            );
        }
    }

    /// `PlayerStreamsRepository.init`: a release that just failed for good, or played, is
    /// relabelled and moved in both panels.
    pub(crate) fn arrange_usenet_outcomes(&self, app: &AppHandle) {
        let arranged = |groups: &mut Vec<Group>| -> bool {
            let mut changed = false;
            for group in groups.iter_mut() {
                if group.addon_id != nuvio_engines::usenet::streams::BUILT_IN_USENET_GROUP_ID
                    || group.streams.is_empty()
                {
                    continue;
                }
                let next = crate::usenet::arrange_outcomes(&group.addon_id, group.streams.clone());
                if next != group.streams {
                    group.streams = next;
                    changed = true;
                }
            }
            changed
        };
        if arranged(&mut lock(&self.sources).groups) {
            self.push_source_fields(app);
        }
        if arranged(&mut lock(&self.episodes).groups) {
            self.push_episode_fields(app);
        }
    }

    pub(super) fn push_source_fields(&self, app: &AppHandle) {
        let (can_resolve, badge_settings) = app
            .state::<crate::auth::Shell>()
            .active()
            .map(|api| {
                (
                    crate::debrid::load_settings(&api).can_resolve_playable_links(),
                    crate::api::load_stream_badge_settings(&api),
                )
            })
            .unwrap_or_else(|| (false, nuvio_core::badges::StreamBadgeSettings::default()));
        let texts = self.hud_texts();
        let fields = lock(&self.sources).fields(can_resolve, &badge_settings, &texts);
        lock(&self.controls).source_fields = fields;
        self.push_controls(false);
    }

    /// `prepareSourcesForPlayerControls`: the search runs once per session unless reloaded.
    pub(super) fn load_sources(&self, app: &AppHandle, force_refresh: bool) {
        let session = self.session.load(Ordering::SeqCst);
        let Some(progress) = super::progress_session(self, session) else {
            return;
        };
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        if force_refresh {
            let mut state = lock(&self.sources);
            if state.session == session {
                state.loaded = true;
                state.generation += 1;
                state.groups.clear();
                state.empty_search_ready = false;
            }
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let host = app.state::<PlayerHost>();
            // `PlayerStreamsRepository.kt:261-347`: the same targets as the Streams screen, so
            // both share one search; the groups start loading in `orderAddonStreams` order.
            let targets = crate::stream_search::build_targets(
                &app,
                &api,
                &progress.content_type,
                &progress.video_id,
                progress.season_number,
                progress.episode_number,
                Some(&progress.parent_meta_id),
            )
            .await;
            let (mut merge, groups) = crate::stream_search::SearchMerge::new(&targets);
            let generation = {
                let mut state = lock(&host.sources);
                if state.session != session || (state.loaded && !force_refresh) {
                    drop(state);
                    crate::api::resume_player_stream_badges("sources");
                    host.push_source_fields(&app);
                    return;
                }
                state.loaded = true;
                state.generation += 1;
                state.empty_search_ready = groups.is_empty();
                state.groups = groups;
                state.generation
            };
            host.push_source_fields(&app);
            if targets.is_empty() {
                return;
            }
            let debrid_settings = crate::debrid::load_settings(&api);
            let badge_rules = crate::api::load_stream_badge_settings(&api).rules;
            let badges = crate::api::new_player_stream_badges(
                &app,
                "sources",
                &progress.content_type,
                &progress.video_id,
                &badge_rules,
                true,
            );
            let apis = app.state::<crate::debrid::DebridShell>().apis();
            let mut search = crate::stream_search::search(&api, apis, targets, force_refresh);
            while let Some(completion) = search.next().await {
                let completion = crate::stream_search::presented(&completion, |streams| {
                    crate::stream_search::present_streams(streams, &badges, &debrid_settings)
                });
                {
                    let mut state = lock(&host.sources);
                    if state.session != session || state.generation != generation {
                        return;
                    }
                    merge.apply(&mut state.groups, completion);
                }
                host.push_source_fields(&app);
            }
            {
                let mut state = lock(&host.sources);
                if state.session != session || state.generation != generation {
                    return;
                }
                crate::stream_search::settle_pending(&mut state.groups);
            }
            host.push_source_fields(&app);
        });
    }

    /// `stopSourcesLoading` (`cancelSourceJob`): the panel stops listening to its search, its
    /// loading groups settle, and the next `loadSources` joins the search again.
    pub(super) fn stop_sources_loading(&self, app: &AppHandle, session: u64) {
        {
            let mut state = lock(&self.sources);
            if state.session != session {
                return;
            }
            state.generation += 1;
            state.loaded = false;
            crate::stream_search::settle_pending(&mut state.groups);
        }
        self.push_source_fields(app);
    }

    /// `"selectSource"` → `switchToSource`.
    pub(super) fn select_source(&self, app: &AppHandle, index: usize) {
        let session = self.session.load(Ordering::SeqCst);
        let (stream, shown) = {
            let state = lock(&self.sources);
            if state.session != session {
                return;
            }
            let shown = state.streams_snapshot();
            (shown.get(index).cloned(), shown)
        };
        let Some(stream) = stream else { return };
        let app = app.clone();
        tauri::async_runtime::spawn(async move { switch_to_source(app, session, stream, None, shown).await });
    }
}

/// `switchToSource`, or `switchToEpisodeStream` when `episode` is set: the episode plays from
/// the start in the same player.
///
/// `shown` is the list the stream was picked from: a Usenet release that fails gives way to the
/// next one in it while Automatic Usenet fallback is on.
pub(super) async fn switch_to_source(
    app: AppHandle,
    session: u64,
    stream: StreamItem,
    episode: Option<nuvio_core::meta::MetaVideo>,
    shown: Vec<StreamItem>,
) {
    let host = app.state::<PlayerHost>();
    let Some(api) = app.state::<crate::auth::Shell>().active() else {
        return;
    };
    let Some(request) = host.current_open_request(session) else {
        return;
    };
    // `prepareServerForPlayer`: server candidates are prepared before switching.
    let stream = if stream.server_target.is_some() && stream.playable_direct_url().is_none() {
        match crate::servers_streams::prepare_stream(&api, stream).await {
            Ok(prepared) => prepared,
            Err(nuvio_engines::servers::ServerError::Cancelled) => return,
            Err(error) => {
                crate::servers::emit_server_toast(
                    &app,
                    crate::servers::playback_failure_message_key(error.failure()),
                );
                return;
            }
        }
    } else {
        stream
    };
    let debrid_settings = crate::debrid::load_settings(&api);
    let mut progress = request.progress.clone();
    if let (Some(progress), Some(video)) = (progress.as_mut(), episode.as_ref()) {
        progress.video_id = video.id.clone();
        progress.season_number = video.season;
        progress.episode_number = video.episode;
        progress.episode_title = Some(video.title.clone()).filter(|title| !title.trim().is_empty());
        progress.episode_thumbnail = video.thumbnail.clone();
        progress.pause_description = video.overview.clone();
    }
    let is_episode_switch = episode.is_some();
    let season = progress.as_ref().and_then(|progress| progress.season_number);
    let episode = progress.as_ref().and_then(|progress| progress.episode_number);
    // `prepareUsenetForPlayer`: a Usenet release opens in the engine first; the engine link it
    // plays from ends with its session, so it is never kept for reuse.
    let stream = if stream.is_usenet() {
        match crate::usenet_platform::prepare_for_player(&app, api.clone(), stream, &shown, season, episode)
            .await
        {
            Some(prepared) => prepared,
            None => return,
        }
    } else {
        stream
    };
    let server_resume_ms = if is_episode_switch && stream.server_target.is_some() {
        if let Some(progress) = progress.as_ref() {
            let entries = crate::watch_progress::current_entries(&app, &api);
            let saved_at = nuvio_trackers::progress::progress_for_video(
                &entries,
                &progress.video_id,
                Some(&progress.parent_meta_id),
                progress.season_number,
                progress.episode_number,
            )
            .map(|entry| entry.last_updated_epoch_ms);
            crate::servers_playback::newer_resume_position_ms(&api, stream.playable_direct_url(), saved_at)
                .await
        } else {
            None
        }
    } else {
        None
    };
    // `resolveDebridForPlayer`; a stale result searches again. Native server requests and server
    // candidates never resolve through Debrid.
    let stream = if stream.server_target.is_none()
        && DirectDebridPlaybackResolver::should_resolve_to_playable_stream(&debrid_settings, &stream)
    {
        let resolver = app.state::<crate::debrid::DebridShell>().resolver();
        match resolver
            .resolve_to_playable_stream(&debrid_settings, &stream, season, episode, false)
            .await
        {
            DirectDebridPlayableResult::Success { stream } => *stream,
            failure => {
                if let Some(key) = failure.toast_message_key() {
                    crate::servers::emit_server_toast(&app, key);
                }
                if failure == DirectDebridPlayableResult::Stale {
                    host.load_sources(&app, true);
                }
                return;
            }
        }
    } else {
        stream
    };
    if host.session.load(Ordering::SeqCst) != session {
        return;
    }
    // `switchToP2pSourceStream` or the direct URL.
    let (source, torrent) = if let Some(url) = stream.playable_direct_url() {
        if url == request.source && !is_episode_switch {
            return;
        }
        (url.to_owned(), None)
    } else if stream.needs_local_debrid_resolve()
        && let Some(info_hash) = stream.p2p_info_hash()
    {
        let file_idx = stream.p2p_file_idx();
        let request = nuvio_engines::p2p::P2pStreamRequest {
            info_hash: info_hash.clone(),
            file_idx: file_idx.and_then(|index| u32::try_from(index).ok()),
            filename: stream.behavior_hints.filename.clone(),
            trackers: stream.p2p_trackers(),
        };
        (
            super::p2p_sentinel_url(&info_hash, request.file_idx),
            Some(request),
        )
    } else {
        return;
    };
    // `requestP2pConsentForPlayerControls`: with P2P off the torrent waits for the consent.
    if torrent.is_some() && !host.p2p_switch_allowed(&app, session, false).await {
        return;
    }
    // `serverResumeMs ?: resolveEpisodeResume(...)` (`PlayerScreenRuntimeSourceActions.kt:485`),
    // read after `flushWatchProgress()`: picking the playing episode again resumes where it is.
    let episode_resume = if !is_episode_switch {
        nuvio_trackers::StreamResumeState::default()
    } else if let Some(position) = server_resume_ms {
        nuvio_trackers::StreamResumeState {
            position_ms: Some(position),
            progress_fraction: None,
        }
    } else {
        progress
            .as_ref()
            .map_or_else(nuvio_trackers::StreamResumeState::default, |next| {
                let flushed = request
                    .progress
                    .as_ref()
                    .filter(|current| current.video_id == next.video_id)
                    .and_then(|current| {
                        let snapshot = host.current()?.snapshot();
                        let ended = nuvio_trackers::completion::is_finished(&snapshot, None);
                        current.entry_at(snapshot.reached_ms(), snapshot.duration_ms, ended, 0)
                    });
                let saved = flushed.or_else(|| {
                    super::episodes::saved_episode_progress(
                        &app,
                        &api,
                        &next.parent_meta_id,
                        &next.video_id,
                        next.season_number,
                        next.episode_number,
                    )
                });
                nuvio_trackers::progress::resolve_episode_resume(saved.as_ref())
            })
    };
    let position_ms = if is_episode_switch {
        episode_resume.position_ms.unwrap_or(0)
    } else {
        host.current()
            .map(|player| player.snapshot().position_ms.max(0))
            .unwrap_or(0)
    };
    // Reuse Last Link keeps the source the user switched to; never an engine link, which ends
    // with its session.
    if let Ok(settings) = crate::api::load_stream_auto_play_settings(&api)
        && settings.reuse_last_link_enabled
        && !stream.addon_id.starts_with("server:")
        && !nuvio_engines::usenet::engine_urls::is_session(&source)
        && let Some(progress) = progress.as_ref()
    {
        let key = cache::stream_link_key(&cache::content_key(
            &progress.content_type,
            &progress.video_id,
            Some(&progress.parent_meta_id),
            progress.season_number,
            progress.episode_number,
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
                &progress.parent_meta_type,
                &progress.parent_meta_id,
            ),
            clear_keys: stream.behavior_hints.clear_keys.clone(),
            ..Default::default()
        };
        if let Ok(payload) = entry.to_storage_json() {
            let _ = api.set_setting(&key, &payload);
        }
    }
    let mut replacement = request;
    replacement.progress = progress.clone();
    if is_episode_switch && let Some(progress) = progress.as_ref() {
        // `PlayerScreenArgs.title` stays the series name; the episode is `episodeText` (TST-04).
        replacement.title = Some(progress.title.clone());
    }
    replacement.headers = if torrent.is_some() {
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
    replacement.source = source;
    replacement.torrent = torrent;
    replacement.start_position_ms = position_ms;
    if is_episode_switch {
        replacement.start_progress_fraction = episode_resume.progress_fraction;
    }
    replacement.behavior_hints = stream.behavior_hints.clone();
    replacement.external_subtitles = stream.external_subtitles.clone();
    replacement.is_auto_play = false;
    replacement.source_auto_selected = false;
    replacement.source_fallback_tried = Vec::new();
    replacement.source_fallback_attempts = 0;
    if let Some(progress) = replacement.progress.as_mut() {
        progress.provider_name = Some(stream.addon_name.clone());
        progress.provider_addon_id = Some(stream.addon_id.clone());
        progress.last_stream_title = Some(stream.label().to_owned());
        progress.last_stream_subtitle = stream.description.clone();
        progress.last_source_url = Some(replacement.source.clone());
    }
    replacement.stream = Some(stream);
    replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
    std::thread::spawn(move || {
        let host = app.state::<PlayerHost>();
        crate::p2p::stop_active_stream(&app);
        if let Err(error) = host.open(&app, replacement) {
            log::warn!("switching source failed: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::stream_auto_play::order_addon_streams;
    use std::collections::HashSet;

    #[test]
    fn sizes_are_formatted_like_the_stream_cards() {
        assert_eq!(format_stream_video_size(None), "");
        assert_eq!(format_stream_video_size(Some(512 * 1024 * 1024)), "SIZE 512 MB");
        assert_eq!(
            format_stream_video_size(Some(3 * 1024 * 1024 * 1024 / 2)),
            "SIZE 1.5 GB"
        );
    }

    fn ordering_group(addon_id: &str, addon_name: &str) -> Group {
        Group::loading(addon_id, addon_name)
    }

    #[test]
    fn source_groups_use_shared_order_addon_streams_with_preferred_addons_plugins_usenet() {
        // `PlayerStreamsRepository.kt:332-347`: addons + plugin groups + server sources +
        // usenet group, then `StreamAutoPlaySelector.orderAddonStreams` with
        // `installedAddonOrder` and `preferredGroupIds`.
        let groups = vec![
            ordering_group("addon:a", "Addon A"),
            ordering_group("addon:b", "Addon B"),
            ordering_group("plugin:provider", "Plugin Provider"),
            ordering_group("server:preferred", "Preferred Server"),
            ordering_group("builtin:usenet", "Built-in Usenet"),
        ];
        let installed_order = vec![
            "Addon B".to_owned(),
            "Addon A".to_owned(),
            "Built-in Usenet".to_owned(),
        ];
        let preferred: HashSet<String> = ["server:preferred".to_owned()].into_iter().collect();
        let ordered = order_addon_streams(groups, &installed_order, &preferred);
        let ids: Vec<&str> = ordered.iter().map(|group| group.addon_id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "server:preferred",
                "addon:b",
                "addon:a",
                "builtin:usenet",
                "plugin:provider",
            ]
        );
    }
}
