// `CollectionEditorRepository.kt` / `CollectionEditorScreen.kt` (9419c682c): the TMDB and Trakt
// source picker helpers of the collection folder editor.
import test from "node:test";
import assert from "node:assert/strict";
import {
  initialTmdbPickerState,
  inputMediaTypes,
  isTraktListIdentifierInput,
  kotlinDoubleText,
  kotlinToDoubleOrNull,
  kotlinToIntOrNull,
  mergeNewSources,
  parseTmdbId,
  tmdbInputBaseTitle,
  tmdbModeControls,
  tmdbSortChips,
  tmdbSourceSubtitle,
  traktListResult,
  traktSourceSubtitle,
  withTmdbBuilderMode,
} from "../apps/desktop/ui/src/lib/collection/sourceEditor.ts";
import {
  catalogRouteKey,
  normalizeTraktListSort,
  normalizeTraktSortHow,
} from "../apps/desktop/ui/src/lib/collection/folderDetail.ts";

const en = JSON.parse(
  (await import("node:fs")).readFileSync(new URL("../apps/desktop/ui/public/i18n/en.json", import.meta.url), "utf8"),
);
/** `t` over the English resources, filling `%1$s` / `%1$d` in order. */
const t = (key, ...params) => {
  const value = en[key];
  assert.equal(typeof value, "string", `missing resource ${key}`);
  return value.replace(/%(\d+)\$[sd]/g, (_, index) => String(params[Number(index) - 1]));
};

test("setTmdbBuilderMode: network forces series, list and collection keep the original order", () => {
  const start = { ...initialTmdbPickerState(), mediaBoth: true, companyResults: [{ id: 1 }], searchError: "x" };
  const network = withTmdbBuilderMode(start, "NETWORK");
  assert.deepEqual(
    [network.mediaType, network.mediaBoth, network.sortBy, network.companyResults, network.searchError],
    ["TV", false, "popularity.desc", [], null],
  );
  assert.equal(withTmdbBuilderMode(start, "LIST").sortBy, "original");
  assert.equal(withTmdbBuilderMode(start, "COLLECTION").mediaBoth, false);
  assert.equal(withTmdbBuilderMode(start, "PERSON").mediaBoth, true);
  // The id input survives a mode change, as upstream.
  assert.equal(withTmdbBuilderMode({ ...start, input: "420" }, "DISCOVER").input, "420");
});

test("picker controls and media types per mode", () => {
  assert.deepEqual(tmdbModeControls("PRODUCTION"), { requiresId: true, media: true, sort: true, filters: false });
  assert.deepEqual(tmdbModeControls("NETWORK"), { requiresId: true, media: false, sort: true, filters: false });
  assert.deepEqual(tmdbModeControls("DISCOVER"), { requiresId: false, media: true, sort: true, filters: true });
  assert.deepEqual(tmdbModeControls("LIST"), { requiresId: true, media: false, sort: false, filters: false });
  const both = { ...initialTmdbPickerState(), mediaBoth: true };
  assert.deepEqual(inputMediaTypes(both, "COMPANY"), ["MOVIE", "TV"]);
  assert.deepEqual(inputMediaTypes(both, "NETWORK"), ["TV"]);
  assert.deepEqual(inputMediaTypes(both, "LIST"), ["MOVIE"]);
  assert.deepEqual(tmdbSortChips({ ...initialTmdbPickerState(), mediaType: "TV" }).at(-1), "first_air_date.desc");
  assert.deepEqual(tmdbSortChips({ ...initialTmdbPickerState(), mediaType: "TV", mediaBoth: true }).at(-1), "primary_release_date.desc");
});

test("parseTmdbId and isTraktListIdentifierInput", () => {
  assert.equal(parseTmdbId(" 8504994 "), 8504994);
  assert.equal(parseTmdbId("https://www.themoviedb.org/company/420"), 420);
  assert.equal(parseTmdbId("https://www.themoviedb.org/person/31-tom-hanks"), 31);
  assert.equal(parseTmdbId("https://x.invalid/?page=2&id=7"), 7);
  assert.equal(parseTmdbId("Marvel Studios"), null);
  assert.equal(parseTmdbId("99999999999"), null);
  assert.equal(isTraktListIdentifierInput("123"), true);
  assert.equal(isTraktListIdentifierInput("https://TRAKT.tv/users/me/lists/x"), true);
  assert.equal(isTraktListIdentifierInput("?id=abc"), true);
  assert.equal(isTraktListIdentifierInput("best horror"), false);
});

test("input-built titles and source subtitles use the upstream resources", () => {
  assert.equal(tmdbInputBaseTitle(t, "", "LIST", 77), "TMDB List 77");
  assert.equal(tmdbInputBaseTitle(t, "", "COMPANY", 420), "TMDB Production 420");
  assert.equal(tmdbInputBaseTitle(t, "", "DISCOVER", null), "TMDB Discover");
  assert.equal(tmdbInputBaseTitle(t, " Mine ", "PERSON", 31), " Mine ");
  assert.equal(
    tmdbSourceSubtitle(t, { provider: "tmdb", tmdbSourceType: "COMPANY", mediaType: "TV", sortBy: "vote_count.desc" }),
    "Production • Series • Most Voted",
  );
  assert.equal(
    tmdbSourceSubtitle(t, { provider: "tmdb", tmdbSourceType: "NETWORK", mediaType: "MOVIE", sortBy: "bogus" }),
    "Network • Series • Popular",
  );
  assert.equal(tmdbSourceSubtitle(t, { provider: "tmdb", tmdbSourceType: "LIST" }), "TMDB List");
  // `valueOf` is case-sensitive: a lower-case type reads as DISCOVER.
  assert.equal(tmdbSourceSubtitle(t, { provider: "tmdb", tmdbSourceType: "person" }), "TMDB Discover • Movies • Popular");
  assert.equal(
    traktSourceSubtitle(
      t,
      { provider: "trakt", traktListId: 42, mediaType: "series", sortBy: "ADDED", sortHow: "desc" },
      normalizeTraktListSort,
      normalizeTraktSortHow,
    ),
    "Series • Recently Added • Descending • ID 42",
  );
  assert.deepEqual(
    traktListResult(t, { traktListId: 9, name: null, owner: "someone", itemCount: 12, likeCount: 3, coverImageUrl: null }),
    { traktListId: 9, title: "Trakt List 9", subtitle: "someone • 12 items • 3 likes", coverImageUrl: null },
  );
  assert.equal(
    traktListResult(t, { traktListId: 9, name: "N", owner: null, itemCount: null, likeCount: null, coverImageUrl: null }).subtitle,
    "Trakt public list",
  );
});

test("Kotlin number parsing and printing of the filter fields", () => {
  assert.equal(kotlinToDoubleOrNull("7"), 7);
  assert.equal(kotlinToDoubleOrNull(" 7.5 "), 7.5);
  assert.equal(kotlinToDoubleOrNull("7."), 7);
  assert.equal(kotlinToDoubleOrNull(""), null);
  assert.equal(kotlinToDoubleOrNull("abc"), null);
  assert.equal(kotlinDoubleText(7), "7.0");
  assert.equal(kotlinDoubleText(7.25), "7.25");
  assert.equal(kotlinToIntOrNull("2024"), 2024);
  assert.equal(kotlinToIntOrNull(" 2024"), null);
  assert.equal(kotlinToIntOrNull("3000000000"), null);
});

test("addTmdbSources / addTraktSourcesToFolder skip known sources and replace an edited list", () => {
  const trakt = (id, sortBy = "rank") => ({ provider: "trakt", traktListId: id, mediaType: "MOVIE", sortBy, sortHow: "asc" });
  const existing = [{ provider: "addon", addonId: "a", type: "movie", catalogId: "x" }, trakt(1)];
  assert.equal(mergeNewSources(existing, [trakt(1)], catalogRouteKey), null);
  const added = mergeNewSources(existing, [trakt(2), trakt(2)], catalogRouteKey);
  assert.deepEqual(added.sources.map((source) => source.traktListId ?? null), [null, 1, 2]);
  assert.equal(added.added.length, 1);
  // Editing list 1: its own key does not block saving it again, and the result takes its place.
  const edited = mergeNewSources(existing, [trakt(1, "added"), { ...trakt(1, "added"), mediaType: "TV" }], catalogRouteKey, 1, true);
  assert.deepEqual(edited.sources.map((source) => [source.provider, source.mediaType ?? null]), [["addon", null], ["trakt", "MOVIE"], ["trakt", "TV"]]);
  // Filters with the same values give the same key, so the same Custom source is not added twice.
  const discover = (filters) => ({ provider: "tmdb", tmdbSourceType: "DISCOVER", mediaType: "MOVIE", sortBy: "popularity.desc", filters });
  assert.equal(mergeNewSources([discover({ withGenres: "28" })], [discover({ withGenres: "28" })], catalogRouteKey), null);
  assert.ok(mergeNewSources([discover({ withGenres: "28" })], [discover({ withGenres: "12" })], catalogRouteKey));
});
