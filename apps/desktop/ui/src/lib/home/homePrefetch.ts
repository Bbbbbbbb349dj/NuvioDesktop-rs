import { imageUrl, type MetaPreview } from "../api";

// Desktop poster prefetch (`HomeCatalogSection.kt:147-207`): `DesktopPrefetchedKeyCapacity = 200`,
// bounded LRU of URLs already enqueued, and the same per-item URL/fallback choice as the card.
const DESKTOP_PREFETCHED_KEY_CAPACITY = 200;
const prefetchedKeys = new Set<string>();
const activePrefetches = new Set<HTMLImageElement>();

export interface DesktopPrefetchOptions {
  isLandscapeMode: boolean;
  alwaysShowLandscapeClearlogo: boolean;
  animated: boolean;
}

function recordDesktopPrefetchedKey(key: string): boolean {
  if (prefetchedKeys.delete(key)) {
    prefetchedKeys.add(key);
    return false;
  }
  prefetchedKeys.add(key);
  if (prefetchedKeys.size > DESKTOP_PREFETCHED_KEY_CAPACITY) {
    const oldest = prefetchedKeys.values().next().value;
    if (oldest !== undefined) prefetchedKeys.delete(oldest);
  }
  return true;
}

export function prefetchDesktopPosterItems(
  items: MetaPreview[],
  options: DesktopPrefetchOptions,
): void {
  for (const item of items) {
    const effectiveLandscapePoster = options.alwaysShowLandscapeClearlogo
      ? null
      : item.landscapePoster;
    const url = (
      options.isLandscapeMode
        ? (effectiveLandscapePoster ?? item.banner ?? item.poster)
        : item.poster
    )?.trim();
    if (!url) continue;
    const cacheTrackingKey = options.animated ? `${url}#anim` : url;
    if (!recordDesktopPrefetchedKey(cacheTrackingKey)) continue;
    const fallbackUrl = (
      options.isLandscapeMode && effectiveLandscapePoster
        ? (item.banner ?? item.rawPosterUrl)
        : item.rawPosterUrl
    )?.trim();
    const hasFallback = Boolean(fallbackUrl && fallbackUrl !== url);

    const image = new Image();
    image.decoding = "async";
    const release = () => {
      image.onload = null;
      image.onerror = null;
      activePrefetches.delete(image);
    };
    image.onload = release;
    image.onerror = () => {
      if (hasFallback && image.dataset.fallback !== "1") {
        image.dataset.fallback = "1";
        image.src = imageUrl(fallbackUrl, "catalogPoster");
        return;
      }
      release();
    };
    activePrefetches.add(image);
    image.src = imageUrl(url, "catalogPoster");
  }
}
