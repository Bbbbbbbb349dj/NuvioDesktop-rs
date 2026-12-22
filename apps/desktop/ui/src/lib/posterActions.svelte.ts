import type { LibraryItem, MetaPreview } from "./api";
import type { PosterZoomAnchor } from "./NuvioPosterZoomActionOverlay.svelte";

/**
 * `PosterActionTarget` with its `PosterZoomAnchor`: the poster whose action overlay is open
 * (`selectedPosterActionTarget` / `selectedPosterAnchor` in `MainAppContent`).
 */
export interface PosterActionTarget {
  preview: MetaPreview;
  /** Set when the poster is a library entry (Library screen or its View All catalog). */
  libraryItem?: LibraryItem | null;
  /** `libraryListKey`: the Library section's list key the poster came from. */
  libraryListKey?: string | null;
  anchor: PosterZoomAnchor;
}

export const posterActions = $state<{ target: PosterActionTarget | null }>({ target: null });

/** `openPosterActions`. */
export function openPosterActions(target: PosterActionTarget) {
  if (posterActions.target) return;
  (document.activeElement as HTMLElement | null)?.blur?.();
  posterActions.target = target;
}

/** A poster card's `onLongClick`, with the card's zoom anchor. */
export type PosterLongPressHandler = ((item: MetaPreview, anchor: PosterZoomAnchor) => void) | null;

/** `onPosterLongClick = { meta -> openPosterActions(PosterActionTarget(meta)) }`. */
export const openPreviewActions: NonNullable<PosterLongPressHandler> = (preview, anchor) =>
  openPosterActions({ preview, anchor });
