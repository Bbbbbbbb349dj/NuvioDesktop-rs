import type { ContinueWatchingItem } from "../api";
import { localizedEpisodeTitle, t } from "../i18n.svelte";
import { computeAirDateBadgeText, computePremiereBadgeText, todayIsoDate } from "../release";

// The texts, badge tones and artwork blur of the Continue Watching cards
// (`HomeContinueWatchingSection.kt`).

/** `ContinueWatchingItem.shouldBlurContinueWatchingArtwork` (`HomeContinueWatchingSection.kt:264-275`):
 *  an unwatched episode's own thumbnail (next up, or under `WatchProgressCompletionPercentThreshold`
 *  90 %), never one already watched. */
export function shouldBlurContinueWatchingArtwork(
  item: Pick<
    ContinueWatchingItem,
    "isWatched" | "isNextUp" | "progressFraction" | "episodeThumbnail" | "background" | "poster"
  >,
  blurUnwatchedEpisodes: boolean,
  useEpisodeThumbnails: boolean,
  artworkUrl: string | null | undefined,
): boolean {
  if (!blurUnwatchedEpisodes || !useEpisodeThumbnails || item.isWatched) return false;
  const thumbnail = item.episodeThumbnail?.trim();
  if (!thumbnail) return false;
  if ([item.background, item.poster].some((url) => url?.trim() === thumbnail)) return false;
  const artwork = artworkUrl?.trim();
  if (!artwork) return false;
  const isUnwatched = item.isNextUp || item.progressFraction < 0.9;
  return isUnwatched && artwork === thumbnail;
}

type CardItem = Pick<
  ContinueWatchingItem,
  | "parentMetaType"
  | "seasonNumber"
  | "episodeNumber"
  | "episodeTitle"
  | "released"
  | "isPremiere"
  | "isReleaseAlert"
  | "isNewSeasonRelease"
  | "progressFraction"
  | "durationMs"
  | "resumePositionMs"
>;

function hasEpisode(item: CardItem): boolean {
  return item.seasonNumber !== null && item.episodeNumber !== null;
}

/** The Card's `airDateText` (`:694-701`): a premiere's badge text, else the full air date of an
 *  episode not started yet. */
export function cardAirDateText(item: CardItem, today = todayIsoDate(), now = Date.now()): string | null {
  if (item.isPremiere) return computePremiereBadgeText(item.released, today, now);
  if (item.progressFraction <= 0 && hasEpisode(item)) {
    return computeAirDateBadgeText(item.released, today, now);
  }
  return null;
}

/** `continueWatchingProgressPercent`. */
export function continueWatchingProgressPercent(progressFraction: number): number {
  return Math.min(99, Math.max(1, Math.round(progressFraction * 100)));
}

/** `continueWatchingCardBadgeText` (`:866-899`): the time left of a started item, else the
 *  premiere, release alert, air date or Next Up. */
export function cardBadgeText(item: CardItem, airDateText: string | null): string {
  if (item.progressFraction > 0) {
    if (item.durationMs <= 0) {
      return t("home_continue_watching_watched", `${continueWatchingProgressPercent(item.progressFraction)}%`);
    }
    const position =
      item.resumePositionMs > 0
        ? item.resumePositionMs
        : Math.trunc(item.durationMs * Math.min(1, Math.max(0, item.progressFraction)));
    const remaining = Math.max(1, Math.floor(Math.max(0, item.durationMs - position) / 60_000));
    const hours = Math.floor(remaining / 60);
    return hours > 0
      ? t("home_continue_watching_hours_minutes_left", hours, remaining % 60)
      : t("home_continue_watching_minutes_left", remaining);
  }
  if (item.isPremiere) return airDateText ?? t("cw_premiere");
  if (item.isReleaseAlert && item.isNewSeasonRelease) return t("cw_new_season");
  if (item.isReleaseAlert) return t("cw_new_episode");
  return airDateText ?? t("home_continue_watching_up_next");
}

/** The Wide (`:973-990`) and Poster (`:1105-1121`, short dates) status badge: only for an
 *  episode not started yet. */
export function statusBadgeText(
  item: CardItem,
  short: boolean,
  today = todayIsoDate(),
  now = Date.now(),
): string | null {
  if (item.progressFraction > 0 || !hasEpisode(item)) return null;
  if (item.isPremiere) return computePremiereBadgeText(item.released, today, now) ?? t("cw_premiere");
  if (item.isReleaseAlert) return item.isNewSeasonRelease ? t("cw_new_season") : t("cw_new_episode");
  return computeAirDateBadgeText(item.released, today, now, short) ?? t("home_continue_watching_up_next");
}

/** `continueWatchingBadgeBackground` (`:1220-1226`): premiere, new season and new episode
 *  colours, in that order; otherwise the background at 80 %. */
export function badgeTone(item: CardItem): "premiere" | "season" | "episode" | null {
  if (item.isPremiere) return "premiere";
  if (item.isNewSeasonRelease) return "season";
  if (item.isReleaseAlert) return "episode";
  return null;
}

/** `streams_episode_badge`: the Card and Poster episode code. */
export function episodeBadge(item: CardItem): string | null {
  return hasEpisode(item) ? t("streams_episode_badge", item.seasonNumber!, item.episodeNumber!) : null;
}

/** `localizedContinueWatchingMetaLine` (`:132-141`): the Wide card's meta line. */
export function metaLine(item: CardItem): string {
  if (hasEpisode(item)) return t("compose_player_episode_code_full", item.seasonNumber!, item.episodeNumber!);
  return item.parentMetaType.toLowerCase() === "cloud" ? t("library_source_cloud") : t("media_movie");
}

/** The Wide card's episode line: `localizedEpisodeTitle` (`:950`). */
export function episodeLine(item: CardItem): string | null {
  return localizedEpisodeTitle(item.episodeTitle, item.episodeNumber);
}

/** The Card's line under the title: the episode title, else the air date (`:713`). */
export function cardEpisodeLine(item: CardItem, airDateText: string | null): string | null {
  return episodeLine(item) ?? airDateText;
}
