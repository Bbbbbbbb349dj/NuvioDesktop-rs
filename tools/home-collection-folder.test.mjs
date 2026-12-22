import test from "node:test";
import assert from "node:assert/strict";
import {
  collectionFolderCardImageUrl,
  collectionFolderCardLayers,
  collectionFolderCardSize,
  folderPosterShape,
} from "../apps/desktop/ui/src/lib/home/collectionFolderCard.ts";
import {
  catalogRouteKey,
  folderCatalogTabLabel,
  folderRowSections,
  initialFolderState,
  rebuildAllTab,
  selectedTabCanLoadMore,
  tmdbFiltersHashCode,
  tmdbMediaType,
} from "../apps/desktop/ui/src/lib/collection/folderDetail.ts";

const folder = (extra = {}) => ({
  id: "f1",
  title: "Folder",
  coverImageUrl: null,
  focusGifUrl: null,
  focusGifEnabled: true,
  mobileFocusGifEnabled: true,
  coverEmoji: null,
  tileShape: "poster",
  hideTitle: false,
  sources: [],
  catalogSources: [],
  ...extra,
});

test("HOME-05: folder cards use the shelf poster width and shapes", () => {
  assert.equal(folderPosterShape("WIDE"), "Landscape");
  assert.equal(folderPosterShape("Square"), "Square");
  assert.equal(folderPosterShape("other"), "Poster");
  assert.deepEqual(collectionFolderCardSize({ tileShape: "poster" }, 126, false), {
    shape: "Poster",
    width: 176,
    aspectRatio: 0.675,
  });
  assert.deepEqual(collectionFolderCardSize({ tileShape: "landscape" }, 126, false), {
    shape: "Landscape",
    width: 288,
    aspectRatio: 1.77,
  });
  assert.deepEqual(collectionFolderCardSize({ tileShape: "square" }, 126, false), {
    shape: "Square",
    width: 176,
    aspectRatio: 1,
  });
  // The catalog landscape mode turns every folder into a landscape card.
  assert.equal(collectionFolderCardSize({ tileShape: "square" }, 126, true).width, 288);
});

test("HOME-05: the focus GIF plays over the static cover only while hovered", () => {
  const gif = folder({ coverImageUrl: "https://img/cover.jpg", focusGifUrl: " https://img/f.gif " });
  assert.equal(collectionFolderCardImageUrl(gif), "https://img/f.gif");
  assert.deepEqual(collectionFolderCardLayers(gif, true, false), { base: "https://img/cover.jpg", animated: null });
  assert.deepEqual(collectionFolderCardLayers(gif, true, true), {
    base: "https://img/cover.jpg",
    animated: "https://img/f.gif",
  });
  // GIF toggle off: the cover only.
  assert.equal(collectionFolderCardImageUrl({ ...gif, mobileFocusGifEnabled: false }), "https://img/cover.jpg");
  // No static cover: the GIF is the card image.
  assert.deepEqual(collectionFolderCardLayers({ ...gif, coverImageUrl: null }, true, false), {
    base: "https://img/f.gif",
    animated: null,
  });
  assert.equal(collectionFolderCardLayers(folder(), true, true), null);
});

const strings = {
  all: "All",
  traktMovieList: "Trakt Movie List",
  traktSeriesList: "Trakt Series List",
  addonNotFound: (id) => `Addon not found: ${id}`,
  typeLabel: (type) => (type === "movie" ? "Movies" : "Series"),
  withType: (name, type) => `${name} - ${type}`,
};
const addon = (id, catalogs, enabled = true) => ({
  manifestUrl: `http://local/${id}/manifest.json`,
  enabled,
  manifest: { id, catalogs },
});
const catalog = (type, id, name, skip = true) => ({
  type,
  id,
  name,
  extra: skip ? [{ name: "skip", isRequired: false, options: [], optionsLimit: null }] : [],
});

test("HOME-06: FolderDetailRepository.initialize builds the All tab and one tab per source", () => {
  const collections = [
    {
      id: "c1",
      title: "Collection",
      viewMode: "rows",
      showAllTab: true,
      folders: [
        folder({
          sources: [
            { provider: "addon", addonId: "a", type: "movie", catalogId: "pop,x", genre: " Drama " },
            { provider: "addon", addonId: "gone", type: "series", catalogId: "missing" },
          ],
        }),
      ],
    },
  ];
  const addons = [addon("b", [catalog("movie", "pop,x", "Popular")]), addon("a", [catalog("movie", "pop", "Popular A", false)])];
  const state = initialFolderState(collections, "c1", "f1", addons, true, strings);
  assert.equal(state.viewMode, "ROWS");
  assert.equal(state.showAllTab, true);
  assert.deepEqual(
    state.tabs.map((tab) => [tab.label, tab.isAllTab, tab.manifestUrl, tab.supportsPagination, tab.isLoading, tab.error]),
    [
      ["All", true, null, false, true, null],
      // The declared addon wins, matching the source catalog id before its first comma.
      ["Popular A · Drama - Movies", false, "http://local/a/manifest.json", false, true, null],
      ["missing - Series", false, null, false, false, "Addon not found: gone"],
    ],
  );
  assert.equal(initialFolderState(collections, "c1", "nope", addons, true, strings).folder, null);
});

test("HOME-06: the All tab merges the sources round-robin without duplicates", () => {
  const item = (id) => ({ id, type: "movie" });
  const tabs = rebuildAllTab([
    { isAllTab: true, items: [], isLoading: true, isLoadingMore: false, error: null },
    { isAllTab: false, items: [item("1"), item("2"), item("3")], isLoading: false, isLoadingMore: false, error: null, supportsPagination: true, nextSkip: 20 },
    { isAllTab: false, items: [item("2"), item("4")], isLoading: false, isLoadingMore: true, error: null, supportsPagination: false, nextSkip: null },
  ]);
  assert.deepEqual(tabs[0].items.map((entry) => entry.id), ["1", "2", "4", "3"]);
  assert.equal(tabs[0].isLoading, false);
  assert.equal(tabs[0].isLoadingMore, true);
  assert.equal(selectedTabCanLoadMore(tabs, 0), true);
  assert.equal(selectedTabCanLoadMore(tabs, 2), false);
});

test("HOME-06: rows mode keeps source tabs with items, keyed by folder and label", () => {
  const tab = (label, extra = {}) => ({
    label,
    isAllTab: false,
    items: [{ id: "1", type: "movie" }],
    source: { provider: "addon" },
    sourceKey: "k",
    manifestUrl: "http://local/a/manifest.json",
    ...extra,
  });
  const sections = folderRowSections(
    [tab("All", { isAllTab: true }), tab("A"), tab("A"), tab("Empty", { items: [] }), tab("No addon", { manifestUrl: null })],
    "f1",
  );
  assert.deepEqual(sections.map((section) => section.key), ["folder_f1_A", "folder_f1_A#1"]);
  assert.equal(folderCatalogTabLabel("Top", "Movies", null, false, strings.withType), "Top");
});

test("collection sources: TMDB and Trakt tabs follow FolderDetailRepository.initialize", () => {
  const collections = [
    {
      id: "c1",
      title: "Collection",
      viewMode: "TABBED_GRID",
      showAllTab: false,
      folders: [
        folder({
          sources: [
            { provider: "TMDB", tmdbSourceType: "PERSON", tmdbId: 31, mediaType: "series", title: " " },
            { provider: "tmdb", tmdbSourceType: "COMPANY", tmdbId: 420, mediaType: "MOVIE", title: "Studio" },
            { provider: "trakt", traktListId: 9, mediaType: "TV", sortBy: "Added", sortHow: null, title: "List" },
          ],
        }),
      ],
    },
  ];
  const state = initialFolderState(collections, "c1", "f1", [], false, strings);
  assert.deepEqual(
    state.tabs.map((tab) => [tab.label, tab.typeLabel, tab.type, tab.catalogId, tab.supportsPagination, tab.isLoading]),
    [
      ["TMDB", "TMDB", "series", "tmdb_person_31_series", false, true],
      ["Studio", "TMDB", "movie", "tmdb_company_420_movie", true, true],
      ["List", "Trakt Series List", "series", "trakt_list_9_tv_added_asc", true, true],
    ],
  );
  assert.equal(tmdbMediaType(" Series "), "TV");
  assert.equal(tmdbMediaType(null), "MOVIE");
});

test("collection sources: catalogRouteKey hashes the TMDB filters like the Kotlin data class", () => {
  const pow31 = (n) => {
    let value = 1n;
    for (let i = 0; i < n; i++) value *= 31n;
    return value;
  };
  const int32 = (value) => Number(BigInt.asIntN(32, value));
  assert.equal(tmdbFiltersHashCode(null), 0);
  assert.equal(tmdbFiltersHashCode({}), 0);
  // The last property alone: "8".hashCode() = 56.
  assert.equal(tmdbFiltersHashCode({ withoutWatchProviders: "8" }), 56);
  // `year` (Int) is the fifteenth of eighteen properties.
  assert.equal(tmdbFiltersHashCode({ year: 2024 }), int32(2024n * pow31(3)));
  // `voteAverageGte` (Double, fifth): 7.0 has the bits 0x401C000000000000.
  assert.equal(tmdbFiltersHashCode({ voteAverageGte: 7 }), int32(0x401c0000n * pow31(13)));
  assert.equal(
    catalogRouteKey({ provider: "tmdb", tmdbSourceType: "COMPANY", tmdbId: 420, mediaType: "MOVIE", sortBy: "popularity.desc" }),
    "tmdb_COMPANY_420_MOVIE_popularity.desc_0",
  );
  assert.equal(
    catalogRouteKey({ provider: "tmdb", filters: { withoutWatchProviders: "8" } }),
    "tmdb_null_null_null_null_56",
  );
  assert.equal(
    catalogRouteKey({ provider: "trakt", traktListId: 5, mediaType: "MOVIE", sortBy: "bogus", sortHow: "DESC" }),
    "trakt_5_MOVIE_rank_desc",
  );
});
