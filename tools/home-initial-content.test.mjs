import test from "node:test";
import assert from "node:assert/strict";
import {
  showNoSources,
  initialContentReady,
  initialContentReleased,
  showLaunchScreen,
  createContentGenerationDeadline,
  INITIAL_HOME_TIMEOUT_MS,
  shouldShowInitialHomeLoading,
} from "../apps/desktop/ui/src/lib/home/homeInitialContent.ts";

// TST-16: after the first sign-in the pulled addons wait for their manifests. Like
// `shouldShowInitialHomeLoading` (`HomeModels.kt:61-65`), Home shows its skeleton until a manifest
// is in, not "no sources", and the launch gate does not release on that empty state.
test("home keeps loading while an addon manifest is still being fetched", () => {
  assert.equal(shouldShowInitialHomeLoading(false, true, false), true);
  assert.equal(shouldShowInitialHomeLoading(false, false, true), true);
  assert.equal(shouldShowInitialHomeLoading(false, false, false), false);
  assert.equal(shouldShowInitialHomeLoading(true, true, true), false);
  const noSources = showNoSources(false, false, false);
  assert.equal(initialContentReady(false, noSources, shouldShowInitialHomeLoading(false, true, false)), false);
  assert.equal(initialContentReady(false, noSources, shouldShowInitialHomeLoading(false, false, false)), true);
});

test("initial content gate releases on rows or on settled no-sources", () => {
  assert.equal(showNoSources(false, false, false), true);
  assert.equal(showNoSources(true, false, false), false);
  assert.equal(showNoSources(false, true, false), false);
  assert.equal(showNoSources(false, false, true), false);
  assert.equal(initialContentReady(true, false, true), true);
  assert.equal(initialContentReady(false, true, true), false);
  assert.equal(initialContentReady(false, true, false), true);
  assert.equal(initialContentReady(false, false, false), false);
});

test("splash releases after 5 s per generation even without rows", () => {
  assert.equal(INITIAL_HOME_TIMEOUT_MS, 5000);
  assert.equal(initialContentReleased(false, false, true, false), false);
  assert.equal(initialContentReleased(false, true, true, false), false);
  assert.equal(initialContentReleased(false, false, false, true), true);
  assert.equal(initialContentReleased(true, false, true, false), true);
  assert.equal(initialContentReleased(false, true, false, false), true);
  // Overlay is not rendered once released, so it cannot intercept pointer events.
  assert.equal(showLaunchScreen(false, "main", false, false, false), true);
  assert.equal(showLaunchScreen(false, "main", false, false, true), false);
  assert.equal(showLaunchScreen(false, "main", false, true, false), false);
});

test("per-generation timer fires after 5 s and resets on reload", () => {
  let now = 0;
  let nextHandle = 1;
  const timers = new Map();
  const schedule = (callback, ms) => {
    const handle = nextHandle++;
    timers.set(handle, { at: now + ms, callback });
    return handle;
  };
  const cancel = (handle) => timers.delete(handle);
  let releases = 0;
  const deadline = createContentGenerationDeadline(5000, () => (releases += 1), schedule, cancel);
  const cancelFirst = deadline.schedule();
  now = 4000;
  cancelFirst(); // profile switch / main content reload resets generation
  assert.equal(timers.size, 0);
  now = 8000;
  deadline.schedule();
  const pending = [...timers.values()];
  assert.equal(pending.length, 1);
  assert.equal(pending[0].at, 13000);
  now = 12999;
  for (const [handle, timer] of [...timers]) {
    if (timer.at <= now) {
      timers.delete(handle);
      timer.callback();
    }
  }
  assert.equal(releases, 0);
  now = 13000;
  for (const [handle, timer] of [...timers]) {
    if (timer.at <= now) {
      timers.delete(handle);
      timer.callback();
    }
  }
  assert.equal(releases, 1);
});
