import test from "node:test";
import assert from "node:assert/strict";
import { createSelectionGuard } from "../apps/desktop/ui/src/lib/streamSelection.ts";

function deferred() {
  let resolve;
  const promise = new Promise((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

async function simulatedPlay(guard, pending) {
  const token = guard.begin();
  await pending.promise;
  return guard.isCurrent(token);
}

test("stale source opens nothing after Esc", async () => {
  const guard = createSelectionGuard();
  const pending = deferred();
  const outcome = simulatedPlay(guard, pending);
  guard.invalidate(); // Esc closes the panel
  pending.resolve();
  assert.equal(await outcome, false);
});

test("stale source opens nothing after Back", async () => {
  const guard = createSelectionGuard();
  const pending = deferred();
  const outcome = simulatedPlay(guard, pending);
  guard.invalidate(); // Back closes the panel
  pending.resolve();
  assert.equal(await outcome, false);
});

test("choosing B supersedes pending A", async () => {
  const guard = createSelectionGuard();
  const a = deferred();
  const b = deferred();
  const outcomeA = simulatedPlay(guard, a);
  const outcomeB = simulatedPlay(guard, b);
  a.resolve();
  b.resolve();
  assert.equal(await outcomeA, false);
  assert.equal(await outcomeB, true);
});

test("control selection still opens when nothing supersedes it", async () => {
  const guard = createSelectionGuard();
  const pending = deferred();
  const outcome = simulatedPlay(guard, pending);
  pending.resolve();
  assert.equal(await outcome, true);
});
