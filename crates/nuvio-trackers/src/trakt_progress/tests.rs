//! Ported from `TraktProgressPagingTest` and `TraktProgressRemovalTest`, plus the mappings.

use super::*;

fn decode_list(payload: &str) -> Result<Vec<String>, String> {
    Ok(payload
        .split(',')
        .filter(|item| !item.trim().is_empty())
        .map(str::to_owned)
        .collect())
}

fn response(status: u16, body: &str) -> TraktRawResponse {
    TraktRawResponse {
        status,
        body: body.into(),
        headers: HashMap::new(),
    }
}

#[allow(clippy::ptr_arg)] // The mapper takes the decoded item type, `String`.
fn history_entry(item: &String, fallback_index: usize) -> Option<WatchProgressEntry> {
    let (show, episode) = item.split_once(':').unwrap();
    let mut entry = WatchProgressEntry::new("series", show, "series", item, "Show");
    entry.season_number = Some(1);
    entry.episode_number = Some(episode.parse().unwrap());
    entry.last_position_ms = 100;
    entry.duration_ms = 1_000;
    entry.last_updated_epoch_ms = 1_000_000 - fallback_index as i64;
    Some(entry)
}

fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn reads_every_page_until_a_short_one() {
    let pages: HashMap<u32, &str> = [(1, "a,b"), (2, "c,d"), (3, "e")].into();
    let items = block_on(read_all_trakt_pages(
        2,
        |page, _| {
            let body = pages[&page].to_owned();
            async move { Ok(body) }
        },
        decode_list,
    ));
    assert_eq!(items.unwrap(), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_failed_page_drops_the_whole_list() {
    let items = block_on(read_all_trakt_pages(
        2,
        |page, _| async move {
            if page == 1 {
                Ok("a,b".to_owned())
            } else {
                Err("HTTP 503".to_owned())
            }
        },
        decode_list,
    ));
    assert!(items.is_none());
}

#[test]
fn an_undecodable_page_drops_the_whole_list() {
    let items = block_on(read_all_trakt_pages(
        2,
        |_, _| async { Ok("not json".to_owned()) },
        |payload: &str| {
            if payload == "not json" {
                Err("bad payload".to_owned())
            } else {
                decode_list(payload)
            }
        },
    ));
    assert!(items.is_none());
}

#[test]
fn keeps_the_newest_episode_per_show_from_the_history() {
    let history = block_on(collect_recent_trakt_episode_history(
        5,
        None,
        |_| async { response(200, "show-a:3,show-b:2,show-a:1") },
        decode_list,
        history_entry,
    ));
    let ids: Vec<String> = history.unwrap().into_iter().map(|entry| entry.video_id).collect();
    assert_eq!(ids, ["show-a:3", "show-b:2"]);
}

#[test]
fn an_error_status_on_a_later_history_page_drops_the_whole_history() {
    let full_page = (0..1000)
        .map(|index| format!("show-a:{}", 1000 - index))
        .collect::<Vec<_>>()
        .join(",");
    let history = block_on(collect_recent_trakt_episode_history(
        5,
        None,
        |page| {
            let body = full_page.clone();
            async move {
                if page == 1 {
                    response(200, &body)
                } else {
                    response(502, "")
                }
            }
        },
        decode_list,
        history_entry,
    ));
    assert!(history.is_none());
}

#[test]
fn an_error_status_or_undecodable_first_history_page_drops_the_history() {
    let failed = block_on(collect_recent_trakt_episode_history(
        5,
        None,
        |_| async { response(429, "") },
        decode_list,
        history_entry,
    ));
    let undecodable = block_on(collect_recent_trakt_episode_history(
        5,
        None,
        |_| async { response(200, "not json") },
        |body: &str| {
            if body == "not json" {
                Err("bad payload".to_owned())
            } else {
                decode_list(body)
            }
        },
        history_entry,
    ));
    assert!(failed.is_none());
    assert!(undecodable.is_none());
}

#[test]
fn an_empty_history_is_a_valid_result() {
    let history = block_on(collect_recent_trakt_episode_history(
        5,
        None,
        |_| async { response(200, "") },
        decode_list,
        history_entry,
    ));
    assert_eq!(history.unwrap(), Vec::new());
}

fn removal_entry(content_id: &str, season: i32, episode: i32) -> WatchProgressEntry {
    let mut entry = WatchProgressEntry::new(
        "series",
        content_id,
        "series",
        &format!("{content_id}:{season}:{episode}"),
        "Show",
    );
    entry.season_number = Some(season);
    entry.episode_number = Some(episode);
    entry.last_position_ms = 100;
    entry.duration_ms = 1_000;
    entry.last_updated_epoch_ms = 10;
    entry
}

#[test]
fn episode_removal_matches_only_the_exact_logical_episode() {
    let target = removal_entry("show", 2, 3);
    let other_episode = removal_entry("show", 2, 4);
    let other_parent = removal_entry("other-show", 2, 3);
    assert!(matches_trakt_removal_context(&target, "show", Some(2), Some(3)));
    assert!(!matches_trakt_removal_context(
        &other_episode,
        "show",
        Some(2),
        Some(3)
    ));
    assert!(!matches_trakt_removal_context(
        &other_parent,
        "show",
        Some(2),
        Some(3)
    ));
}

#[test]
fn incomplete_episode_context_never_widens_removal_to_the_whole_show() {
    let episode = removal_entry("show", 2, 3);
    assert!(!has_complete_trakt_episode_context(Some(2), None));
    assert!(!has_complete_trakt_episode_context(None, Some(3)));
    assert!(!matches_trakt_removal_context(&episode, "show", Some(2), None));
    assert!(!matches_trakt_removal_context(&episode, "show", None, Some(3)));
}

#[test]
fn show_removal_matches_only_entries_from_the_requested_parent() {
    assert!(matches_trakt_removal_context(
        &removal_entry("show", 1, 1),
        " show ",
        None,
        None
    ));
    assert!(!matches_trakt_removal_context(
        &removal_entry("other-show", 1, 1),
        "show",
        None,
        None
    ));
}

#[test]
fn playback_rows_map_with_percent_and_completion() {
    let item: TraktPlaybackItem = serde_json::from_str(
        r#"{"id":5,"progress":95.0,"paused_at":"2024-01-02T03:04:05.000Z",
            "show":{"title":"Show","ids":{"trakt":1,"imdb":"tt100"}},
            "episode":{"title":"Pilot","season":1,"number":2,"ids":{"trakt":9}}}"#,
    )
    .unwrap();
    let entry = map_playback_episode(&item, 0, 0).unwrap();
    assert_eq!(entry.video_id, "tt100:1:2");
    assert!(entry.is_completed);
    assert_eq!(entry.source, SOURCE_TRAKT_PLAYBACK);
    assert_eq!(entry.last_updated_epoch_ms, 1_704_164_645_000);
    let fraction: TraktPlaybackItem =
        serde_json::from_str(r#"{"progress":0.5,"movie":{"title":"Film","ids":{"tmdb":7}}}"#).unwrap();
    let movie = map_playback_movie(&fraction, 2, 10_000).unwrap();
    assert_eq!(movie.parent_meta_id, "tmdb:7");
    assert_eq!(movie.progress_percent, Some(50.0));
    assert_eq!(movie.last_updated_epoch_ms, 8_000);
}

#[test]
fn watched_show_seed_picks_the_furthest_or_latest_episode() {
    let item: TraktWatchedShowSnapshotItem = serde_json::from_str(
        r#"{"show":{"title":"Show","ids":{"imdb":"tt1"}},"seasons":[
            {"number":0,"episodes":[{"number":1,"last_watched_at":"2030-01-01T00:00:00.000Z"}]},
            {"number":1,"episodes":[
                {"number":5,"last_watched_at":"2020-01-01T00:00:00.000Z"},
                {"number":2,"last_watched_at":"2021-01-01T00:00:00.000Z"}]}]}"#,
    )
    .unwrap();
    assert_eq!(map_watched_show_seed(&item, true, 0).unwrap().video_id, "tt1:1:5");
    assert_eq!(
        map_watched_show_seed(&item, false, 0).unwrap().video_id,
        "tt1:1:2"
    );
}

#[test]
fn iso_dates_and_retry_delays_match_upstream() {
    assert_eq!(
        epoch_ms_to_trakt_iso(1_704_164_645_000),
        "2024-01-02T03:04:05.000Z"
    );
    assert_eq!(epoch_ms_to_trakt_iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
    assert_eq!(trakt_watched_retry_delay_ms(0, Some("3")), 3_000);
    assert_eq!(trakt_watched_retry_delay_ms(2, None), 4_000);
    assert_eq!(trakt_watched_retry_delay_ms(9, None), 32_000);
    assert!(is_transient_trakt_watched_status(503));
    assert!(!is_transient_trakt_watched_status(404));
}

#[test]
fn watched_show_caches_mark_shared_ids_as_ambiguous_and_remap_seeds() {
    let items: Vec<TraktWatchedShowSnapshotItem> = serde_json::from_str(
        r#"[{"show":{"title":"A","ids":{"imdb":"tt1","tmdb":10,"trakt":100,"slug":"a"}},
             "seasons":[{"number":1,"episodes":[{"number":1},{"number":2,"plays":0}]}]},
            {"show":{"title":"B","ids":{"imdb":"tt1","tmdb":20,"trakt":200}}}]"#,
    )
    .unwrap();
    let caches = WatchedShowCaches::from_items(&items);
    assert!(caches.siblings["tt1"].contains(AMBIGUOUS_ID_MARKER));
    assert_eq!(caches.episodes_by_id["tmdb:10"], [(1, 1)].into());
    assert!(!caches.episodes_by_id.contains_key("tt1"));
    assert_eq!(caches.trakt_path_id_by_id["tmdb:10"], "a");
    let mut seed = WatchProgressEntry::new("series", "tt1", "series", "tt1:1:1", "A");
    seed.season_number = Some(1);
    seed.episode_number = Some(1);
    // `tt1` is ambiguous and its sibling set is cleared to the marker, so it stays.
    assert_eq!(caches.fix_ambiguous_seeds(vec![seed])[0].parent_meta_id, "tt1");
}

#[test]
fn merges_keep_the_newest_row_and_the_richer_metadata() {
    let mut old = WatchProgressEntry::new("movie", "tt1", "movie", "tt1", "Film");
    old.last_position_ms = 10;
    old.duration_ms = 100;
    old.last_updated_epoch_ms = 1;
    let mut new = old.clone();
    new.last_updated_epoch_ms = 5;
    let merged = merge_newest_by_video_id([old.clone(), new.clone()]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].last_updated_epoch_ms, 5);
    let mut rich = new.clone();
    rich.poster = Some("p".into());
    let merged = merge_entries_prefer_rich_metadata(std::slice::from_ref(&new), &[rich]);
    assert_eq!(merged[0].poster.as_deref(), Some("p"));
    assert_eq!(canonical_lookup_key(" tmdb:5 "), "tmdb:5");
}

// Ported from `TraktTrackingProgressProviderTest`.

#[test]
fn continue_watching_cutoff_is_provider_policy() {
    let now = 100 * MILLIS_PER_DAY;
    assert_eq!(
        continue_watching_cutoff_epoch_ms(60, now),
        Some(40 * MILLIS_PER_DAY)
    );
    assert_eq!(
        continue_watching_cutoff_epoch_ms(TRAKT_CONTINUE_WATCHING_DAYS_CAP_ALL, now),
        None
    );
}

#[test]
fn optimistic_playback_next_up_seed_obeys_provider_threshold_and_freshness() {
    let now = 1_000_000;
    let mut recent = WatchProgressEntry::new("series", "show", "series", "show:1:4", "Show");
    recent.season_number = Some(1);
    recent.episode_number = Some(4);
    recent.last_position_ms = 940;
    recent.duration_ms = 1_000;
    recent.last_updated_epoch_ms = now - 1_000;
    recent.progress_percent = Some(95.0);
    recent.source = SOURCE_TRAKT_PLAYBACK.into();
    assert!(should_use_as_next_up_seed(&recent, now));
    let mut lower = recent.clone();
    lower.progress_percent = Some(94.0);
    assert!(!should_use_as_next_up_seed(&lower, now));
    let mut stale = recent.clone();
    stale.last_updated_epoch_ms = now - 4 * 60 * 1_000;
    assert!(!should_use_as_next_up_seed(&stale, now));
}
