import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { localizedSeasonEpisodeCode } from "./i18n.svelte";
import { t } from "./i18n.svelte";
import { showToast } from "./toast/toast.svelte";
import {
  EVENT_WATCH_PROGRESS,
  playerOpen,
  watchProgressResume,
  type StreamItem,
} from "./api";

type StreamSubtitle = StreamItem["externalSubtitles"][number];

/** Mirror of `nuvio_core::downloads::DownloadItem` (upstream `DownloadItem`). */
export interface DownloadItem {
  id: string;
  contentType: string;
  parentMetaId: string;
  parentMetaType: string;
  videoId: string;
  title: string;
  logo: string | null;
  poster: string | null;
  background: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  episodeTitle: string | null;
  episodeThumbnail: string | null;
  streamTitle: string;
  streamSubtitle: string | null;
  providerName: string;
  providerAddonId: string | null;
  sourceUrl: string;
  sourceHeaders: Record<string, string>;
  sourceResponseHeaders: Record<string, string>;
  torrentSource: {
    infoHash: string;
    fileIdx: number | null;
    filename: string | null;
    trackers: string[];
  } | null;
  subtitleRequests: { url: string; addonId: string; addonName: string }[];
  sourceSubtitles: StreamSubtitle[];
  localFileUri: string | null;
  fileName: string;
  status: "Downloading" | "Paused" | "Completed" | "Failed";
  downloadedBytes: number;
  totalBytes: number | null;
  errorMessage: string | null;
  createdAtEpochMs: number;
  updatedAtEpochMs: number;
}

export interface DownloadTorrentStats {
  connectedPeers: number;
  connectedSeeds: number;
  downloadRateBytesPerSecond: number;
}

export interface DownloadsUiState {
  items: DownloadItem[];
  torrentStats: Record<string, DownloadTorrentStats>;
  queuedTorrentIds: string[];
}

export type DownloadEnqueueResult = "Started" | "Replaced" | "MissingUrl" | "UnsupportedFormat" | "P2pDisabled";

export interface DownloadWatchStatus {
  isWatched: boolean;
  progress: number;
  remainingMs: number;
}

export const DOWNLOAD_TEXT_SEPARATOR = " • ";

export const downloadsStore = $state<{
  items: DownloadItem[];
  loaded: boolean;
  started: boolean;
  hasUnseenCompleted: boolean;
  speeds: Record<string, number>;
  torrentStats: Record<string, DownloadTorrentStats>;
  queuedTorrentIds: string[];
  watchStatuses: Record<string, DownloadWatchStatus>;
}>({
  items: [],
  loaded: false,
  started: false,
  hasUnseenCompleted: false,
  speeds: {},
  torrentStats: {},
  queuedTorrentIds: [],
  watchStatuses: {},
});

let unlisteners: UnlistenFn[] = [];
let speedSamples = new Map<string, { bytes: number; at: number }>();

function formatBytes(bytes: number): string {
  if (bytes <= 0) return `0 ${t("unit_bytes_b")}`;
  const kib = 1024;
  const mib = kib * 1024;
  const gib = mib * 1024;
  if (bytes >= gib) return `${(Math.trunc((bytes / gib) * 10) / 10).toFixed(1)} ${t("unit_bytes_gb")}`;
  if (bytes >= mib) return `${(Math.trunc((bytes / mib) * 10) / 10).toFixed(1)} ${t("unit_bytes_mb")}`;
  if (bytes >= kib) return `${(Math.trunc((bytes / kib) * 10) / 10).toFixed(1)} ${t("unit_bytes_kb")}`;
  return `${bytes} ${t("unit_bytes_b")}`;
}

export { formatBytes as formatDownloadBytes };

export function formatDownloadTimeLeft(remainingMs: number): string {
  const totalMinutes = Math.max(1, Math.trunc(remainingMs / 60_000));
  const hours = Math.trunc(totalMinutes / 60);
  return hours > 0
    ? t("home_continue_watching_hours_minutes_left", hours, totalMinutes % 60)
    : t("home_continue_watching_minutes_left", totalMinutes);
}

export function downloadItemSizeOnDisk(item: DownloadItem): number {
  return item.status === "Completed" ? (item.totalBytes ?? item.downloadedBytes) : item.downloadedBytes;
}

export function downloadItemHasKnownSize(item: DownloadItem): boolean {
  return (item.totalBytes ?? 0) > 0;
}

export function downloadItemProgress(item: DownloadItem): number {
  const total = item.totalBytes && item.totalBytes > 0 ? item.totalBytes : 0;
  if (!total) return 0;
  return Math.min(1, Math.max(0, item.downloadedBytes / total));
}

export function downloadPosterArtwork(item: DownloadItem): string | null {
  return [item.poster, item.background, item.episodeThumbnail].find((value) => value?.trim()) ?? null;
}

export function downloadLandscapeArtwork(item: DownloadItem): string | null {
  return [item.episodeThumbnail, item.background, item.poster].find((value) => value?.trim()) ?? null;
}

export function downloadEpisodeCode(item: DownloadItem): string | null {
  return item.seasonNumber !== null && item.episodeNumber !== null
    ? localizedSeasonEpisodeCode(item.seasonNumber, item.episodeNumber)
    : null;
}

export function downloadEpisodeLabel(item: DownloadItem): string | null {
  const code = downloadEpisodeCode(item);
  if (!code) return null;
  return [code, item.episodeTitle?.trim()].filter(Boolean).join(DOWNLOAD_TEXT_SEPARATOR);
}

export function downloadEpisodeDisplayTitle(item: DownloadItem): string {
  const episode = localizedSeasonEpisodeCode(null, item.episodeNumber);
  return (
    [episode, item.episodeTitle?.trim()].filter(Boolean).join(DOWNLOAD_TEXT_SEPARATOR) || item.title
  );
}

export function sortedForSeriesDownloads(items: DownloadItem[]): DownloadItem[] {
  return [...items].sort((a, b) => {
    const seasonA = a.seasonNumber ?? Number.MAX_SAFE_INTEGER;
    const seasonB = b.seasonNumber ?? Number.MAX_SAFE_INTEGER;
    if (seasonA !== seasonB) return seasonA - seasonB;
    const episodeA = a.episodeNumber ?? Number.MAX_SAFE_INTEGER;
    const episodeB = b.episodeNumber ?? Number.MAX_SAFE_INTEGER;
    if (episodeA !== episodeB) return episodeA - episodeB;
    const titleA = (a.episodeTitle ?? "").trim().toLowerCase();
    const titleB = (b.episodeTitle ?? "").trim().toLowerCase();
    if (titleA !== titleB) return titleA < titleB ? -1 : 1;
    const mainA = a.title.trim().toLowerCase();
    const mainB = b.title.trim().toLowerCase();
    if (mainA !== mainB) return mainA < mainB ? -1 : 1;
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
  });
}

function updateSpeeds(items: DownloadItem[]) {
  const downloading = items.filter((item) => item.status === "Downloading");
  const nextSpeeds: Record<string, number> = { ...downloadsStore.speeds };
  for (const item of downloading) {
    const previous = speedSamples.get(item.id);
    speedSamples.set(item.id, { bytes: item.downloadedBytes, at: item.updatedAtEpochMs });
    if (!previous) continue;
    const elapsedMs = item.updatedAtEpochMs - previous.at;
    const receivedBytes = item.downloadedBytes - previous.bytes;
    if (elapsedMs <= 0 || receivedBytes < 0) continue;
    const bytesPerSecond = Math.trunc((receivedBytes * 1000) / elapsedMs);
    const current = nextSpeeds[item.id];
    nextSpeeds[item.id] = current === undefined ? bytesPerSecond : Math.trunc((current * 7 + bytesPerSecond * 3) / 10);
  }
  const downloadingIds = new Set(downloading.map((item) => item.id));
  for (const id of [...speedSamples.keys()]) {
    if (!downloadingIds.has(id)) speedSamples.delete(id);
  }
  for (const id of Object.keys(nextSpeeds)) {
    if (!downloadingIds.has(id)) delete nextSpeeds[id];
  }
  downloadsStore.speeds = nextSpeeds;
}

function applyState(state: DownloadsUiState) {
  downloadsStore.torrentStats = state.torrentStats ?? {};
  downloadsStore.queuedTorrentIds = state.queuedTorrentIds ?? [];
  applyItems(state.items);
}

function applyItems(items: DownloadItem[]) {
  const previousStatuses = new Map(downloadsStore.items.map((item) => [item.id, item.status]));
  if (
    items.some(
      (item) =>
        item.status === "Completed" &&
        previousStatuses.has(item.id) &&
        previousStatuses.get(item.id) !== "Completed",
    )
  ) {
    downloadsStore.hasUnseenCompleted = true;
  }
  downloadsStore.items = items;
  downloadsStore.loaded = true;
  updateSpeeds(items);
}

export function markDownloadsCompletedSeen() {
  downloadsStore.hasUnseenCompleted = false;
}

async function refreshWatchStatuses() {
  try {
    downloadsStore.watchStatuses = await invoke<Record<string, DownloadWatchStatus>>(
      "downloads_watch_statuses",
    );
  } catch {
    // No active session/profile yet.
  }
}

export async function ensureDownloadsStarted(): Promise<void> {
  if (!downloadsStore.started) {
    downloadsStore.started = true;
    try {
      unlisteners.push(
        await listen<DownloadsUiState>("downloads-state", ({ payload }) => {
          applyItems(payload.items);
          void refreshWatchStatuses();
        }),
      );
      for (const event of [EVENT_WATCH_PROGRESS, "watched"]) {
        unlisteners.push(await listen(event, () => void refreshWatchStatuses()));
      }
    } catch (failure) {
      console.warn("downloads listeners failed", failure);
    }
  }
  await refreshDownloadsState();
}

export async function refreshDownloadsState(): Promise<DownloadsUiState> {
  try {
    const state = await invoke<DownloadsUiState>("downloads_state");
    applyItems(state.items);
    await refreshWatchStatuses();
    return state;
  } catch (failure) {
    console.warn("downloads state failed", failure);
    return {
      items: downloadsStore.items,
      torrentStats: downloadsStore.torrentStats,
      queuedTorrentIds: downloadsStore.queuedTorrentIds,
    };
  }
}

export async function refreshDownloadWatchStatuses(): Promise<void> {
  await refreshWatchStatuses();
}

export function stopDownloadsListeners() {
  for (const stop of unlisteners) stop();
  unlisteners = [];
}

export async function enqueueDownload(request: {
  contentType: string;
  videoId: string;
  parentMetaId: string;
  parentMetaType: string;
  title: string;
  logo: string | null;
  poster: string | null;
  background: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  episodeTitle: string | null;
  episodeThumbnail: string | null;
  stream: StreamItem;
}): Promise<DownloadEnqueueResult> {
  try {
    const result = await invoke<DownloadEnqueueResult>("downloads_enqueue", { request });
    const key =
      result === "Started"
        ? "downloads_enqueue_started"
        : result === "Replaced"
          ? "downloads_enqueue_replaced"
          : result === "MissingUrl"
            ? "downloads_enqueue_missing_url"
            : result === "P2pDisabled"
              ? "downloads_enqueue_p2p_disabled"
              : "downloads_enqueue_unsupported_format";
    showToast(t(key));
    await refreshDownloadsState();
    return result;
  } catch (failure) {
    showToast(String(failure));
    return "UnsupportedFormat";
  }
}

export async function pauseDownload(id: string) {
  applyState(await invoke<DownloadsUiState>("downloads_pause", { downloadId: id }));
}

export async function resumeDownload(id: string) {
  applyState(await invoke<DownloadsUiState>("downloads_resume", { downloadId: id }));
}

export async function retryDownload(id: string) {
  applyState(await invoke<DownloadsUiState>("downloads_retry", { downloadId: id }));
}

export async function pauseAllDownloads() {
  applyState(await invoke<DownloadsUiState>("downloads_pause_all"));
}

export async function resumeAllDownloads() {
  applyState(await invoke<DownloadsUiState>("downloads_resume_all"));
}

export async function cancelDownload(id: string) {
  applyState(await invoke<DownloadsUiState>("downloads_cancel", { downloadId: id }));
}

export async function openDownloadsDirectory(): Promise<boolean> {
  try {
    const opened = await invoke<boolean>("downloads_open_directory");
    if (!opened) showToast(t("downloads_open_directory_failed"));
    return opened;
  } catch {
    showToast(t("downloads_open_directory_failed"));
    return false;
  }
}

export async function downloadsPlayableUri(id: string): Promise<string | null> {
  try {
    return await invoke<string | null>("downloads_playable_uri", { downloadId: id });
  } catch {
    return null;
  }
}

export async function downloadsLocalSubtitles(localVideoUri: string): Promise<StreamSubtitle[]> {
  try {
    return await invoke<StreamSubtitle[]>("downloads_local_subtitles", { localVideoUri });
  } catch {
    return [];
  }
}

export async function findPlayableDownload(
  parentMetaId: string,
  seasonNumber: number | null = null,
  episodeNumber: number | null = null,
  videoId: string | null = null,
): Promise<DownloadItem | null> {
  try {
    const item = await invoke<DownloadItem | null>("downloads_find_playable", {
      parentMetaId,
      seasonNumber,
      episodeNumber,
      videoId,
    });
    if (item) {
      if (!downloadsStore.items.some((existing) => existing.id === item.id)) {
        await refreshDownloadsState();
      }
      return item;
    }
  } catch {
    // Fall through to the loaded in-memory list.
  }
  const normalizedVideo = videoId?.trim() ?? "";
  if (normalizedVideo) {
    const byVideo = downloadsStore.items.find(
      (item) => item.videoId === normalizedVideo && item.status === "Completed",
    );
    if (byVideo) return byVideo;
  }
  const normalizedParent = parentMetaId.trim();
  return (
    downloadsStore.items.find((item) => {
      if (item.status !== "Completed" || item.parentMetaId !== normalizedParent) return false;
      if (seasonNumber !== null && episodeNumber !== null) {
        return item.seasonNumber === seasonNumber && item.episodeNumber === episodeNumber;
      }
      return item.seasonNumber === null && item.episodeNumber === null;
    }) ?? null
  );
}

/** `MainAppContent.openDownloadedItem`: plays the local file with local subtitles + resume. */
export async function openDownloadedItem(
  item: DownloadItem,
  options: {
    startFromBeginning?: boolean;
    startPositionMs?: number | null;
    progressFraction?: number | null;
    /**
     * `launchPlaybackWithDownloadPreference(pauseDescription = …)` (`MainAppContent.kt:1052`): a
     * download opened from Details or Continue Watching keeps the launch's description; the
     * Downloads screen opens it without one (`openDownloadedItem`, `MainAppContent.kt:907`).
     */
    pauseDescription?: string | null;
  } = {},
): Promise<boolean> {
  const localUri = await downloadsPlayableUri(item.id);
  if (!localUri) {
    showToast(t("downloads_error_request_failed"));
    return false;
  }
  const subtitles = await downloadsLocalSubtitles(localUri);
  let resumePosition = options.startPositionMs ?? null;
  let resumeFraction = options.progressFraction ?? null;
  if (resumePosition === null && resumeFraction === null) {
    try {
      const resume = await watchProgressResume(
        item.videoId,
        item.parentMetaId,
        item.seasonNumber,
        item.episodeNumber,
      );
      if (resume.positionMs && resume.positionMs > 0) resumePosition = resume.positionMs;
      else if (resume.progressFraction && resume.progressFraction > 0) {
        resumeFraction = resume.progressFraction;
      }
    } catch {
      // Start from the beginning.
    }
  }
  if (options.startFromBeginning) {
    resumePosition = 0;
    resumeFraction = null;
  }
  try {
    await playerOpen({
      source: localUri,
      title: item.title,
      headers: [],
      externalSubtitles: subtitles,
      startPositionMs: resumePosition && resumePosition > 0 ? resumePosition : undefined,
      startProgressFraction:
        !(resumePosition && resumePosition > 0) && resumeFraction && resumeFraction > 0
          ? resumeFraction
          : undefined,
      progress: {
        contentType: item.contentType,
        parentMetaId: item.parentMetaId,
        parentMetaType: item.parentMetaType,
        videoId: item.videoId,
        title: item.title,
        imdbId: null,
        logo: item.logo,
        poster: item.poster,
        background: item.background,
        seasonNumber: item.seasonNumber,
        episodeNumber: item.episodeNumber,
        episodeTitle: item.episodeTitle,
        episodeThumbnail: item.episodeThumbnail,
        providerName: item.providerName,
        providerAddonId: item.providerAddonId,
        lastStreamTitle: item.streamTitle,
        lastStreamSubtitle: item.streamSubtitle,
        pauseDescription: options.pauseDescription ?? null,
        lastSourceUrl: localUri,
      },
    });
    return true;
  } catch (failure) {
    showToast(String(failure));
    return false;
  }
}

export function downloadWatchStatusText(status: DownloadWatchStatus | undefined): string | null {
  if (!status) return null;
  if (status.isWatched) return t("episodes_cd_watched");
  if (status.remainingMs > 0) return formatDownloadTimeLeft(status.remainingMs);
  if (status.progress > 0) {
    return t("home_continue_watching_watched", `${Math.trunc(status.progress * 100)}%`);
  }
  return null;
}

export function downloadTorrentStatusText(item: DownloadItem): string {
  if (downloadsStore.queuedTorrentIds.includes(item.id)) return t("downloads_torrent_waiting");
  const stats = downloadsStore.torrentStats[item.id];
  if (!stats || stats.connectedPeers <= 0) return t("player_torrent_connecting_peers");
  return t("player_torrent_peer_info", stats.connectedSeeds, stats.connectedPeers);
}

export function downloadActiveStatusText(item: DownloadItem, speed: number | undefined): string {
  const total = item.totalBytes && item.totalBytes > 0 ? item.totalBytes : null;
  const transferred = total
    ? `${formatBytes(item.downloadedBytes)} / ${formatBytes(total)}`
    : formatBytes(item.downloadedBytes);
  if (item.status === "Paused") return t("downloads_status_paused", transferred);
  if (item.status === "Failed") return item.errorMessage?.trim() || t("downloads_status_failed");
  const percent = `${Math.trunc(downloadItemProgress(item) * 100)}%`;
  const speedBytes = speed && speed > 0 ? speed : null;
  if (speedBytes === null) {
    return total
      ? [percent, transferred].join(DOWNLOAD_TEXT_SEPARATOR)
      : t("downloads_status_downloading", transferred);
  }
  const speedText = t("downloads_speed", formatBytes(speedBytes));
  if (!total) return [transferred, speedText].join(DOWNLOAD_TEXT_SEPARATOR);
  const remaining = Math.max(0, total - item.downloadedBytes);
  const timeLeft = formatDownloadTimeLeft((remaining * 1000) / speedBytes);
  return [percent, speedText, timeLeft].join(DOWNLOAD_TEXT_SEPARATOR);
}

export function toggleDownloadTransfer(item: DownloadItem) {
  if (item.status === "Downloading") void pauseDownload(item.id);
  else if (item.status === "Paused") void resumeDownload(item.id);
  else if (item.status === "Failed") void retryDownload(item.id);
}
