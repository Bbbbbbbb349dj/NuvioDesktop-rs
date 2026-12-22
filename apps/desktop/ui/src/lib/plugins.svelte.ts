import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { APP_FEATURE_POLICY } from "./appFeaturePolicy";
import type { PluginRuntimeResult, PluginScraper, PluginsUiState } from "./pluginStreams";

export type {
  PluginProviderGroup,
  PluginRepositoryItem,
  PluginRuntimeResult,
  PluginScraper,
  PluginsUiState,
} from "./pluginStreams";
export {
  buildPluginProviderGroups,
  normalizeStreamType,
  pluginContentId,
  pluginResultToStreamItem,
  sortStreamsForGroupedDisplay,
} from "./pluginStreams";

export type AddPluginRepositoryResult =
  | { success: import("./pluginStreams").PluginRepositoryItem }
  | { error: string };

export const pluginsStore = $state<{
  state: PluginsUiState;
  started: boolean;
}>({
  state: {
    pluginsEnabled: APP_FEATURE_POLICY.pluginsEnabled,
    groupStreamsByRepository: false,
    repositories: [],
    scrapers: [],
  },
  started: false,
});

let unlisten: UnlistenFn | null = null;

function apply(state: PluginsUiState) {
  pluginsStore.state = state;
}

export async function ensurePluginsStarted() {
  if (pluginsStore.started) return;
  pluginsStore.started = true;
  if (!unlisten) {
    unlisten = await listen<PluginsUiState>("plugins-state", (event) => {
      if (event.payload) apply(event.payload);
    });
  }
  try {
    apply(await invoke<PluginsUiState>("plugins_state"));
  } catch {
    // Inactive sessions have no plugin state.
  }
}

export async function addPluginRepository(rawUrl: string) {
  return invoke<AddPluginRepositoryResult>("plugins_add_repository", { rawUrl });
}

export async function removePluginRepository(manifestUrl: string) {
  apply(await invoke<PluginsUiState>("plugins_remove_repository", { manifestUrl }));
}

export async function refreshPluginRepository(manifestUrl: string) {
  apply(
    await invoke<PluginsUiState>("plugins_refresh_repository", {
      manifestUrl,
      pushAfterRefresh: true,
    }),
  );
}

export async function setPluginsEnabled(enabled: boolean) {
  apply(await invoke<PluginsUiState>("plugins_set_enabled", { enabled }));
}

export async function setPluginsGroupStreams(enabled: boolean) {
  apply(await invoke<PluginsUiState>("plugins_set_group_streams", { enabled }));
}

export async function togglePluginScraper(scraperId: string, enabled: boolean) {
  apply(await invoke<PluginsUiState>("plugins_toggle_scraper", { scraperId, enabled }));
}

export async function testPluginScraper(scraperId: string) {
  return invoke<PluginRuntimeResult[]>("plugins_test_scraper", { scraperId });
}

export async function getPluginSettingsLayout(scraperId: string) {
  return invoke<string | null>("plugins_get_settings_layout", { scraperId });
}

export async function getPluginScraperSettings(scraperId: string) {
  return invoke<string | null>("plugins_scraper_settings_get", { scraperId });
}

export async function savePluginScraperSettings(scraperId: string, payload: string) {
  return invoke<void>("plugins_scraper_settings_save", { scraperId, payload });
}

export async function enabledPluginScrapers(kind: string) {
  return invoke<PluginScraper[]>("plugins_enabled_scrapers", { kind });
}

export async function executePluginScraper(
  scraperId: string,
  tmdbId: string,
  mediaType: string,
  season: number | null,
  episode: number | null,
) {
  return invoke<PluginRuntimeResult[]>("plugins_execute_scraper", {
    scraperId,
    tmdbId,
    mediaType,
    season,
    episode,
  });
}
