// Desktop Coil image decode policy at upstream 3bc13a527 (`AsyncImage.kt`,
// `AsyncImage.desktop.kt`, `DesktopCardPrefetchOptions.desktop.kt`): catalog/shelf cards,
// collection covers and Continue Watching use a 640 px long-edge cap; the generic Auto/default
// path (catalog grid, logos, cast, hover preview) caps at 2048 px; hero/detail backdrops are
// explicitly unresized (`Disabled`). Each surface keeps its own policy function so a future
// upstream tier policy (e.g. "Automatic" 384/512 alongside 640) can replace one entry without
// touching callers.

export const DESKTOP_CARD_DECODE_SIZE_PX = 640;
export const DESKTOP_HERO_MAX_DECODE_SIZE_PX = 2048;

export type ImageSurface =
  | "catalogPoster"
  | "catalogScreenPoster"
  | "posterGrid"
  | "collectionCover"
  | "continueWatching"
  | "collectionSheetThumb"
  | "heroBackdrop"
  | "detailBackdrop"
  | "hoverPreview"
  | "logo"
  | "castAvatar"
  | "personAvatar"
  | "addonIcon"
  | "streamBadge"
  | "profileAvatar"
  | "blurredBackdrop";

export function catalogPosterDecodeLimit(): number {
  return DESKTOP_CARD_DECODE_SIZE_PX;
}

export function catalogScreenPosterDecodeLimit(): number {
  // `CatalogScreen.kt:505-511` omits desktopImageScaling, so desktop Coil uses Auto (2048).
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function posterGridDecodeLimit(): number {
  return DESKTOP_CARD_DECODE_SIZE_PX;
}

export function collectionCoverDecodeLimit(): number {
  return DESKTOP_CARD_DECODE_SIZE_PX;
}

export function continueWatchingDecodeLimit(): number {
  return DESKTOP_CARD_DECODE_SIZE_PX;
}

export function collectionSheetThumbDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function heroBackdropDecodeLimit(): number | null {
  // `HomeHeroSection.kt:308-343` and detail heroes pass Disabled: unresized.
  return null;
}

export function detailBackdropDecodeLimit(): number | null {
  return null;
}

export function hoverPreviewDecodeLimit(): number {
  // `HomePosterHoverPreview.kt:446-452` uses the default Auto path (2048).
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function logoDecodeLimit(): number {
  // Logos are Auto (2048), `ContentScale.Fit`.
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function castAvatarDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function personAvatarDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function addonIconDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function streamBadgeDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function profileAvatarDecodeLimit(): number {
  return DESKTOP_HERO_MAX_DECODE_SIZE_PX;
}

export function blurredBackdropDecodeLimit(): number {
  // `ArtworkBackdrop.kt:61-65`: exact 128 px blurred palette bitmap.
  return 128;
}

const LIMITS: Record<ImageSurface, () => number | null> = {
  catalogPoster: catalogPosterDecodeLimit,
  catalogScreenPoster: catalogScreenPosterDecodeLimit,
  posterGrid: posterGridDecodeLimit,
  collectionCover: collectionCoverDecodeLimit,
  continueWatching: continueWatchingDecodeLimit,
  collectionSheetThumb: collectionSheetThumbDecodeLimit,
  heroBackdrop: heroBackdropDecodeLimit,
  detailBackdrop: detailBackdropDecodeLimit,
  hoverPreview: hoverPreviewDecodeLimit,
  logo: logoDecodeLimit,
  castAvatar: castAvatarDecodeLimit,
  personAvatar: personAvatarDecodeLimit,
  addonIcon: addonIconDecodeLimit,
  streamBadge: streamBadgeDecodeLimit,
  profileAvatar: profileAvatarDecodeLimit,
  blurredBackdrop: blurredBackdropDecodeLimit,
};

/** Long-edge decode cap in physical pixels for a surface, or `null` for unresized artwork. */
export function decodeLimitForSurface(surface: ImageSurface): number | null {
  return LIMITS[surface]();
}

/**
 * Requested long edge in physical pixels: the surface's fixed upstream decode limit, never the
 * rendered card size (deriving from rendered size is upstream PR #1448's Automatic policy, not
 * Dev). The Rust cache preserves aspect and never upscales smaller source images.
 */
export function targetImageEdge(surface: ImageSurface): number | null {
  return decodeLimitForSurface(surface);
}
