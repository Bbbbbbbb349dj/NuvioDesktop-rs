import {
  playerOpen,
  type CloudLibraryFile,
  type CloudLibraryItem,
  type ContinueWatchingItem,
} from "./api";
import {
  CLOUD_LIBRARY_CONTENT_TYPE,
  cloudLibraryPlaybackVideoId,
  cloudLibraryProviderPosterUrl,
  cloudLibraryStableKey,
  findCloudPlaybackTargetForProgressResult,
  resolveCloudLibraryPlayback,
} from "./cloudLibrary.svelte";
import { t } from "./i18n.svelte";
import { showToast } from "./toast/toast.svelte";

// Port of `launchCloudLibraryFile` and the cloud branches of `openContinueWatching` /
// `onCloudFilePlay` in `MainAppContent.kt`.

export async function launchCloudLibraryFile(
  item: CloudLibraryItem,
  file: CloudLibraryFile,
  options: {
    resumePositionMs?: number | null;
    resumeProgressFraction?: number | null;
    startFromBeginning?: boolean;
  } = {},
): Promise<boolean> {
  let resolved;
  try {
    resolved = await resolveCloudLibraryPlayback(item, file);
  } catch (failure) {
    console.warn("cloud library resolve failed", failure);
    return false;
  }
  if (resolved.status !== "success") return false;
  const playbackTitle =
    resolved.filename?.trim() || file.name.trim() || item.name.trim();
  const streamSubtitle = item.name.trim() !== playbackTitle ? item.name : null;
  const poster = cloudLibraryProviderPosterUrl(item.providerId);
  const startFromBeginning = options.startFromBeginning ?? false;
  const positionMs = startFromBeginning ? 0 : (options.resumePositionMs ?? 0);
  const progressFraction = startFromBeginning
    ? undefined
    : options.resumeProgressFraction !== null && options.resumeProgressFraction !== undefined
      ? options.resumeProgressFraction
      : undefined;
  try {
    await playerOpen({
      source: resolved.url,
      title: playbackTitle,
      headers: [],
      startPositionMs: positionMs,
      startProgressFraction: progressFraction,
      progress: {
        contentType: CLOUD_LIBRARY_CONTENT_TYPE,
        parentMetaId: cloudLibraryStableKey(item),
        parentMetaType: CLOUD_LIBRARY_CONTENT_TYPE,
        videoId: cloudLibraryPlaybackVideoId(item, file),
        title: playbackTitle,
        imdbId: null,
        logo: null,
        poster,
        background: null,
        seasonNumber: null,
        episodeNumber: null,
        episodeTitle: null,
        episodeThumbnail: null,
        providerName: item.providerName,
        providerAddonId: `cloud:${item.providerId}`,
        lastStreamTitle: playbackTitle,
        lastStreamSubtitle: streamSubtitle,
        pauseDescription: null,
        lastSourceUrl: resolved.url,
      },
    });
  } catch (failure) {
    console.warn("cloud library playback failed", failure);
    return false;
  }
  return true;
}

export async function playCloudContinueWatching(
  item: ContinueWatchingItem,
  startFromBeginning: boolean,
): Promise<void> {
  const lookup = await findCloudPlaybackTargetForProgressResult(
    item.parentMetaId,
    item.videoId,
  );
  switch (lookup.status) {
    case "found": {
      const launched = await launchCloudLibraryFile(lookup.target.item, lookup.target.file, {
        resumePositionMs: item.resumePositionMs,
        resumeProgressFraction: item.resumeProgressFraction,
        startFromBeginning,
      });
      if (!launched) showToast(t("cloud_library_play_failed"));
      return;
    }
    case "disabled":
      showToast(t("cloud_library_play_disabled"));
      return;
    case "notConnected": {
      const providerName = lookup.providerName?.trim();
      showToast(
        providerName
          ? t("cloud_library_play_provider_not_connected", providerName)
          : t("cloud_library_play_not_connected"),
      );
      return;
    }
    case "notFound":
      showToast(t("cloud_library_play_failed"));
      return;
  }
}
