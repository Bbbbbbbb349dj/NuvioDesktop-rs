import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  streamBadgeMatchKey,
  mergeStreamBadgeMatches,
  streamBadgeEventMatches,
} from "../apps/desktop/ui/src/lib/streamBadges.ts";

const stream = (name, url = "https://example.test/a.mp4", badges = []) => ({
  name,
  url,
  addonId: "a",
  addonName: "Direct",
  behaviorHints: { filename: null },
  badges,
});

test("match key ignores url and merge adds badges by key without touching others", () => {
  const matched = stream("Matched", "https://example.test/a.mp4", [{ name: "EXISTING", imageURL: "x" }]);
  const other = stream("Other", "https://example.test/b.mp4");
  const group = { addonId: "a", streams: [matched, other] };
  const untouched = { addonId: "b", streams: [stream("Other")] };
  const key = streamBadgeMatchKey(matched);
  assert.equal(streamBadgeMatchKey({ ...matched, url: "https://example.test/c.mp4" }), key);
  const merged = mergeStreamBadgeMatches([group, untouched], "a", { [key]: [{ name: "EXISTING", imageURL: "x" }, { name: "WEB", imageURL: "web" }], unknown: [{ name: "NOPE", imageURL: "n" }] });
  assert.deepEqual(merged[0].streams[0].badges.map((b) => b.name), ["EXISTING", "WEB"]);
  assert.equal(merged[0].streams[1], other);
  assert.equal(merged[1], untouched);
  const groups = [group, untouched];
  assert.equal(mergeStreamBadgeMatches(groups, "a", { unknown: [{ name: "NOPE" }] }), groups);
});

// An episode is searched with its video id (STR-11), and the backend sends the matched badges under
// that id; the Streams panel compared them with the series id and dropped every one for episodes.
test("badge events are taken for the id the search was sent with, also for an episode", () => {
  const episodeSearch = { kind: "series", id: "tt0000001:1:1", season: 1, episode: 1 };
  const event = (id, season = 1, episode = 1) => ({ kind: "series", id, season, episode, matched: {} });
  assert.equal(streamBadgeEventMatches(event("tt0000001:1:1"), episodeSearch), true);
  assert.equal(streamBadgeEventMatches(event("tt0000001"), episodeSearch), false, "the series id is not the search");
  assert.equal(streamBadgeEventMatches(event("tt0000001:1:2", 1, 2), episodeSearch), false, "another episode");
  assert.equal(streamBadgeEventMatches(event("tt0000001:1:1"), null), false, "no search yet");
  const movieSearch = { kind: "movie", id: "tt0000002", season: null, episode: null };
  assert.equal(
    streamBadgeEventMatches({ kind: "movie", id: "tt0000002", season: null, episode: null }, movieSearch),
    true,
  );

  const panel = readFileSync(new URL("../apps/desktop/ui/src/views/StreamsPanel.svelte", import.meta.url), "utf8");
  assert.match(panel, /const id = targetId;\n\s*badgeSearch = \{ kind, id, season: episode\?\.season \?\? null, episode: episode\?\.episode \?\? null \};/);
  assert.match(panel, /if \(!streamBadgeEventMatches\(payload, badgeSearch\)\) return;/);
  assert.match(panel, /streamsBadgesCancel\(badgeSearch\.kind, badgeSearch\.id, badgeSearch\.season, badgeSearch\.episode\)/);
  assert.doesNotMatch(panel, /payload\.id !== meta\.id/);
});
