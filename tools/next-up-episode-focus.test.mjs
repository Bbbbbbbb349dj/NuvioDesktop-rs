import test from "node:test";
import assert from "node:assert/strict";
import { episodeFocusFromContinueWatching, resolveFocusedEpisode, normalizeFocusSeason, EpisodeFocusScrollKeeper, DETAIL_EPISODE_FOCUS_HEADER_INSET_PX } from "../apps/desktop/ui/src/lib/details/episodeFocus.ts";

test("Next Up continue watching items carry a detail episode focus; others do not", () => {
  assert.deepEqual(episodeFocusFromContinueWatching({ isNextUp: true, videoId: "tt1:2:5", seasonNumber: 2, episodeNumber: 5 }), { videoId: "tt1:2:5", seasonNumber: 2, episodeNumber: 5 });
  assert.equal(episodeFocusFromContinueWatching({ isNextUp: false, videoId: "tt1:2:5", seasonNumber: 2, episodeNumber: 5 }), null);
});

test("resolveFocusedEpisode matches by videoId first, then season/episode", () => {
  const videos = [
    { id: "tt1:1:1", season: 1, episode: 1, title: "S1E1" },
    { id: "tt1:2:5", season: 2, episode: 5, title: "The Tapped Episode" },
    { id: "special:0:1", season: null, episode: 1, title: "Special" },
  ];
  assert.equal(resolveFocusedEpisode(videos, { videoId: "tt1:2:5", seasonNumber: 2, episodeNumber: 5 })?.title, "The Tapped Episode");
  assert.equal(resolveFocusedEpisode(videos, { videoId: "missing", seasonNumber: 2, episodeNumber: 5 })?.title, "The Tapped Episode");
  assert.equal(resolveFocusedEpisode(videos, { videoId: "", seasonNumber: null, episodeNumber: 1 })?.title, "Special");
  assert.equal(resolveFocusedEpisode(videos, { videoId: "", seasonNumber: 3, episodeNumber: 5 }), null);
  assert.equal(resolveFocusedEpisode(videos, null), null);
  assert.equal(normalizeFocusSeason(null), 0);
  assert.equal(normalizeFocusSeason(2), 2);
});


test("late metadata above does not displace the focused episode until the user scrolls", () => {
  const keeper = new EpisodeFocusScrollKeeper();
  assert.equal(keeper.targetScrollY(800), 800 - DETAIL_EPISODE_FOCUS_HEADER_INSET_PX);
  assert.equal(keeper.didFocus, true);
  // Cast metadata loads above, increasing the section top by 200px: keep the episode in view.
  assert.equal(keeper.repositionIfNeeded(800 - 56, 1000, false), 1000 - 56);
  // Programmatic scroll progress is not a user scroll; stop only on user input.
  assert.equal(keeper.repositionIfNeeded(1000 - 56, 1000, true), null);
  const user = new EpisodeFocusScrollKeeper();
  user.markUserScroll();
  assert.equal(user.targetScrollY(900), null);
  assert.equal(user.repositionIfNeeded(500, 900, false), null);
});
