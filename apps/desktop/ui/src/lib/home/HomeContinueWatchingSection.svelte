<script lang="ts">
  import { t } from "../i18n.svelte";

  import Icon from "../Icon.svelte";
  import { cardDepthCss, isCardDepthEnabledFor } from "../cardDepth.svelte";
  import { cloudLibraryDisplayArtworkUrl } from "../cloudLibrary.svelte";
  import { imageUrl, type ContinueWatchingItem, type ContinueWatchingSectionStyle } from "../api";
  import { desktopDragScroll } from "../desktopDragScroll";
  import {
    badgeTone,
    cardAirDateText,
    cardBadgeText,
    cardEpisodeLine,
    continueWatchingProgressPercent,
    episodeBadge,
    episodeLine,
    metaLine,
    shouldBlurContinueWatchingArtwork,
    statusBadgeText,
  } from "./continueWatchingCardText";
  import type { PosterCardStyle } from "../theme";
  import type { PosterZoomAnchor } from "../NuvioPosterZoomActionOverlay.svelte";
  import DisintegratingContainer from "../DisintegratingContainer.svelte";
  import type { DisintegrationRequest } from "../disintegrationRequest";
  import { continueWatchingItemKey } from "../disintegrationControllers";
  import { ScopedDisintegrationTracker } from "../scopedDisintegrationTracker";

  // `HomeContinueWatchingSection` with `ContinueWatchingSectionStyle.Card` (the default) inside
  // `NuvioShelfSection`: a titled row of landscape cards with the remaining-time badge and the
  // progress bar. Click opens (`onItemClick`); a 500 ms press or a secondary click opens the
  // actions (`onItemLongPress`, `secondaryClick`).
  let {
    items,
    style = "Card",
    title = t("compose_settings_page_continue_watching"),
    useEpisodeThumbnails = true,
    blurNextUp = false,
    posterStyle,
    padX,
    viewportWidth,
    onItemClick,
    onItemLongPress,
    disintegrationRequest = null,
  }: {
    items: ContinueWatchingItem[];
    /** `ContinueWatchingPreferencesUiState.style`. */
    style?: ContinueWatchingSectionStyle;
    /** `compose_settings_page_continue_watching` (`HomeContinueWatchingSection.kt:357`), or
     *  `upcoming_section_title` for the Upcoming row (`HomeScreen.kt:1405`). */
    title?: string;
    /** `ContinueWatchingPreferencesUiState.useEpisodeThumbnails`. */
    useEpisodeThumbnails?: boolean;
    /** `ContinueWatchingPreferencesUiState.blurNextUp`. */
    blurNextUp?: boolean;
    posterStyle: PosterCardStyle | null;
    /** `homeSectionHorizontalPaddingForWidth` (the page padding). */
    padX: number;
    viewportWidth: number;
    onItemClick: (item: ContinueWatchingItem) => void;
    /** With the card's zoom anchor (the whole card, or the poster frame in the Poster style). */
    onItemLongPress: (item: ContinueWatchingItem, anchor: PosterZoomAnchor) => void;
    disintegrationRequest?: DisintegrationRequest<string> | null;
  } = $props();

  const LONG_PRESS_MS = 500;

  // `desktopCatalogShelfPosterBaseWidthDp` (× 1.4), `landscapePosterWidth` (× 180 / 110) and
  // `ContinueWatchingLandscapeCardScale` (× 1.2); the height follows `PosterLandscapeAspectRatio`.
  const baseWidth = $derived(Math.round((posterStyle?.widthDp ?? 126) * 1.4));
  const cardWidth = $derived(baseWidth * (180 / 110) * 1.2);
  const radius = $derived(posterStyle?.cornerRadiusDp ?? 12);
  // `continueWatchingLandscapeCardMetrics`.
  const metrics = $derived(
    baseWidth <= 108
      ? { pad: 8, gap: 1, inset: 6, badgeX: 6, badgeY: 2, barX: 8, barBottom: 3, title: 12, meta: 9, badge: 8 }
      : baseWidth <= 120
        ? { pad: 9, gap: 1, inset: 6, badgeX: 7, badgeY: 3, barX: 8, barBottom: 3, title: 13, meta: 10, badge: 9 }
        : { pad: 10, gap: 2, inset: 7, badgeX: 7, badgeY: 3, barX: 9, barBottom: 4, title: 14, meta: 10, badge: 10 },
  );
  // `rememberContinueWatchingLayout(maxWidth, posterCardStyle)`: the Wide and Poster metrics and
  // the item gap per width class; the poster width is `desktopCatalogShelfPosterBaseWidthDp`.
  const layout = $derived(
    viewportWidth >= 1440
      ? { gap: 20, wideW: 400, wideH: 160, strip: 100, widePad: 16, bar: 6, wideTitle: 20, wideMeta: 16,
          posterTitle: 16, posterTitleBlock: 40, posterMeta: 14, barLabel: 14, wideBadge: 14, posterBadge: 12 }
      : viewportWidth >= 1024
        ? { gap: 18, wideW: 350, wideH: 140, strip: 90, widePad: 14, bar: 5, wideTitle: 18, wideMeta: 15,
            posterTitle: 15, posterTitleBlock: 40, posterMeta: 13, barLabel: 13, wideBadge: 13, posterBadge: 10 }
        : viewportWidth >= 768
          ? { gap: 16, wideW: 320, wideH: 130, strip: 85, widePad: 12, bar: 4, wideTitle: 17, wideMeta: 14,
              posterTitle: 14, posterTitleBlock: 38, posterMeta: 12, barLabel: 12, wideBadge: 12, posterBadge: 10 }
          : { gap: 16, wideW: 280, wideH: 120, strip: 80, widePad: 12, bar: 4, wideTitle: 16, wideMeta: 13,
              posterTitle: 14, posterTitleBlock: 38, posterMeta: 12, barLabel: 11, wideBadge: 12, posterBadge: 10 },
  );
  const itemGap = $derived(layout.gap);

  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  let longPressed = false;

  function firstNonBlank(...values: (string | null | undefined)[]): string | null {
    return values.find((value) => value && value.trim() !== "")?.trim() ?? null;
  }

  /** `continueWatchingCardArtworkUrl`; next-up cards with an air date and no alert prefer the
   *  backdrop (`preferBackdropForNextUp`). */
  function artwork(item: ContinueWatchingItem, airDateText: string | null): string | null {
    const preferBackdrop = item.isNextUp && airDateText !== null && !item.isReleaseAlert;
    if ((item.isNextUp && preferBackdrop) || !useEpisodeThumbnails) {
      return firstNonBlank(item.background, item.poster, item.episodeThumbnail, item.imageUrl);
    }
    return firstNonBlank(item.episodeThumbnail, item.background, item.poster, item.imageUrl);
  }

  /** `continueWatchingArtworkUrl` (Wide): the poster first unless episode thumbnails win. */
  function wideArtwork(item: ContinueWatchingItem): string | null {
    return useEpisodeThumbnails
      ? firstNonBlank(item.episodeThumbnail, item.poster, item.background, item.imageUrl)
      : firstNonBlank(item.poster, item.background, item.episodeThumbnail, item.imageUrl);
  }

  /** `continueWatchingPosterArtworkUrl`: episodes keep the series art before the thumbnail. */
  function posterArtwork(item: ContinueWatchingItem): string | null {
    if (item.seasonNumber === null || item.episodeNumber === null) return wideArtwork(item);
    const thumbnail = item.episodeThumbnail?.trim() || null;
    const other = item.imageUrl?.trim() && item.imageUrl.trim() !== thumbnail ? item.imageUrl : null;
    return firstNonBlank(
      item.poster,
      item.background,
      other,
      useEpisodeThumbnails ? item.episodeThumbnail : null,
      item.imageUrl,
    );
  }

  /** `shouldBlurContinueWatchingArtwork(blurNextUp, useEpisodeThumbnails, artworkUrl)`. */
  function blurred(item: ContinueWatchingItem, art: string | null): boolean {
    return shouldBlurContinueWatchingArtwork(item, blurNextUp, useEpisodeThumbnails, art);
  }

  /** `posterCardClickable(zoomImageUrl, zoomCornerRadius)` on the card (Poster: its frame). */
  function anchorOf(card: HTMLElement): PosterZoomAnchor {
    const element = card.querySelector<HTMLElement>(".poster-frame") ?? card;
    return { element, cornerRadius: radius, imageUrl: element.querySelector("img")?.src ?? null };
  }

  let pressOrigin: { x: number; y: number } | null = null;

  function onPointerDown(event: PointerEvent, item: ContinueWatchingItem) {
    if (event.button !== 0) return;
    const card = event.currentTarget as HTMLElement;
    longPressed = false;
    pressOrigin = { x: event.clientX, y: event.clientY };
    clearTimeout(pressTimer);
    pressTimer = setTimeout(() => {
      longPressed = true;
      pressOrigin = null;
      onItemLongPress(item, anchorOf(card));
    }, LONG_PRESS_MS);
  }

  function onRowPointerMove(event: PointerEvent) {
    if (!pressOrigin) return;
    if (Math.hypot(event.clientX - pressOrigin.x, event.clientY - pressOrigin.y) > 8) {
      cancelPress();
    }
  }

  function cancelPress() {
    clearTimeout(pressTimer);
    pressOrigin = null;
  }

  function onClick(item: ContinueWatchingItem) {
    cancelPress();
    if (longPressed) {
      longPressed = false;
      return;
    }
    onItemClick(item);
  }

  function onContextMenu(event: MouseEvent, item: ContinueWatchingItem) {
    event.preventDefault();
    cancelPress();
    onItemLongPress(item, anchorOf(event.currentTarget as HTMLElement));
  }

  const tracker = new ScopedDisintegrationTracker<string, string, ContinueWatchingItem>((item) =>
    continueWatchingItemKey(item),
  );
  let trackerVersion = $state(0);
  const entries = $derived.by(() => {
    void trackerVersion;
    return tracker.sync("continue-watching", items, disintegrationRequest);
  });

  function onDisintegrated(key: string) {
    tracker.onDisintegrated(key);
    trackerVersion++;
  }
</script>

<svelte:window onpointermove={onRowPointerMove} />

{#if items.length > 0}
  <section class="shelf" style:--page-pad-x="{padX}px">
    <div class="shelf-head">
      <h2 class="shelf-title">{title}</h2>
    </div>
    <div
      class="row"
      use:desktopDragScroll
      style:padding-inline="{padX}px"
      style:gap="{itemGap}px"
    >
      {#each entries as entry (entry.key)}
        {@const item = entry.item}
        {#if style === "Wide"}
          {@const art = wideArtwork(item)}
          {@const badge = statusBadgeText(item, false)}
          {@const tone = badgeTone(item)}
          {@const subtitle = episodeLine(item)}
          <!-- `HomeContinueWatchingSection.kt:724`: cardMetrics.cornerRadius shape. -->
          <DisintegratingContainer
            disintegrating={entry.exiting}
            onDisintegrated={() => onDisintegrated(entry.key)}
          >
          <button
            type="button"
            class="card wide"
            data-focus-ring-target
            style:width="{layout.wideW}px"
            style:height="{layout.wideH}px"
            style:--card-radius="{radius}px"
            onclick={() => !entry.exiting && onClick(item)}
            onpointerdown={(event) => !entry.exiting && onPointerDown(event, item)}
            onpointerup={cancelPress}
            onpointerleave={cancelPress}
            oncontextmenu={(event) => {
              if (entry.exiting) {
                event.preventDefault();
                return;
              }
              onContextMenu(event, item);
            }}
          >
            <span class="strip" style:width="{layout.strip}px">
              {#if art}
                <img
                  class="strip-art"
                  class:blurred={blurred(item, art)}
                  class:fit={item.parentMetaType.toLowerCase() === "cloud"}
                  src={imageUrl(cloudLibraryDisplayArtworkUrl(art) ?? art, "continueWatching")}
                  alt=""
                  loading="lazy"
                />
              {/if}
              {#if item.shufflePlayback}
                <span class="shuffle-badge" title={t("shuffle_badge")} aria-label={t("shuffle_badge")}>
                  <Icon name="shuffle" size={16} />
                </span>
              {/if}
            </span>
            <span class="wide-body" style:padding="{layout.widePad}px">
              <span class="wide-top">
                <span class="wide-head">
                  <span class="wide-title" style:font-size="calc({layout.wideTitle}px * var(--nuvio-font-scale))">{item.title}</span>
                  {#if badge}
                    <span
                      class="up-next"
                      class:compact={layout.wideW < 350}
                      class:premiere={tone === "premiere"}
                      class:episode={tone === "episode"}
                      class:season={tone === "season"}
                      style:font-size="calc({layout.wideBadge}px * var(--nuvio-font-scale))"
                    >
                      {badge}
                    </span>
                  {/if}
                </span>
                <span class="wide-meta" style:font-size="calc({layout.wideMeta}px * var(--nuvio-font-scale))">{metaLine(item)}</span>
                {#if subtitle}
                  <span class="wide-meta" style:font-size="calc({layout.wideMeta}px * var(--nuvio-font-scale))">{subtitle}</span>
                {/if}
              </span>
              {#if item.progressFraction > 0}
                <span class="wide-progress">
                  <span class="progress wide-track" style:height="{layout.bar}px">
                    <span class="progress-fill" style:width="{Math.min(1, item.progressFraction) * 100}%"></span>
                  </span>
                  <span class="wide-label" style:font-size="calc({layout.barLabel}px * var(--nuvio-font-scale))">{t("home_continue_watching_watched", `${continueWatchingProgressPercent(item.progressFraction)}%`)}</span>
                </span>
              {/if}
            </span>
          </button>
          </DisintegratingContainer>
        {:else if style === "Poster"}
          {@const art = posterArtwork(item)}
          {@const badge = statusBadgeText(item, true)}
          {@const tone = badgeTone(item)}
          {@const code = episodeBadge(item)}
          <!-- `HomeContinueWatchingSection.kt:915`: poster cornerRadius shape. -->
          <DisintegratingContainer
            disintegrating={entry.exiting}
            onDisintegrated={() => onDisintegrated(entry.key)}
          >
          <button
            type="button"
            class="poster-card"
            style:width="{baseWidth}px"
            style:--card-radius="{radius}px"
            onclick={() => !entry.exiting && onClick(item)}
            onpointerdown={(event) => !entry.exiting && onPointerDown(event, item)}
            onpointerup={cancelPress}
            onpointerleave={cancelPress}
            oncontextmenu={(event) => {
              if (entry.exiting) {
                event.preventDefault();
                return;
              }
              onContextMenu(event, item);
            }}
          >
            <span
              class="poster-frame"
              data-focus-ring-target
              class:card-depth={isCardDepthEnabledFor("continue_watching")}
              style={cardDepthCss("continue_watching")}
            >
              {#if art}
                <img
                  class="art"
                  class:blurred={blurred(item, art)}
                  class:fit={item.parentMetaType.toLowerCase() === "cloud"}
                  src={imageUrl(cloudLibraryDisplayArtworkUrl(art) ?? art, "continueWatching")}
                  alt={item.title}
                  loading="lazy"
                />
              {/if}
              {#if item.shufflePlayback}
                <span class="shuffle-badge" title={t("shuffle_badge")} aria-label={t("shuffle_badge")}>
                  <Icon name="shuffle" size={16} />
                </span>
              {/if}
              {#if badge}
                <span
                  class="up-next compact poster-badge"
                  class:premiere={tone === "premiere"}
                  class:episode={tone === "episode"}
                  class:season={tone === "season"}
                  style:font-size="calc({layout.posterBadge}px * var(--nuvio-font-scale))"
                >
                  {badge}
                </span>
              {/if}
              {#if item.progressFraction > 0}
                <span class="poster-progress">
                  <span class="progress poster-track" style:width="{baseWidth - 32}px" style:height="{layout.bar}px">
                    <span class="progress-fill" style:width="{Math.min(1, item.progressFraction) * 100}%"></span>
                  </span>
                </span>
              {/if}
            </span>
            <span class="poster-copy">
              <span class="poster-title-block" style:height="{layout.posterTitleBlock}px">
                <span class="poster-title" style:font-size="calc({layout.posterTitle}px * var(--nuvio-font-scale))">{item.title}</span>
              </span>
              {#if code}
                <span class="poster-code" style:font-size="calc({layout.posterMeta}px * var(--nuvio-font-scale))">{code}</span>
              {/if}
            </span>
          </button>
          </DisintegratingContainer>
        {:else}
          {@const airDateText = cardAirDateText(item)}
          {@const art = artwork(item, airDateText)}
          {@const code = episodeBadge(item)}
          {@const episodeText = cardEpisodeLine(item, airDateText)}
          {@const tone = badgeTone(item)}
          <!-- `HomeContinueWatchingSection.kt:1062`: compact card cornerRadius shape. -->
          <DisintegratingContainer
            disintegrating={entry.exiting}
            onDisintegrated={() => onDisintegrated(entry.key)}
          >
          <button
            type="button"
            class="card"
            data-focus-ring-target
            class:card-depth={isCardDepthEnabledFor("continue_watching")}
            style="width:{cardWidth}px;--card-radius:{radius}px;--pad:{metrics.pad}px;{cardDepthCss("continue_watching")}"
            onclick={() => !entry.exiting && onClick(item)}
            onpointerdown={(event) => !entry.exiting && onPointerDown(event, item)}
            onpointerup={cancelPress}
            onpointerleave={cancelPress}
            oncontextmenu={(event) => {
              if (entry.exiting) {
                event.preventDefault();
                return;
              }
              onContextMenu(event, item);
            }}
          >
            {#if art}
              <img class="art" class:blurred={blurred(item, art)} src={imageUrl(cloudLibraryDisplayArtworkUrl(art) ?? art, "continueWatching")} alt={item.title} loading="lazy" />
              <span class="fade"></span>
            {/if}
            {#if item.shufflePlayback}
              <span
                class="shuffle-badge"
                style:top="{metrics.inset}px"
                style:left="{metrics.inset}px"
                title={t("shuffle_badge")}
                aria-label={t("shuffle_badge")}
              >
                <Icon name="shuffle" size={16} />
              </span>
            {/if}
            <span class="copy" style:gap="{metrics.gap}px">
              {#if code}
                <span class="meta strong" style:font-size="calc({metrics.meta}px * var(--nuvio-font-scale))">{code}</span>
              {/if}
              <span class="title" style:font-size="calc({metrics.title}px * var(--nuvio-font-scale))">{item.title}</span>
              {#if episodeText}
                <span class="meta muted" style:font-size="calc({metrics.meta}px * var(--nuvio-font-scale))">{episodeText}</span>
              {/if}
            </span>
            <span
              class="badge"
              class:premiere={tone === "premiere"}
              class:episode={tone === "episode"}
              class:season={tone === "season"}
              style:top="{metrics.inset}px"
              style:right="{metrics.inset}px"
              style:padding="{metrics.badgeY}px {metrics.badgeX}px"
              style:font-size="calc({metrics.badge}px * var(--nuvio-font-scale))"
            >
              {cardBadgeText(item, airDateText)}
            </span>
            {#if item.progressFraction > 0}
              <span
                class="bar"
                style:left="{metrics.barX}px"
                style:right="{metrics.barX}px"
                style:bottom="{metrics.barBottom}px"
              >
                <span
                  class="bar-fill"
                  style:width="{Math.min(1, Math.max(0, item.progressFraction)) * 100}%"
                ></span>
              </span>
            {/if}
          </button>
          </DisintegratingContainer>
        {/if}
      {/each}
    </div>
  </section>
{/if}

<style>
  /* `HomeContinueWatchingSection(padding(bottom = 12.dp))`; header and row 10 dp apart. */
  .shelf {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 12px;
  }

  /* NuvioShelfSectionHeader keeps the default 40 dp View all pill in the layout
     even without an action, centred alongside the title. */
  .shelf-head {
    display: flex;
    min-height: 40px;
    align-items: center;
    padding: 0 var(--page-pad-x);
  }

  /* `titleLarge`: 18 sp / 24 sp, SemiBold. */
  .shelf-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row {
    display: flex;
    overflow-x: auto;
    overflow-y: hidden;
    /* Room for the 1.045 hover/focus scale + 4px focus ring (`nuvioShelfHoverOverdraw`). */
    padding-block: 14px;
    margin-block: -14px;
    scrollbar-width: none;
  }

  /* `ContinueWatchingCard`: landscape (1.77) on surfaceVariant, clipped to the poster radius,
     hover scale 1.045 (`desktopPosterHoverScale`). */
  .card {
    position: relative;
    flex: 0 0 auto;
    aspect-ratio: 1.77;
    overflow: hidden;
    border: 0;
    border-radius: var(--card-radius);
    padding: 0;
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

  .art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* `ContinueWatchingWideCard`: surface at 92 %, 1.5 dp white 15 % border, the poster radius;
     the artwork strip on surfaceVariant, then the copy split top / bottom. */
  .card.wide {
    display: flex;
    aspect-ratio: auto;
    border: 1.5px solid rgb(255 255 255 / 15%);
    background: color-mix(in srgb, var(--nuvio-surface) 92%, transparent);
  }

  .strip {
    position: relative;
    flex: none;
    height: 100%;
    overflow: hidden;
    background: var(--nuvio-surface-card);
  }

  .strip-art {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .fit {
    object-fit: contain;
  }

  .wide-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
  }

  .wide-top {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .wide-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 4px;
    min-width: 0;
  }

  /* titleMedium Bold. */
  .wide-title {
    flex: 1;
    min-width: 0;
    line-height: 1.4;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* bodySmall Medium, onSurfaceVariant. */
  .wide-meta {
    font-family: system-ui, sans-serif;
    color: var(--nuvio-text-muted);
    line-height: 1.33;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .wide-progress {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* labelSmall Medium, onSurfaceVariant. */
  .wide-label {
    font-family: system-ui, sans-serif;
    color: var(--nuvio-text-muted);
    line-height: 1.45;
    font-weight: 500;
  }

  /* `NuvioProgressBar`: chip-shaped track, accent fill. */
  .progress {
    display: block;
    overflow: hidden;
    border-radius: 999px;
  }

  .wide-track {
    width: 100%;
    background: rgb(255 255 255 / 10%);
  }

  .poster-track {
    background: color-mix(in srgb, var(--nuvio-accent) 16%, transparent);
  }

  .progress-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--nuvio-accent);
  }

  /* `UpNextBadge`: 12 dp corners and 8 × 4 dp (4 dp and 6 × 3 dp when compact), labelSmall
     Bold in white on the alert colour or the background at 80 %. */
  .up-next {
    font-family: system-ui, sans-serif;
    flex: none;
    padding: 4px 8px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-bg) 80%, transparent);
    color: #fff;
    line-height: 1.45;
    font-weight: 700;
    white-space: nowrap;
  }

  .up-next.compact {
    padding: 3px 6px;
    border-radius: 4px;
  }

  .up-next.episode {
    background: #1d4ed8;
  }

  .up-next.season {
    background: #b45309;
  }

  .up-next.premiere {
    background: #7c3aed;
  }

  /* `ContinueWatchingPosterCard`: a column 8 dp apart that scales on hover; the 0.675 frame on
     surfaceVariant with the poster radius. */
  .poster-card {
    display: flex;
    flex: 0 0 auto;
    flex-direction: column;
    gap: 8px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--nuvio-text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform 200ms cubic-bezier(0.2, 0, 0, 1);
  }

  :root:not([data-nav-active="true"]) .poster-card:hover,
  .poster-card:focus-visible {
    transform: scale(1.045);
  }

  .poster-card:focus-visible {
    outline: none;
  }

  .poster-frame {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 0.675;
    overflow: hidden;
    border-radius: var(--card-radius);
    background: var(--nuvio-surface-card);
  }

  .poster-badge {
    position: absolute;
    top: 8px;
    right: 8px;
  }

  /* The progress pill: 10 dp in, fully rounded surface, 6 dp padding. */
  .poster-progress {
    position: absolute;
    left: 50%;
    bottom: 10px;
    padding: 6px;
    transform: translateX(-50%);
    border-radius: 999px;
    background: var(--nuvio-surface);
  }

  .poster-copy {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    padding: 0 4px;
  }

  .poster-title-block {
    flex: 1;
    min-width: 0;
  }

  /* bodyMedium SemiBold, 18 sp line, two lines. */
  .poster-title {
    display: -webkit-box;
    overflow: hidden;
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  /* labelSmall SemiBold, onSurfaceVariant. */
  .poster-code {
    font-family: system-ui, sans-serif;
    flex: none;
    padding-left: 6px;
    color: var(--nuvio-text-muted);
    line-height: 1.45;
    font-weight: 600;
  }

  /* `Modifier.blur(18.dp)`: Skia's radius 18 is a sigma of 18 × 0.57735 + 0.5. */
  .shuffle-badge {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: rgb(0 0 0 / 80%);
    color: #fff;
  }

  .blurred {
    filter: blur(10.9px);
  }

  /* From 45 % of the height: transparent → background 70 % (at 60 %) → 95 %. */
  .fade {
    position: absolute;
    inset: 45% 0 0;
    background: linear-gradient(
      180deg,
      transparent 0%,
      color-mix(in srgb, var(--nuvio-bg) 70%, transparent) 60%,
      color-mix(in srgb, var(--nuvio-bg) 95%, transparent) 100%
    );
  }

  .copy {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    padding: var(--pad);
    min-width: 0;
  }

  .copy > span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `titleSmall` SemiBold. */
  .title {
    font-family: system-ui, sans-serif;
    line-height: 1.43;
    font-weight: 600;
  }

  /* `labelMedium` SemiBold (episode code) / `bodySmall` Medium at 72 % (episode title). */
  .meta {
    line-height: 1.33;
  }

  .meta.strong {
    font-weight: 600;
  }

  .meta.muted {
    font-family: system-ui, sans-serif;
    font-weight: 500;
    color: color-mix(in srgb, var(--nuvio-text) 72%, transparent);
  }

  /* Status badge: 4 dp corners, background at 80 %, white `labelSmall` SemiBold. */
  .badge.episode {
    background: #1d4ed8;
  }
  .badge.season {
    background: #b45309;
  }
  .badge.premiere {
    background: #7c3aed;
  }
  .badge {
    font-family: system-ui, sans-serif;
    position: absolute;
    border-radius: 4px;
    background: color-mix(in srgb, var(--nuvio-bg) 80%, transparent);
    color: #fff;
    line-height: 1.45;
    font-weight: 600;
    white-space: nowrap;
  }

  /* Progress: 3 dp pill, black 30 % track, primary fill. */
  .bar {
    position: absolute;
    height: 3px;
    border-radius: 999px;
    overflow: hidden;
    background: rgb(0 0 0 / 30%);
  }

  .bar-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--nuvio-accent);
  }
</style>
