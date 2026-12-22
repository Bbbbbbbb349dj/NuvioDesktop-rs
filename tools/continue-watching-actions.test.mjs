import test from "node:test";
import assert from "node:assert/strict";
import { continueWatchingActionIds } from "../apps/desktop/ui/src/lib/home/continueWatchingActions.ts";

const all = { streamAutoPlayEnabled: true, canStream: true, canPlay: true, canMarkWatched: true };

test("in-progress item offers every action in the upstream order", () => {
  assert.deepEqual(continueWatchingActionIds({ parentMetaType: "series", isNextUp: false }, all), [
    "details",
    "playManually",
    "startFromBeginning",
    "markWatched",
    "remove",
  ]);
});

test("play manually needs stream auto-play and a stream source", () => {
  const item = { parentMetaType: "movie", isNextUp: false };
  assert.ok(!continueWatchingActionIds(item, { ...all, streamAutoPlayEnabled: false }).includes("playManually"));
  assert.ok(!continueWatchingActionIds(item, { ...all, canStream: false }).includes("playManually"));
});

test("start from beginning needs a playable source and an in-progress item", () => {
  assert.ok(
    !continueWatchingActionIds({ parentMetaType: "movie", isNextUp: false }, { ...all, canPlay: false }).includes(
      "startFromBeginning",
    ),
  );
  assert.ok(
    !continueWatchingActionIds({ parentMetaType: "series", isNextUp: true }, all).includes("startFromBeginning"),
  );
});

test("cloud files have no details or manual pick but always restart", () => {
  assert.deepEqual(
    continueWatchingActionIds(
      { parentMetaType: "Cloud", isNextUp: false },
      { streamAutoPlayEnabled: true, canStream: true, canPlay: false, canMarkWatched: false },
    ),
    ["startFromBeginning", "remove"],
  );
});
