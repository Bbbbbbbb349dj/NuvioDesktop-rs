//! Regression tests of the 2026-12-18 stream selection and playback start audit
//! (`docs/audits/2026-12-18-stream-start.md`, STR-xx). Local state only: a temporary database,
//! no network.

use std::sync::Arc;

use nuvio_net::{HttpClient, ImageCache, NetConfig};
use nuvio_storage::Database;

use super::ApiState;

fn state(root: &std::path::Path) -> Arc<ApiState> {
    let database = Arc::new(Database::open(&root.join("nuvio.db")).unwrap());
    let http = HttpClient::new(NetConfig::default()).unwrap();
    let images = ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
    Arc::new(ApiState::new(database, http, images))
}

// ---- STR-01: the external player choice (`PlayerSettingsStorage.desktop.kt:47, 296-297`) ----

#[test]
fn str01_external_player_choice_is_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    let mut settings = super::load_player_settings(&api).unwrap();
    assert!(!settings.external_player_enabled);
    settings.external_player_enabled = true;
    settings.external_player_id = Some("player".into());
    super::write_player_settings(&api, &settings).unwrap();
    assert_eq!(
        api.get_setting("desktop_external_player_enabled")
            .unwrap()
            .as_deref(),
        Some("true")
    );
    assert!(super::load_player_settings(&api).unwrap().external_player_enabled);
    settings.external_player_enabled = false;
    super::write_player_settings(&api, &settings).unwrap();
    assert!(!super::load_player_settings(&api).unwrap().external_player_enabled);
}

#[test]
fn str01_forward_subtitles_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    let mut settings = super::load_player_settings(&api).unwrap();
    settings.external_player_forward_subtitles = true;
    super::write_player_settings(&api, &settings).unwrap();
    assert!(
        super::load_player_settings(&api)
            .unwrap()
            .external_player_forward_subtitles
    );
}

/// `externalPlayerSendSkipSegments = !isDesktop && ...` (`PlayerSettingsRepository.kt:395`): off
/// on desktop, and a value synced from another device is left as stored.
#[test]
fn str01_send_skip_segments_is_off_on_desktop_and_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.set_setting("external_player_send_skip_segments", "true")
        .unwrap();
    let settings = super::load_player_settings(&api).unwrap();
    assert!(!settings.external_player_send_skip_segments);
    super::write_player_settings(&api, &settings).unwrap();
    assert_eq!(
        api.get_setting("external_player_send_skip_segments")
            .unwrap()
            .as_deref(),
        Some("true")
    );
}

// ---- STR-02: the direct auto-play flow (`StreamsRepository.kt:126-129, 147-159`) ----

fn context(api: &Arc<ApiState>, parent: &str) -> crate::stream_auto_play::StreamAutoPlayContext {
    tauri::async_runtime::block_on(crate::stream_auto_play::stream_auto_play_context(
        crate::auth::ActiveApi::from_shared(Arc::clone(api)),
        Some(parent.to_owned()),
    ))
    .unwrap()
}

/// Reuse Last Link alone does not start the direct flow: MANUAL mode shows the list.
#[test]
fn str02_manual_mode_with_reuse_last_link_is_not_a_direct_auto_play_flow() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.set_setting("stream_reuse_last_link_enabled", "true").unwrap();
    let context = context(&api, "tt0000001");
    assert_eq!(
        context.settings.mode,
        nuvio_core::stream_auto_play::StreamAutoPlayMode::Manual
    );
    assert!(!context.auto_play_enabled);
}

/// Prefer + Reuse Binge Group without a remembered group: MANUAL mode shows the list.
#[test]
fn str02_manual_mode_with_binge_settings_but_no_group_is_not_a_direct_flow() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.set_setting("stream_auto_play_reuse_binge_group", "true")
        .unwrap();
    let context = context(&api, "tt0000001");
    assert!(context.settings.prefer_binge_group && context.settings.reuse_binge_group);
    assert!(context.persisted_binge_group.is_none());
    assert!(!context.auto_play_enabled);
}

#[test]
fn str02_first_stream_and_configured_regex_are_direct_flows() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.set_setting("stream_auto_play_mode", "FIRST_STREAM").unwrap();
    assert!(context(&api, "tt0000001").auto_play_enabled);
    api.set_setting("stream_auto_play_mode", "REGEX_MATCH").unwrap();
    assert!(!context(&api, "tt0000001").auto_play_enabled, "no regex yet");
    api.set_setting("stream_auto_play_regex", "1080p").unwrap();
    assert!(context(&api, "tt0000001").auto_play_enabled);
}

// ---- STR-03: `findEmbeddedStreams` before any addon (`StreamsRepository.kt:161-182`) ----

fn embedded_video(id: &str, season: i32, episode: i32, url: &str) -> nuvio_core::meta::MetaVideo {
    nuvio_core::meta::MetaVideo {
        id: id.into(),
        title: format!("Episode {episode}"),
        season: Some(season),
        episode: Some(episode),
        streams: vec![nuvio_core::streams::StreamItem {
            name: Some("Embedded".into()),
            url: Some(url.into()),
            addon_name: "Fixture".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn meta_with_embedded_streams(videos: Vec<nuvio_core::meta::MetaVideo>) -> nuvio_core::meta::MetaDetails {
    nuvio_core::meta::MetaDetails {
        id: "tt0000001".into(),
        kind: "series".into(),
        name: "Fixture".into(),
        videos,
        ..Default::default()
    }
}

fn urls(streams: &[nuvio_core::streams::StreamItem]) -> Vec<&str> {
    streams
        .iter()
        .filter_map(|stream| stream.url.as_deref())
        .collect()
}

#[test]
fn str03_embedded_streams_are_listed_by_the_stream_search() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    let meta = meta_with_embedded_streams(vec![embedded_video(
        "tt0000001:1:1",
        1,
        1,
        "http://127.0.0.1:9/embedded.mp4",
    )]);
    api.cache_meta("series", "tt0000001", &meta);
    assert!(super::embedded_streams_available(&meta, "tt0000001:1:1"));
    let sources = super::streams_sources(
        crate::auth::ActiveApi::from_shared(Arc::clone(&api)),
        "series".into(),
        "tt0000001:1:1".into(),
        Some(1),
        Some(1),
        Some("tt0000001".into()),
    )
    .unwrap();
    let embedded = sources.embedded.expect("the embedded group is returned");
    assert_eq!(embedded.addon_name, "Fixture");
    assert_eq!(urls(&embedded.streams), ["http://127.0.0.1:9/embedded.mp4"]);
    // The embedded group replaces the addon search, as upstream returns before it.
    assert!(sources.sources.is_empty());
    assert_eq!(sources.empty_reason, None);
}

#[test]
fn str03_without_embedded_streams_the_addon_search_runs() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.cache_meta("series", "tt0000001", &meta_with_embedded_streams(Vec::new()));
    let sources = super::streams_sources(
        crate::auth::ActiveApi::from_shared(Arc::clone(&api)),
        "series".into(),
        "tt0000001:1:1".into(),
        Some(1),
        Some(1),
        Some("tt0000001".into()),
    )
    .unwrap();
    assert!(sources.embedded.is_none());
    assert_eq!(sources.empty_reason, Some("NoAddonsInstalled"));
}

#[test]
fn str03_find_embedded_streams_follows_the_upstream_match_order() {
    let meta = meta_with_embedded_streams(vec![
        embedded_video("pilot", 1, 1, "http://127.0.0.1:9/s1e1.mp4"),
        embedded_video("other:2:3", 2, 3, "http://127.0.0.1:9/s2e3.mp4"),
    ]);
    // Direct id.
    assert_eq!(
        urls(&super::find_embedded_streams(&meta, "pilot")),
        ["http://127.0.0.1:9/s1e1.mp4"]
    );
    // Season and episode from the last two parts.
    assert_eq!(
        urls(&super::find_embedded_streams(&meta, "tt0000001:2:3")),
        ["http://127.0.0.1:9/s2e3.mp4"]
    );
    // Id prefix.
    assert_eq!(
        urls(&super::find_embedded_streams(&meta, "other")),
        ["http://127.0.0.1:9/s2e3.mp4"]
    );
    // The title itself, when no video id starts with it: every video's streams.
    assert_eq!(
        urls(&super::find_embedded_streams(&meta, "tt0000001")),
        ["http://127.0.0.1:9/s1e1.mp4", "http://127.0.0.1:9/s2e3.mp4"]
    );
    assert!(super::find_embedded_streams(&meta, "tt0000001:9:9").is_empty());
}

// ---- STR-15 / STR-17: the Reuse Last Link entry the Streams panel saves ----

#[test]
fn str15_str17_saved_link_has_sanitized_headers_and_the_content_language() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    api.set_setting(
        nuvio_core::stream_auto_play::keys::REUSE_LAST_LINK_ENABLED,
        "true",
    )
    .unwrap();
    api.cache_meta(
        "series",
        "tt0000001",
        &nuvio_core::meta::MetaDetails {
            id: "tt0000001".into(),
            kind: "series".into(),
            name: "Fixture".into(),
            country: Some("Japan".into()),
            ..Default::default()
        },
    );
    let target = crate::stream_auto_play::LinkCacheTarget {
        kind: "series".into(),
        video_id: "tt0000001:1:1".into(),
        parent_meta_id: Some("tt0000001".into()),
        season: Some(1),
        episode: Some(1),
    };
    let entry = nuvio_core::stream_auto_play::cache::CachedStreamLink {
        url: "http://127.0.0.1:9/video.mkv".into(),
        stream_name: "Stream".into(),
        request_headers: [("Range".to_string(), "bytes=0-".to_string())].into(),
        ..Default::default()
    };
    tauri::async_runtime::block_on(crate::stream_auto_play::stream_link_cache_save(
        crate::auth::ActiveApi::from_shared(Arc::clone(&api)),
        target,
        entry,
    ))
    .unwrap();
    let key = nuvio_core::stream_auto_play::cache::stream_link_key(
        &nuvio_core::stream_auto_play::cache::content_key(
            "series",
            "tt0000001:1:1",
            Some("tt0000001"),
            Some(1),
            Some(1),
        ),
    );
    let stored: nuvio_core::stream_auto_play::cache::CachedStreamLink =
        serde_json::from_str(&api.get_setting(&key).unwrap().unwrap()).unwrap();
    assert_eq!(stored.content_language.as_deref(), Some("ja"));
    assert!(stored.request_headers.is_empty());
}

// ---- STR-12: the binge group on every open and external launch (`PlayerScreenRuntimeEffects.kt:117-122`) ----

#[test]
fn str12_every_player_open_saves_the_group_with_the_stream_info_hash() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    // A Debrid-resolved HTTP stream that still names its torrent.
    let request: crate::player_host::PlayerOpenRequest = serde_json::from_value(serde_json::json!({
        "source": "http://127.0.0.1:9/resolved.mkv",
        "behaviorHints": { "bingeGroup": "fixture-1080p", "filename": "Fixture.S01E02.mkv", "notWebReady": false },
        "progress": { "parentMetaId": "tt0000001", "parentMetaType": "series", "videoId": "tt0000001:1:2" },
        "stream": {
            "url": "http://127.0.0.1:9/resolved.mkv",
            "infoHash": "0123456789abcdef0123456789abcdef01234567",
            "addonId": "addon:fixture",
            "addonName": "Fixture"
        }
    }))
    .unwrap();
    crate::player_host::remember_binge_group(&api, &request);
    let saved = crate::stream_auto_play::load_binge_group(&api, "tt0000001").unwrap();
    assert_eq!(saved.binge_group, "fixture-1080p");
    assert_eq!(saved.filename.as_deref(), Some("Fixture.S01E02.mkv"));
    assert_eq!(
        saved.info_hash.as_deref(),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
}

#[test]
fn str12_external_launch_saves_the_group_alone() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    crate::stream_auto_play::save_binge_group(&api, "tt0000001", "old", Some("old.mkv"), Some("abc"));
    let request: crate::external_player::ExternalPlaybackRequest =
        serde_json::from_value(serde_json::json!({
            "sourceUrl": "http://127.0.0.1:9/video.mkv",
            "title": "Fixture",
            "sourceHeaders": {},
            "resumePositionMs": 0,
            "playbackSession": { "parentMetaId": "tt0000001", "parentMetaType": "series" },
            "behaviorHints": { "bingeGroup": "fixture-2160p", "notWebReady": false }
        }))
        .unwrap();
    crate::external_player::remember_binge_group(&api, &request);
    let saved = crate::stream_auto_play::load_binge_group(&api, "tt0000001").unwrap();
    assert_eq!(saved.binge_group, "fixture-2160p");
    assert_eq!(saved.filename, None);
    assert_eq!(saved.info_hash, None);
}

// ---- STR-11: `effectiveVideoId` (`StreamDestination.kt:105-156`) ----

#[test]
fn str11_episode_launch_searches_with_the_meta_video_id() {
    let dir = tempfile::tempdir().unwrap();
    let api = state(dir.path());
    let mut video = embedded_video("tt0000001:1:2", 1, 2, "http://127.0.0.1:9/unused.mp4");
    video.streams.clear();
    api.cache_meta("series", "tt0000001", &meta_with_embedded_streams(vec![video]));
    let resolve = |season, episode| {
        tauri::async_runtime::block_on(crate::stream_auto_play::stream_effective_video_id(
            crate::auth::ActiveApi::from_shared(Arc::clone(&api)),
            "series".into(),
            "tt0000001".into(),
            season,
            episode,
        ))
        .unwrap()
    };
    // A Continue Watching row saved with another id scheme still finds the meta's episode.
    assert_eq!(resolve(1, 2).as_deref(), Some("tt0000001:1:2"));
    // No such episode in the meta: the launch keeps its own id.
    assert_eq!(resolve(9, 9), None);
}
