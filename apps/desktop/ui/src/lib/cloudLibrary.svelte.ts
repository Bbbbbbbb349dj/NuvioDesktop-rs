import {
  cloudLibraryRefresh,
  cloudLibraryResolvePlayback,
  debridSettingsGet,
  type CloudLibraryFile,
  type CloudLibraryItem,
  type CloudLibraryPlaybackResult,
  type CloudLibraryProviderState,
  type CloudLibraryUiState,
  type DebridSettingsView,
} from "./api";

// Port of `features/cloud/CloudLibraryRepository.kt`, `CloudLibraryModels.kt` and the provider
// mapping helpers (`TorboxCloudLibraryProviderApi.kt`, `PremiumizeCloudLibraryProviderApi.kt`).

export const CLOUD_LIBRARY_CONTENT_TYPE = "cloud";
export const TORBOX_CLOUD_LIBRARY_POSTER_URL = "https://torbox.app/assets/logo-bb7a9579.svg";
export const PREMIUMIZE_CLOUD_LIBRARY_POSTER_URL = "https://www.premiumize.me/icon_normal.svg";
const TORBOX_CLOUD_LIBRARY_POSTER_DATA_URL =
  "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjM2NyAzMDggNzY2IDg4NCI+PHBvbHlnb24gZmlsbD0iIzAwNDQ0RCIgcG9pbnRzPSI3NDkuOTksNzQ5Ljk5IDc0OS45OSwxMTkxLjk2IDM2Ny4yNSw5NzAuOTcgMzY3LjI1LDUyOS4wMSIvPjxwb2x5Z29uIGZpbGw9IiMzNEJBOTAiIHBvaW50cz0iMTEzMi43NSw1MjkuMDEgMTEzMi43NSw5NzAuOTcgNzQ5Ljk5LDExOTEuOTYgNzQ5Ljk5LDc0OS45OSA4NzIuODcsNjc5LjA1IDk1Ni43MSw2MzAuNjYiLz48cG9seWdvbiBmaWxsPSIjNTJBMTUzIiBwb2ludHM9IjExMzIuNzUsNTI5LjAxIDc0OS45OSw3NDkuOTkgMzY3LjI1LDUyOS4wMSA3NDkuOTksMzA4LjA0Ii8+PHBvbHlnb24gZmlsbD0iI0ZGRkZGRiIgcG9pbnRzPSIxMDQzLjA0LDczOS4zNiA5NTguNjYsMTA1Ny4wOCA5NTIuNCw4NTEuODQgODM5LjcxLDkxNS4zOSA4NzIuODcsNjc5LjA1IDk1Ni43MSw2MzAuNjYgOTMxLjgxLDc5OS4yMSIvPjwvc3ZnPg==";

export type CloudLibraryPlaybackTarget = {
  item: CloudLibraryItem;
  file: CloudLibraryFile;
};

export type CloudLibraryPlaybackTargetLookupResult =
  | { status: "found"; target: CloudLibraryPlaybackTarget }
  | { status: "disabled" }
  | { status: "notConnected"; providerName: string | null }
  | { status: "notFound" };

let uiState = $state<CloudLibraryUiState>({
  isLoaded: false,
  isEnabled: true,
  isRefreshing: false,
  providers: [],
});
let loadedConnectionKey = "";

const CLOUD_PROVIDERS = new Set(["torbox", "premiumize"]);

export function cloudLibraryState(): CloudLibraryUiState {
  return uiState;
}

export function cloudLibraryProviderId(providerIdOrContentId: string | null | undefined): string {
  const trimmed = (providerIdOrContentId ?? "").trim();
  return trimmed
    .replace(/^cloud:/, "")
    .split(":")[0]
    .toLowerCase();
}

export function cloudLibraryStableKey(item: CloudLibraryItem): string {
  return `${item.providerId}:${item.type}:${item.id}`;
}

export function cloudLibraryPlayableFiles(item: CloudLibraryItem): CloudLibraryFile[] {
  return item.files.filter((file) => file.playable);
}

export function cloudLibraryPlaybackVideoId(item: CloudLibraryItem, file: CloudLibraryFile): string {
  return `${cloudLibraryStableKey(item)}:${file.id ?? file.name}`;
}

export function cloudLibraryProviderPosterUrl(providerIdOrContentId: string | null | undefined): string | null {
  switch (cloudLibraryProviderId(providerIdOrContentId)) {
    case "torbox":
      return TORBOX_CLOUD_LIBRARY_POSTER_URL;
    case "premiumize":
      return PREMIUMIZE_CLOUD_LIBRARY_POSTER_URL;
    default:
      return null;
  }
}

export function cloudLibraryDisplayArtworkUrl(url: string | null | undefined): string | null {
  const trimmed = url?.trim() ?? "";
  if (trimmed === TORBOX_CLOUD_LIBRARY_POSTER_URL) return TORBOX_CLOUD_LIBRARY_POSTER_DATA_URL;
  return trimmed || null;
}

function providerDisplayName(providerId: string, settings?: DebridSettingsView | null): string | null {
  const normalized = providerId.trim();
  if (!normalized) return null;
  const fromSettings = settings?.providers.find((provider) => provider.id.toLowerCase() === normalized.toLowerCase());
  if (fromSettings) return fromSettings.displayName;
  switch (normalized.toLowerCase()) {
    case "torbox":
      return "Torbox";
    case "premiumize":
      return "Premiumize";
    case "realdebrid":
      return "Real-Debrid";
    default:
      return normalized.charAt(0).toUpperCase() + normalized.slice(1);
  }
}

function connectionKey(settings: DebridSettingsView): string {
  return settings.providers
    .filter((provider) => provider.connected && CLOUD_PROVIDERS.has(provider.id.toLowerCase()))
    .map((provider) => `${provider.id.toLowerCase()}:${provider.apiKeyHash ?? ""}`)
    .sort()
    .join(",");
}

async function readSettings(): Promise<DebridSettingsView | null> {
  try {
    return (await debridSettingsGet()).settings;
  } catch (failure) {
    console.warn("cloud library settings failed", failure);
    return null;
  }
}

function disabledState(): CloudLibraryUiState {
  return { isLoaded: true, isEnabled: false, isRefreshing: false, providers: [] };
}

export async function refreshCloudLibraryNow(): Promise<CloudLibraryUiState> {
  const settings = await readSettings();
  if (settings && !settings.cloudLibraryEnabled) {
    loadedConnectionKey = "";
    uiState = disabledState();
    return uiState;
  }
  const connection = settings ? connectionKey(settings) : loadedConnectionKey;
  uiState = {
    ...uiState,
    isEnabled: true,
    isRefreshing: true,
    providers: uiState.providers.map((provider) => ({
      ...provider,
      isLoading: true,
      errorMessage: null,
    })),
  };
  try {
    uiState = await cloudLibraryRefresh();
    loadedConnectionKey = connection;
  } catch (failure) {
    console.warn("cloud library refresh failed", failure);
    uiState = {
      isLoaded: true,
      isEnabled: true,
      isRefreshing: false,
      providers: uiState.providers.map((provider) => ({
        ...provider,
        isLoading: false,
        errorMessage: String(failure),
      })),
    };
  }
  return uiState;
}

export async function ensureCloudLibraryLoaded(): Promise<void> {
  if (uiState.isRefreshing) return;
  const settings = await readSettings();
  if (settings && !settings.cloudLibraryEnabled) {
    loadedConnectionKey = "";
    uiState = disabledState();
    return;
  }
  if (!settings) {
    if (!uiState.isLoaded) await refreshCloudLibraryNow();
    return;
  }
  const key = connectionKey(settings);
  if (!uiState.isLoaded || key !== loadedConnectionKey) {
    await refreshCloudLibraryNow();
  }
}

export async function refreshCloudLibrary(): Promise<void> {
  await refreshCloudLibraryNow();
}

export function findCloudPlaybackTargetForProgress(
  contentId: string,
  videoId: string,
  state: CloudLibraryUiState = uiState,
): CloudLibraryPlaybackTarget | null {
  const normalizedContentId = contentId.trim();
  const normalizedVideoId = videoId.trim();
  if (!normalizedContentId) return null;
  const items = state.providers.flatMap((provider) => provider.items);
  const matchingItems = items.filter((item) => cloudLibraryStableKey(item) === normalizedContentId);
  if (matchingItems.length === 0) return null;
  for (const item of matchingItems) {
    const exactFile = cloudLibraryPlayableFiles(item).find(
      (file) => cloudLibraryPlaybackVideoId(item, file) === normalizedVideoId,
    );
    if (exactFile) return { item, file: exactFile };
  }
  const singleItem = matchingItems.length === 1 ? matchingItems[0] : null;
  if (!singleItem) return null;
  const playable = cloudLibraryPlayableFiles(singleItem);
  if (playable.length !== 1) return null;
  return { item: singleItem, file: playable[0] };
}

export async function findCloudPlaybackTargetForProgressResult(
  contentId: string,
  videoId: string,
): Promise<CloudLibraryPlaybackTargetLookupResult> {
  const settings = await readSettings();
  if (settings && !settings.cloudLibraryEnabled) {
    loadedConnectionKey = "";
    uiState = disabledState();
    return { status: "disabled" };
  }
  const providerId = cloudLibraryProviderId(contentId) || cloudLibraryProviderId(videoId);
  const connectedProviders = settings
    ? settings.providers.filter(
        (provider) => provider.connected && CLOUD_PROVIDERS.has(provider.id.toLowerCase()),
      )
    : [];
  if (settings && connectedProviders.length === 0) {
    return {
      status: "notConnected",
      providerName: providerId ? providerDisplayName(providerId, settings) : null,
    };
  }
  if (
    providerId &&
    settings &&
    !connectedProviders.some((provider) => provider.id.toLowerCase() === providerId)
  ) {
    return { status: "notConnected", providerName: providerDisplayName(providerId, settings) };
  }
  const current = findCloudPlaybackTargetForProgress(contentId, videoId);
  if (current) return { status: "found", target: current };
  await refreshCloudLibraryNow();
  const refreshed = findCloudPlaybackTargetForProgress(contentId, videoId);
  if (refreshed) return { status: "found", target: refreshed };
  if (!settings) {
    const currentSettings = await readSettings();
    if (!currentSettings) return { status: "notFound" };
    if (!currentSettings.cloudLibraryEnabled) return { status: "disabled" };
    const connected = currentSettings.providers.filter(
      (provider) => provider.connected && CLOUD_PROVIDERS.has(provider.id.toLowerCase()),
    );
    if (connected.length === 0) {
      return {
        status: "notConnected",
        providerName: providerId ? providerDisplayName(providerId, currentSettings) : null,
      };
    }
  }
  return { status: "notFound" };
}

function rememberResolvedPlaybackUrl(item: CloudLibraryItem, file: CloudLibraryFile, url: string): void {
  const normalizedUrl = url.trim();
  if (!normalizedUrl) return;
  const targetItemKey = cloudLibraryStableKey(item);
  const targetFileKey = file.id ?? file.name;
  let didUpdate = false;
  const providers: CloudLibraryProviderState[] = uiState.providers.map((providerState) => {
    if (providerState.providerId !== item.providerId) return providerState;
    const items = providerState.items.map((candidateItem) => {
      if (cloudLibraryStableKey(candidateItem) !== targetItemKey) return candidateItem;
      const files = candidateItem.files.map((candidateFile) => {
        if ((candidateFile.id ?? candidateFile.name) !== targetFileKey) return candidateFile;
        didUpdate = true;
        return { ...candidateFile, playbackUrl: normalizedUrl };
      });
      return { ...candidateItem, files };
    });
    return { ...providerState, items };
  });
  if (didUpdate) uiState = { ...uiState, providers };
}

export async function resolveCloudLibraryPlayback(
  item: CloudLibraryItem,
  file: CloudLibraryFile,
): Promise<CloudLibraryPlaybackResult> {
  const result = await cloudLibraryResolvePlayback(item, file);
  if (result.status === "success") {
    rememberResolvedPlaybackUrl(item, file, result.url);
  }
  return result;
}
