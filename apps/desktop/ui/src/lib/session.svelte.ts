export interface SessionStatus {
  scope: string | null;
  configured: boolean;
  custom: string | null;
  link: boolean;
  user: { id: string; email: string | null; is_anonymous: boolean } | null;
  notice: boolean;
  expiresIn: number | null;
  /** The stored session could not be refreshed/validated yet; cached auth stays usable. */
  retrying?: boolean;
}

/** `profile`: `ProfileRepository.activeProfileId` once the gate selected a profile. */
export const session = $state<{ status: SessionStatus | null; profile: number }>({
  status: null,
  profile: 1,
});

/** Per-session, per-profile key (`ProfileScopedKey`); profile 1 keeps the unscoped key. */
export function storageKey(key: string) {
  const scope = session.status?.scope;
  const scoped = session.profile > 1 ? `${key}_${session.profile}` : key;
  return scope ? `${scope}:${scoped}` : scoped;
}

export function leaveSession() {
  try {
    const scope = session.status?.scope;
    if (scope) {
      for (const key of Object.keys(localStorage)) {
        if (key.startsWith(`${scope}:`)) localStorage.removeItem(key);
      }
    }
  } finally {
    location.reload();
  }
}
