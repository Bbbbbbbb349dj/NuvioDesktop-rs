/**
 * Gate decision for a profile operation failure (AppGate.kt @9419c682c /
 * ProfileRepository.kt:132-165):
 * - session-invalid errors sign out (Rust already expired the session) -> AuthScreen;
 * - profiles_state failures with a valid session keep the gate going with cached/empty profiles;
 * - pullProfiles failures are logged and keep the cached list;
 * - profiles_switch failures return to the profile picker (PIN rules unchanged).
 */
export type ProfileFailureSource = "state" | "pull" | "switch";

export type ProfileFailureAction = "signOut" | "continueGate" | "ignore" | "showPicker";

export function profileFailureAction(
  source: ProfileFailureSource,
  sessionExpired: boolean,
): ProfileFailureAction {
  if (sessionExpired) return "signOut";
  if (source === "state") return "continueGate";
  if (source === "pull") return "ignore";
  return "showPicker";
}
