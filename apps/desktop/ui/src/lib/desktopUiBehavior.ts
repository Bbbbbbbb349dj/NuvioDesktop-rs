// Port of ShelfRow.kt / DesktopScrollbar.desktop.kt / DetailActionButtons.kt pure rules.

export const SHELF_ARROW_SIZE = 40;
export const SHELF_ARROW_INSET = 8;
export const SHELF_PAGE_FRACTION = 0.9;
export const SHELF_PAGE_DURATION_MS = 240;
export const HORIZONTAL_SCROLLBAR_TOP_PADDING = 8;
export const HORIZONTAL_SCROLLBAR_THICKNESS = 6;
export const HORIZONTAL_SCROLLBAR_MIN_THUMB = 48;
export const DETAIL_TOOLTIP_DELAY_MS = 400;

export function maxScrollLeft(scrollWidth: number, clientWidth: number): number {
  return Math.max(0, scrollWidth - clientWidth);
}

/** Scroll offset from the logical start (0 at LTR left / RTL right). */
export function scrollOffsetFromStart(scrollLeft: number, clientWidth: number, scrollWidth: number, rtl: boolean): number {
  const max = maxScrollLeft(scrollWidth, clientWidth);
  if (rtl) {
    // Chromium/WebKit use negative scrollLeft in RTL; Safari legacy may use positive from the left.
    const offset = scrollLeft <= 0 ? -scrollLeft : Math.max(0, max - scrollLeft);
    return Math.min(max, Math.max(0, offset));
  }
  return Math.min(max, Math.max(0, scrollLeft));
}

export function shelfDirections(scrollLeft: number, clientWidth: number, scrollWidth: number, rtl: boolean) {
  const max = maxScrollLeft(scrollWidth, clientWidth);
  const offset = scrollOffsetFromStart(scrollLeft, clientWidth, scrollWidth, rtl);
  return {
    canScrollBackward: offset > 1,
    canScrollForward: max > 0 && offset < max - 1,
  };
}

export function shelfPageDelta(clientWidth: number, padX: number, forward: boolean, rtl: boolean): number {
  const width = Math.max(1, clientWidth - padX * 2);
  const magnitude = width * SHELF_PAGE_FRACTION;
  const direction = forward ? 1 : -1;
  return (rtl ? -1 : 1) * direction * magnitude;
}

export function shelfWheelDelta(deltaX: number, rtl: boolean): number {
  return rtl ? -deltaX : deltaX;
}

export function scrollbarThumb(
  scrollLeft: number,
  clientWidth: number,
  scrollWidth: number,
  trackWidth: number,
  rtl: boolean,
): { left: number; width: number; range: number; progress: number } {
  const max = maxScrollLeft(scrollWidth, clientWidth);
  const progress = max > 0 ? scrollOffsetFromStart(scrollLeft, clientWidth, scrollWidth, rtl) / max : 0;
  const width = Math.max(
    Math.min(HORIZONTAL_SCROLLBAR_MIN_THUMB, trackWidth),
    Math.min(trackWidth, scrollWidth > 0 ? (clientWidth / scrollWidth) * trackWidth : trackWidth),
  );
  const range = Math.max(0, trackWidth - width);
  const left = rtl ? (1 - progress) * range : progress * range;
  return { left, width, range, progress };
}

export function scrollLeftFromThumbLeft(
  thumbLeft: number,
  trackWidth: number,
  thumbWidth: number,
  clientWidth: number,
  scrollWidth: number,
  rtl: boolean,
): number {
  const range = Math.max(0, trackWidth - thumbWidth);
  const clamped = Math.min(range, Math.max(0, thumbLeft));
  const progress = range > 0 ? clamped / range : 0;
  const logicalProgress = rtl ? 1 - progress : progress;
  const target = logicalProgress * maxScrollLeft(scrollWidth, clientWidth);
  return rtl ? (target === 0 ? 0 : -target) : target;
}

export function detailTooltipVisible(controllerNavigationActive: boolean): boolean {
  return !controllerNavigationActive;
}

/** Only the single hovered button may own the PlainTooltip; hover never triggers its click. */
export function nextDetailTooltip(current: string | null, hovered: string, controllerNavigationActive: boolean): string | null {
  if (controllerNavigationActive) return null;
  return current === hovered ? current : hovered;
}

export function tooltipPlacement(
  anchor: { left: number; right: number; top: number; bottom: number; width: number },
  tooltip: { width: number; height: number },
  viewport: { width: number; height: number },
): { left: number; top: number } {
  const margin = 8;
  const gap = 8;
  const maxLeft = Math.max(margin, viewport.width - margin - tooltip.width);
  const centered = anchor.left + anchor.width / 2 - tooltip.width / 2;
  const left = Math.min(maxLeft, Math.max(margin, centered));
  const above = anchor.top - gap - tooltip.height;
  const top = above < margin ? Math.min(Math.max(margin, anchor.bottom + gap), viewport.height - margin - tooltip.height) : above;
  return { left, top };
}
