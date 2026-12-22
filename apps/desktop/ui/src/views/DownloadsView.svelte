<script lang="ts">
  import { useBackHandler } from "../lib/backHandler.svelte";
  import { onMount, untrack } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "../lib/Icon.svelte";
  import { imageUrl } from "../lib/api";
  import {
    DOWNLOAD_TEXT_SEPARATOR,
    cancelDownload,
    downloadActiveStatusText,
  downloadTorrentStatusText,
    downloadEpisodeCode,
    downloadEpisodeDisplayTitle,
    downloadEpisodeLabel,
    downloadItemHasKnownSize,
    downloadItemProgress,
    downloadItemSizeOnDisk,
    downloadLandscapeArtwork,
    downloadPosterArtwork,
    downloadWatchStatusText,
    downloadsStore,
    ensureDownloadsStarted,
    formatDownloadBytes,
    markDownloadsCompletedSeen,
    openDownloadsDirectory,
    pauseAllDownloads,
    refreshDownloadWatchStatuses,
    resumeAllDownloads,
    sortedForSeriesDownloads,
    toggleDownloadTransfer,
    type DownloadItem,
  } from "../lib/downloads.svelte";
  import DialogButton from "../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../lib/dialog/DialogSurface.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import NuvioDesktopVerticalScrollbar from "../lib/NuvioDesktopVerticalScrollbar.svelte";
  import NuvioModalBottomSheet from "../lib/NuvioModalBottomSheet.svelte";
  import { extractIds, resolveCustomPoster } from "../lib/customPoster";
  import { customPosterPatternFor, ensureCustomPosterLoaded } from "../lib/customPosterSettings.svelte";
  import type { PosterCardStyle } from "../lib/theme";

  let {
    onBack,
    onOpenDownload,
    onOpenDetails,
    initialShowId = null,
    posterStyle = null,
  }: {
    onBack: () => void;
    onOpenDownload: (item: DownloadItem) => void;
    onOpenDetails: (item: DownloadItem) => void;
    initialShowId?: string | null;
    /** `rememberPosterCardStyleUiState()`: the corner radius of posters and thumbnails. */
    posterStyle?: PosterCardStyle | null;
  } = $props();

  let scroller = $state<HTMLElement | null>(null);
  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);
  // `rememberLibraryPosterPattern()`: the custom poster pattern when the Library screen uses it.
  const posterPattern = $derived(customPosterPatternFor("library"));

  let selectedShowId = $state<string | null>(untrack(() => initialShowId));
  let actionsItemId = $state<string | null>(null);
  let deleteItemId = $state<string | null>(null);
  let artworkErrors = $state<Record<string, boolean>>({});

  const items = $derived(downloadsStore.items);
  const activeItems = $derived(items.filter((item) => item.status !== "Completed"));
  const completedItems = $derived(items.filter((item) => item.status === "Completed"));
  const selectedShowTitle = $derived(
    selectedShowId
      ? items.find((item) => item.seasonNumber !== null && item.episodeNumber !== null && item.parentMetaId === selectedShowId)?.title
      : null,
  );
  const actionsItem = $derived(actionsItemId ? items.find((item) => item.id === actionsItemId) ?? null : null);
  const deleteItem = $derived(deleteItemId ? items.find((item) => item.id === deleteItemId) ?? null : null);

  onMount(() => {
    void ensureDownloadsStarted().then(() => refreshDownloadWatchStatuses());
    void ensureCustomPosterLoaded().catch(() => undefined);
  });

  $effect(() => {
    void completedItems.length;
    markDownloadsCompletedSeen();
  });

  $effect(() => {
    if (
      downloadsStore.loaded &&
      selectedShowId &&
      !items.some((item) => item.parentMetaId === selectedShowId)
    ) {
      selectedShowId = null;
    }
  });

  function poster(item: DownloadItem): string | null {
    return downloadPosterArtwork(item);
  }

  /** `DownloadPoster`: the custom poster (`DownloadItem.customPosterUrl`) before the original. */
  function customPoster(item: DownloadItem): string | null {
    if (!posterPattern.trim()) return null;
    return resolveCustomPoster(
      posterPattern,
      extractIds(item.parentMetaId),
      item.parentMetaType.toLowerCase() === "movie" ? "movie" : "series",
    );
  }

  let customPosterErrors = $state<Record<string, boolean>>({});

  function posterSource(item: DownloadItem): string | null {
    const custom = customPoster(item);
    if (custom && !customPosterErrors[item.id]) return custom;
    return poster(item);
  }

  function posterFailed(item: DownloadItem) {
    if (customPoster(item) && !customPosterErrors[item.id]) customPosterErrors[item.id] = true;
    else artworkErrors[item.id] = true;
  }

  function landscape(item: DownloadItem): string | null {
    return downloadLandscapeArtwork(item);
  }

  function imageFailed(id: string) {
    return artworkErrors[id] === true;
  }

  function headerBack() {
    if (selectedShowId) selectedShowId = null;
    else onBack();
  }

  // `DownloadsScreen.kt:108-110`: back from a show page returns to the downloads root; the
  // actions sheet, when open, is dismissed first.
  useBackHandler(() => selectedShowId !== null, () => (selectedShowId = null));
  useBackHandler(() => actionsItemId !== null, () => (actionsItemId = null));

  function watchStatus(item: DownloadItem) {
    return downloadsStore.watchStatuses[item.id];
  }

  interface DownloadedEntry {
    key: string;
    addedAt: number;
    kind: "movie" | "show";
    item?: DownloadItem;
    episodes?: DownloadItem[];
    downloadingCount?: number;
  }

  const downloadedEntries = $derived.by((): DownloadedEntry[] => {
    const completed = items.filter((item) => item.status === "Completed");
    const downloadingByShow = new Map<string, number>();
    for (const item of items) {
      if (item.seasonNumber !== null && item.episodeNumber !== null && item.status !== "Completed") {
        downloadingByShow.set(item.parentMetaId, (downloadingByShow.get(item.parentMetaId) ?? 0) + 1);
      }
    }
    const movies: DownloadedEntry[] = completed
      .filter((item) => item.seasonNumber === null || item.episodeNumber === null)
      .map((item) => ({ key: item.id, addedAt: item.createdAtEpochMs, kind: "movie", item }));
    const showsById = new Map<string, DownloadItem[]>();
    for (const item of completed) {
      if (item.seasonNumber !== null && item.episodeNumber !== null) {
        const list = showsById.get(item.parentMetaId) ?? [];
        list.push(item);
        showsById.set(item.parentMetaId, list);
      }
    }
    const shows: DownloadedEntry[] = [...showsById.entries()].map(([showId, episodes]) => {
      const sorted = sortedForSeriesDownloads(episodes);
      return {
        key: `show:${showId}`,
        addedAt: Math.max(...sorted.map((episode) => episode.createdAtEpochMs)),
        kind: "show",
        episodes: sorted,
        downloadingCount: downloadingByShow.get(showId) ?? 0,
      };
    });
    return [...movies, ...shows].sort((a, b) => b.addedAt - a.addedAt);
  });

  const showEpisodes = $derived(
    selectedShowId
      ? sortedForSeriesDownloads(
          items.filter(
            (item) =>
              item.seasonNumber !== null &&
              item.episodeNumber !== null &&
              item.parentMetaId === selectedShowId,
          ),
        )
      : [],
  );

  const showSeasons = $derived.by(() => {
    const groups = new Map<number, DownloadItem[]>();
    for (const episode of showEpisodes) {
      const season = episode.seasonNumber ?? 0;
      const list = groups.get(season) ?? [];
      list.push(episode);
      groups.set(season, list);
    }
    return [...groups.entries()].sort(([a], [b]) => a - b);
  });

  const totalSize = $derived(items.reduce((sum, item) => sum + downloadItemSizeOnDisk(item), 0));
  const titleCount = $derived(new Set(items.map((item) => item.parentMetaId)).size);
  const activeActionText = $derived.by(() => {
    if (activeItems.length < 2) return null;
    if (activeItems.some((item) => item.status === "Downloading")) return t("downloads_pause_all");
    if (activeItems.some((item) => item.status === "Paused")) return t("downloads_resume_all");
    return null;
  });

  function toggleAllActive() {
    if (activeItems.some((item) => item.status === "Downloading")) void pauseAllDownloads();
    else void resumeAllDownloads();
  }

  function deleteName(item: DownloadItem): string {
    return [item.title, downloadEpisodeCode(item)].filter(Boolean).join(" ");
  }

  async function openDirectory() {
    await openDownloadsDirectory();
  }

  function toggleActionItem(item: DownloadItem) {
    toggleDownloadTransfer(item);
  }

  function playActionItem(item: DownloadItem) {
    actionsItemId = null;
    onOpenDownload(item);
  }

  function detailsActionItem(item: DownloadItem) {
    actionsItemId = null;
    onOpenDetails(item);
  }

  function deleteActionItem(item: DownloadItem) {
    deleteItemId = item.id;
    actionsItemId = null;
  }

  async function confirmDelete() {
    if (!deleteItem) return;
    const id = deleteItem.id;
    deleteItemId = null;
    await cancelDownload(id);
  }

  function showActionLabel(item: DownloadItem): string {
    switch (item.status) {
      case "Downloading":
        return t("compose_action_pause");
      case "Paused":
        return t("action_resume");
      case "Failed":
        return t("action_retry");
      default:
        return t("action_play");
    }
  }

  function showActionIcon(item: DownloadItem): "pause" | "download" | "refresh" {
    if (item.status === "Downloading") return "pause";
    if (item.status === "Failed") return "refresh";
    return "download";
  }
</script>

<!-- `DownloadsScreen` (`DownloadsScreen.kt`): a `NuvioScreen` (16 dp sides, 10 dp top, 18 dp
     bottom, 12 dp between items, desktop scrollbar) whose sticky header is `NuvioScreenHeader`. -->
<div class="downloads-screen" data-compose-route style:--download-radius="{radius}px">
  <div class="scroll" bind:this={scroller}>
    <!-- `NuvioScreenHeader`: back + displayLarge title, the fullscreen action and the folder
         action, on the screen background, 4 dp under it. -->
    <header class="header">
      <div class="leading">
        <button type="button" class="icon-button" aria-label={t("action_back")} title={t("action_back")} onclick={headerBack}>
          <Icon name="arrowBack" size={24} />
        </button>
        <h1 class="title">
          {selectedShowId === null
            ? t("compose_settings_root_downloads_title")
            : (selectedShowTitle ?? t("downloads_show_downloads"))}
        </h1>
      </div>
      <div class="actions">
        <FullscreenActionButton size={48} iconSize={24} />
        <button
          type="button"
          class="icon-button folder"
          aria-label={t("downloads_open_directory")}
          title={t("downloads_open_directory")}
          onclick={() => void openDirectory()}
        >
          <Icon name="folder" size={24} />
        </button>
      </div>
    </header>

    {#if selectedShowId === null}
      {#if items.length === 0}
        {@render emptyState(t("downloads_empty_title"), t("downloads_empty_message"))}
      {:else}
        <p class="summary">
          {[t("downloads_titles", titleCount), formatDownloadBytes(totalSize)].join(DOWNLOAD_TEXT_SEPARATOR)}
        </p>
        {#if activeItems.length > 0}
          <div class="section-header">
            <span class="section-label">{t("downloads_section_active")}</span>
            {#if activeActionText}
              <button type="button" class="section-action" onclick={toggleAllActive}>{activeActionText}</button>
            {/if}
          </div>
          {#each activeItems as item (item.id)}
            {@render activeRow(item, false)}
          {/each}
        {/if}
        {#if downloadedEntries.length > 0}
          <div class="section-header">
            <span class="section-label">{t("downloads_section_downloaded")}</span>
          </div>
          {#each downloadedEntries as entry (entry.key)}
            {#if entry.kind === "movie" && entry.item}
              {@const item = entry.item}
              {@const status = downloadWatchStatusText(watchStatus(item))}
              <button
                type="button"
                class="row"
                onclick={() => onOpenDownload(item)}
                oncontextmenu={(event) => {
                  event.preventDefault();
                  actionsItemId = item.id;
                }}
              >
                {@render posterArt(item)}
                <span class="row-main">
                  <span class="row-title">{item.title}</span>
                  <span class="row-subtitle">
                    {[t("media_movie"), formatDownloadBytes(downloadItemSizeOnDisk(item))].join(DOWNLOAD_TEXT_SEPARATOR)}
                  </span>
                  {#if status}<span class="row-status">{status}</span>{/if}
                </span>
                {@render moreButton(item)}
              </button>
            {:else if entry.kind === "show" && entry.episodes}
              {@const episodes = entry.episodes}
              {@const cover = episodes[0]}
              <button type="button" class="row" onclick={() => (selectedShowId = cover.parentMetaId)}>
                {@render posterArt(cover)}
                <span class="row-main">
                  <span class="row-title">{cover.title}</span>
                  <span class="row-subtitle">
                    {[
                      t("media_series"),
                      t("downloads_episodes", episodes.length),
                      formatDownloadBytes(episodes.reduce((sum, episode) => sum + downloadItemSizeOnDisk(episode), 0)),
                    ].join(DOWNLOAD_TEXT_SEPARATOR)}
                  </span>
                  {#if (entry.downloadingCount ?? 0) > 0}
                    <span class="row-status">{t("downloads_downloading_count", entry.downloadingCount ?? 0)}</span>
                  {/if}
                </span>
                <!-- `KeyboardArrowRight` in textMuted with 12 dp on each side. -->
                <span class="chevron"><Icon name="keyboardArrowRight" size={24} /></span>
              </button>
            {/if}
          {/each}
        {/if}
      {/if}
    {:else if showEpisodes.length === 0}
      {@render emptyState(t("downloads_empty_title"), null)}
    {:else}
      {@const watchedCount = showEpisodes.filter((item) => watchStatus(item)?.isWatched).length}
      <p class="summary">
        {[
          t("downloads_episodes", showEpisodes.length),
          formatDownloadBytes(showEpisodes.reduce((sum, item) => sum + downloadItemSizeOnDisk(item), 0)),
          watchedCount > 0 ? t("downloads_watched_count", watchedCount) : null,
        ]
          .filter(Boolean)
          .join(DOWNLOAD_TEXT_SEPARATOR)}
      </p>
      {#each showSeasons as [season, seasonEpisodes] (season)}
        <div class="section-header">
          <span class="section-label">{season === 0 ? t("episodes_specials") : t("episodes_season", season)}</span>
          <span class="section-detail">
            {[
              t("downloads_episodes", seasonEpisodes.length),
              formatDownloadBytes(seasonEpisodes.reduce((sum, item) => sum + downloadItemSizeOnDisk(item), 0)),
            ].join(DOWNLOAD_TEXT_SEPARATOR)}
          </span>
        </div>
        {#each seasonEpisodes as item (item.id)}
          {#if item.status === "Completed"}
            {@const status = downloadWatchStatusText(watchStatus(item))}
            <button
              type="button"
              class="row"
              onclick={() => onOpenDownload(item)}
              oncontextmenu={(event) => {
                event.preventDefault();
                actionsItemId = item.id;
              }}
            >
              {@render thumbnail(item, watchStatus(item)?.progress ?? 0)}
              <span class="row-main">
                <span class="row-title">{downloadEpisodeDisplayTitle(item)}</span>
                <span class="row-subtitle">
                  {[formatDownloadBytes(downloadItemSizeOnDisk(item)), status].filter(Boolean).join(DOWNLOAD_TEXT_SEPARATOR)}
                </span>
              </span>
              {@render moreButton(item)}
            </button>
          {:else}
            {@render activeRow(item, true)}
          {/if}
        {/each}
      {/each}
    {/if}
  </div>
  <NuvioDesktopVerticalScrollbar target={scroller} />

  {#if actionsItem}
    {@const item = actionsItem}
    {@const meta = [
      downloadItemSizeOnDisk(item) > 0 ? formatDownloadBytes(downloadItemSizeOnDisk(item)) : null,
      item.providerName.trim() || null,
    ]
      .filter(Boolean)
      .join(DOWNLOAD_TEXT_SEPARATOR)}
    <!-- `DownloadActionSheet`: `DownloadSheetHeader`, `NuvioBottomSheetDivider` and the
         `NuvioBottomSheetActionRow`s; every action dismisses the sheet. -->
    <NuvioModalBottomSheet label={item.title} onDismissRequest={() => (actionsItemId = null)}>
      <div class="sheet">
        <div class="sheet-header">
          {@render posterArt(item)}
          <div class="sheet-copy">
            <span class="sheet-title">{item.title}</span>
            {#if downloadEpisodeLabel(item)}
              <span class="sheet-subtitle">{downloadEpisodeLabel(item)}</span>
            {/if}
            <span class="sheet-meta">{meta}</span>
          </div>
        </div>
        <div class="sheet-divider"></div>
        {#if item.status === "Completed"}
          {@render sheetAction("play", (watchStatus(item)?.progress ?? 0) > 0 ? t("action_resume") : t("action_play"), () =>
            playActionItem(item),
          )}
        {:else}
          {@render sheetAction(showActionIcon(item), showActionLabel(item), () => {
            toggleActionItem(item);
            actionsItemId = null;
          })}
        {/if}
        {@render sheetAction("info", t("cw_action_go_to_details"), () => detailsActionItem(item))}
        {@render sheetAction("deleteOutline", t("action_delete"), () => deleteActionItem(item))}
      </div>
    </NuvioModalBottomSheet>
  {/if}

  {#if deleteItem}
    <div class="dialog-layer">
      <DialogSurface
        title={t("downloads_delete_title", deleteName(deleteItem))}
        onDismissRequest={() => (deleteItemId = null)}
      >
        <p class="dialog-message">
          {downloadItemSizeOnDisk(deleteItem) > 0
            ? t("downloads_delete_message", formatDownloadBytes(downloadItemSizeOnDisk(deleteItem)))
            : t("action_delete_confirm_message")}
        </p>
        <DialogButtons>
          <DialogButton text={t("action_cancel")} onclick={() => (deleteItemId = null)} />
          <DialogButton text={t("action_delete")} style="destructive" onclick={() => void confirmDelete()} />
        </DialogButtons>
      </DialogSurface>
    </div>
  {/if}
</div>

{#snippet emptyState(title: string, message: string | null)}
  <!-- `DownloadsEmptyState`: 64 dp `surfaceCard` circle with the 32 dp download icon, titleMedium,
       bodyMedium textMuted; 24 × 64 dp padding, 8 dp apart. -->
  <div class="empty">
    <span class="empty-icon"><Icon name="download" size={32} /></span>
    <p class="empty-title">{title}</p>
    {#if message}<p class="empty-message">{message}</p>{/if}
  </div>
{/snippet}

{#snippet posterArt(item: DownloadItem)}
  <!-- `DownloadPoster`: a 48 dp `NuvioPosterCard` (2:3, poster corner radius, `surface`), the
       title in titleMedium textMuted when there is no artwork. -->
  {@const source = posterSource(item)}
  <span class="poster">
    {#if source && !imageFailed(item.id)}
      <img src={imageUrl(source)} alt="" onerror={() => posterFailed(item)} />
    {:else}
      <span class="poster-title">{item.title}</span>
    {/if}
  </span>
{/snippet}

{#snippet thumbnail(item: DownloadItem, progress: number)}
  <!-- `DownloadThumbnail`: 96 dp 16:9 on `surfaceCard`, the 20 dp `Movie` icon without artwork,
       a 3 dp `NuvioProgressBar` 4 dp inside the bottom edge. -->
  <span class="thumb">
    {#if landscape(item) && !imageFailed(item.id)}
      <img src={imageUrl(landscape(item))} alt="" onerror={() => (artworkErrors[item.id] = true)} />
    {:else}
      <Icon name="movie" size={20} />
    {/if}
    {#if progress > 0}
      <span class="watch-progress"><span style:width="{Math.min(1, progress) * 100}%"></span></span>
    {/if}
  </span>
{/snippet}

{#snippet moreButton(item: DownloadItem)}
  <span
    role="button"
    tabindex="0"
    class="icon-button more"
    aria-label={t("details_actions_menu_label")}
    title={t("details_actions_menu_label")}
    onclick={(event) => {
      event.stopPropagation();
      actionsItemId = item.id;
    }}
    onkeydown={(event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        event.stopPropagation();
        actionsItemId = item.id;
      }
    }}
  >
    <Icon name="moreVert" size={24} />
  </span>
{/snippet}

{#snippet activeRow(item: DownloadItem, inShowPage: boolean)}
  <!-- `ActiveDownloadRow`: the episode title on a show page; elsewhere the title with
       `episodeLabel()` under it. The footer is the status (`danger` when failed) and, for a
       downloading torrent, the peers line. -->
  {@const label = inShowPage ? null : downloadEpisodeLabel(item)}
  {@const downloading = item.status === "Downloading"}
  <button
    type="button"
    class="row"
    onclick={() => (actionsItemId = item.id)}
    oncontextmenu={(event) => {
      event.preventDefault();
      actionsItemId = item.id;
    }}
  >
    {@render thumbnail(item, 0)}
    <span class="row-main">
      <span class="row-title">{inShowPage ? downloadEpisodeDisplayTitle(item) : item.title}</span>
      {#if label}<span class="row-subtitle">{label}</span>{/if}
      <span class="row-status" class:failed={item.status === "Failed"}>
        {downloadActiveStatusText(item, downloadsStore.speeds[item.id])}
      </span>
      {#if item.torrentSource && downloading}
        <span class="row-status">{downloadTorrentStatusText(item)}</span>
      {/if}
    </span>
    <!-- `TransferButton`: an `IconButton` with the 32 dp ring (2 dp `borderStrong` track, the
         accent gradient while downloading, textMuted otherwise; indeterminate while the size is
         unknown) and the 16 dp pause/download icon; Retry in `danger` when failed. -->
    <span
      role="button"
      tabindex="0"
      class="icon-button transfer"
      class:failed={item.status === "Failed"}
      aria-label={showActionLabel(item)}
      title={showActionLabel(item)}
      onclick={(event) => {
        event.stopPropagation();
        toggleDownloadTransfer(item);
      }}
      onkeydown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          event.stopPropagation();
          toggleDownloadTransfer(item);
        }
      }}
    >
      {#if item.status === "Failed"}
        <Icon name="refresh" size={24} />
      {:else}
        <span class="ring-box">
          <span
            class="ring"
            class:downloading
            class:indeterminate={downloading && !downloadItemHasKnownSize(item)}
            style:--progress={downloadItemProgress(item)}
          ></span>
          <Icon name={downloading ? "pause" : "download"} size={16} />
        </span>
      {/if}
    </span>
  </button>
{/snippet}

{#snippet sheetAction(icon: "play" | "pause" | "download" | "refresh" | "info" | "deleteOutline", title: string, run: () => void)}
  <button type="button" class="sheet-action" onclick={run}>
    <span class="sheet-action-icon"><Icon name={icon} size={24} /></span>
    <span class="sheet-action-title">{title}</span>
  </button>
{/snippet}

<style>
  .downloads-screen {
    position: relative;
    width: 100%;
    height: 100vh;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }

  /* `NuvioScreen`: `screenTop` 10 dp, `screenHorizontal` 16 dp, `screenBottom` 18 dp, `listGap`
     12 dp; the list fills the width. */
  .scroll {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    overflow-y: auto;
    padding: 10px 16px 18px;
    scrollbar-width: none;
  }

  .scroll::-webkit-scrollbar {
    display: none;
  }

  /* `stickyHeader { NuvioScreenHeader }`: on the background, 4 dp under the row, bottom aligned. */
  .header {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    flex: none;
    align-items: flex-end;
    justify-content: space-between;
    padding-bottom: 4px;
    background: var(--nuvio-bg);
  }

  .leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  /* displayLarge: 38 / 42 Bold, -1.2 sp. */
  .title {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
  }

  /* Material 3 `IconButton`: 48 dp target, 40 dp state layer. */
  .icon-button {
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 4px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    background-clip: content-box;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  /* The folder `Icon` sets no tint and `NuvioScreenHeader` provides no `LocalContentColor`, so it
     draws in Compose's default black, as the official app shows it (LXV-27). */
  .icon-button.folder {
    color: #000;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background-color: var(--nuvio-overlay-hover);
  }

  .icon-button:focus-visible,
  .row:focus-visible,
  .section-action:focus-visible,
  .sheet-action:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* `SummaryText`: bodyMedium textSecondary. */
  .summary {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `SectionHeader`: 8 dp above; `NuvioSectionLabel` (labelMedium Bold textMuted) and the
     titleMedium accent `NuvioActionLabel` or the bodySm textMuted detail. */
  .section-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 8px;
  }

  .section-label {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }

  .section-action {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .section-detail {
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 64px 24px;
    text-align: center;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    margin-bottom: 8px;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  .empty-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .empty-message {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `DownloadRow`: full width, 12 dp apart, vertically centred, no padding of its own. */
  .row {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .thumb {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 96px;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--download-radius);
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  .thumb img,
  .poster img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* `NuvioProgressBar(height = 3 dp)`: chip-shaped, `playerTimelineTrack` behind the accent. */
  .watch-progress {
    position: absolute;
    right: 4px;
    bottom: 4px;
    left: 4px;
    height: 3px;
    overflow: hidden;
    border-radius: 999px;
    background: rgb(255 255 255 / 30%);
  }

  .watch-progress > span {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--nuvio-accent);
  }

  .poster {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border-radius: var(--download-radius);
    background: var(--nuvio-surface);
  }

  .poster-title {
    display: -webkit-box;
    padding: 0 14px;
    overflow: hidden;
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .row-main {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  /* titleMedium textPrimary; bodySm textSecondary; `StatusText` bodySm textMuted (danger). */
  .row-title,
  .row-subtitle,
  .row-status {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-title {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .row-subtitle,
  .row-status {
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .row-subtitle {
    color: var(--nuvio-text-secondary);
  }

  .row-status {
    color: var(--nuvio-text-muted);
  }

  .row-status.failed,
  .transfer.failed {
    color: var(--nuvio-danger);
  }

  .more {
    color: var(--nuvio-text-secondary);
  }

  .chevron {
    display: grid;
    flex: none;
    place-items: center;
    padding: 0 12px;
    color: var(--nuvio-text-muted);
  }

  .ring-box {
    position: relative;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
  }

  /* The 2 dp `borderStrong` track drawn behind the indicator. */
  .ring-box::before,
  .ring {
    position: absolute;
    inset: 0;
    border-radius: 50%;
  }

  .ring-box::before {
    content: "";
    border: 2px solid #3a4040;
  }

  .ring {
    --ring-mask: radial-gradient(farthest-side, transparent calc(100% - 2px), #000 calc(100% - 2px));
    background: var(--nuvio-text-muted);
    mask:
      conic-gradient(#000 calc(var(--progress) * 1turn), transparent 0),
      var(--ring-mask);
    mask-composite: intersect;
  }

  /* `gradientMask(accentBrush())`: the accent gradient while downloading. */
  .ring.downloading {
    background: var(--nuvio-accent-gradient);
  }

  .ring.indeterminate {
    mask:
      conic-gradient(#000 0.25turn, transparent 0),
      var(--ring-mask);
    mask-composite: intersect;
    animation: ring-spin 1.2s linear infinite;
  }

  @keyframes ring-spin {
    to {
      transform: rotate(1turn);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ring.indeterminate {
      animation: none;
    }
  }

  /* `DownloadActionSheet`: `screenHorizontal` under the actions. */
  .sheet {
    display: flex;
    flex-direction: column;
    padding-bottom: 16px;
  }

  /* `DownloadSheetHeader`: 16 × 14 dp padding, 14 dp gap; titleLarge (2 lines), bodyMedium
     textSecondary, bodySm textMuted, 4 dp apart. */
  .sheet-header {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
  }

  .sheet-copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .sheet-title {
    display: -webkit-box;
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .sheet-subtitle,
  .sheet-meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sheet-subtitle {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .sheet-meta {
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  /* `NuvioBottomSheetDivider`. */
  .sheet-divider {
    height: 1px;
    margin: 0 16px;
    background: var(--nuvio-border);
  }

  /* `NuvioBottomSheetActionRow`. */
  .sheet-action {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 56px;
    margin: 0 8px;
    padding: 8px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .sheet-action:hover {
    background: var(--nuvio-overlay-hover);
  }

  .sheet-action-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    color: var(--nuvio-accent);
  }

  .sheet-action-title {
    flex: 1;
    overflow: hidden;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dialog-layer {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgb(0 0 0 / 55%);
  }

  .dialog-message {
    margin: 0 0 16px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
  }
</style>
