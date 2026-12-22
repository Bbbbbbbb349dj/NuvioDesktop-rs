import type { StreamItem } from "./api";

export interface PluginRepositoryItem {
  manifestUrl: string;
  name: string;
  description: string | null;
  version: string | null;
  scraperCount: number;
  lastUpdated: number;
  isRefreshing: boolean;
  errorMessage: string | null;
}

export interface PluginScraper {
  id: string;
  repositoryUrl: string;
  name: string;
  description: string;
  version: string;
  filename: string;
  supportedTypes: string[];
  enabled: boolean;
  manifestEnabled: boolean;
  hasSettings: boolean;
  logo: string | null;
  contentLanguage: string[];
  formats: string[] | null;
  code: string;
}

export interface PluginsUiState {
  pluginsEnabled: boolean;
  groupStreamsByRepository: boolean;
  repositories: PluginRepositoryItem[];
  scrapers: PluginScraper[];
}

export interface PluginRuntimeResult {
  title: string;
  name: string | null;
  url: string;
  quality: string | null;
  size: string | null;
  language: string | null;
  provider: string | null;
  kind: string | null;
  seeders: number | null;
  peers: number | null;
  infoHash: string | null;
  headers: Record<string, string> | null;
  subtitles: { url: string; language: string; name: string | null; headers: Record<string, string> | null }[] | null;
  clearKeys: string | null;
}

/** `normalizeStreamType` (`StreamModels.kt:174-175`). */
export function normalizeStreamType(raw: string | null | undefined): string | null {
  const value = (raw ?? "").trim().toLowerCase();
  return value || null;
}

/** `pluginContentId` (`PluginContentIds.kt`). */
export function pluginContentId(videoId: string, season: number | null, episode: number | null) {
  const trimmed = videoId.trim();
  if (!trimmed) return videoId;
  let value = trimmed;
  if (value.startsWith("tmdb:")) value = value.slice(5);
  else if (value.startsWith("tmdb/")) value = value.slice(5);
  if (season !== null && episode !== null) {
    const suffix = `:${season}:${episode}`;
    if (value.endsWith(suffix)) value = value.slice(0, -suffix.length);
  }
  const base = value.split("/")[0];
  return base || trimmed;
}

export interface PluginProviderGroup {
  addonId: string;
  addonName: string;
  scrapers: PluginScraper[];
}

function compareCodeUnits(left: string, right: string) {
  return left < right ? -1 : left > right ? 1 : 0;
}

function fallbackRepositoryLabel(manifestUrl: string, fallbackLabel: string) {
  const withoutQuery = manifestUrl.split("?")[0] ?? manifestUrl;
  const withoutManifest = withoutQuery.replace(/\/manifest\.json$/, "");
  const afterScheme = withoutManifest.includes("://")
    ? withoutManifest.slice(withoutManifest.indexOf("://") + 3)
    : withoutManifest;
  const host = afterScheme.split("/")[0] ?? "";
  if (host) return host;
  const last = withoutManifest.split("/").filter(Boolean).pop() ?? "";
  return last || fallbackLabel;
}

/** `List<PluginScraper>.toPluginProviderGroups`. */
export function buildPluginProviderGroups(
  scrapers: PluginScraper[],
  repositories: PluginRepositoryItem[],
  groupByRepository: boolean,
  fallbackLabel: string,
): PluginProviderGroup[] {
  if (!groupByRepository) {
    return scrapers.map((scraper) => ({
      addonId: `plugin:${scraper.id}`,
      addonName: scraper.name,
      scrapers: [scraper],
    }));
  }
  const repositoryNameByUrl = new Map(
    repositories.map((repository) => [repository.manifestUrl, repository.name]),
  );
  const grouped = new Map<string, PluginScraper[]>();
  for (const scraper of scrapers) {
    const list = grouped.get(scraper.repositoryUrl) ?? [];
    list.push(scraper);
    grouped.set(scraper.repositoryUrl, list);
  }
  return [...grouped.entries()]
    .map(([repositoryUrl, list]) => ({
      addonId: `plugin-repo:${repositoryUrl.toLowerCase()}`,
      addonName:
        (repositoryNameByUrl.get(repositoryUrl) ?? "").trim() ||
        fallbackRepositoryLabel(repositoryUrl, fallbackLabel),
      scrapers: [...list].sort((left, right) =>
        compareCodeUnits(left.name.toLowerCase(), right.name.toLowerCase()),
      ),
    }))
    .sort((left, right) =>
      compareCodeUnits(left.addonName.toLowerCase(), right.addonName.toLowerCase()),
    );
}

/** `PluginRuntimeResult.toStreamItem` (`StreamFetchSupport.kt:87-138`). */
export function pluginResultToStreamItem(
  result: PluginRuntimeResult,
  scraper: PluginScraper,
  addonName: string,
  addonId: string,
  includeScraperNameInSubtitle = false,
): StreamItem {
  const subtitleParts = [
    includeScraperNameInSubtitle && scraper.name.trim() ? scraper.name : null,
    result.quality?.trim() || null,
    result.size?.trim() || null,
    result.language?.trim() || null,
  ].filter((value): value is string => Boolean(value));
  const requestHeaders: Record<string, string> = {};
  for (const [key, value] of Object.entries(result.headers ?? {})) {
    const headerName = key.trim();
    const headerValue = value.trim();
    if (!headerName || !headerValue || headerName.toLowerCase() === "range") continue;
    requestHeaders[headerName] = headerValue;
  }
  const hasHeaders = Object.keys(requestHeaders).length > 0;
  return {
    name: result.name ?? result.title,
    title: null,
    description: subtitleParts.length > 0 ? subtitleParts.join(" \u2022 ") : null,
    url: result.url,
    infoHash: result.infoHash,
    fileIdx: null,
    externalUrl: null,
    clientResolve: null,
    sourceName: scraper.name,
    addonName,
    addonId,
    // Each provider keeps its manifest logo, in a repository group too (PR #3053).
    addonLogo: scraper.logo?.trim() || null,
    streamType: normalizeStreamType(result.kind),
    badges: [],
    externalSubtitles: (result.subtitles ?? []).map((subtitle) => ({
      url: subtitle.url,
      language: subtitle.language,
      name: subtitle.name,
      headers: subtitle.headers,
    })),
    serverTarget: null,
    behaviorHints: {
      videoHash: null,
      bingeGroup: null,
      notWebReady: hasHeaders,
      filename: null,
      videoSize: null,
      clearKeys: result.clearKeys,
      proxyHeaders: hasHeaders
        ? { request: requestHeaders, response: null }
        : null,
    },
  };
}

/** `List<StreamItem>.sortedForGroupedDisplay` (`StreamFetchSupport.kt:141-148`). */
export function sortStreamsForGroupedDisplay(streams: StreamItem[]): StreamItem[] {
  const key = (stream: StreamItem) => {
    const sourceName = (stream.sourceName ?? "").toLowerCase();
    const label = stream.name && stream.name.trim() ? stream.name : "Stream";
    const subtitle = (stream.description ?? "").toLowerCase();
    return [sourceName, label.toLowerCase(), subtitle];
  };
  return streams
    .map((stream, index) => ({ stream, index, key: key(stream) }))
    .sort((left, right) => {
      for (let i = 0; i < 3; i++) {
        const order = compareCodeUnits(left.key[i] ?? "", right.key[i] ?? "");
        if (order !== 0) return order;
      }
      return left.index - right.index;
    })
    .map(({ stream }) => stream);
}
