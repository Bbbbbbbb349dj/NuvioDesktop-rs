// What Continue Watching and Watch Party ask the Streams screen for (KEY-01, KEY-02 of
// docs/audits/2026-12-21-logs-keys-touch-drift.md): upstream's `StreamLaunch` names the video id.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import {
  continueWatchingStreamLaunch,
  partyStreamLaunch,
} from "../apps/desktop/ui/src/lib/streams/streamLaunch.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (path) => readFileSync(join(root, path), "utf8");

const item = (fields) => ({
  parentMetaId: "tmdb:100",
  parentMetaType: "series",
  videoId: "tmdb:100:1:2",
  title: "A show",
  logo: null,
  poster: null,
  background: null,
  seasonNumber: 1,
  episodeNumber: 2,
  episodeTitle: "Two",
  episodeThumbnail: null,
  pauseDescription: "About",
  released: null,
  resumePositionMs: 60_000,
  ...fields,
});

test("a numbered episode is searched with its own id", () => {
  const launch = continueWatchingStreamLaunch(item(), false, false);
  assert.equal(launch.meta.id, "tmdb:100");
  assert.equal(launch.episode.id, "tmdb:100:1:2");
  assert.deepEqual([launch.episode.season, launch.episode.episode], [1, 2]);
  assert.equal(launch.initialPositionMs, 60_000);
});

test("an anime episode without a season keeps its video id (KEY-01)", () => {
  const launch = continueWatchingStreamLaunch(
    item({ parentMetaId: "kitsu:7", videoId: "kitsu:7:5", seasonNumber: null, episodeNumber: 5 }),
    false,
    false,
  );
  assert.equal(launch.episode.id, "kitsu:7:5");
  assert.deepEqual([launch.episode.season, launch.episode.episode], [null, 5]);
});

test("a video with no numbers is searched with its id, a movie with its title's (KEY-01)", () => {
  const video = { parentMetaId: "channel:1", videoId: "channel:1:clip", seasonNumber: null, episodeNumber: null };
  assert.equal(continueWatchingStreamLaunch(item(video), false, true).episode.id, "channel:1:clip");
  const movie = { parentMetaId: "tmdb:9", videoId: "tmdb:9", seasonNumber: null, episodeNumber: null };
  assert.equal(continueWatchingStreamLaunch(item(movie), true, false).episode, null);
  assert.equal(continueWatchingStreamLaunch(item(movie), true, false).initialPositionMs, null);
});

const media = {
  type: "series",
  meta_id: "mal:3",
  meta_type: "series",
  video_id: "mal:3:4",
  season: null,
  episode: 4,
  title: "A show",
  episode_title: "Four",
  description: "About",
};

test("a party title always shows its sources and starts where the party is (KEY-02)", () => {
  const launch = partyStreamLaunch(media, 90_000);
  assert.equal(launch.manualSelection, true);
  assert.equal(launch.startFromBeginning, false);
  assert.equal(launch.initialPositionMs, 90_000);
  assert.equal(launch.episode.id, "mal:3:4");
  assert.equal(launch.title, "A show");
  assert.equal(launch.meta.description, null);
  // No position yet: from the beginning, not from the member's own progress.
  assert.equal(partyStreamLaunch(media, null).startFromBeginning, true);
  assert.equal(partyStreamLaunch({ ...media, season: null, episode: null, video_id: null }, null).episode, null);
});

test("each party launch mounts its own panel, over a closed player (KEY-02)", () => {
  const app = read("apps/desktop/ui/src/App.svelte");
  assert.match(app, /\{#key partyWatch\}/);
  assert.match(app, /\{\.\.\.partyStreamLaunch\(partyWatch\.media, partyWatch\.positionMs\)\}/);
  assert.doesNotMatch(app, /partyWatch = media/);
  const party = read("apps/desktop/src-tauri/src/party.rs");
  const watch = party.slice(party.indexOf("OverlayControl::Watch => {"));
  assert.ok(watch.indexOf(".close(&app, ") < watch.indexOf('"event": "partyWatch"'));
});
