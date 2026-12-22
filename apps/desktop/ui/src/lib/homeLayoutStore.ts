import type { HomeCatalogSettings, HomeLayoutSnapshot, HomeLayoutWrite } from "./api";

// `HomeCatalogSettingsRepository` keeps one live copy: `syncCatalogs` / `syncCollections`
// normalize it and only `persist()`, the cloud pull changes the same copy, and only the user's
// setters call `HomeCatalogSettingsSyncService.triggerPush()`. The screens here hold copies they
// read over IPC, so every write names the stored revision it was built from; a refused write
// (the pull, another screen or a profile switch changed the stored copy) starts again from the
// newest copy. Audit LAY-01..LAY-04: a copy read before the start-up pull must never replace the
// pulled layout, and a normalization must never reach the account.

export interface HomeLayoutBackend {
  read(): Promise<HomeLayoutSnapshot>;
  normalize(revision: string, settings: HomeCatalogSettings): Promise<HomeLayoutWrite>;
  update(revision: string, settings: HomeCatalogSettings, push: boolean): Promise<HomeLayoutWrite>;
}

/** Writes refused this many times in a row give up (the next reload starts again). */
export const HOME_LAYOUT_WRITE_ATTEMPTS = 5;

function sameSettings(left: HomeCatalogSettings, right: HomeCatalogSettings): boolean {
  return JSON.stringify(left) === JSON.stringify(right);
}

/**
 * `syncCatalogs` / `syncCollections`: `normalize` the newest stored layout and keep it on this
 * device. `profile` is the profile the screen shows; a stored copy of another profile is left
 * alone. Returns the stored snapshot the screen should show, or `null` when it should not change.
 */
export async function normalizeStoredLayout(
  backend: HomeLayoutBackend,
  normalize: (settings: HomeCatalogSettings) => HomeCatalogSettings,
  profile: number | null,
): Promise<HomeLayoutSnapshot | null> {
  let snapshot = await backend.read();
  for (let attempt = 0; attempt < HOME_LAYOUT_WRITE_ATTEMPTS; attempt += 1) {
    if (profile !== null && snapshot.profile !== profile) return null;
    const next = normalize(snapshot.settings);
    if (sameSettings(next, snapshot.settings)) return snapshot;
    const outcome = await backend.normalize(snapshot.revision, next);
    if (outcome.status !== "conflict") return outcome.snapshot;
    snapshot = outcome.snapshot;
  }
  return null;
}

/**
 * A user change (`setEnabled`, `setCustomTitle`, `move…`, `resetToDefaults`, the switches):
 * `edit` receives the newest stored layout and returns the changed one, or `null` for no change.
 * `push` follows upstream's setter (`triggerPush()` or not). Returns the stored snapshot after the
 * change (the unchanged one when the edit changed nothing), or `null` when the stored copy belongs
 * to another profile or kept changing.
 */
export async function updateStoredLayout(
  backend: HomeLayoutBackend,
  edit: (settings: HomeCatalogSettings) => HomeCatalogSettings | null,
  push: boolean,
  profile: number | null,
): Promise<HomeLayoutSnapshot | null> {
  let snapshot = await backend.read();
  for (let attempt = 0; attempt < HOME_LAYOUT_WRITE_ATTEMPTS; attempt += 1) {
    if (profile !== null && snapshot.profile !== profile) return null;
    const next = edit(snapshot.settings);
    if (next === null || sameSettings(next, snapshot.settings)) return snapshot;
    const outcome = await backend.update(snapshot.revision, next, push);
    if (outcome.status !== "conflict") return outcome.snapshot;
    snapshot = outcome.snapshot;
  }
  return null;
}
