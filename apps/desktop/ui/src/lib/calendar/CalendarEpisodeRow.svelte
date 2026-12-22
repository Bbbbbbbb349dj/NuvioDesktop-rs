<script lang="ts">
  import { imageUrl } from "../api";
  import { t } from "../i18n.svelte";
  import CalendarEpisodeStatus from "./CalendarEpisodeStatus.svelte";
  import type { CalendarEntryView } from "./CalendarModels";

  // `CalendarEpisodeRow` / `EntryArtwork` (`CalendarEpisodeRow.kt`): a 12 dp rounded row with a
  // 16:9 thumbnail (default 128 dp; 104 dp in the day list/agenda), title, code + title and badge.
  let {
    entry,
    todayIso,
    blurUnwatched,
    useEpisodeThumbnails,
    onClick,
    thumbnailWidth = 128,
    class: className = "",
  }: {
    entry: CalendarEntryView;
    todayIso: string;
    blurUnwatched: boolean;
    useEpisodeThumbnails: boolean;
    onClick: () => void;
    thumbnailWidth?: number;
    class?: string;
  } = $props();

  /** `CalendarEntry.artworkUrl` (`CalendarEpisodeRow.kt`). */
  function artworkUrl(entry: CalendarEntryView, useEpisodeThumbnails: boolean): string | null {
    if (useEpisodeThumbnails) {
      return entry.episode.thumbnail ?? entry.background ?? entry.poster;
    }
    return entry.background ?? entry.poster ?? entry.episode.thumbnail;
  }

  /** `CalendarEntry.blursArtwork`: only an episode thumbnail that is distinct from series art. */
  function blursArtwork(entry: CalendarEntryView, url: string | null, blurUnwatched: boolean): boolean {
    const thumbnail = entry.episode.thumbnail;
    return (
      blurUnwatched &&
      thumbnail !== null &&
      url === thumbnail &&
      thumbnail !== entry.background &&
      thumbnail !== entry.poster
    );
  }

  function episodeLine(entry: CalendarEntryView): string {
    const code = t("compose_player_episode_code", entry.episode.season, entry.episode.episode);
    const title = entry.episode.title?.trim();
    return title ? `${code} · ${title}` : code;
  }

  const artwork = $derived(artworkUrl(entry, useEpisodeThumbnails));
  const blur = $derived(blursArtwork(entry, artwork, blurUnwatched));
</script>

<button type="button" class="row {className}" onclick={onClick}>
  <span class="art" style:width="{thumbnailWidth}px">
    {#if artwork}
      <img
        class:blurred={blur}
        src={imageUrl(artwork, "catalogPoster")}
        alt=""
        loading="lazy"
        onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
      />
    {/if}
  </span>
  <span class="copy">
    <span class="name">{entry.name}</span>
    <span class="episode">{episodeLine(entry)}</span>
    <CalendarEpisodeStatus {entry} {todayIso} />
  </span>
</button>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    box-sizing: border-box;
    padding: 4px 0;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  :root:not([data-nav-active="true"]) .row:hover {
    background: rgb(245 247 248 / 6%);
  }
  .row:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
  .art {
    position: relative;
    display: block;
    flex: none;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 10px;
    background: var(--nuvio-surface-card);
  }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .art img.blurred {
    filter: blur(18px);
    transform: scale(1.1);
  }
  .copy {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    min-width: 0;
  }
  /* titleMedium: 16 / 20 SemiBold. */
  .name {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* bodyMedium: 14 / 20 Normal. */
  .episode {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
</style>
