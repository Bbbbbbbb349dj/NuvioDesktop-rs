// Continue Watching card texts, badges, artwork blur and click action against upstream
// NuvioDesktop 9419c682c (`HomeContinueWatchingSection.kt`, `AirDateUtils.kt`, `HomeScreen.kt`;
// audit CW-05, CW-06 and CW-14).
import test from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// `t` renders the key and its arguments, so the tests read which string and form was chosen.
const i18n = `data:text/javascript,${encodeURIComponent(
  "export const t = (key, ...params) => params.length ? key + '(' + params.join(',') + ')' : key;" +
    "export const localeTag = () => 'en-US';" +
    "export const localizeMessage = (text) => text;" +
    "export const localizedMediaStatusLabel = (status) => status;" +
    "export const localizedMediaTypeLabel = (type) => type;" +
    "export const localizedEpisodeTitle = (title, number) => {" +
    "  const value = title?.trim(); if (!value) return null;" +
    "  const match = /^Episode\\s+(\\d+)$/i.exec(value);" +
    "  return match ? 'streams_episode_fallback_title ' + (match[1] ?? number) : value; };",
)}`;
// `api.ts` only needs these at call time; the tests never reach the Tauri runtime.
const stubs = {
  "@tauri-apps/api/core":
    "export const invoke = () => Promise.reject(new Error('no Tauri runtime')); export class Channel {}",
  "./removalConfirmation.svelte": "export const withRemovalConfirmation = (action) => action;",
  "./library/trackingMembership": "export const showTrackingMembershipRewriteFeedback = () => {};",
};
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "../i18n.svelte" || specifier === "./i18n.svelte") return { url: i18n, shortCircuit: true };
    if (specifier in stubs) {
      return { url: `data:text/javascript,${encodeURIComponent(stubs[specifier])}`, shortCircuit: true };
    }
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (specifier.startsWith(".")) return nextResolve(`${specifier}.ts`, context);
      throw error;
    }
  },
});

const { computePremiereBadgeText } = await import("../apps/desktop/ui/src/lib/release.ts");
const text = await import("../apps/desktop/ui/src/lib/home/continueWatchingCardText.ts");
const { continueWatchingOpensDetails } = await import("../apps/desktop/ui/src/lib/api.ts");

const TODAY = "2026-12-17";
const NOW = Date.parse("2026-12-17T12:00:00Z");
const episode = {
  parentMetaType: "series",
  seasonNumber: 2,
  episodeNumber: 1,
  episodeTitle: null,
  released: null,
  isPremiere: false,
  isReleaseAlert: false,
  isNewSeasonRelease: false,
  progressFraction: 0,
  durationMs: 0,
  resumePositionMs: 0,
};

test("premiere badge text follows the days until release", () => {
  assert.equal(computePremiereBadgeText(null, TODAY, NOW), null);
  assert.equal(computePremiereBadgeText("2026-12-01", TODAY, NOW), "cw_premiere");
  assert.equal(computePremiereBadgeText("2026-12-18", TODAY, NOW), "cw_premiere_tomorrow");
  assert.equal(computePremiereBadgeText("2026-12-21", TODAY, NOW), "cw_premiere_in_days(4)");
  assert.match(computePremiereBadgeText("2027-01-30", TODAY, NOW), /^cw_premiere_date\(/);
});

test("the card shows the full air date and puts it under the title without an episode title", () => {
  const item = { ...episode, released: "2026-12-19" };
  const airDate = text.cardAirDateText(item, TODAY, NOW);
  assert.equal(airDate, "cw_airs_in_days(2)");
  assert.equal(text.cardBadgeText(item, airDate), airDate);
  assert.equal(text.cardEpisodeLine(item, airDate), airDate);
  assert.equal(text.cardEpisodeLine({ ...item, episodeTitle: "Episode 1" }, airDate), "streams_episode_fallback_title 1");
  // Started items have no air date.
  assert.equal(text.cardAirDateText({ ...item, progressFraction: 0.4 }, TODAY, NOW), null);
});

test("only the poster badge uses the short air date", () => {
  const item = { ...episode, released: "2026-12-19" };
  assert.equal(text.statusBadgeText(item, false, TODAY, NOW), "cw_airs_in_days(2)");
  assert.equal(text.statusBadgeText(item, true, TODAY, NOW), "cw_airs_in_days_short(2)");
  assert.equal(text.statusBadgeText({ ...item, progressFraction: 0.5 }, false, TODAY, NOW), null);
  assert.equal(text.statusBadgeText({ ...episode }, false, TODAY, NOW), "home_continue_watching_up_next");
});

test("a premiere comes before release alerts in text and colour", () => {
  const premiere = { ...episode, released: "2026-12-18", isPremiere: true, isReleaseAlert: true, isNewSeasonRelease: true };
  const airDate = text.cardAirDateText(premiere, TODAY, NOW);
  assert.equal(airDate, "cw_premiere_tomorrow");
  assert.equal(text.cardBadgeText(premiere, airDate), "cw_premiere_tomorrow");
  assert.equal(text.cardBadgeText({ ...premiere, released: null }, null), "cw_premiere");
  assert.equal(text.statusBadgeText(premiere, true, TODAY, NOW), "cw_premiere_tomorrow");
  assert.equal(text.badgeTone(premiere), "premiere");
  assert.equal(text.badgeTone({ ...episode, isReleaseAlert: true, isNewSeasonRelease: true }), "season");
  assert.equal(text.badgeTone({ ...episode, isReleaseAlert: true }), "episode");
  assert.equal(text.badgeTone(episode), null);
});

test("episode codes and the wide meta line use their string keys", () => {
  assert.equal(text.episodeBadge(episode), "streams_episode_badge(2,1)");
  assert.equal(text.metaLine(episode), "compose_player_episode_code_full(2,1)");
  const movie = { ...episode, seasonNumber: null, episodeNumber: null };
  assert.equal(text.episodeBadge(movie), null);
  assert.equal(text.metaLine(movie), "media_movie");
  assert.equal(text.metaLine({ ...movie, parentMetaType: "Cloud" }), "library_source_cloud");
});

// `shouldBlurContinueWatchingArtwork` (`HomeContinueWatchingSection.kt:264-275`), formerly a
// test-only Rust copy (audit CW-14).
test("only an unwatched episode's own thumbnail is blurred", () => {
  const card = {
    isWatched: false,
    isNextUp: true,
    progressFraction: 0,
    episodeThumbnail: " episode.jpg ",
    background: "backdrop.jpg",
    poster: "poster.jpg",
  };
  const blur = text.shouldBlurContinueWatchingArtwork;
  assert.equal(blur(card, true, true, "episode.jpg"), true);
  assert.equal(blur(card, false, true, "episode.jpg"), false);
  assert.equal(blur(card, true, false, "episode.jpg"), false);
  assert.equal(blur({ ...card, isWatched: true }, true, true, "episode.jpg"), false);
  assert.equal(blur(card, true, true, "backdrop.jpg"), false);
  assert.equal(blur(card, true, true, " "), false);
  assert.equal(blur({ ...card, background: "episode.jpg" }, true, true, "episode.jpg"), false);
  assert.equal(blur({ ...card, isNextUp: false, progressFraction: 0.5 }, true, true, "episode.jpg"), true);
  assert.equal(blur({ ...card, isNextUp: false, progressFraction: 0.9 }, true, true, "episode.jpg"), false);
});

// `ContinueWatchingClickAction.opensDetails` (`HomeScreen.kt:1824-1835`), formerly a test-only
// Rust copy (audit CW-14).
test("the click action opens details for upcoming next-up cards only when asked", () => {
  const upcoming = { ...episode, isNextUp: true, released: "2099-01-01" };
  const aired = { ...episode, isNextUp: true, released: "2024-01-01" };
  assert.equal(continueWatchingOpensDetails("STREAM", upcoming, NOW), false);
  assert.equal(continueWatchingOpensDetails("DETAILS", aired, NOW), true);
  assert.equal(continueWatchingOpensDetails("DETAILS_FOR_UPCOMING", upcoming, NOW), true);
  assert.equal(continueWatchingOpensDetails("DETAILS_FOR_UPCOMING", aired, NOW), false);
  assert.equal(continueWatchingOpensDetails("DETAILS_FOR_UPCOMING", { ...upcoming, isNextUp: false }, NOW), false);
});
