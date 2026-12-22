<script lang="ts">
  import { imageUrl } from "../api";
  import { t } from "../i18n.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";
  import type { PosterCardStyle } from "../theme";
  import CalendarEpisodeStatus from "./CalendarEpisodeStatus.svelte";
  import type { CalendarEntryView } from "./CalendarModels";

  // `CalendarEpisodeCard` (`CalendarEpisodeCard.kt`): a landscape card (1.77) at
  // `continueWatchingLandscapeCardWidth(cardStyle.widthDp)` with poster radius, Card Depth and
  // the episode thumbnail/background artwork, code, name, episode title and status badge.
  let {
    entry,
    todayIso,
    blurUnwatched,
    useEpisodeThumbnails,
    posterStyle,
    onClick,
  }: {
    entry: CalendarEntryView;
    todayIso: string;
    blurUnwatched: boolean;
    useEpisodeThumbnails: boolean;
    posterStyle: PosterCardStyle | null;
    onClick: () => void;
  } = $props();

  const width = $derived((posterStyle?.widthDp ?? 126) * (180 / 110) * 1.2);
  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);

  function artworkUrl(entry: CalendarEntryView, useEpisodeThumbnails: boolean): string | null {
    if (useEpisodeThumbnails) {
      return entry.episode.thumbnail ?? entry.background ?? entry.poster;
    }
    return entry.background ?? entry.poster ?? entry.episode.thumbnail;
  }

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

  const artwork = $derived(artworkUrl(entry, useEpisodeThumbnails));
  const blur = $derived(blursArtwork(entry, artwork, blurUnwatched));
</script>

<button
  type="button"
  class="card"
  class:card-depth={isCardDepthEnabledFor("episode_cards")}
  style:width="{width}px"
  style:--card-radius="{radius}px"
  style={cardDepthCss("episode_cards")}
  onclick={onClick}
>
  {#if artwork}
    <img
      class="art"
      class:blurred={blur}
      src={imageUrl(artwork, "catalogPoster")}
      alt=""
      loading="lazy"
      onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
    />
  {/if}
  <span class="fade"></span>
  <span class="copy">
    <span class="code">{t("compose_player_episode_code", entry.episode.season, entry.episode.episode)}</span>
    <span class="name">{entry.name}</span>
    {#if entry.episode.title?.trim()}
      <span class="episode">{entry.episode.title}</span>
    {/if}
  </span>
  <CalendarEpisodeStatus {entry} {todayIso} showAired={false} class="status" />
</button>

<style>
  .card {
    position: relative;
    display: block;
    flex: none;
    aspect-ratio: 1.77;
    overflow: hidden;
    padding: 0;
    border: 0;
    border-radius: var(--card-radius);
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform 200ms cubic-bezier(0.2, 0, 0, 1);
  }
  :root:not([data-nav-active="true"]) .card:hover,
  .card:focus-visible {
    transform: scale(1.045);
  }
  .card:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
  .art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .art.blurred {
    filter: blur(18px);
    transform: scale(1.1);
  }
  .fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      transparent 45%,
      color-mix(in srgb, var(--nuvio-bg) 70%, transparent) 78%,
      color-mix(in srgb, var(--nuvio-bg) 95%, transparent) 100%
    );
  }
  .copy {
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  /* labelMedium: 12 / 15 SemiBold, 0.8 sp. */
  .code {
    color: var(--nuvio-text);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(15px * var(--nuvio-font-scale));
    font-weight: 600;
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }
  /* titleSmall: 14 / 20 Medium, SemiBold override. */
  .name {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* bodySmall: 12 / 16 Normal. */
  .episode {
    color: var(--nuvio-text-secondary);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Only this card's status badge: an unscoped `:global(.status)` moved every `.status` element
     of the app to the top-right corner of its positioned ancestor (LXV-14). */
  .card > :global(.status) {
    position: absolute;
    top: 7px;
    right: 7px;
  }
</style>
