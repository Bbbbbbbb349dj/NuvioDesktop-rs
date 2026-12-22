<script lang="ts">
  import { localizeMessage, t } from "../i18n.svelte";

  import {
    imageUrl,
    libraryAdd,
    libraryContains,
    libraryRemove,
    posterToggleWatched,
    previewToLibrary,
    type MetaPreview,
  } from "../api";
  import { notifyLocalLibraryChange } from "../cloud.svelte";
  import { RemovalCancelled } from "../removalConfirmation.svelte";
  import { showToast } from "../toast/toast.svelte";
  import Icon from "../Icon.svelte";
  import { cubicBezier, fastOutSlowInEasing } from "../motion";
  import NuvioPosterWatchedOverlay from "../NuvioPosterWatchedOverlay.svelte";
  import HomePosterHoverTrailer from "./HomePosterHoverTrailer.svelte";
  import { posterZoomOverlayCoordinator } from "../posterZoomCoordinator.svelte";
  import { formatReleaseDateForDisplay } from "../release";
  import { isPosterWatched } from "../watched.svelte";
  import { controllerState } from "../controller.svelte";
  import {
    HOVER_PREVIEW_ENTER_DURATION_MS,
    HOVER_PREVIEW_EXIT_DURATION_MS,
    posterHoverPreview,
    posterHoverSettings,
  } from "./posterHoverPreview.svelte";

  // `HomePosterHoverPreviewActiveHost`'s `Popup` and `HomePosterPreviewCard`: a 420 dp card
  // (`Radius.xl`, `elevation.overlay`, hairline `borderStrong`) on the background colour with
  // the 16:9 banner (or poster), the clearlogo or title, the watched badge, the metadata line,
  // up to three genres, three description lines and the View Details / watched / library row.
  // `HomePosterPreviewPositionProvider` centres it on the card, 24 dp above its top, kept 16 dp
  // inside the window. With trailers on, the hero trailer plays over the artwork.

  const EDGE_MARGIN = 16;
  const TOP_OVERLAP = 24;
  const decelerate = cubicBezier(0, 0, 0, 1);
  const emphasized = cubicBezier(0.2, 0, 0, 1);

  const entry = $derived(
    posterZoomOverlayCoordinator.visible > 0 || controllerState.isNavigationActive
      ? null
      : posterHoverPreview.entry,
  );
  const item = $derived(entry?.params.item ?? null);

  let cardWidth = $state(420);
  let cardHeight = $state(0);
  let position = $state<{ x: number; y: number } | null>(null);
  let isSaved = $state(false);
  let logoFailed = $state(false);

  // `LaunchedEffect(popupMounted)`: the saved state is read when the popup mounts.
  $effect(() => {
    const current = item;
    logoFailed = false;
    isSaved = false;
    if (!current) return;
    let cancelled = false;
    void libraryContains(current.type, current.id)
      .then((saved) => {
        if (!cancelled) isSaved = saved;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  // The popup follows its anchor's layout bounds (the hover scale is drawn, not laid out).
  $effect(() => {
    const current = entry;
    if (!current) {
      position = null;
      return;
    }
    let frame = 0;
    const place = () => {
      const anchor = current.anchor;
      const rect = anchor.getBoundingClientRect();
      const width = anchor.offsetWidth;
      const height = anchor.offsetHeight;
      const left = rect.left + rect.width / 2 - width / 2;
      const top = rect.top + rect.height / 2 - height / 2;
      const maxX = Math.max(EDGE_MARGIN, window.innerWidth - cardWidth - EDGE_MARGIN);
      const maxY = Math.max(EDGE_MARGIN, window.innerHeight - cardHeight - EDGE_MARGIN);
      const x = Math.min(Math.max(left + (width - cardWidth) / 2, EDGE_MARGIN), maxX);
      const y = Math.min(Math.max(top - TOP_OVERLAP, EDGE_MARGIN), maxY);
      if (!position || position.x !== x || position.y !== y) position = { x, y };
      frame = requestAnimationFrame(place);
    };
    place();
    return () => cancelAnimationFrame(frame);
  });

  // The hoverable leaves when the popup is removed while a zoom overlay is shown.
  $effect(() => {
    if (posterZoomOverlayCoordinator.visible > 0) posterHoverPreview.entry?.setPreviewHovered(false);
  });

  // `fadeIn(decelerate) + scaleIn(0.9, emphasized) + slideInVertically(height / 18)` over 260 ms.
  function previewIn(node: HTMLElement) {
    const height = node.offsetHeight;
    return {
      duration: HOVER_PREVIEW_ENTER_DURATION_MS,
      css: (t: number) => {
        const fade = decelerate(t);
        const scale = 0.9 + 0.1 * emphasized(t);
        const offset = (1 - decelerate(t)) * (height / 18);
        return `opacity:${fade};transform:translateY(${offset}px) scale(${scale})`;
      },
    };
  }

  // `fadeOut + scaleOut(0.97) + slideOutVertically(height / 32)`, default tweens of 170 ms.
  function previewOut(node: HTMLElement) {
    const height = node.offsetHeight;
    return {
      duration: HOVER_PREVIEW_EXIT_DURATION_MS,
      css: (t: number) => {
        const progress = fastOutSlowInEasing(1 - t);
        return `opacity:${1 - progress};transform:translateY(${progress * (height / 32)}px) scale(${1 - 0.03 * progress})`;
      },
    };
  }

  /** `previewMetadataLine`: type, formatted release and IMDb rating. */
  function metadataLine(preview: MetaPreview): string {
    const parts = [preview.type.charAt(0).toUpperCase() + preview.type.slice(1)];
    const release = preview.releaseInfo?.trim() ? formatReleaseDateForDisplay(preview.releaseInfo) : "";
    if (release.trim()) parts.push(release);
    const rating = preview.imdbRating?.trim();
    if (rating) parts.push(`${t("source_imdb")} ${rating}`);
    return parts.join(" • ");
  }

  function open() {
    const current = entry;
    if (!current?.params.onOpen) return;
    current.params.onOpen(current.params.item);
    // The card navigates away: the popup leaves with it.
    current.dismissByScroll();
  }

  function onContextMenu(event: MouseEvent) {
    event.preventDefault();
    const current = entry;
    const anchor = current?.params.zoomAnchor?.();
    if (current?.params.onLongPress && anchor) current.params.onLongPress(current.params.item, anchor);
  }

  async function toggleWatched(event: MouseEvent) {
    event.stopPropagation();
    if (!item) return;
    await posterToggleWatched(item).catch((error) => console.warn("watched toggle failed", error));
  }

  async function toggleSaved(event: MouseEvent) {
    event.stopPropagation();
    const current = item;
    if (!current) return;
    try {
      if (isSaved) await libraryRemove(current.type, current.id, current.name);
      else await libraryAdd(previewToLibrary(current));
      notifyLocalLibraryChange();
      if (item === current) isSaved = await libraryContains(current.type, current.id);
    } catch (error) {
      if (error instanceof RemovalCancelled) return;
      // `showFailure`: `error.message ?: tracking_lists_update_failed` as a toast
      // (`HomePosterHoverPreview.kt:311-315`); commands reject with a bare string, an i18n key or a
      // `ui_text` marker.
      console.warn("library toggle failed", error);
      const message = String(error instanceof Error ? error.message : error).trim();
      showToast(message ? localizeMessage(message) : t("tracking_lists_update_failed"));
    }
  }
</script>

{#if entry && item && position}
  {@const watched = isPosterWatched(item)}
  {@const artwork = item.banner ?? item.poster}
  {@const genres = item.genres.slice(0, 3).join(" • ")}
  <div class="popup" style:left="{position.x}px" style:top="{position.y}px">
    {#if entry.visible}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="card"
        class:clickable={!!entry.params.onOpen}
        class:on-backdrop={entry.params.onBackdrop}
        bind:offsetWidth={cardWidth}
        bind:offsetHeight={cardHeight}
        in:previewIn
        out:previewOut
        onpointerenter={() => entry.setPreviewHovered(true)}
        onpointerleave={() => entry.setPreviewHovered(false)}
        onwheel={() => entry.dismissByScroll()}
        onclick={open}
        oncontextmenu={onContextMenu}
      >
        <div class="art">
          {#if artwork}
                <img class="artwork" src={imageUrl(artwork, "hoverPreview")} alt={item.name} />
          {/if}
          {#if posterHoverSettings.trailerEnabled}
            <HomePosterHoverTrailer
              playbackSource={entry.trailerSource}
              soundEnabled={posterHoverSettings.trailerSoundEnabled}
              startPositionSeconds={posterHoverSettings.trailerStartSeconds}
            />
          {/if}
          <span class="gradient"></span>
          {#if item.logo?.trim() && !logoFailed}
            <img
              class="logo"
          src={imageUrl(item.logo, "logo")}
              alt={t("poster_logo_content_description", item.name)}
              onerror={() => (logoFailed = true)}
            />
          {:else}
            <span class="name">{item.name}</span>
          {/if}
          <NuvioPosterWatchedOverlay {watched} inset={10} />
        </div>
        <div class="body">
          <span class="metadata">{metadataLine(item)}</span>
          {#if genres.trim()}
            <span class="genres">{genres}</span>
          {/if}
          {#if item.description?.trim()}
            <span class="description">{item.description}</span>
          {/if}
          {#if entry.params.onOpen}
            <div class="actions">
              <button type="button" class="details" tabindex="-1" onclick={(event) => { event.stopPropagation(); open(); }}>
                <span>{t("home_view_details")}</span>
                <Icon name="arrowForward" size={16} />
              </button>
              <button
                type="button"
                class="icon-action"
                class:active={watched}
                tabindex="-1"
                aria-label={watched ? t("hero_mark_unwatched") : t("hero_mark_watched")}
                title={watched ? t("hero_mark_unwatched") : t("hero_mark_watched")}
                onclick={toggleWatched}
              >
                <Icon name={watched ? "checkCircle" : "checkCircleOutline"} size={21} />
              </button>
              <button
                type="button"
                class="icon-action"
                class:active={isSaved}
                tabindex="-1"
                aria-label={isSaved ? t("hero_remove_from_library") : t("hero_add_to_library")}
                title={isSaved ? t("hero_remove_from_library") : t("hero_add_to_library")}
                onclick={toggleSaved}
              >
                <Icon name={isSaved ? "check" : "add"} size={21} />
              </button>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  /* `Popup(focusable = false)` over the window, below the zoom action overlay. */
  .popup {
    position: fixed;
    z-index: 900;
    width: 420px;
  }

  .card {
    display: flex;
    flex-direction: column;
    width: 420px;
    overflow: hidden;
    border: 0.5px solid #3a4040;
    border-radius: 16px;
    background: var(--nuvio-bg);
    box-shadow: 0 6px 12px rgb(0 0 0 / 40%);
    transform-origin: center;
  }

  .card.clickable {
    cursor: pointer;
  }

  .art {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    background: var(--nuvio-surface);
  }

  .artwork {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Transparent → background 8 % at 58 % → background 94 % at the bottom. */
  .gradient {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      transparent 0%,
      color-mix(in srgb, var(--nuvio-bg) 8%, transparent) 58%,
      color-mix(in srgb, var(--nuvio-bg) 94%, transparent) 100%
    );
  }

  /* 180 × 52 dp, `ContentScale.Fit` aligned to the start, 18 dp in and 14 dp up. */
  .logo {
    position: absolute;
    left: 18px;
    bottom: 14px;
    width: 180px;
    height: 52px;
    object-fit: contain;
    object-position: left center;
  }

  /* `headlineLarge` (26 / 30, -0.8 sp) in Bold, two lines, 18 × 16 dp padding. */
  .name {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    padding: 16px 18px;
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* 14 dp top, 18 dp sides and bottom, 10 dp between lines. */
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 18px 18px;
  }

  /* `labelLarge` (14 / 18, SemiBold), textSecondary. */
  .metadata {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* `bodyMedium` (14 / 20), textMuted. */
  .genres {
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .description {
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* `Spacer(s2)`, then the 40 dp row 10 dp apart. */
  .actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 2px;
  }

  /* Accent `Surface` with `shapes.button` (16 dp), labelLarge, 8 dp, a 16 dp arrow. */
  .details {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-width: 0;
    height: 40px;
    padding: 0 16px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }

  /* `DetailIconAction(size = s40)`: surfaceVariant (textPrimary 8 % over a backdrop) with
     onSurface, onBackground with background when active, a 21 dp icon. */
  .icon-action {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .on-backdrop .icon-action {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  .icon-action.active,
  .on-backdrop .icon-action.active {
    background: var(--nuvio-text);
    color: var(--nuvio-bg);
  }
</style>
