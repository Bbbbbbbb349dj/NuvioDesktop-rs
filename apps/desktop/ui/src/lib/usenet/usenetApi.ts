import { invoke } from "@tauri-apps/api/core";
import type { CachedStreamLink, LinkCacheTarget, StreamItem } from "../api";

/**
 * Mirrors of the Usenet serde shapes (`nuvio_engines::usenet::model`, `src-tauri/src/usenet.rs`),
 * which keep upstream's JSON names (`UsenetSources.kt`, `UsenetEngineSettings.kt`,
 * `StreamRanking.kt`). Configuration is strictly generic: no indexer or provider presets.
 */

export interface UsenetProvider {
  id: string;
  name: string;
  host: string;
  port: number;
  tls: boolean;
  username: string;
  password: string;
  connections: number;
  enabled: boolean;
  /** Equal priorities share article traffic; lower priorities only fill missing articles. */
  priority: number;
}

export interface UsenetIndexer {
  id: string;
  name: string;
  apiUrl: string;
  apiKey: string;
  enabled: boolean;
  priority: number;
  apiPath: string;
  /** `null` uses the global fetch setting; zero reads all pages. */
  fetchResultsLimit: number | null;
}

export type UsenetSort = "QUALITY" | "LARGEST" | "SMALLEST" | "NEWEST" | "INDEXER";

export type StreamRankingPreset = "ORIGINAL" | "BALANCED" | "BEST_QUALITY" | "SMALLER_FILES" | "HD_SDR" | "CUSTOM";
export type StreamRankingKey =
  | "TIER"
  | "SCORE"
  | "LANGUAGE"
  | "RESOLUTION"
  | "QUALITY"
  | "SIZE"
  | "AGE"
  | "INDEXER"
  | "SIZE_PREFERENCE";
export type StreamReleaseQuality = "REMUX" | "BLURAY" | "WEB_DL" | "WEBRIP" | "HDTV" | "DVD" | "CAM" | "UNKNOWN";
export type StreamRankingField =
  | "TITLE"
  | "GROUP"
  | "QUALITY"
  | "RESOLUTION"
  | "CODEC"
  | "VISUAL"
  | "AUDIO"
  | "LANGUAGE"
  | "INDEXER"
  | "SIZE_GB"
  | "AGE_DAYS"
  | "MEDIA_TYPE";
export type StreamRankingOperator = "IS" | "IS_NOT" | "CONTAINS" | "MATCHES" | "AT_LEAST" | "AT_MOST";
export type StreamRankingAction = "BOOST" | "EXCLUDE" | "REQUIRE";

export interface StreamRankingTier {
  name: string;
  resolutions: number[];
  qualities: StreamReleaseQuality[];
}

export interface StreamRankingSort {
  key: StreamRankingKey;
  descending: boolean;
}

export interface StreamRankingCondition {
  field: StreamRankingField;
  operator: StreamRankingOperator;
  value: string;
}

export interface StreamRankingRule {
  name: string;
  enabled: boolean;
  action: StreamRankingAction;
  score: number;
  matchAny: boolean;
  conditions: StreamRankingCondition[];
  minimumRemaining: number;
}

export interface StreamRankingProfile {
  version: number;
  name: string;
  tiers: StreamRankingTier[];
  sort: StreamRankingSort[];
  preferredLanguages: string[];
  preferredMovieSizeGb: number;
  preferredEpisodeSizeGb: number;
  topPerBucket: number;
  rules: StreamRankingRule[];
}

export interface StreamRankingSettings {
  preset: StreamRankingPreset;
  custom: StreamRankingProfile | null;
  preferredLanguage: string;
}

export interface UsenetSourceConfiguration {
  enabled: boolean;
  firstUseAccepted: boolean;
  providers: UsenetProvider[];
  indexers: UsenetIndexer[];
  sort: UsenetSort;
  ranking: StreamRankingSettings;
  minResolution: number;
  maxSizeGb: number;
  maxAgeDays: number;
  maxResults: number;
  indexerResultsLimit: number;
  excludeLowQuality: boolean;
  excludeFullDisc: boolean;
  indexerFallback: boolean;
  hideDuplicates: boolean;
  showReleaseNames: boolean;
  useStreamFormatter: boolean;
  availableFirst: boolean;
  progressiveResults: boolean;
  addonsAbove: string[] | null;
}

export interface UsenetConfiguration {
  profile: string;
  readAhead: number;
  maxConnections: number;
  prewarmOnLaunch: boolean;
  fastMkvStartup: boolean;
  fastNzbFetch: boolean;
  prefetchResults: boolean;
  cacheNzb: boolean;
  allowPrivateNetwork: boolean;
  holeFilling: boolean;
  maxMissingArticles: number;
  maxConsecutiveMissing: number;
  searchUserAgent: string;
  downloadUserAgent: string;
  fallbackEnabled: boolean;
  fallbackMaxAttempts: number;
}

/** `UsenetUiState`, plus whether this computer can play Usenet and the User-Agents sent. */
export interface UsenetUiState {
  profileId: number;
  sources: UsenetSourceConfiguration;
  engine: UsenetConfiguration;
  loaded: boolean;
  /** The stored sources could not be read. */
  error: boolean;
  supported: boolean;
  /** `NUVIO_USER_AGENT`. */
  nuvioUserAgent: string;
}

export type UsenetIndexerProblem = "AUTH" | "UNREACHABLE" | "RESPONSE";

/** `UsenetIndexerStatus`. */
export interface UsenetIndexerStatus {
  pausedUntil: number;
  problem: UsenetIndexerProblem | null;
  apiHitsLeft: number | null;
  grabsLeft: number | null;
  leftAt: number;
}

export type UsenetProviderTestResult =
  | "SUCCESS"
  | "UNREACHABLE"
  | "TLS"
  | "AUTH"
  | "REFUSED"
  | "PRIVATE_NETWORK"
  | "INVALID";

/** `BUILT_IN_USENET_GROUP_ID` / `_NAME`: the built-in group among the addon groups; like an addon's
 * name, its name is not translated. */
export const BUILT_IN_USENET_GROUP_ID = "builtin:usenet";
export const BUILT_IN_USENET_GROUP_NAME = "Built-in Usenet";
/** `USENET_BADGE_STYLE_LABEL` and the built-in badges, which keep their English names. */
export const USENET_BADGE_STYLE_LABEL = "label";
export const USENET_BADGE_UNAVAILABLE = "UNAVAILABLE";
export const USENET_BADGE_AVAILABLE = "AVAILABLE";
export const USENET_BADGE_SEASON_PACK = "SEASON PACK";

export const EVENT_USENET_STATE = "usenet-state";
/** An indexer status may have changed (`UsenetPlatform.indexerStatusChanges`). */
export const EVENT_USENET_INDEXER_STATUS = "usenet-indexer-status";
/** `UsenetPlayback.lastStartupReport` changed. */
export const EVENT_USENET_STARTUP_REPORT = "usenet-startup-report";

export const UNLIMITED_RESULTS = 0;
export const AUTO_INDEXER_RESULTS = 0;
export const MAX_INDEXER_RESULTS = 1000;
export const INDEXER_RESULT_CHOICES = [100, 200, 500, MAX_INDEXER_RESULTS];
export const DEFAULT_API_PATH = "/api";
export const USENET_PRIORITIES = [1, 2, 3, 4, 5];
export const PROFILE_LOW_MEMORY = "low-memory";
export const PROFILE_BALANCED = "balanced";
export const PROFILE_THROUGHPUT = "throughput";
export const USENET_PROFILES = [PROFILE_LOW_MEMORY, PROFILE_BALANCED, PROFILE_THROUGHPUT];
/** `StreamRankingPresets.languages`. */
export const RANKING_LANGUAGES = [
  "en", "ja", "de", "fr", "nl", "es", "it", "pt", "ko", "zh", "hi", "ru", "uk", "ar", "pl", "tr", "multi", "dual",
];

/** `newUsenetSourceId`. */
export function newUsenetSourceId(): string {
  return crypto.randomUUID();
}

/** `UsenetProvider()`. */
export function newUsenetProvider(): UsenetProvider {
  return {
    id: newUsenetSourceId(),
    name: "",
    host: "",
    port: 563,
    tls: true,
    username: "",
    password: "",
    connections: 20,
    enabled: true,
    priority: 1,
  };
}

/** `UsenetIndexer()`. */
export function newUsenetIndexer(): UsenetIndexer {
  return {
    id: newUsenetSourceId(),
    name: "",
    apiUrl: "",
    apiKey: "",
    enabled: true,
    priority: 1,
    apiPath: "",
    fetchResultsLimit: null,
  };
}

/** `isValidUserAgent`: printable ASCII on one line, at most 256 characters. */
export function isValidUserAgent(value: string): boolean {
  return value.length <= 256 && /^[\x20-\x7e]*$/.test(value);
}

/** `searchAgent` / `downloadAgent`: the User-Agent sent, Nuvio's own when none was chosen. */
export function sentUserAgent(chosen: string, nuvioUserAgent: string): string {
  return chosen.trim() || nuvioUserAgent;
}

/** `replaceOrAdd`. */
export function replaceOrAdd<T extends { id: string }>(list: T[], value: T): T[] {
  return list.some((item) => item.id === value.id)
    ? list.map((item) => (item.id === value.id ? value : item))
    : [...list, value];
}

/** `moveWithinPriority`: moves the element with `id` one place up (-1) or down (+1) within its priority. */
export function moveWithinPriority<T extends { id: string; priority: number }>(list: T[], id: string, direction: number): T[] {
  const from = list.findIndex((item) => item.id === id);
  const to = from + direction;
  if (from < 0 || to < 0 || to >= list.length || list[to].priority !== list[from].priority) return list;
  const next = [...list];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

export const usenetState = () => invoke<UsenetUiState>("usenet_state");
/** Replaces the active profile's sources; rejects with the validation message. */
export const usenetSaveSources = (sources: UsenetSourceConfiguration) =>
  invoke<UsenetUiState>("usenet_save_sources", { sources });
export const usenetSaveEngineSettings = (engine: UsenetConfiguration) =>
  invoke<UsenetUiState>("usenet_save_engine_settings", { engine });
/** `UsenetPlatform.indexerStatus` for every indexer of the active profile, by id. */
export const usenetIndexerStatuses = () => invoke<Record<string, UsenetIndexerStatus>>("usenet_indexer_statuses");
/** `UsenetPlatform.testProvider`. */
export const usenetTestProvider = (provider: UsenetProvider, allowPrivateNetwork: boolean) =>
  invoke<UsenetProviderTestResult>("usenet_test_provider", { provider, allowPrivateNetwork });

/** `TuneReading` (`ProviderTuning.kt`): one measured setting. */
export interface TuneReading {
  port: number;
  tls: boolean;
  connections: number;
  mbps: number;
}

export type TunePhase = "LIMIT" | "PORT" | "CONNECTIONS";

/** `TuneProgress`: what a run is doing now; `readings` are the settings measured so far. */
export interface TuneProgress {
  phase: TunePhase;
  connections: number;
  port: number;
  tls: boolean;
  readings: TuneReading[];
}

/** `TuneResult`. */
export interface TuneResult {
  /** Connections accepted before one was refused; `null` when no refusal was confirmed. */
  limit: number | null;
  tried: number;
  port: number;
  tls: boolean;
  /** The connection allowance to use. */
  connections: number;
  fastestConnections: number;
  mbps: number;
  readings: TuneReading[];
  downloadedBytes: number;
}

export type TuneFailure = "CONNECT" | "TEST_DATA" | "MISSING_ARTICLES" | "TOO_SLOW";

/** `TuneOutcome`. */
export type TuneOutcome =
  | { type: "success"; result: TuneResult }
  | { type: "failed"; reason: TuneFailure; connect: UsenetProviderTestResult | null };

/** A tuning run reported progress (`EVENT_USENET_TUNE_PROGRESS`). */
export const EVENT_USENET_TUNE_PROGRESS = "usenet-tune-progress";
export interface TuneProgressEvent {
  run: number;
  progress: TuneProgress;
}

/**
 * `UsenetPlatform.tuneProvider` for the saved provider `providerId`: the backend reads its stored
 * credentials, so none cross the webview. `null` when the run was stopped.
 */
export const usenetTuneProvider = (providerId: string, run: number) =>
  invoke<TuneOutcome | null>("usenet_tune_provider", { providerId, run });
/** Stops the tuning run `run`; it signs every connection out. */
export const usenetTuneStop = (run: number) => invoke<void>("usenet_tune_stop", { run });

/** `UsenetPlatform.testIndexer`: a live capabilities request and a one-result search. */
export const usenetTestIndexer = (indexer: UsenetIndexer) => invoke<boolean>("usenet_test_indexer", { indexer });

/** `UsenetPlaybackException`: why preparing a Usenet stream failed, as the engine classified it. */
export interface UsenetPlaybackError {
  message: string;
  /** The engine's failure kind, such as "missing-article", when it sent one. */
  failure: string | null;
  scope: "SOURCE" | "PROVIDER" | "ENGINE";
}

/** `UsenetPlayback.prepare`: the release opened in the engine, playing from its local URL. */
export const usenetPrepare = (stream: StreamItem, season: number | null, episode: number | null) =>
  invoke<StreamItem>("usenet_prepare", { stream, season, episode });
/** `UsenetPlayback.release`: ends the engine session of `url` that no player owns. */
export const usenetRelease = (url: string | null) => invoke<void>("usenet_release", { url });

/** `UsenetStartupReport`: the last startup's timings. Durations are milliseconds; null is not measured. */
export interface UsenetStartupReport {
  recordedAtMs: number | null;
  fastMkvStartup: boolean;
  fastNzbFetch: boolean;
  totalMs: number | null;
  engineBootMs: number | null;
  engineReused: boolean;
  sessionMs: number | null;
  handoffMs: number | null;
  playerMs: number | null;
  decoderSetupMs: number | null;
  prefetch: "SKIPPED_FEW_CONNECTIONS" | "HEAD_AND_TAIL_READY" | "PARTIAL" | "OFF" | "NOT_APPLICABLE";
  nzbLoadMs: number | null;
  selectionMs: number | null;
  archiveDiscoveryMs: number | null;
  longestRequestWaitMs: number | null;
  headReadyMs: number | null;
  tailReadyMs: number | null;
  firstMediaBytesMs: number | null;
  providerSetupMs: number | null;
  firstNntpMetadataMs: number | null;
  nzbCacheLookupMs: number | null;
  nzbHeadersMs: number | null;
  nzbBodyReadMs: number | null;
  nzbParseMs: number | null;
  nzbIndexMs: number | null;
  nzbCacheIoMs: number | null;
  nzbCacheBindMs: number | null;
  nzbLookup: "HIT" | "DISABLED" | "MISS" | "EXPIRED" | "INVALID" | "DISK_ERROR" | null;
  nzbWrite: "SAVED" | "OVERSIZED" | "CANCELLED" | "INVALID" | "DISK_ERROR" | "BUSY" | null;
  nzbBytes: number | null;
  articleCacheHits: number | null;
  sharedDownloads: number | null;
  articleDownloads: number | null;
  cancelledDownloads: number | null;
  articleBufferBytes: number | null;
}

/** `UsenetStartupReport.parse(UsenetPlayback.lastStartupReport)`; null before the first startup. */
export const usenetStartupReport = () => invoke<UsenetStartupReport | null>("usenet_startup_report");

/** Shown for a value that was not measured or does not apply, as on NuvioTV. */
export const NOT_MEASURED = "\u2014";

/** `ms`: whole milliseconds, or the not-measured dash. */
export function formatMs(value: number | null | undefined): string {
  return value != null && Number.isFinite(value) && value >= 0 ? `${Math.round(value)} ms` : NOT_MEASURED;
}

/** `count`. */
export function formatCount(value: number | null | undefined): string {
  return value != null ? String(value) : NOT_MEASURED;
}

/** `mebibytes`: one decimal, as upstream rounds it. */
export function formatMebibytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return NOT_MEASURED;
  const tenths = Math.round((bytes / 1_048_576) * 10);
  return `${Math.trunc(tenths / 10)}.${tenths % 10} MiB`;
}

/** `StatsPeriod`. */
export type UsenetStatsPeriod = "LAST_7_DAYS" | "LAST_30_DAYS" | "ALL_TIME";
/** `StatsContent`. */
export type UsenetStatsContent = "ALL" | "MOVIES" | "SHOWS";
export const STATS_PERIODS: UsenetStatsPeriod[] = ["LAST_7_DAYS", "LAST_30_DAYS", "ALL_TIME"];
export const STATS_CONTENTS: UsenetStatsContent[] = ["ALL", "MOVIES", "SHOWS"];

/** `IndexerCounts`. */
export interface UsenetIndexerCounts {
  searches: number;
  emptySearches: number;
  failedSearches: number;
  pausedSearches: number;
  releases: number;
  requests: number;
  failedRequests: number;
  limitedRequests: number;
  answered: number;
  responseMs: number;
  grabs: number;
  played: number;
  unavailable: number;
}

/** `ProviderCounts`. */
export interface UsenetProviderCounts {
  sessions: number;
  failedOpens: number;
  articles: number;
  bytes: number;
  missing: number;
  errors: number;
  ttfbMs: number;
  ttfbSessions: number;
}

/** `IndexerStatsUi`, with `searchYield` and `averageResponseMs` worked out. */
export interface UsenetIndexerStats {
  counts: UsenetIndexerCounts | null;
  today: UsenetIndexerCounts | null;
  since: number | null;
  searchYield: { percent: number; averageReleases: number } | null;
  averageResponseMs: number | null;
}

/** `ProviderStatsUi`, with `completion` and `averageFirstByteMs` worked out. */
export interface UsenetProviderStats {
  counts: UsenetProviderCounts | null;
  since: number | null;
  completion: number | null;
  averageFirstByteMs: number | null;
}

/** `StatsBar`. */
export interface UsenetStatsBar {
  id: string;
  name: string;
  value: number;
  fraction: number;
}

/** `UsenetStatsSnapshot`, with the page's three comparisons (`statsBars`). */
export interface UsenetStatsSnapshot {
  period: UsenetStatsPeriod;
  content: UsenetStatsContent;
  indexers: Record<string, UsenetIndexerStats>;
  providers: Record<string, UsenetProviderStats>;
  playedBars: UsenetStatsBar[];
  grabBars: UsenetStatsBar[];
  servedBars: UsenetStatsBar[];
}

/** `UsenetPlatform.statsRevision` changed. */
export const EVENT_USENET_STATS = "usenet-stats";
/** `UsenetPlatform.stats` for the active profile's sources. */
export const usenetStats = () => invoke<UsenetStatsSnapshot>("usenet_stats");
export const usenetSetStatsPeriod = (period: UsenetStatsPeriod) => invoke<void>("usenet_set_stats_period", { period });
export const usenetSetStatsContent = (content: UsenetStatsContent) =>
  invoke<void>("usenet_set_stats_content", { content });
export const usenetResetStats = () => invoke<void>("usenet_reset_stats");

/** `decimal`: `value` with `places` decimals, without a locale's grouping. */
export function formatDecimal(value: number, places: number): string {
  const factor = 10 ** places;
  const scaled = Math.round(value * factor);
  if (places === 0) return String(scaled);
  const whole = Math.trunc(scaled / factor);
  const fraction = String(Math.abs(scaled % factor)).padStart(places, "0");
  return `${whole}.${fraction}`;
}

/** `RankingPreviewRow`. */
export interface RankingPreviewRow {
  title: string;
  score: number;
  tier: string | null;
  matches: string[];
  overflow: boolean;
}

/** `RankingPreview`: the releases in sorted order, and those the profile's filters left out. */
export interface RankingPreview {
  results: RankingPreviewRow[];
  excluded: string[];
}

/** `StreamRankingEditing.startingDraft` for the active profile's sources. */
export const usenetRankingDraft = () => invoke<StreamRankingProfile>("usenet_ranking_draft");
/** `UsenetPlatform.previewRanking` of the preview lines; rejects with the reason they cannot be previewed. */
export const usenetPreviewRanking = (profile: StreamRankingProfile, samples: string, mediaType: string) =>
  invoke<RankingPreview>("usenet_preview_ranking", { profile, samples, mediaType });
/** `StreamRankingEditing.exportJson`. */
export const usenetExportRanking = (profile: StreamRankingProfile) => invoke<string>("usenet_export_ranking", { profile });
/** `StreamRankingEditing.importJson`; rejects with the reason the text is not a profile. */
export const usenetImportRanking = (text: string) => invoke<StreamRankingProfile>("usenet_import_ranking", { text });

/** `UsenetPlayback.rememberForReuse`: keeps a built-in release (its NZB, not the engine link) for Reuse Last Link. */
export const usenetRememberForReuse = (target: LinkCacheTarget, listed: StreamItem) =>
  invoke<void>("usenet_remember_for_reuse", { target, listed });
/** `UsenetPlayback.restoreForReuse`: the kept release, ready to open with today's sources; null when it cannot. */
export const usenetRestoreForReuse = (cached: CachedStreamLink, series: boolean) =>
  invoke<StreamItem | null>("usenet_restore_for_reuse", { cached, series });

/** `UsenetPlayback.outcomeChanges`: a release failed for good or played. */
export const EVENT_USENET_OUTCOMES = "usenet-outcomes";
/** `UsenetPlayback.arrangeOutcomes` of one shown group; other groups come back unchanged. */
export const usenetArrangeOutcomes = (addonId: string, streams: StreamItem[]) =>
  invoke<StreamItem[]>("usenet_arrange_outcomes", { addonId, streams });

/** `UsenetFallbackMessages.reason`: a string resource, or a short text that may hold `ui_text` markers. */
export interface UsenetFallbackReason {
  key: string | null;
  text: string | null;
}

/** `usenet-fallback-attempt`: automatic fallback moves on to the next shown release. */
export const EVENT_USENET_FALLBACK_ATTEMPT = "usenet-fallback-attempt";
export interface UsenetFallbackAttempt {
  requestId: string;
  attempt: number;
  reason: UsenetFallbackReason | null;
}

/**
 * Why nothing opened: the selected release's error, or `exhausted` when fallback tried every
 * release it could (`UsenetFallbackExhaustedException`).
 */
export interface UsenetFallbackFailure extends UsenetPlaybackError {
  exhausted: boolean;
  lastFailure: UsenetPlaybackError | null;
  budgetExhausted: boolean;
}

/**
 * `UsenetPlayback.fallbackSession` + `prepareWithFallback`: the opened stream and the listed release
 * it came from; rejects with a `UsenetFallbackFailure`.
 */
export const usenetPrepareWithFallback = (
  requestId: string,
  stream: StreamItem,
  shown: StreamItem[],
  season: number | null,
  episode: number | null,
) =>
  invoke<{ prepared: StreamItem; current: StreamItem }>("usenet_prepare_with_fallback", {
    requestId,
    stream,
    shown,
    season,
    episode,
  });

/** `UsenetPlayback.prefetchFirst`: with prefetching on, opens the first Usenet release shown. */
export const usenetPrefetchFirst = (owner: string, streams: StreamItem[], season: number | null, episode: number | null) =>
  invoke<void>("usenet_prefetch_first", { owner, streams, season, episode });
/** `UsenetPlayback.cancelPrefetch`: the screen `owner` no longer needs its prefetched session. */
export const usenetCancelPrefetch = (owner: string) => invoke<void>("usenet_cancel_prefetch", { owner });
