import {
  membershipBackgroundLoad,
  membershipBackgroundsList,
  type ProfileBackgroundItem,
} from "./api";
import { hasEntitlement } from "./membership.svelte";
import type { NuvioProfile } from "./profiles.svelte";

/** `ProfileBackgroundRepository` state: catalog, cached PNG data URLs and selected lookup. */
export const backgroundStore = $state<{
  catalog: ProfileBackgroundItem[];
  images: Record<string, string>;
  loading: boolean;
  loaded: boolean;
}>({
  catalog: [],
  images: {},
  loading: false,
  loaded: false,
});

function landscapeKey(id: string, version: number): string {
  return `${id}-v${version}`;
}

function portraitKey(id: string, version: number): string {
  return `${id}-portrait-v${version}`;
}

export function imageForBackground(
  id: string,
  portrait = false,
): string | undefined {
  const item = backgroundStore.catalog.find((entry) => entry.id === id);
  if (!item) return undefined;
  return backgroundStore.images[
    portrait ? portraitKey(id, item.assetVersion) : landscapeKey(id, item.assetVersion)
  ];
}

export async function loadBackgroundImage(
  id: string,
  portrait = false,
): Promise<string | null> {
  if (!hasEntitlement("PROFILE_BACKGROUNDS")) return null;
  const item = backgroundStore.catalog.find((entry) => entry.id === id);
  if (!item) return null;
  const key = portrait
    ? portraitKey(id, item.assetVersion)
    : landscapeKey(id, item.assetVersion);
  const cached = backgroundStore.images[key];
  if (cached) return cached;
  try {
    const dataUrl = await membershipBackgroundLoad(id, portrait);
    backgroundStore.images[key] = dataUrl;
    return dataUrl;
  } catch {
    return null;
  }
}

export async function ensureBackgroundsLoaded(force = false): Promise<void> {
  if (!hasEntitlement("PROFILE_BACKGROUNDS")) return;
  if (backgroundStore.loading) return;
  if (backgroundStore.loaded && !force) return;
  backgroundStore.loading = true;
  try {
    const items = await membershipBackgroundsList();
    backgroundStore.catalog = items;
    backgroundStore.loaded = true;
    void preloadLandscapeImages();
  } catch {
    backgroundStore.catalog = [];
  } finally {
    backgroundStore.loading = false;
  }
}

export async function preloadLandscapeImages(): Promise<void> {
  await Promise.all(
    backgroundStore.catalog.map((item) => loadBackgroundImage(item.id, false)),
  );
}

/** `resolveProfileBackground(profile, entitlements)`. */
export function resolveProfileBackgroundUrl(
  profile: Pick<NuvioProfile, "profile_background_id" | "profile_background_url">,
  portrait = false,
): string | null {
  if (!hasEntitlement("PROFILE_BACKGROUNDS")) return null;
  const custom = profile.profile_background_url?.trim();
  if (custom) return custom;
  const id = profile.profile_background_id?.trim();
  if (!id) return null;
  return imageForBackground(id, portrait) ?? imageForBackground(id, false) ?? null;
}
