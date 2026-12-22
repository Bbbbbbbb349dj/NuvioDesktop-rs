//! The resume prompt on launch (`ResumePromptRepository`, `ResumePromptStorage`).
//!
//! Opening the player with a video stores that it is playing; leaving it from the UI clears
//! the mark. A mark left behind (the app closed while playing) offers that title once on the
//! next launch when `showResumePromptOnLaunch` is on.

use crate::api::ApiState;
use nuvio_trackers::ContinueWatchingItem;
use nuvio_trackers::progress::progress_for_video;

/// `nuvio_resume_prompt` keys; not profile scoped, as upstream.
const WAS_IN_PLAYER: &str = "resume_prompt.was_in_player";
const LAST_VIDEO_ID: &str = "resume_prompt.last_player_video_id";

fn store(api: &ApiState, key: &str, value: Option<&str>) {
    let database = api.database();
    let result = match value {
        Some(value) => database.set_setting(key, value),
        None => database.remove_setting(key),
    };
    if let Err(error) = result {
        log::warn!("resume prompt mark not stored: {error}");
    }
}

/// `markPlayerEntered`.
pub fn mark_player_entered(api: &ApiState, video_id: &str) {
    store(api, WAS_IN_PLAYER, Some("true"));
    store(
        api,
        LAST_VIDEO_ID,
        Some(video_id).filter(|id| !id.trim().is_empty()),
    );
}

/// `markPlayerExitedNormally`.
pub fn mark_player_exited_normally(api: &ApiState) {
    store(api, WAS_IN_PLAYER, Some("false"));
    store(api, LAST_VIDEO_ID, None);
}

/// `consumeResumePrompt` (`ResumePromptRepository.kt:24-66`) for the active profile: the row of
/// the active progress source when it can still be resumed, otherwise the next released (or
/// shuffled) episode of a finished one, built from that row. Off without consuming when the
/// preference is off (the launch effect does not run then).
#[tauri::command]
pub async fn resume_prompt_consume(
    app: tauri::AppHandle,
    api: crate::auth::ActiveApi,
) -> Option<ContinueWatchingItem> {
    let api = api.shared();
    let profile = api.profile();
    if !crate::watch_progress::load_preferences(&api, profile).show_resume_prompt_on_launch {
        return None;
    }
    let database = api.database();
    if database.get_setting(WAS_IN_PLAYER).ok().flatten().as_deref() != Some("true") {
        return None;
    }
    let video_id = database.get_setting(LAST_VIDEO_ID).ok().flatten();
    mark_player_exited_normally(&api);
    let video_id = video_id.filter(|id| !id.trim().is_empty())?;
    let entries = crate::watch_progress::current_entries(&app, &api);
    let entry = progress_for_video(&entries, &video_id, None, None, None)?;
    if entry.is_resumable() {
        return Some(entry.to_continue_watching_item());
    }
    if !entry.is_episode() {
        return None;
    }
    let meta = crate::api::fetch_meta(&api, &entry.parent_meta_type, &entry.parent_meta_id)
        .await
        .ok()?;
    let shuffle_settings = crate::shuffle::load_profile(&api).settings(&meta.id, &meta.kind);
    if shuffle_settings.enabled {
        let watched_state = crate::watched::load(&api, profile);
        let watched = nuvio_trackers::shuffle::watched_shuffle_episodes(&meta.videos, |video| {
            watched_state.is_watched(&meta.id, &meta.kind, video.season, video.episode)
        });
        let progress = nuvio_trackers::shuffle::shuffle_episode_progress(&meta.id, &entries);
        let current = (entry.season_number?, entry.episode_number?);
        let next = crate::shuffle::with_shuffle(|shuffle| {
            shuffle.select(
                profile,
                &meta.id,
                &meta.videos,
                shuffle_settings.include_watched,
                &watched,
                &progress,
                nuvio_trackers::shuffle::ShuffleSurface::Playback,
                Some(current),
                0,
                None,
            )
        })?;
        let mut item = entry.to_up_next_continue_watching_item(&next);
        item.shuffle_playback = true;
        item.is_release_alert = false;
        item.is_new_season_release = false;
        return Some(item);
    }
    let next = nuvio_trackers::primary_action::next_released_episode(
        &meta,
        entry.season_number?,
        entry.episode_number?,
        &nuvio_core::release_date::today_iso_date(),
        nuvio_core::release_date::now_epoch_ms(),
    )?;
    Some(entry.to_up_next_continue_watching_item(next))
}
