import test from "node:test";
import assert from "node:assert/strict";
import { profileFailureAction } from "../apps/desktop/ui/src/lib/profiles/profileFailure.ts";

test("session-invalid profile failures route to sign out for every operation", () => {
  for (const source of ["state", "pull", "switch"]) {
    assert.equal(profileFailureAction(source, true), "signOut");
  }
});

test("profiles_state failure with a valid session continues the gate with cached profiles", () => {
  assert.equal(profileFailureAction("state", false), "continueGate");
});

test("pullProfiles failure with a valid session is ignored keeping the cached list", () => {
  assert.equal(profileFailureAction("pull", false), "ignore");
});

test("profiles_switch failure with a valid session returns to the profile picker", () => {
  assert.equal(profileFailureAction("switch", false), "showPicker");
});
