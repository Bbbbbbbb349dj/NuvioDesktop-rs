import { untrack } from "svelte";
import { trailerResolveForMeta, type MetaPreview } from "../api";
import type { TrailerPlaybackSource } from "../trailer/trailerPlayback.svelte";
import type { PosterZoomAnchor } from "../NuvioPosterZoomActionOverlay.svelte";
import type { PosterLongPressHandler } from "../posterActions.svelte";
import { posterZoomOverlayCoordinator } from "../posterZoomCoordinator.svelte";

// `HomePosterHoverPreview` (desktop): hovering a poster card for `hoverPreviewOpenDelayMillis`
// opens a larger preview popup above it. The popup stays while the card or the popup itself is
// hovered, closes 120 ms after both are left (then plays its 170 ms exit), closes at once when
// the popup is scrolled (and stays closed until the pointer leaves the card), and never opens
// while a poster zoom action overlay is visible.

const HOVER_PREVIEW_CLOSE_DELAY_MS = 120;
/** `HoverTrailerExtractionDebounceMillis`. */
const HOVER_TRAILER_EXTRACTION_DEBOUNCE_MS = 1_000;
export const HOVER_PREVIEW_ENTER_DURATION_MS = 260;
export const HOVER_PREVIEW_EXIT_DURATION_MS = 170;

/**
 * `PosterCardStyleUiState`'s hover preview fields; `trailerEnabled` is
 * `TrailerPlaybackMode.IN_APP && hoverPreviewTrailerEnabled` (desktop plays trailers in the app).
 */
export const posterHoverSettings = $state({
  enabled: true,
  openDelayMillis: 2_000,
  trailerEnabled: false,
  trailerSoundEnabled: false,
  trailerStartSeconds: 0,
});

export interface PosterHoverPreviewParams {
  item: MetaPreview;
  /** `onClick`: the preview's View Details button and the card itself. */
  onOpen: ((item: MetaPreview) => void) | null;
  /** `onLongClick`: the preview's secondary click, with the card's zoom anchor. */
  onLongPress?: PosterLongPressHandler;
  zoomAnchor?: () => PosterZoomAnchor | null;
  /** `LocalOnBackdrop`: the details screen draws its rails over the artwork backdrop. */
  onBackdrop?: boolean;
}

export interface PosterHoverPreviewEntry {
  owner: symbol;
  params: PosterHoverPreviewParams;
  /** The popup's anchor (the layout bounds of the hovered card). */
  anchor: HTMLElement;
  /** `previewVisible`: drives the enter / exit animation of the mounted popup. */
  visible: boolean;
  previewHovered: boolean;
  setPreviewHovered: (hovered: boolean) => void;
  dismissByScroll: () => void;
  /** `trailerPlaybackSource`, resolved while the card is hovered. */
  trailerSource: TrailerPlaybackSource | null;
}

/** The mounted popup (`popupMounted`), if any. */
export const posterHoverPreview = $state<{ entry: PosterHoverPreviewEntry | null }>({ entry: null });

export function posterHoverPreviewAction(node: HTMLElement, initial: PosterHoverPreviewParams | null) {
  const owner = Symbol("poster-hover-preview");
  let params = initial;
  let anchorHovered = false;
  let previewDismissedByScroll = false;
  let timer = 0;
  // The host's trailer state (`trailerRequestId`, `trailerResolutionPending`,
  // `trailerPlaybackSource`): it lives while the host does (card hovered or popup mounted).
  let trailerTimer = 0;
  let trailerPending = false;
  let trailerSource: TrailerPlaybackSource | null = null;
  let trailerGeneration = 0;

  function resetTrailer() {
    if (trailerTimer) clearTimeout(trailerTimer);
    trailerTimer = 0;
    trailerPending = false;
    trailerSource = null;
    trailerGeneration += 1;
  }

  /** `LaunchedEffect(anchorHovered, trailerPlaybackEnabled)`. */
  function scheduleTrailer() {
    if (trailerTimer) clearTimeout(trailerTimer);
    trailerTimer = 0;
    if (!anchorHovered || !posterHoverSettings.trailerEnabled || trailerSource || trailerPending || !params) return;
    const item = params.item;
    const generation = trailerGeneration;
    trailerTimer = window.setTimeout(() => {
      trailerTimer = 0;
      trailerPending = true;
      void trailerResolveForMeta(item.type, item.id)
        .catch(() => null)
        .then((source) => {
          if (generation !== trailerGeneration) return;
          trailerPending = false;
          trailerSource = posterHoverSettings.trailerEnabled ? source : null;
          if (mounted()) posterHoverPreview.entry!.trailerSource = trailerSource;
        });
    }, HOVER_TRAILER_EXTRACTION_DEBOUNCE_MS);
  }

  const mounted = () => posterHoverPreview.entry?.owner === owner;
  const clearTimer = () => {
    if (timer) clearTimeout(timer);
    timer = 0;
  };

  function unmount() {
    if (!mounted()) return;
    posterHoverPreview.entry = null;
    syncTrailer();
  }

  function mount() {
    if (!params) return;
    const entry: PosterHoverPreviewEntry = {
      owner,
      params,
      anchor: node,
      visible: false,
      previewHovered: false,
      trailerSource,
      setPreviewHovered: (hovered) => {
        if (!mounted()) return;
        posterHoverPreview.entry!.previewHovered = hovered;
        run();
      },
      dismissByScroll: () => {
        previewDismissedByScroll = true;
        clearTimer();
        unmount();
      },
    };
    posterHoverPreview.entry = entry;
  }

  // The `LaunchedEffect(anchorHovered, previewHovered, openDelayMillis, previewDismissedByScroll)`
  // of `HomePosterHoverPreviewActiveHost`: every input change restarts it.
  function run() {
    clearTimer();
    syncTrailer();
    const previewHovered = mounted() && posterHoverPreview.entry!.previewHovered;
    if (previewDismissedByScroll) {
      if (!anchorHovered && !previewHovered) previewDismissedByScroll = false;
      return;
    }
    // `needsHoverHost`: no host (and no pending open) while a zoom overlay is visible or the
    // preview is disabled.
    if (
      !params ||
      !posterHoverSettings.enabled ||
      posterZoomOverlayCoordinator.visible > 0 ||
      controllerState.isNavigationActive
    ) {
      if (mounted()) posterHoverPreview.entry!.visible = false;
      return;
    }
    if (anchorHovered || previewHovered) {
      if (!mounted()) {
        timer = window.setTimeout(() => {
          timer = 0;
          mount();
          // `withFrameNanos {}`: the popup composes hidden for a frame, then animates in.
          requestAnimationFrame(() => {
            if (mounted()) posterHoverPreview.entry!.visible = true;
          });
        }, posterHoverSettings.openDelayMillis);
      } else {
        posterHoverPreview.entry!.visible = true;
      }
    } else if (mounted()) {
      timer = window.setTimeout(() => {
        if (mounted()) posterHoverPreview.entry!.visible = false;
        timer = window.setTimeout(() => {
          timer = 0;
          unmount();
        }, HOVER_PREVIEW_EXIT_DURATION_MS);
      }, HOVER_PREVIEW_CLOSE_DELAY_MS);
    }
  }

  /** The trailer state follows the host (`needsHoverHost`) and the trailer setting. */
  function syncTrailer() {
    const hostAlive =
      posterHoverSettings.enabled &&
      posterZoomOverlayCoordinator.visible === 0 &&
      ((anchorHovered && !previewDismissedByScroll) || mounted());
    if (!hostAlive || !posterHoverSettings.trailerEnabled) {
      if (trailerSource || trailerPending || trailerTimer) resetTrailer();
      if (mounted()) posterHoverPreview.entry!.trailerSource = null;
      return;
    }
    scheduleTrailer();
  }

  const onEnter = () => {
    anchorHovered = true;
    if (controllerState.isNavigationActive) return;
    run();
  };
  const onLeave = () => {
    anchorHovered = false;
    run();
  };
  node.addEventListener("pointerenter", onEnter);
  node.addEventListener("pointerleave", onLeave);

  // The zoom overlay and the settings are inputs of `needsHoverHost` / the effect as well.
  const disposeEffects = $effect.root(() => {
    $effect(() => {
      void posterZoomOverlayCoordinator.visible;
      void posterHoverSettings.enabled;
      void posterHoverSettings.openDelayMillis;
      void posterHoverSettings.trailerEnabled;
      untrack(() => {
        if (anchorHovered || mounted()) run();
      });
    });
  });

  return {
    update(next: PosterHoverPreviewParams | null) {
      params = next;
      if (mounted() && next) posterHoverPreview.entry!.params = next;
      if (!next) {
        clearTimer();
        unmount();
      }
    },
    destroy() {
      clearTimer();
      resetTrailer();
      disposeEffects();
      node.removeEventListener("pointerenter", onEnter);
      node.removeEventListener("pointerleave", onLeave);
      unmount();
    },
  };
}
import { controllerState } from "../controller.svelte";
