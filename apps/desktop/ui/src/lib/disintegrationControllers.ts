import { DisintegrationRequestController } from "./disintegrationRequest";

// `MainAppContent`: one controller for the Library lists, one for Continue Watching.
export const libraryDisintegrationRequests = new DisintegrationRequestController<string>();
export const continueWatchingDisintegrationRequests = new DisintegrationRequestController<string>();

/** `librarySectionItemKey`: section list key + item type/id. */
export function librarySectionItemKey(
  sectionType: string,
  item: { type: string; id: string },
): string {
  return `${sectionType}|${item.type}|${item.id}`;
}

/** `continueWatchingItemKey`: parentMetaId + season/episode (-1 when missing). */
export function continueWatchingItemKey(item: {
  parentMetaId: string;
  seasonNumber: number | null;
  episodeNumber: number | null;
}): string {
  return `${item.parentMetaId}:${item.seasonNumber ?? -1}:${item.episodeNumber ?? -1}`;
}
