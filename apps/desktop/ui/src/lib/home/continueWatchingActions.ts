// The Continue Watching long-press actions (`MainAppContent.kt:2092-2161`).
import type { ContinueWatchingItem } from "../api";

export type ContinueWatchingActionId =
  | "details"
  | "playManually"
  | "startFromBeginning"
  | "markWatched"
  | "remove";

export interface ContinueWatchingActionContext {
  /** `StreamAutoPlayPolicy.isEffectivelyEnabled` of the player settings (`streamAutoPlayEnabled`). */
  streamAutoPlayEnabled: boolean;
  /** `PlaybackAvailability.canStream(type, videoId)`. */
  canStream: boolean;
  /** `PlaybackAvailability.canPlay(...)`: a stream source or a playable download. */
  canPlay: boolean;
  /** `ContinueWatchingItem.canMarkWatched()`. */
  canMarkWatched: boolean;
}

/** `isCloudLibraryContinueWatchingItem`. */
export function isCloudContinueWatchingItem(item: Pick<ContinueWatchingItem, "parentMetaType">): boolean {
  return item.parentMetaType.toLowerCase() === "cloud";
}

/** `canSelectContinueWatchingStreams` (`MainAppContent.kt:1240-1242`). */
export function canSelectContinueWatchingStreams(
  item: Pick<ContinueWatchingItem, "parentMetaType">,
  canStream: boolean,
): boolean {
  return !isCloudContinueWatchingItem(item) && canStream;
}

/** `canPlayContinueWatching` (`MainAppContent.kt:1231-1238`). */
export function canPlayContinueWatching(
  item: Pick<ContinueWatchingItem, "parentMetaType">,
  canPlay: boolean,
): boolean {
  return isCloudContinueWatchingItem(item) || canPlay;
}

/**
 * The zoom overlay actions in their upstream order (`MainAppContent.kt:2108-2155`): Go to
 * details (not for cloud files), Play manually (`showManualPlayOption`), Start from beginning
 * (in-progress items that can play), Mark as watched and Remove.
 */
export function continueWatchingActionIds(
  item: Pick<ContinueWatchingItem, "parentMetaType" | "isNextUp">,
  context: ContinueWatchingActionContext,
): ContinueWatchingActionId[] {
  const ids: ContinueWatchingActionId[] = [];
  if (!isCloudContinueWatchingItem(item)) ids.push("details");
  if (context.streamAutoPlayEnabled && canSelectContinueWatchingStreams(item, context.canStream)) {
    ids.push("playManually");
  }
  if (!item.isNextUp && canPlayContinueWatching(item, context.canPlay)) ids.push("startFromBeginning");
  if (context.canMarkWatched) ids.push("markWatched");
  ids.push("remove");
  return ids;
}
