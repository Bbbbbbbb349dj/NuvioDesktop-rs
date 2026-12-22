/**
 * `PosterZoomOverlayCoordinator`: whether a poster zoom action overlay is on screen. Every
 * `NuvioPosterZoomActionOverlay` shows it while mounted, and the hover previews stay closed
 * meanwhile.
 */
export const posterZoomOverlayCoordinator = $state({ visible: 0 });

export function showPosterZoomOverlay() {
  posterZoomOverlayCoordinator.visible += 1;
}

export function hidePosterZoomOverlay() {
  posterZoomOverlayCoordinator.visible = Math.max(0, posterZoomOverlayCoordinator.visible - 1);
}
