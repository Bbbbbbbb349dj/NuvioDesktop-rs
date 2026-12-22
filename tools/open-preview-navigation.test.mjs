import test from "node:test";
import assert from "node:assert/strict";
import { isShowingDetailFor, resolveOpenMetaTarget } from "../apps/desktop/ui/src/lib/openPreviewNavigation.ts";

const ironMan = { type: "movie", id: "tt0371746", name: "Iron Man" };
const avengers = { type: "movie", id: "tt0848228", name: "The Avengers" };

test("opening the title already on screen does not push a duplicate detail route", () => {
  assert.equal(isShowingDetailFor(ironMan, ironMan), true);
});

test("one Back returns to the previous page after reopening the same title", () => {
  const stack = [avengers, ironMan];
  let route = ironMan;
  if (!isShowingDetailFor(route, ironMan)) { stack.push(ironMan); route = ironMan; }
  assert.deepEqual(stack, [avengers, ironMan]);
  stack.pop();
  assert.deepEqual(stack, [avengers]);
});

test("collection click on a page keyed by its tmdb id does not push after resolution", async () => {
  const tmdbIronMan = { type: "movie", id: "tmdb:1726", name: "Iron Man" };
  const result = await resolveOpenMetaTarget(tmdbIronMan, { ...tmdbIronMan }, async () => "tt0371746");
  assert.equal(result, null);
});

test("collection click that resolves to the current title does not push a duplicate route", async () => {
  const tmdbIronMan = { type: "movie", id: "tmdb:1726", name: "Iron Man" };
  let called = false;
  const result = await resolveOpenMetaTarget(ironMan, tmdbIronMan, async () => { called = true; return "tt0371746"; });
  assert.equal(result, null);
  assert.equal(called, true);
});

test("collection click on another tmdb title pushes the resolved route", async () => {
  const tmdbIronMan2 = { type: "movie", id: "tmdb:10138", name: "Iron Man 2" };
  const result = await resolveOpenMetaTarget(ironMan, tmdbIronMan2, async () => "tt1228705");
  assert.deepEqual(result, { ...tmdbIronMan2, id: "tt1228705" });
});

test("opening another title pushes its detail route", async () => {
  const ironMan2 = { type: "movie", id: "tt1228705", name: "Iron Man 2" };
  const result = await resolveOpenMetaTarget(ironMan, ironMan2, async () => null);
  assert.deepEqual(result, ironMan2);
});

test("collection target is never considered the current detail", () => {
  assert.equal(isShowingDetailFor(ironMan, { ...ironMan, hasCollectionTarget: true }), false);
});
