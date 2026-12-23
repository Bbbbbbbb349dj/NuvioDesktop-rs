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

/** `continueWatchingItemKey`: one card per title, so its next episode takes the card over in place. */
export function continueWatchingItemKey(item: { parentMetaId: string; videoId: string }): string {
  return item.parentMetaId.trim() ? item.parentMetaId : item.videoId;
}
