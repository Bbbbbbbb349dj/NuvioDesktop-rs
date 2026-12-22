// Port of 1749b49d5 ProfileSelectionRouting.rememberedStartup.
export type RememberedStartup =
  | { kind: "None" }
  | { kind: "Enter"; profile: { profile_index: number; pin_enabled: boolean } }
  | { kind: "Unlock"; profile: { profile_index: number; pin_enabled: boolean } };

export function rememberedStartup<T extends { profile_index: number; pin_enabled: boolean }>(
  profiles: readonly T[],
  rememberLastProfileEnabled: boolean,
  hasEverSelectedProfile: boolean,
  activeProfileIndex: number,
): { kind: "None" } | { kind: "Enter"; profile: T } | { kind: "Unlock"; profile: T } {
  if (!rememberLastProfileEnabled || !hasEverSelectedProfile) return { kind: "None" };
  const profile = profiles.find((item) => item.profile_index === activeProfileIndex);
  if (!profile) return { kind: "None" };
  return profile.pin_enabled
    ? { kind: "Unlock", profile }
    : { kind: "Enter", profile };
}

/** Keyed-only startup unlock trigger: dismissing the PIN dialog must not reopen it until the index changes. */
export class StartupUnlockTracker {
  private lastIndex: number | null = null;
  next<T extends { profile_index: number; pin_enabled: boolean }>(
    startupUnlockProfileIndex: number | null,
    profiles: readonly T[],
    interactionEnabled: boolean,
    editMode: boolean,
  ): T | null {
    if (startupUnlockProfileIndex === null) {
      this.lastIndex = null;
      return null;
    }
    if (startupUnlockProfileIndex === this.lastIndex) return null;
    this.lastIndex = startupUnlockProfileIndex;
    if (!interactionEnabled || editMode) return null;
    return profiles.find((item) => item.profile_index === startupUnlockProfileIndex && item.pin_enabled) ?? null;
  }
}
