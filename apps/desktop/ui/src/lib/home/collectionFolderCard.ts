// `CollectionFolderCard` sizing and artwork (`HomeCollectionRowSection.kt` at 9419c682c).

/** `PosterShape` of a folder (`CollectionFolder.posterShape`). */
export type FolderPosterShape = "Poster" | "Landscape" | "Square";

interface FolderLike {
  tileShape: string;
  coverImageUrl?: string | null;
  focusGifUrl?: string | null;
  mobileFocusGifEnabled: boolean;
}

/** `PosterLandscapeAspectRatio`. */
export const POSTER_LANDSCAPE_ASPECT_RATIO = 1.77;
/** Poster card ratio of `CollectionFolderCard`. */
export const FOLDER_POSTER_ASPECT_RATIO = 0.675;
/** `PosterLandscapeWidthScale`. */
const POSTER_LANDSCAPE_WIDTH_SCALE = 180 / 110;

/** `CollectionFolder.posterShape`: `poster`, `landscape`/`wide`, `square`, any case; else poster. */
export function folderPosterShape(tileShape: string): FolderPosterShape {
  switch (tileShape.toLowerCase()) {
    case "landscape":
    case "wide":
      return "Landscape";
    case "square":
      return "Square";
    default:
      return "Poster";
  }
}

/** `desktopCatalogShelfPosterBaseWidthDp`: the poster width × 1.4, rounded. */
export function desktopCatalogShelfPosterBaseWidth(widthDp: number): number {
  return Math.round(widthDp * 1.4);
}

/**
 * `CollectionFolderCard`: the catalog landscape mode turns every folder into a landscape card;
 * posters and squares take the shelf poster width, landscape cards `landscapePosterWidth`.
 */
export function collectionFolderCardSize(
  folder: Pick<FolderLike, "tileShape">,
  posterWidthDp: number,
  landscapeMode: boolean,
): { shape: FolderPosterShape; width: number; aspectRatio: number } {
  const base = desktopCatalogShelfPosterBaseWidth(posterWidthDp);
  const shape = landscapeMode ? "Landscape" : folderPosterShape(folder.tileShape);
  switch (shape) {
    case "Landscape":
      return { shape, width: base * POSTER_LANDSCAPE_WIDTH_SCALE, aspectRatio: POSTER_LANDSCAPE_ASPECT_RATIO };
    case "Square":
      return { shape, width: base, aspectRatio: 1 };
    default:
      return { shape, width: base, aspectRatio: FOLDER_POSTER_ASPECT_RATIO };
  }
}

function firstNonBlank(...candidates: (string | null | undefined)[]): string | null {
  const found = candidates.find((candidate) => candidate != null && candidate.trim() !== "");
  return found ? found.trim() : null;
}

/**
 * `collectionFolderCardImageUrl`: the focus GIF first when the folder's `mobileFocusGifEnabled`
 * (the editor's "Show GIF when configured", `CollectionMobileSettingsRepository`) is on, else the
 * cover (`HomeCollectionRowSection.kt:199`).
 */
export function collectionFolderCardImageUrl(folder: FolderLike): string | null {
  return folder.mobileFocusGifEnabled
    ? firstNonBlank(folder.focusGifUrl, folder.coverImageUrl)
    : firstNonBlank(folder.coverImageUrl);
}

/** `isAnimatedCollectionFolderImage`: the card shows the folder's focus GIF. */
export function isAnimatedCollectionFolderImage(folder: FolderLike, imageUrl: string): boolean {
  const gifUrl = firstNonBlank(folder.focusGifUrl);
  return gifUrl !== null && folder.mobileFocusGifEnabled && imageUrl === gifUrl;
}

/**
 * `CollectionCardRemoteImage` (desktop): the static cover stays underneath; the GIF plays over it
 * while the card is hovered, or always when there is no static cover.
 */
export function collectionFolderCardLayers(
  folder: FolderLike,
  animateGifs: boolean,
  hovered: boolean,
): { base: string; animated: string | null } | null {
  const imageUrl = collectionFolderCardImageUrl(folder);
  if (!imageUrl) return null;
  const animateIfPossible = animateGifs && isAnimatedCollectionFolderImage(folder, imageUrl);
  const staticImageUrl = firstNonBlank(folder.coverImageUrl);
  const base = animateIfPossible ? (staticImageUrl ?? imageUrl) : imageUrl;
  const shouldAnimate = animateIfPossible && (hovered || staticImageUrl === null);
  return { base, animated: shouldAnimate && base !== imageUrl ? imageUrl : null };
}
