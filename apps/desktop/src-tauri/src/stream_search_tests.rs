//! `StreamSearchSessions` (`StreamSearchSessionsTest.kt` and the STR-09 / STR-18 rules of
//! `docs/audits/2026-12-18-stream-start.md`). Mock searches only: no network, no app data.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::*;

const PROFILE: i32 = 1;

fn key(profile_id: i32, episode: i32, source_configuration: &str) -> StreamSearchKey {
    StreamSearchKey {
        profile_id,
        kind: "series".into(),
        video_id: format!("tt2026:1:{episode}"),
        season: Some(1),
        episode: Some(episode),
        source_configuration: source_configuration.into(),
    }
}

fn stream(addon_id: &str, name: &str) -> StreamItem {
    StreamItem {
        name: Some(name.into()),
        url: Some(format!("https://example.invalid/{name}.mkv")),
        addon_name: addon_id.into(),
        addon_id: addon_id.into(),
        ..StreamItem::default()
    }
}

fn addon(addon_id: &str, names: &[&str]) -> StreamLoadCompletion {
    StreamLoadCompletion::Addon {
        addon_id: addon_id.into(),
        streams: names.iter().map(|name| stream(addon_id, name)).collect(),
        error: None,
        loading: false,
    }
}

/// A search that counts its loads and reports `completions` at once.
fn counting(
    loads: &Arc<AtomicUsize>,
    completions: Vec<StreamLoadCompletion>,
) -> impl FnOnce(Reporter) -> BoxFuture<'static, ()> {
    let loads = Arc::clone(loads);
    move |reporter| {
        async move {
            loads.fetch_add(1, Ordering::SeqCst);
            for completion in completions {
                reporter.report(completion);
            }
        }
        .boxed()
    }
}

async fn collect(mut subscription: StreamSearchSubscription) -> Vec<StreamLoadCompletion> {
    let mut completions = Vec::new();
    while let Some(completion) = subscription.next().await {
        completions.push((*completion).clone());
    }
    completions
}

fn found() -> Vec<StreamLoadCompletion> {
    vec![addon("addon:a", &["1080p"])]
}

#[tokio::test]
async fn a_second_search_for_the_same_episode_reuses_the_results() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    let first = collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    let second = collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    assert_eq!(first, second);
    assert_eq!(first, found());
}

#[tokio::test]
async fn force_refresh_starts_a_new_search() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    collect(store.search(key(PROFILE, 1, "s"), true, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    assert_eq!(store.len(), 1, "the refreshed search replaces the held one");
}

#[tokio::test]
async fn another_episode_is_a_separate_search() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    collect(store.search(key(PROFILE, 2, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    assert_eq!(store.len(), 2, "both episodes stay held");
}

/// `removeObsoleteLocked`: a search of another profile drops the previous profile's searches.
#[tokio::test]
async fn another_profile_is_a_separate_search_and_drops_the_old_profile() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    collect(store.search(key(PROFILE, 2, "s"), false, counting(&loads, found()))).await;
    collect(store.search(key(PROFILE + 1, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 3);
    assert_eq!(store.len(), 1, "only the new profile's search is held");
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 4, "the old profile searches again");
}

/// A changed source setup (addons, servers, plugins or debrid account) searches again and
/// drops the search of the older setup for that episode.
#[tokio::test]
async fn a_changed_source_setup_is_a_separate_search() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    collect(store.search(
        key(PROFILE, 1, "addon:a|debrid:none"),
        false,
        counting(&loads, found()),
    ))
    .await;
    collect(store.search(
        key(PROFILE, 1, "addon:a|server:other|debrid:none"),
        false,
        counting(&loads, found()),
    ))
    .await;
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    assert_eq!(store.len(), 1);
}

/// A search in progress is joined: the second listener gets what already arrived, then the rest.
#[tokio::test]
async fn a_search_in_progress_is_joined_with_its_partial_results() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(tokio::sync::Notify::new());
    let launch = {
        let (loads, release) = (Arc::clone(&loads), Arc::clone(&release));
        move |reporter: Reporter| {
            async move {
                loads.fetch_add(1, Ordering::SeqCst);
                reporter.report(addon("addon:fast", &["fast"]));
                release.notified().await;
                reporter.report(addon("addon:slow", &["slow"]));
            }
            .boxed()
        }
    };
    let mut first = store.search(key(PROFILE, 1, "s"), false, launch);
    assert_eq!(*first.next().await.unwrap(), addon("addon:fast", &["fast"]));
    // The preload started it; auto-play joins without a second load.
    let mut second = store.search(key(PROFILE, 1, "s"), false, counting(&loads, Vec::new()));
    assert_eq!(*second.next().await.unwrap(), addon("addon:fast", &["fast"]));
    release.notify_one();
    assert_eq!(*first.next().await.unwrap(), addon("addon:slow", &["slow"]));
    assert_eq!(*second.next().await.unwrap(), addon("addon:slow", &["slow"]));
    assert!(first.next().await.is_none());
    assert!(second.next().await.is_none());
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

/// Dropping a listener (leaving a screen) does not stop the search for the others.
#[tokio::test]
async fn a_listener_that_leaves_does_not_stop_the_search() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(tokio::sync::Notify::new());
    let launch = {
        let (loads, release) = (Arc::clone(&loads), Arc::clone(&release));
        move |reporter: Reporter| {
            async move {
                loads.fetch_add(1, Ordering::SeqCst);
                release.notified().await;
                reporter.report(addon("addon:a", &["late"]));
            }
            .boxed()
        }
    };
    drop(store.search(key(PROFILE, 1, "s"), false, launch));
    release.notify_one();
    let joined = collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, Vec::new()))).await;
    assert_eq!(joined, vec![addon("addon:a", &["late"])]);
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

/// `COMPLETED_TTL_MS`: a finished search is reused for 15 minutes, then searched again.
#[tokio::test]
async fn a_finished_search_expires_after_fifteen_minutes() {
    let base = Instant::now();
    let elapsed_secs = Arc::new(AtomicU64::new(0));
    let store = {
        let elapsed_secs = Arc::clone(&elapsed_secs);
        StreamSearchSessions::with_clock(Box::new(move || {
            base + Duration::from_secs(elapsed_secs.load(Ordering::SeqCst))
        }))
    };
    let loads = Arc::new(AtomicUsize::new(0));
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    elapsed_secs.store(15 * 60 - 1, Ordering::SeqCst);
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 1, "reused just before the TTL");
    elapsed_secs.store(30 * 60 - 1, Ordering::SeqCst);
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(
        loads.load(Ordering::SeqCst),
        2,
        "searched again once the TTL passed"
    );
}

/// `complete`: a search that found nothing is not kept.
#[tokio::test]
async fn a_search_without_results_is_not_kept() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    let empty = vec![StreamLoadCompletion::Addon {
        addon_id: "addon:a".into(),
        streams: Vec::new(),
        error: Some(SourceFailure::Message("HTTP 500".into())),
        loading: false,
    }];
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, empty.clone()))).await;
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, empty))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}

/// `clear` (profile switch, account wipe): listeners end and the next request searches again.
#[tokio::test]
async fn clear_ends_the_listeners_and_drops_every_search() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    let never = {
        let loads = Arc::clone(&loads);
        move |reporter: Reporter| {
            async move {
                loads.fetch_add(1, Ordering::SeqCst);
                reporter.report(addon("addon:a", &["partial"]));
                std::future::pending::<()>().await;
            }
            .boxed()
        }
    };
    let mut listening = store.search(key(PROFILE, 1, "s"), false, never);
    assert!(listening.next().await.is_some());
    collect(store.search(key(PROFILE, 2, "s"), false, counting(&loads, found()))).await;
    store.clear();
    assert!(
        tokio::time::timeout(Duration::from_secs(1), listening.next())
            .await
            .expect("the listener ends at once")
            .is_none()
    );
    assert_eq!(store.len(), 0);
    collect(store.search(key(PROFILE, 2, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 3);
}

/// `MAX_SESSIONS`: the oldest search goes first.
#[tokio::test]
async fn at_most_twelve_searches_are_held() {
    let store = StreamSearchSessions::new();
    let loads = Arc::new(AtomicUsize::new(0));
    for episode in 1..=13 {
        collect(store.search(key(PROFILE, episode, "s"), false, counting(&loads, found()))).await;
    }
    assert_eq!(store.len(), MAX_SESSIONS);
    collect(store.search(key(PROFILE, 13, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 13, "the newest is still held");
    collect(store.search(key(PROFILE, 1, "s"), false, counting(&loads, found()))).await;
    assert_eq!(loads.load(Ordering::SeqCst), 14, "the oldest was dropped");
}

// ---- Targets and the groups a screen builds from them ------------------------------------------

fn manifest(id: &str, name: &str) -> nuvio_core::addons::AddonManifest {
    nuvio_core::addons::AddonManifest {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        version: "1".into(),
        logo_url: None,
        resources: vec![nuvio_core::addons::AddonResource {
            name: "stream".into(),
            types: vec!["series".into()],
            id_prefixes: Vec::new(),
        }],
        types: vec!["series".into()],
        id_prefixes: Vec::new(),
        catalogs: Vec::new(),
        behavior_hints: Default::default(),
        transport_url: format!("http://127.0.0.1:9/{id}/manifest.json"),
    }
}

fn server(addon_id: &str, name: &str, preferred: bool) -> crate::servers_streams::ServerSource {
    crate::servers_streams::ServerSource {
        addon_id: addon_id.into(),
        addon_name: name.into(),
        preferred,
    }
}

fn addon_target(id: &str, manifest_name: &str, addon_name: &str) -> InstalledStreamAddonTarget {
    let manifest = manifest(id, manifest_name);
    InstalledStreamAddonTarget {
        addon_id: crate::api::stream_addon_instance_id(&manifest),
        addon_name: addon_name.into(),
        manifest_url: manifest.transport_url.clone(),
        manifest,
    }
}

fn managed_addon(
    id: &str,
    manifest_name: &str,
    user_set_name: Option<&str>,
) -> nuvio_core::addons::ManagedAddon {
    let manifest = manifest(id, manifest_name);
    let mut addon = nuvio_core::addons::ManagedAddon::pending(manifest.transport_url.clone(), true);
    addon.manifest = Some(manifest);
    addon.user_set_name = user_set_name.map(str::to_owned);
    addon
}

/// The custom addon name (upstream `displayTitle`) names the loading group and the installed
/// order; a renamed addon's group must stay in installation order, not sort by its manifest name.
#[test]
fn renamed_addons_use_display_title_for_group_names_and_installed_order() {
    let stream_addons = stream_addon_targets_from(
        vec![
            managed_addon("renamed", "ZZZ Addon", Some("Alpha Custom")),
            managed_addon("plain", "AAA Addon", None),
        ],
        "series",
        "tt2026:1:2",
    );
    let targets = StreamSearchTargets {
        kind: "series".into(),
        video_id: "tt2026:1:2".into(),
        season: Some(1),
        episode: Some(2),
        stream_addons,
        server_sources: Vec::new(),
        plugin_groups: Vec::new(),
        usenet_source: None,
        debrid_configuration: "none".into(),
    };
    let order = targets.installed_order();
    assert_eq!(order, vec!["Alpha Custom".to_string(), "AAA Addon".to_string()]);
    let (_, groups) = SearchMerge::new(&targets);
    let group_names: Vec<String> = groups.iter().map(|group| group.addon_name.clone()).collect();
    assert_eq!(
        group_names, order,
        "the group names and installed order use the same display names"
    );
    assert_eq!(
        groups
            .iter()
            .map(|group| group.addon_id.clone())
            .collect::<Vec<_>>(),
        vec![
            targets.stream_addons[0].addon_id.clone(),
            targets.stream_addons[1].addon_id.clone(),
        ]
    );
}

/// Built-in Usenet among renamed addons: `BuiltInUsenetOrder.sourceOrder(addonNames =
/// streamAddons.map { it.addonName }, addonUrls = streamAddons.map { it.manifestUrl }, ...)` takes
/// the display names, so the installed order, the loading groups and auto-play's addon names agree
/// with Usenet at the place the user put it (`StreamsRepository.kt:246-252`).
#[test]
fn built_in_usenet_is_placed_among_renamed_addons_by_their_display_names() {
    use nuvio_engines::usenet::model::UsenetSourceConfiguration;
    use nuvio_engines::usenet::streams::{BUILT_IN_USENET_GROUP_ID, BUILT_IN_USENET_GROUP_NAME};
    let stream_addons = stream_addon_targets_from(
        vec![
            managed_addon("renamed", "ZZZ Addon", Some("Alpha Custom")),
            managed_addon("plain", "AAA Addon", None),
        ],
        "series",
        "tt2026:1:2",
    );
    let above = stream_addons[0].manifest_url.clone();
    let targets = StreamSearchTargets {
        kind: "series".into(),
        video_id: "tt2026:1:2".into(),
        season: Some(1),
        episode: Some(2),
        stream_addons,
        server_sources: Vec::new(),
        plugin_groups: Vec::new(),
        usenet_source: Some(crate::usenet::UsenetStreamTarget {
            config: UsenetSourceConfiguration {
                addons_above: Some(vec![above]),
                ..Default::default()
            },
            kind: "series".into(),
            video_id: "tt2026:1:2".into(),
            season: Some(1),
            episode: Some(2),
            content_id: None,
        }),
        debrid_configuration: "none".into(),
    };
    let order = targets.installed_order();
    assert_eq!(order, ["Alpha Custom", BUILT_IN_USENET_GROUP_NAME, "AAA Addon"]);
    assert!(
        !order.iter().any(|name| name == "ZZZ Addon"),
        "the manifest name of a renamed addon is not used"
    );
    let (_, groups) = SearchMerge::new(&targets);
    assert_eq!(
        groups
            .iter()
            .map(|group| (group.addon_name.as_str(), group.addon_id.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Alpha Custom", targets.stream_addons[0].addon_id.as_str()),
            (BUILT_IN_USENET_GROUP_NAME, BUILT_IN_USENET_GROUP_ID),
            ("AAA Addon", targets.stream_addons[1].addon_id.as_str()),
        ]
    );
}

fn targets(servers: Vec<crate::servers_streams::ServerSource>) -> StreamSearchTargets {
    StreamSearchTargets {
        kind: "series".into(),
        video_id: "tt2026:1:2".into(),
        season: Some(1),
        episode: Some(2),
        stream_addons: vec![
            addon_target("first", "First", "First"),
            addon_target("second", "Second", "Second"),
        ],
        server_sources: servers,
        plugin_groups: Vec::new(),
        usenet_source: None,
        debrid_configuration: "none".into(),
    }
}

#[test]
fn the_source_configuration_names_every_source_and_the_debrid_account() {
    let targets = targets(vec![server("server:box", "Box", false)]);
    let first = targets.stream_addons[0].addon_id.clone();
    let second = targets.stream_addons[1].addon_id.clone();
    assert_eq!(
        targets.source_configuration(),
        format!("addon:{first}|addon:{second}|server:server:box|debrid:none")
    );
    let mut other_account = targets;
    other_account.debrid_configuration = "torbox:1".into();
    assert!(other_account.source_configuration().ends_with("|debrid:torbox:1"));
}

/// STR-18: the fallback reads the shared search's groups in `orderAddonStreams` order: preferred
/// servers first, then addons in installed order, then the other servers; each group shows as
/// soon as it answers, without waiting for the others.
#[test]
fn groups_follow_order_addon_streams_and_include_media_servers() {
    let targets = targets(vec![
        server("server:other", "Other box", false),
        server("server:preferred", "Preferred box", true),
    ]);
    let (mut merge, mut groups) = SearchMerge::new(&targets);
    let ids = |groups: &[SearchGroup]| {
        groups
            .iter()
            .map(|group| group.addon_id.clone())
            .collect::<Vec<_>>()
    };
    let first = targets.stream_addons[0].addon_id.clone();
    let second = targets.stream_addons[1].addon_id.clone();
    assert_eq!(
        ids(&groups),
        vec![
            "server:preferred".to_string(),
            first.clone(),
            second.clone(),
            "server:other".to_string()
        ]
    );
    assert!(groups.iter().all(|group| group.loading));

    merge.apply(&mut groups, addon(&second, &["second-1080p"]));
    merge.apply(&mut groups, addon("server:other", &["box-2160p"]));
    let settings = nuvio_core::stream_auto_play::StreamAutoPlaySettings {
        mode: nuvio_core::stream_auto_play::StreamAutoPlayMode::FirstStream,
        ..Default::default()
    };
    let flat: Vec<StreamItem> = groups.iter().flat_map(|group| group.streams.clone()).collect();
    let pick = |flat: &[StreamItem], tried: &HashSet<String>| {
        nuvio_core::stream_auto_play::next_episode::next_source_fallback_candidate(
            flat,
            &settings,
            tried,
            None,
            None,
            &targets.installed_order(),
            false,
            None,
        )
        .and_then(|stream| stream.name)
    };
    // Picked while the first addon and the preferred server are still loading.
    assert_eq!(pick(&flat, &HashSet::new()).as_deref(), Some("second-1080p"));
    let tried: HashSet<String> = flat
        .iter()
        .take(1)
        .filter_map(nuvio_core::stream_auto_play::next_episode::player_source_identity_key)
        .collect();
    assert_eq!(
        pick(&flat, &tried).as_deref(),
        Some("box-2160p"),
        "then the media server"
    );

    merge.apply(&mut groups, addon("server:preferred", &["preferred-1080p"]));
    let flat: Vec<StreamItem> = groups.iter().flat_map(|group| group.streams.clone()).collect();
    assert_eq!(pick(&flat, &HashSet::new()).as_deref(), Some("preferred-1080p"));
    assert!(
        groups.iter().any(|group| group.loading),
        "the first addon is still loading"
    );
    settle_pending(&mut groups);
    assert!(groups.iter().all(|group| !group.loading));
}

fn scraper_fixture(id: &str) -> nuvio_core::plugins::PluginScraper {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "repositoryUrl": "repo",
        "name": id,
        "description": "",
        "version": "1",
        "filename": "fixture.js",
        "supportedTypes": ["series"],
        "enabled": true,
        "manifestEnabled": true,
        "code": "",
    }))
    .unwrap()
}

/// The plugin half of `fetchStreams`: scrapers merge into their group, sorted for grouped
/// display, and the group loads until every scraper finished.
#[test]
fn plugin_scrapers_merge_into_their_group() {
    let mut targets = targets(Vec::new());
    targets.plugin_groups = vec![crate::plugins::PluginRuntimeGroup {
        addon_id: "plugin-repo:repo".into(),
        addon_name: "Repo".into(),
        scrapers: vec![scraper_fixture("one"), scraper_fixture("two")],
    }];
    let (mut merge, mut groups) = SearchMerge::new(&targets);
    let scraper = |name: &str| StreamLoadCompletion::PluginScraper {
        addon_id: "plugin-repo:repo".into(),
        streams: vec![StreamItem {
            source_name: Some(name.into()),
            ..stream("plugin-repo:repo", name)
        }],
        error: None,
    };
    merge.apply(&mut groups, scraper("zeta"));
    let plugin = |groups: &[SearchGroup]| {
        groups
            .iter()
            .find(|group| group.addon_id == "plugin-repo:repo")
            .cloned()
            .unwrap()
    };
    assert!(plugin(&groups).loading);
    merge.apply(&mut groups, scraper("alpha"));
    let group = plugin(&groups);
    assert!(!group.loading);
    let names: Vec<_> = group
        .streams
        .iter()
        .filter_map(|stream| stream.name.clone())
        .collect();
    assert_eq!(names, ["alpha", "zeta"]);
}

/// `StreamSearchTargets` with built-in Usenet: it is one more source of the shared search, keyed by
/// its configuration, listed where it was placed among the addons and loading until its indexers
/// answered (`StreamSearchSessions.kt:51-65`, `StreamsRepository.kt:246-267`).
#[test]
fn built_in_usenet_joins_the_search_at_its_place_among_the_addons() {
    use nuvio_engines::usenet::model::UsenetSourceConfiguration;
    use nuvio_engines::usenet::streams::{BUILT_IN_USENET_GROUP_ID, BUILT_IN_USENET_GROUP_NAME};
    let mut targets = targets(Vec::new());
    let first_url = targets.stream_addons[0].manifest_url.clone();
    targets.usenet_source = Some(crate::usenet::UsenetStreamTarget {
        config: UsenetSourceConfiguration {
            addons_above: Some(vec![first_url]),
            ..Default::default()
        },
        kind: "series".into(),
        video_id: "tt2026:1:2".into(),
        season: Some(1),
        episode: Some(2),
        content_id: None,
    });
    assert!(!targets.is_empty());
    assert_eq!(
        targets.installed_order(),
        ["First", BUILT_IN_USENET_GROUP_NAME, "Second"]
    );
    let key = targets.usenet_source.as_ref().unwrap().configuration_key();
    assert!(
        targets
            .source_configuration()
            .contains(&format!("|usenet:{key}|"))
    );
    let (mut merge, mut groups) = SearchMerge::new(&targets);
    let usenet = groups
        .iter()
        .position(|group| group.addon_id == BUILT_IN_USENET_GROUP_ID)
        .unwrap();
    assert_eq!(usenet, 1);
    assert!(groups[usenet].loading);
    // A partial update keeps the group loading; the last one settles it.
    let update = |loading: bool| StreamLoadCompletion::Addon {
        addon_id: BUILT_IN_USENET_GROUP_ID.into(),
        streams: vec![stream(BUILT_IN_USENET_GROUP_ID, "release")],
        error: None,
        loading,
    };
    merge.apply(&mut groups, update(true));
    let group = groups
        .iter()
        .find(|group| group.addon_id == BUILT_IN_USENET_GROUP_ID)
        .unwrap();
    assert!(group.loading && group.streams.len() == 1);
    merge.apply(&mut groups, update(false));
    let group = groups
        .iter()
        .find(|group| group.addon_id == BUILT_IN_USENET_GROUP_ID)
        .unwrap();
    assert!(!group.loading);
    // Another Usenet setup is another search.
    let mut other = targets.usenet_source.clone().unwrap();
    other.config.max_results = 10;
    assert_ne!(other.configuration_key(), key);
}

fn cancel_test_api(root: &std::path::Path) -> crate::api::ApiState {
    let database = std::sync::Arc::new(nuvio_storage::Database::open(&root.join("nuvio.db")).unwrap());
    let http = nuvio_net::HttpClient::new(nuvio_net::NetConfig::default()).unwrap();
    let images = nuvio_net::ImageCache::new(http.clone(), root.join("images"), 1024).unwrap();
    crate::api::ApiState::new(database, http, images)
}

fn requests_in_flight(api: &crate::api::ApiState) -> usize {
    api.memory_stats()
        .into_iter()
        .find(|(name, _, _)| *name == "requests.in_flight")
        .map_or(0, |(_, count, _)| count)
}

/// R11-01: a `cancel_request` that lands while `streams_search` still builds its targets (the
/// profile state and the plugins lock) is not lost: no search starts (no badges handle, only
/// `Done`) and the token is released. Before the fix the token was registered after the targets,
/// so this cancel found nothing.
#[tokio::test]
async fn a_cancel_while_the_targets_are_built_stops_the_search() {
    const ID: &str = "streams:series:tt2026:search";
    let dir = tempfile::tempdir().unwrap();
    let api = cancel_test_api(dir.path());
    let started = crate::api::begin_stream_search(&api, Some(ID), async {
        api.cancel_request(ID);
        targets(Vec::new())
    })
    .await;
    assert!(started.is_none(), "a cancelled search must not start");
    assert_eq!(requests_in_flight(&api), 0);

    // Control: without a cancel the search starts and stays cancellable until it ends.
    let (token, started) = crate::api::begin_stream_search(&api, Some(ID), async { targets(Vec::new()) })
        .await
        .expect("the search starts");
    assert_eq!(started.stream_addons.len(), 2);
    assert!(!token.is_cancelled());
    api.cancel_request(ID);
    assert!(
        token.is_cancelled(),
        "closing the panel reaches the running search"
    );

    // Nothing to search: no search, and the token is released.
    let empty = crate::api::begin_stream_search(&api, Some(ID), async {
        let mut nothing = targets(Vec::new());
        nothing.stream_addons.clear();
        nothing
    })
    .await;
    assert!(empty.is_none());
    assert_eq!(requests_in_flight(&api), 0);
}

/// R11-01: a reload of the Streams panel cancels its search and starts a new one under the same
/// id while the old one still builds its targets. The old one must not release the new one's
/// token, or closing the panel afterwards would be lost again.
#[tokio::test]
async fn a_reload_while_the_targets_are_built_keeps_the_new_search_cancellable() {
    const ID: &str = "streams:series:tt2026:search";
    let dir = tempfile::tempdir().unwrap();
    let api = cancel_test_api(dir.path());
    let mut newer = None;
    let older = crate::api::begin_stream_search(&api, Some(ID), async {
        api.cancel_request(ID);
        newer = crate::api::begin_stream_search(&api, Some(ID), async { targets(Vec::new()) }).await;
        targets(Vec::new())
    })
    .await;
    assert!(older.is_none());
    let (token, _) = newer.expect("the reloaded search starts");
    assert_eq!(requests_in_flight(&api), 1);
    api.cancel_request(ID);
    assert!(
        token.is_cancelled(),
        "closing the panel reaches the reloaded search"
    );
}

/// TST-28: the log says why a held search was not reused, naming only the kinds of source that
/// changed: the setup holds the addons' manifest URLs, which never reach the log.
#[test]
fn a_miss_names_its_reason_without_the_addon_urls() {
    let before = "addon:addon:a:https://one.invalid/secret/manifest.json|plugin:repo:x,y|debrid:none";
    let after = "addon:addon:a:https://one.invalid/secret/manifest.json|addon:addon:b:https://two.invalid/k/manifest.json|plugin:repo:x,y|debrid:tb:42";
    let requested = key(PROFILE, 1, after);
    assert_eq!(miss_reason(&requested, &[], &[]), "no search held for it");
    assert_eq!(
        miss_reason(&requested, std::slice::from_ref(&requested), &[]),
        "the held search expired (15 min)"
    );
    let reason = miss_reason(&requested, &[], &[key(PROFILE, 1, before)]);
    assert_eq!(
        reason,
        "the held search used another source setup (addon, debrid changed)"
    );
    assert!(!reason.contains("://"));
    // Another episode's or another profile's search says nothing about this one.
    assert_eq!(
        miss_reason(&requested, &[key(PROFILE, 2, after)], &[key(2, 1, before)]),
        "no search held for it"
    );
    assert_eq!(
        changed_source_kinds("server:s1|debrid:none", "server:s2|debrid:none"),
        vec!["server"]
    );
    assert!(changed_source_kinds(after, after).is_empty());
}

// ---- TST-30: a large badge pack held every addon group back --------------------------------------

/// A badge pack like a large imported one: `count` different filters over resolution, HDR,
/// codec, audio, source and language tags, every fourth one a list of release-group style
/// tokens. Compiling it takes this regex engine about 1.4 ms a filter in a release build.
fn large_badge_pack(source: &str, count: usize) -> nuvio_core::badges::StreamBadgeRules {
    use nuvio_core::badges::{StreamBadgeFilter, StreamBadgeImport, StreamBadgeRules};
    const TAGS: [&str; 8] = [
        r"(?i)(?<![a-z0-9])(?:2160p|4k|uhd)(?![a-z0-9])",
        r"(?i)\b(?:dv|dovi|dolby[ ._-]?vision)\b",
        r"(?i)\b(?:x265|h[ ._]?265|hevc)\b",
        r"(?i)\batmos\b",
        r"(?i)\bremux\b",
        r"(?i)\bweb[ ._-]?(?:dl|rip)\b",
        r"(?i)\b(?:español|français|deutsch|italiano)\b",
        r"(?i)\b(?:multi|dual[ ._-]?audio)\b",
    ];
    let filters = (0..count)
        .map(|index| StreamBadgeFilter {
            id: format!("f{index}"),
            name: format!("TAG{index}"),
            pattern: if index % 4 == 3 {
                let tokens: Vec<String> = (0..24).map(|token| format!("GRP{index}X{token}")).collect();
                format!(r"(?i)(?<=[-.\[ ])(?:{})(?=[\].\s]|$)", tokens.join("|"))
            } else {
                format!("{}(?:{index})?", TAGS[index % TAGS.len()])
            },
            ..StreamBadgeFilter::default()
        })
        .collect();
    StreamBadgeRules {
        imports: vec![StreamBadgeImport {
            source_url: format!("https://badges.invalid/{source}.json"),
            filters,
            groups: Vec::new(),
            is_active: true,
        }],
    }
}

/// A test API whose profile has imported `rules`.
fn api_with_badges(
    root: &std::path::Path,
    rules: &nuvio_core::badges::StreamBadgeRules,
) -> crate::api::ApiState {
    let api = cancel_test_api(root);
    crate::api::save_stream_badge_rules(&api, rules).unwrap();
    assert_eq!(
        crate::api::load_stream_badge_settings(&api).rules,
        rules.normalized()
    );
    api
}

/// The Streams screen's presentation, its badge handle made as `deferred_badges_handle` makes it.
fn presentation(api: &crate::api::ApiState) -> crate::api::StreamPresentation {
    crate::api::StreamPresentation::start(api, |rules| {
        Arc::new(nuvio_core::badges::DeferredStreamBadges::new(
            rules.clone(),
            None,
            Arc::new(|_| {}),
        ))
    })
}

/// When the fake sources answered, by group id; plugins under `plugins`.
#[derive(Default)]
struct Answers {
    addons: Vec<(String, Instant)>,
    last_plugin: Option<Instant>,
}

/// The tester's setup (TST-30), shorter: four addons answering after 1.0, 1.1, 1.6 and 1.9 s
/// with 18, 56, 15 and 65 streams, and 100 plugin scrapers in four repositories answering
/// from 0.2 s to `plugins_until`, most with nothing and some with a few streams.
fn tester_like_search(
    plugins_until: Duration,
    answers: Arc<Mutex<Answers>>,
) -> impl FnOnce(Reporter) -> BoxFuture<'static, ()> {
    move |reporter| {
        let mut tasks: Vec<BoxFuture<'static, ()>> = Vec::new();
        for (index, (after_ms, count)) in [(1000u64, 18usize), (1100, 56), (1600, 15), (1900, 65)]
            .into_iter()
            .enumerate()
        {
            let (reporter, answers) = (reporter.clone(), Arc::clone(&answers));
            tasks.push(
                async move {
                    tokio::time::sleep(Duration::from_millis(after_ms)).await;
                    let addon_id = format!("addon:fixture.{index}:http://127.0.0.1:9/{index}/manifest.json");
                    let streams = (0..count)
                        .map(|n| {
                            stream(
                                &addon_id,
                                &format!("Fixture.Movie.2026.2160p.WEB-DL.REMUX.Atmos-GRP{n}"),
                            )
                        })
                        .collect();
                    answers
                        .lock()
                        .unwrap()
                        .addons
                        .push((addon_id.clone(), Instant::now()));
                    reporter.report(StreamLoadCompletion::Addon {
                        addon_id,
                        streams,
                        error: None,
                        loading: false,
                    });
                }
                .boxed(),
            );
        }
        let span = u64::try_from(plugins_until.as_millis()).unwrap() - 200;
        for index in 0..100u64 {
            let (reporter, answers) = (reporter.clone(), Arc::clone(&answers));
            tasks.push(
                async move {
                    tokio::time::sleep(Duration::from_millis(200 + span * index / 99)).await;
                    let addon_id = format!("plugin:http://127.0.0.1:9/repo{}/manifest.json", index % 4);
                    let count = if index % 7 == 3 { 1 + index % 5 } else { 0 };
                    let streams = (0..count)
                        .map(|n| {
                            stream(
                                &addon_id,
                                &format!("Fixture.Movie.2026.1080p.WEB-DL-P{index}S{n}"),
                            )
                        })
                        .collect();
                    answers.lock().unwrap().last_plugin = Some(Instant::now());
                    reporter.report(StreamLoadCompletion::PluginScraper {
                        addon_id,
                        streams,
                        error: None,
                    });
                }
                .boxed(),
            );
        }
        async move {
            futures::future::join_all(tasks).await;
        }
        .boxed()
    }
}

/// One addon group on its way to the screen.
#[derive(Debug, Clone)]
struct Sent {
    addon_id: String,
    streams: usize,
    at: Instant,
}

/// Runs the tester-like search through the Streams screen's `forward_stream_search` with a large
/// badge pack, and returns the search start, the addon groups as the screen got them, and when
/// the fake sources answered. Stops listening after 12 s, so the code before TST-30 (which took
/// about a minute here) fails quickly instead of hanging.
async fn run_tester_like_search(source: &str) -> (Instant, Vec<Sent>, Arc<Mutex<Answers>>) {
    let dir = tempfile::tempdir().unwrap();
    let api = api_with_badges(dir.path(), &large_badge_pack(source, 150));
    let presentation = presentation(&api);
    let answers = Arc::new(Mutex::new(Answers::default()));
    let started = Instant::now();
    let subscription = StreamSearchSessions::new().search(
        key(PROFILE, 30, source),
        false,
        tester_like_search(Duration::from_secs(4), Arc::clone(&answers)),
    );
    let mut sent = Vec::new();
    let token = tokio_util::sync::CancellationToken::new();
    crate::api::forward_stream_search(
        &api,
        subscription,
        &token,
        &presentation,
        "movie",
        "tmdb:30",
        started,
        |event| {
            if let crate::api::StreamSearchEvent::Addon {
                addon_id, streams, ..
            } = &event
            {
                sent.push(Sent {
                    addon_id: addon_id.clone(),
                    streams: streams.len(),
                    at: Instant::now(),
                });
            }
            started.elapsed() < Duration::from_secs(12)
        },
    )
    .await;
    (started, sent, answers)
}

/// TST-30: with about 100 plugin scrapers still running, an addon that answers after 1 s is on
/// the screen within about 1.2 s. Before the fix its 18 streams waited for 18 compilations of
/// the badge pack (17 s on the tester's PC).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fast_addon_reaches_the_screen_while_slow_plugins_run() {
    let (started, sent, answers) = run_tester_like_search("tst30-first").await;
    let first = sent.first().expect("an addon group reached the screen");
    let answered = answers
        .lock()
        .unwrap()
        .addons
        .iter()
        .find(|(addon_id, _)| *addon_id == first.addon_id)
        .map(|(_, at)| *at)
        .unwrap();
    assert_eq!(first.streams, 18);
    assert!(
        first.at.duration_since(started) <= Duration::from_millis(1200),
        "the 1 s addon reached the screen after {:?}",
        first.at.duration_since(started)
    );
    assert!(
        first.at.duration_since(answered) <= Duration::from_millis(200),
        "it waited {:?} after it answered",
        first.at.duration_since(answered)
    );
}

/// TST-30: every addon group reaches the screen before the plugin scrapers finish. Before the
/// fix the tester's other three groups (56, 15 and 65 streams) never did in the 42 s logged.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_addon_group_reaches_the_screen_before_the_plugins_finish() {
    let (_, sent, answers) = run_tester_like_search("tst30-all").await;
    let answers = answers.lock().unwrap();
    let plugins_done = answers.last_plugin.expect("the plugins answered");
    let mut counts: Vec<usize> = sent.iter().map(|group| group.streams).collect();
    counts.sort_unstable();
    assert_eq!(counts, vec![15, 18, 56, 65], "addon groups on screen: {sent:?}");
    for group in &sent {
        assert!(
            group.at < plugins_done,
            "{} reached the screen {:?} after the last plugin answered",
            group.addon_id,
            group.at.duration_since(plugins_done)
        );
    }
}

/// TST-30: the search starts at once when the panel asks, whatever the badge pack. Before the fix
/// the badge handle compiled the pack twice first (1.6-1.9 s on the tester's PC).
#[tokio::test]
async fn the_search_starts_without_waiting_for_the_badge_rules() {
    const ID: &str = "streams:movie:tmdb:30:search";
    let dir = tempfile::tempdir().unwrap();
    let api = api_with_badges(dir.path(), &large_badge_pack("tst30-start", 150));
    let launched = Arc::new(Mutex::new(None::<Instant>));
    let opened = Instant::now();
    let (_token, targets) = crate::api::begin_stream_search(&api, Some(ID), async { targets(Vec::new()) })
        .await
        .expect("the search goes ahead");
    let presentation = presentation(&api);
    let launch = Arc::clone(&launched);
    let _subscription = StreamSearchSessions::new().search(targets.key(PROFILE), false, move |_| {
        *launch.lock().unwrap() = Some(Instant::now());
        async {}.boxed()
    });
    let gap = launched
        .lock()
        .unwrap()
        .expect("the search started")
        .duration_since(opened);
    assert!(
        gap < Duration::from_millis(150),
        "the search started {gap:?} after the panel asked"
    );
    // The pack is still compiled for the badges, on its own thread.
    let compiled = nuvio_core::badges::compiled_rules(&large_badge_pack("tst30-start", 150).normalized());
    drop(presentation);
    assert_eq!(compiled.filters().len(), 150);
}

/// The timing log names how long a live result waited before the screen took it; results held
/// from before the listener joined have no wait.
#[tokio::test]
async fn a_listener_hears_how_long_each_live_result_waited() {
    let store = StreamSearchSessions::new();
    let (release, released) = tokio::sync::oneshot::channel::<()>();
    let mut first = store.search(key(PROFILE, 31, "wait"), false, move |reporter| {
        async move {
            reporter.report(addon("addon:held", &["1080p"]));
            let _ = released.await;
            reporter.report(addon("addon:live", &["2160p"]));
        }
        .boxed()
    });
    let (held, waited) = first.next_with_wait().await.unwrap();
    assert!(matches!(&*held, StreamLoadCompletion::Addon { addon_id, .. } if addon_id == "addon:held"));
    assert!(
        waited.is_some(),
        "the first listener was there when it was reported"
    );
    let mut joined = store.search(key(PROFILE, 31, "wait"), false, |_| async {}.boxed());
    release.send(()).unwrap();
    let (_, held_wait) = joined.next_with_wait().await.unwrap();
    assert_eq!(held_wait, None, "held from before this listener joined");
    let (live, live_wait) = joined.next_with_wait().await.unwrap();
    assert!(matches!(&*live, StreamLoadCompletion::Addon { addon_id, .. } if addon_id == "addon:live"));
    assert!(live_wait.is_some());
}

/// LOG-08: the webview's label is cut to a few characters, which would hide a URL's shape from the
/// log's own redaction, so it is redacted first.
#[test]
fn a_webview_label_holds_no_address_or_configuration() {
    assert_eq!(
        super::clean_label("streams series tt0903747:1:2"),
        "streams series tt0903747:1:2"
    );
    for label in [
        "streams movie https://addon.example/k3yLabelAAA/stream",
        "streams movie https%3A%2F%2Faddon.example%2Fk3yLabelAAA",
        "streams movie {\"apikey\":\"k3yLabelAAA\"}",
    ] {
        let cleaned = super::clean_label(label);
        assert!(!cleaned.contains("k3yLabelAAA"), "{cleaned}");
    }
}
