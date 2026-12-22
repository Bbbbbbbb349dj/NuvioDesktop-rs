import type { ContinueWatchingItem, MetaDetails, MetaVideo } from "../api";
import type { PartyMedia } from "../party.svelte";

/** `StreamLaunch` (`StreamLaunchStore.kt`) as `StreamsPanel` takes it. */
export interface StreamLaunch {
  meta: Pick<MetaDetails, "id" | "type" | "name" | "description" | "logo" | "poster" | "background"> & {
    imdbId: string | null;
  };
  title: string;
  logo: string | null;
  poster: string | null;
  background: string | null;
  episode: MetaVideo | null;
  startFromBeginning: boolean;
  manualSelection: boolean;
  /** `resumePositionMs`: where to start when nothing was watched yet. */
  initialPositionMs: number | null;
}

/**
 * The launch's video when it is not the title itself: `StreamLaunch.videoId` names what to search
 * whatever its numbers. An anime entry may have an episode without a season (`kitsu:<id>:5`), and a
 * movie or a channel a video id of its own (KEY-01).
 */
function launchVideo(
  parentMetaId: string,
  video: {
    id: string;
    season: number | null;
    episode: number | null;
    title: string | null;
    thumbnail: string | null;
    overview: string | null;
    released: string | null;
  },
): MetaVideo | null {
  if (video.season === null && video.episode === null && video.id === parentMetaId) return null;
  return {
    id: video.id,
    title: video.title ?? "",
    released: video.released,
    available: true,
    thumbnail: video.thumbnail,
    seasonPoster: null,
    season: video.season,
    episode: video.episode,
    overview: video.overview,
    runtime: null,
    rating: null,
  };
}

/** `openContinueWatching` (`MainAppContent.kt:1288-1306`). */
export function continueWatchingStreamLaunch(
  item: ContinueWatchingItem,
  startFromBeginning: boolean,
  manualSelection: boolean,
): StreamLaunch {
  return {
    meta: {
      id: item.parentMetaId,
      type: item.parentMetaType,
      name: item.title,
      imdbId: null,
      description: item.pauseDescription,
      logo: item.logo,
      poster: item.poster,
      background: item.background,
    },
    title: item.title,
    logo: item.logo,
    poster: item.poster,
    background: item.background,
    episode: launchVideo(item.parentMetaId, {
      id: item.videoId || item.parentMetaId,
      season: item.seasonNumber,
      episode: item.episodeNumber,
      title: item.episodeTitle,
      thumbnail: item.episodeThumbnail,
      overview: item.pauseDescription,
      released: item.released,
    }),
    startFromBeginning,
    manualSelection,
    initialPositionMs: startFromBeginning ? null : item.resumePositionMs || null,
  };
}

/**
 * `openPartyMedia` (`MainAppContent.kt:1104-1128`): the list is always shown, so the member picks a
 * source or the host's (KEY-02), and playback starts where the party is; `positionMs` is null when
 * the party has no position for this title yet.
 */
export function partyStreamLaunch(media: PartyMedia, positionMs: number | null): StreamLaunch {
  const logo = media.logo ?? null;
  const poster = media.poster ?? null;
  const background = media.background ?? null;
  return {
    // `pauseDescription = null`.
    meta: { id: media.meta_id, type: media.meta_type, name: media.title, imdbId: null, description: null, logo, poster, background },
    title: media.title,
    logo,
    poster,
    background,
    episode: launchVideo(media.meta_id, {
      id: media.video_id ?? media.meta_id,
      season: media.season ?? null,
      episode: media.episode ?? null,
      title: media.episode_title ?? null,
      thumbnail: null,
      overview: null,
      released: null,
    }),
    startFromBeginning: positionMs === null,
    manualSelection: true,
    initialPositionMs: positionMs,
  };
}
