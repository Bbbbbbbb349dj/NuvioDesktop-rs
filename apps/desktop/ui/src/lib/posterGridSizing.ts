// `PosterGridSizing.kt` / `PosterCardDimensions.kt`.

const POSTER_GRID_MINIMUM_COLUMNS = 3;
const POSTER_GRID_SPACING = 12;
const POSTER_GRID_HORIZONTAL_PADDING = 16;

/** `catalogPosterBaseWidthDp` on desktop: × `NuvioDesktopCatalogPosterScale` (1.4). */
export function catalogPosterBaseWidth(widthDp: number): number {
  return Math.round(widthDp * 1.4);
}

/** `landscapePosterWidth`: × 180 / 110. */
export function landscapePosterWidth(baseWidth: number): number {
  return (baseWidth * 180) / 110;
}

/** `posterGridColumnCountForWidth`. */
export function posterGridColumnCountForWidth(width: number): number {
  if (width >= 1400) return 7;
  if (width >= 1200) return 6;
  if (width >= 1000) return 5;
  if (width >= 840) return 4;
  return POSTER_GRID_MINIMUM_COLUMNS;
}

/** `posterGridColumnCountForCatalogWidth`. */
export function posterGridColumnCountForCatalogWidth(width: number, widthDp: number): number {
  const poster = catalogPosterBaseWidth(widthDp);
  const available = Math.max(0, width - POSTER_GRID_HORIZONTAL_PADDING * 2);
  return Math.max(
    POSTER_GRID_MINIMUM_COLUMNS,
    Math.trunc((available + POSTER_GRID_SPACING) / (poster + POSTER_GRID_SPACING)),
  );
}

/** `ultrawideViewportProgress`: 0 at 16:9, 1 at 32:9. */
function ultrawideViewportProgress(width: number, height: number): number {
  if (height <= 0) return 0;
  const aspect = width / height;
  return Math.min(1, Math.max(0, (aspect - 16 / 9) / (32 / 9 - 16 / 9)));
}

/** `posterGridColumnCountForViewport` (desktop sizing). */
export function posterGridColumnCountForViewport(width: number, height: number, widthDp: number): number {
  const breakpointColumns = posterGridColumnCountForWidth(width);
  const progress = ultrawideViewportProgress(width, height);
  if (progress <= 0) return breakpointColumns;
  const referenceWidth = Math.min(width, height * (16 / 9));
  const referenceColumns = posterGridColumnCountForWidth(referenceWidth);
  const referenceAvailable = Math.max(0, referenceWidth - POSTER_GRID_HORIZONTAL_PADDING * 2);
  const referencePoster =
    (referenceAvailable - POSTER_GRID_SPACING * (referenceColumns - 1)) / referenceColumns;
  const sharedPoster = catalogPosterBaseWidth(widthDp);
  const targetPoster = referencePoster + (sharedPoster - referencePoster) * progress;
  const available = Math.max(0, width - POSTER_GRID_HORIZONTAL_PADDING * 2);
  const responsiveColumns = Math.max(
    POSTER_GRID_MINIMUM_COLUMNS,
    Math.round((available + POSTER_GRID_SPACING) / (targetPoster + POSTER_GRID_SPACING)),
  );
  return Math.max(breakpointColumns, responsiveColumns);
}
