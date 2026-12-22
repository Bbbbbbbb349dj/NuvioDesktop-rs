import test from "node:test";
import assert from "node:assert/strict";
import {
  DisintegrationRequestController,
} from "../apps/desktop/ui/src/lib/disintegrationRequest.ts";
import {
  ScopedDisintegrationTracker,
} from "../apps/desktop/ui/src/lib/scopedDisintegrationTracker.ts";

function tracker() {
  return new ScopedDisintegrationTracker((item) => item);
}

test("request controller arms, cancels and notifies listeners", () => {
  const controller = new DisintegrationRequestController();
  const seen = [];
  const unsubscribe = controller.subscribe((request) => seen.push(request));
  const first = controller.arm("first");
  assert.equal(first.id, 1);
  assert.equal(first.isActive, true);
  controller.cancel(first);
  assert.equal(controller.current.id, 1);
  assert.equal(controller.current.isActive, false);
  const second = controller.arm("second");
  assert.equal(second.id, 2);
  controller.cancel(first);
  assert.equal(controller.current.id, 2);
  assert.equal(controller.current.isActive, true);
  unsubscribe();
  controller.arm("third");
  assert.equal(seen.length, 4);
});

test("armed removal retains item for disintegration", () => {
  const t = tracker();
  t.sync("trakt", ["first", "second"]);
  const entries = t.sync("trakt", ["second"], { id: 1, key: "first", isActive: true });
  assert.deepEqual(entries.map((entry) => entry.item), ["first", "second"]);
  assert.equal(entries[0].exiting, true);
  assert.equal(entries[1].exiting, false);
});

test("unarmed removal drops item without disintegration", () => {
  const t = tracker();
  t.sync("trakt", ["first", "second"]);
  const entries = t.sync("trakt", ["second"]);
  assert.deepEqual(entries.map((entry) => entry.item), ["second"]);
  assert.ok(entries.every((entry) => !entry.exiting));
});

test("request first seen with initial snapshot does not arm future removal", () => {
  const t = tracker();
  const request = { id: 1, key: "first", isActive: true };
  t.sync("trakt", ["first"], request);
  assert.deepEqual(t.sync("trakt", [], request), []);
});

test("armed request survives unchanged snapshots until removal", () => {
  const t = tracker();
  t.sync("trakt", ["first", "second"]);
  const request = { id: 1, key: "first", isActive: true };
  t.sync("trakt", ["first", "second"], request);
  const entries = t.sync("trakt", ["second"], request);
  assert.equal(entries.find((entry) => entry.item === "first").exiting, true);
});

test("cancelled request drops removed item without disintegration", () => {
  const t = tracker();
  t.sync("trakt", ["first", "second"]);
  const request = { id: 1, key: "first", isActive: true };
  t.sync("trakt", ["first", "second"], request);
  const entries = t.sync("trakt", ["second"], { ...request, isActive: false });
  assert.deepEqual(entries.map((entry) => entry.item), ["second"]);
  assert.ok(entries.every((entry) => !entry.exiting));
});

test("source replacement drops armed items without disintegration", () => {
  const t = tracker();
  t.sync("trakt", ["trakt-one", "trakt-two"]);
  t.sync("trakt", ["trakt-one", "trakt-two"], { id: 1, key: "trakt-one", isActive: true });
  const entries = t.sync("simkl", ["simkl-one"]);
  assert.deepEqual(entries.map((entry) => entry.item), ["simkl-one"]);
  assert.ok(entries.every((entry) => !entry.exiting));
  assert.deepEqual(t.sync("nuvio-sync", []), []);
});

test("reset starts the next snapshot without removals", () => {
  const t = tracker();
  t.sync("trakt", ["first"]);
  t.reset();
  const entries = t.sync("trakt", ["second"]);
  assert.deepEqual(entries.map((entry) => entry.item), ["second"]);
  assert.ok(entries.every((entry) => !entry.exiting));
});

test("reset keeps the last request so the same request is not armed again", () => {
  const t = tracker();
  const request = { id: 1, key: "first", isActive: true };
  t.sync("trakt", ["first"]);
  t.sync("trakt", ["first"], request);
  t.reset();
  t.sync("trakt", ["first"]);
  t.sync("trakt", ["first"], request);
  const entries = t.sync("trakt", []);
  assert.deepEqual(entries, []);
});

test("onDisintegrated removes exiting entry and bumps version", () => {
  const t = tracker();
  t.sync("trakt", ["first", "second"]);
  const request = { id: 1, key: "first", isActive: true };
  t.sync("trakt", ["first", "second"], request);
  const entries = t.sync("trakt", ["second"], request);
  assert.equal(t.version, 0);
  t.onDisintegrated(entries[0].key);
  assert.equal(t.version, 1);
  assert.deepEqual(t.sync("trakt", ["second"], request).map((entry) => entry.item), ["second"]);
});
