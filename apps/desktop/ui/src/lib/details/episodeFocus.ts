// Port of d80f5c253 Next Up focus: ContinueWatchingItem.toContinueWatchingDetailRoute.
export interface EpisodeFocus {
  videoId: string;
  seasonNumber: number | null;
  episodeNumber: number | null;
}

export interface ContinueWatchingFocusSource {
  isNextUp: boolean;
  videoId: string;
  seasonNumber: number | null;
  episodeNumber: number | null;
}

export function episodeFocusFromContinueWatching(item: ContinueWatchingFocusSource): EpisodeFocus | null {
  if (!item.isNextUp) return null;
  return {
    videoId: item.videoId ?? "",
    seasonNumber: item.seasonNumber,
    episodeNumber: item.episodeNumber,
  };
}

export function normalizeFocusSeason(season: number | null | undefined): number {
  return season ?? 0;
}

export function resolveFocusedEpisode<T extends { id: string; season: number | null; episode: number | null }>(
  videos: readonly T[],
  focus: EpisodeFocus | null | undefined,
): T | null {
  if (!focus) return null;
  if (focus.videoId.trim()) {
    const byId = videos.find((video) => video.id === focus.videoId);
    if (byId) return byId;
  }
  if (focus.episodeNumber == null) return null;
  const season = normalizeFocusSeason(focus.seasonNumber);
  return (
    videos.find(
      (video) => video.episode === focus.episodeNumber && normalizeFocusSeason(video.season) === season,
    ) ?? null
  );
}

// Port of d80f5c253 rememberEpisodeFocusScroll: scroll the details page so the episodes section
// stays in view while late metadata above loads; stop when the user scrolls.
export const DETAIL_EPISODE_FOCUS_HEADER_INSET_PX = 56;

export class EpisodeFocusScrollKeeper {
  didFocus = false;
  keepInView = true;

  markUserScroll(): void {
    this.keepInView = false;
  }

  targetScrollY(sectionTopInDocument: number, headerInsetPx = DETAIL_EPISODE_FOCUS_HEADER_INSET_PX): number | null {
    if (!this.keepInView) return null;
    this.didFocus = true;
    return Math.max(0, sectionTopInDocument - headerInsetPx);
  }

  repositionIfNeeded(
    currentScrollY: number,
    sectionTopInDocument: number,
    scrollInProgress: boolean,
    headerInsetPx = DETAIL_EPISODE_FOCUS_HEADER_INSET_PX,
  ): number | null {
    if (!this.keepInView) return null;
    if (scrollInProgress) {
      this.keepInView = false;
      return null;
    }
    const target = Math.max(0, sectionTopInDocument - headerInsetPx);
    if (Math.abs(currentScrollY - target) <= 1) return null;
    this.didFocus = true;
    return target;
  }
}
