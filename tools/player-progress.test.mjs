// Player progress parity (audit 2026-12-18, PRG-xx): static guards on the Rust player host where
// the behaviour depends on a running player. Upstream reference: NuvioDesktop 9419c682c.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const rust = (path) =>
  readFileSync(new URL(`../apps/desktop/src-tauri/src/${path}`, import.meta.url), "utf8");

// PRG-01 / PRG-07: `playbackSession` keeps the player's profile, title and artwork for every
// episode it switches to (PlayerScreenRuntimePlaybackActions.kt:80-106,
// PlayerScreenRuntimeSourceActions.kt:541-557, 688-713). Next-episode auto-play must build the next
// session from the current one, never from `WatchProgressPlaybackSession::default()` (profile 0, no
// artwork).
test("prg01_auto_play_continues_the_current_session", () => {
  const autoPlay = rust("player_host/next_episode_auto_play.rs");
  assert.match(autoPlay, /super::progress_session\(&app\.state::<PlayerHost>\(\), target\.session\)/);
  assert.match(autoPlay, /\.\.current\.for_episode\(&target\.info\.video_id, &target\.video\)/);
  assert.match(autoPlay, /downloaded_episode_progress\(\s*&current,/);
  assert.doesNotMatch(
    autoPlay,
    /WatchProgressPlaybackSession \{[^}]*\.\.Default::default\(\)/s,
    "an auto-play session built from defaults has profile 0 and no artwork",
  );
});

// PRG-02 / STR-07: an episode the player switches to (Episodes panel, next-episode auto-play, a
// downloaded episode) starts at its saved, unfinished row (`serverResumeMs ?: resolveEpisodeResume`,
// PlayerScreenRuntimeSourceActions.kt:314, 485, 520-530, 679-686), never at 0.
test("prg02_episode_switches_resume_the_saved_row", () => {
  const sources = rust("player_host/sources.rs");
  assert.match(sources, /resolve_episode_resume\(saved\.as_ref\(\)\)/);
  assert.match(sources, /replacement\.start_progress_fraction = episode_resume\.progress_fraction;/);
  assert.doesNotMatch(sources, /let position_ms = if is_episode_switch \{\s*server_resume_ms\.unwrap_or\(0\)/);
  const autoPlay = rust("player_host/next_episode_auto_play.rs");
  assert.match(autoPlay, /start_position_ms: episode_resume\.position_ms\.unwrap_or\(0\),\s*start_progress_fraction: episode_resume\.progress_fraction,/);
  assert.match(autoPlay, /start_position_ms: resume\.position_ms\.unwrap_or\(0\),\s*start_progress_fraction: resume\.progress_fraction,/);
  assert.doesNotMatch(autoPlay, /start_position_ms: 0,\s*start_progress_fraction: None,/);
  const episodes = rust("player_host/episodes.rs");
  assert.match(episodes, /nuvio_trackers::progress::resolve_episode_resume\(entry\.as_ref\(\)\)/);
});

// PRG-04: refreshing an expired link goes through `playReplacementSource`, which keeps the pending
// position and percentage until the first load completed (PlayerScreenRuntimeSourceFallback.kt:33-36,
// PlayerScreenRuntimeEffects.kt:1116). The port must not drop the resume percentage before that.
test("prg04_expired_link_refresh_keeps_the_pending_fraction", () => {
  const fallback = rust("player_host/source_fallback.rs");
  const start = fallback.indexOf("async fn refresh_expired_link(");
  const end = fallback.indexOf("\nasync fn ", start + 1);
  const refresh = fallback.slice(start, end < 0 ? undefined : end);
  assert.match(refresh, /let load_completed = host\.initial_load_completed\(session\);/);
  assert.match(refresh, /if load_completed \{\s*replacement\.start_progress_fraction = None;\s*\}/);
  assert.doesNotMatch(refresh, /\n    replacement\.start_progress_fraction = None;/);
});

// PRG-03: upstream desktop opens mpv at `start=<percent>%` for a resume by percentage and marks the
// initial seek as handled (NativePlayerController.kt:409, windows/player_bridge.cpp:1929-1938,
// PlayerEngine.desktop.kt:277-279). The port passes the fraction at load, torrents included, and does
// not seek afterwards.
test("prg03_fraction_resume_loads_at_the_percentage", () => {
  const host = rust("player_host.rs");
  assert.match(host, /initial_progress_fraction: load_fraction,/);
  assert.match(host, /self\.start_torrent\(\s*app,\s*session,\s*torrent,\s*request\.start_position_ms\.max\(0\),\s*load_fraction,\s*\);/);
  assert.match(host, /player\.load_source\(&url, start_position_ms, start_fraction\);/);
  assert.match(host, /if target > 0 && !self\.initial_fraction_at_load\.load\(Ordering::SeqCst\) \{\s*player\.seek_to\(target\);/);
});

/** The text of `pub fn record_playback(` up to the next top-level function. */
function recordPlayback() {
  const source = rust("watch_progress.rs");
  const start = source.indexOf("pub fn record_playback(");
  assert.ok(start >= 0, "record_playback not found");
  const end = source.indexOf("\n/// `pushScrobbleToServer`", start);
  return source.slice(start, end < 0 ? undefined : end);
}

// PRG-06: upstream cascades a completed playback row into the watched history only when the progress
// provider does not own completed history (`shouldCascadeCompletedProgressToWatchedHistory`,
// WatchProgressRules.kt:172-175; Trakt and MDBList own it).
test("prg06_completion_cascade_skips_owning_providers", () => {
  const record = recordPlayback();
  assert.match(record, /let cascade_to_watched = !source\.owns_completed_history_projection\(\);/);
  const calls = record.match(/crate::watched::on_progress_entry_updated\(/g) ?? [];
  const gated = record.match(/if cascade_to_watched \{\s*crate::watched::on_progress_entry_updated\(/g) ?? [];
  assert.equal(calls.length, 2);
  assert.equal(gated.length, calls.length, "every watched cascade is gated on the provider");
});

// PRG-08: for a profile that is no longer the active one, upstream only resolves the identity,
// de-duplicates, stores and pushes (`WatchProgressRepository.kt:1375-1398`): no Next Up dismissal
// clearing, publish, enrichment or watched cascade. (No provider keeps an optimistic row since the
// Trakt snapshot engine, upstream PR #2961.)
test("prg08_other_profile_save_only_stores_and_pushes", () => {
  const record = recordPlayback();
  assert.match(record, /let other_profile = profile != api\.profile\(\);/);
  assert.match(record, /state\.apply_playback\(entry, sync_remote && !provider_source && !other_profile\)/);
  const early = record.indexOf("if other_profile {");
  assert.ok(early > 0, "no early return for another profile");
  for (const effect of ["clear_dismissed(", "notify(app, profile)", "spawn_metadata_resolution(", "on_progress_entry_updated("]) {
    assert.ok(record.indexOf(effect) > early, `${effect} runs before the other-profile return`);
  }
  assert.match(record.slice(early), /^if other_profile \{\s*if sync_remote && let PlaybackUpsert::Stored\(stored\) = outcome \{\s*push\(/);
});
