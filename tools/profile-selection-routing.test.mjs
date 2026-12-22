import test from "node:test";
import assert from "node:assert/strict";
import { rememberedStartup, StartupUnlockTracker } from "../apps/desktop/ui/src/lib/profiles/rememberedStartup.ts";

const unlocked = { profile_index: 2, pin_enabled: false };
const locked = { profile_index: 3, pin_enabled: true };

test("remembered startup selects unlocked profile, unlocks locked profile, or does nothing", () => {
  assert.deepEqual(rememberedStartup([unlocked, locked], true, true, 2), { kind: "Enter", profile: unlocked });
  assert.deepEqual(rememberedStartup([unlocked, locked], true, true, 3), { kind: "Unlock", profile: locked });
  assert.equal(rememberedStartup([unlocked, locked], false, true, 2).kind, "None");
  assert.equal(rememberedStartup([unlocked, locked], true, false, 2).kind, "None");
  assert.equal(rememberedStartup([unlocked], true, true, 99).kind, "None");
});


test("gate decisions: Enter, Unlock and None drive startup routing", () => {
  assert.equal(rememberedStartup([unlocked, locked], true, true, 2).kind, "Enter");
  assert.equal(rememberedStartup([unlocked, locked], true, true, 3).kind, "Unlock");
  assert.equal(rememberedStartup([unlocked, locked], true, true, 7).kind, "None");
});

test("dismissing the startup PIN dialog does not reopen it until the unlock index changes", () => {
  const tracker = new StartupUnlockTracker();
  assert.equal(tracker.next(3, [unlocked, locked], true, false)?.profile_index, 3);
  // Dialog dismissed: pinProfile becomes null; effect re-evaluation with same index must return null.
  assert.equal(tracker.next(3, [unlocked, locked], true, false), null);
  assert.equal(tracker.next(null, [unlocked, locked], true, false), null);
  assert.equal(tracker.next(3, [unlocked, locked], true, false)?.profile_index, 3);
});
