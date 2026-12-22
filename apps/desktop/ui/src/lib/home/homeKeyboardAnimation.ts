// 2a25a6ef4 web-equivalent of ControllerFocusEngine revealHomeRow tween(200, FastOutSlowIn)
// and repeated vertical navigation during an active animation.
export const HOME_ROW_REVEAL_DURATION_MS = 200;
export const EDGE_MARGIN_PX = 16;

export function fastOutSlowIn(t: number): number {
  const x = Math.min(1, Math.max(0, t));
  // Cubic-bezier approximation of Compose FastOutSlowInEasing (0.4, 0, 0.2, 1).
  return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
}

export function revealAnimationScrollY(fromY: number, toY: number, elapsedMs: number, durationMs = HOME_ROW_REVEAL_DURATION_MS): number {
  if (durationMs <= 0) return toY;
  return fromY + (toY - fromY) * fastOutSlowIn(elapsedMs / durationMs);
}

export function shelfRevealTargetY(scrollY: number, sectionTop: number, sectionHeight: number, viewportHeight: number): number {
  const desiredTop = Math.max(EDGE_MARGIN_PX, (viewportHeight - sectionHeight) / 2);
  return Math.max(0, scrollY + sectionTop - desiredTop);
}

export function nextShelfFocusIndex(currentIndex: number, direction: 1 | -1, count: number): number {
  if (count <= 0) return -1;
  if (currentIndex < 0) return direction > 0 ? 0 : count - 1;
  return Math.min(count - 1, Math.max(0, currentIndex + direction));
}

export function isScrollAnimationActive(elapsedMs: number, durationMs = HOME_ROW_REVEAL_DURATION_MS): boolean {
  return elapsedMs >= 0 && elapsedMs < durationMs;
}

// ControllerFocusEngine.kt: entering navigation waits one frame (withFrameNanos) before the home
// vertical scroll animation starts; home rows use unclipped bounds in the DOM port already because
// collectFocusables inspects mounted DOM nodes via getBoundingClientRect (no viewport clipping).
export function enteringNavigationFrameDelay(enteringNavigation: boolean): number {
  return enteringNavigation ? 1 : 0;
}
