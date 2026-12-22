// Library screen parity against upstream NuvioDesktop 9419c682c (`LibraryScreen.kt`,
// `LibrarySavedContent.kt`, `LibraryDisplaySettings.kt`, `LibraryDownloadsButton.kt`;
// audit docs/audits/2026-12-17-library.md, LIB-01..LIB-22).
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ui = path.join(root, "apps/desktop/ui/src");
const read = (file) => fs.readFileSync(path.join(ui, file), "utf8");
const screen = await import("../apps/desktop/ui/src/lib/library/libraryScreen.ts");

/** The markup between `start` and the first `end` after it. */
function block(source, start, end) {
  const from = source.indexOf(start);
  assert.notEqual(from, -1, `missing ${start}`);
  const to = source.indexOf(end, from);
  assert.notEqual(to, -1, `missing ${end}`);
  return source.slice(from, to);
}

test("LIB-04: header actions follow NuvioScreenHeader and LibraryScreen order", () => {
  const actions = block(read("views/LibraryView.svelte"), '<div class="actions">', "<!-- `LibrarySourceSwitch` -->");
  const order = ["<FullscreenActionButton", 'aria-label={t("library_create_list")}', "onclick={toggleLayout}", 'aria-label={t("calendar_title")}', "<LibraryDownloadsButton"].map(
    (marker) => {
      const index = actions.indexOf(marker);
      assert.notEqual(index, -1, `missing ${marker}`);
      return index;
    },
  );
  assert.deepEqual([...order].sort((a, b) => a - b), order);
});

test("LIB-21: the calendar action draws Icons.Rounded.CalendarMonth and Create List Rounded.Add", () => {
  const actions = block(read("views/LibraryView.svelte"), '<div class="actions">', "<!-- `LibrarySourceSwitch` -->");
  assert.match(actions, /<Icon name="calendarMonth" size=\{24\} \/>/);
  assert.match(actions, /<Icon name="roundedAdd" size=\{24\} \/>/);
});

test("LIB-01: the Downloads button styles itself as a 48 dp IconButton", () => {
  const source = read("lib/library/LibraryDownloadsButton.svelte");
  assert.doesNotMatch(source, /class="icon-button/, "must not rely on the parent's scoped .icon-button");
  const rule = block(source, ".downloads-button {", "}");
  assert.match(rule, /width: 48px/);
  assert.match(rule, /height: 48px/);
  assert.match(rule, /border: 0/);
  assert.match(rule, /background: transparent/);
});

test("LIB-02: icon buttons give Icon a colour (onSurfaceVariant, onSurface for Back)", () => {
  const source = read("views/LibraryView.svelte");
  assert.match(block(source, "  .icon-button {", "}"), /color: var\(--nuvio-text-muted\)/);
  assert.match(block(source, "  .icon-button.on-surface {", "}"), /color: var\(--nuvio-text\)/);
  assert.match(block(source, 'class="icon-button on-surface"', "</button>"), /action_back/);
});

test("LIB-21: accent stops come from the theme gradient, or the single accent", () => {
  assert.deepEqual(screen.accentGradientStops("linear-gradient(90deg, #112233, #445566, #778899)", "#fff"), [
    "#112233",
    "#445566",
    "#778899",
  ]);
  assert.deepEqual(screen.accentGradientStops("linear-gradient(90deg, rgb(1, 2, 3), #445566)", "#fff"), [
    "rgb(1, 2, 3)",
    "#445566",
  ]);
  assert.deepEqual(screen.accentGradientStops(" #abcdef ", "#fff"), ["#abcdef"]);
  assert.deepEqual(screen.accentGradientStops("", "#fefefe"), ["#fefefe"]);
});

test("LIB-21: the flowing download gradient is the mirrored accent period", () => {
  assert.equal(
    screen.downloadsFlowGradient(["#111111", "#222222", "#333333"]),
    "linear-gradient(to bottom, #111111 0.000%, #222222 25.000%, #333333 50.000%, #222222 75.000%, #111111 100.000%)",
  );
  // Fewer than two stops: the accent and the accent at overlayLight (0.35).
  assert.equal(
    screen.downloadsFlowGradient(["#123456"]),
    "linear-gradient(to bottom, var(--nuvio-accent) 0.000%, color-mix(in srgb, var(--nuvio-accent) 35%, transparent) 50.000%, var(--nuvio-accent) 100.000%)",
  );
});

const en = JSON.parse(fs.readFileSync(path.join(root, "apps/desktop/ui/public/i18n/en.json"), "utf8"));
const SOURCES = ["LOCAL", "TRAKT", "SIMKL", "MDBLIST"];

test("LIB-03: the Saved title follows the source; Cloud and Servers say Library", () => {
  assert.deepEqual(
    SOURCES.map((source) => en[screen.libraryHeaderTitleKey("Saved", source)]),
    ["Library", "Trakt Library", "Simkl Watchlist", "MDBList Library"],
  );
  for (const view of ["Cloud", "Servers"]) {
    for (const source of SOURCES) assert.equal(screen.libraryHeaderTitleKey(view, source), "library_title");
  }
  assert.match(read("views/LibraryView.svelte"), /t\(libraryHeaderTitleKey\(sourceMode, librarySource\)\)/);
});

test("LIB-05: failed and empty cards use the source's own texts", () => {
  assert.deepEqual(SOURCES.map(screen.libraryLoadFailedKey), [
    "library_load_failed",
    "library_trakt_load_failed",
    "library_simkl_load_failed",
    "library_mdblist_load_failed",
  ]);
  assert.deepEqual(
    SOURCES.map((source) => screen.libraryEmptyKeys(source).title),
    ["library_empty_title", "library_trakt_empty_title", "library_simkl_empty_title", "library_mdblist_empty_title"],
  );
  for (const source of SOURCES) {
    const keys = screen.libraryEmptyKeys(source);
    for (const key of [screen.libraryLoadFailedKey(source), keys.title, keys.message]) assert.ok(en[key], key);
  }
});

test("LIB-06: every sort option is labelled from the upstream string resources", () => {
  assert.deepEqual(
    screen.LIBRARY_SORT_OPTIONS.map((option) => en[screen.LIBRARY_SORT_LABEL_KEYS[option]]),
    ["Tracker Order", "Recently Added", "Oldest Added", "Recently Released", "Oldest Released", "Title A–Z", "Title Z–A"],
  );
  assert.doesNotMatch(read("views/LibraryView.svelte"), /Provider Order|Newest Release|Oldest Release/);
});

test("availableLibrarySortOptions / effectiveLibrarySortOption per source", () => {
  assert.deepEqual(screen.availableLibrarySortOptions("LOCAL"), ["ADDED_DESC", "ADDED_ASC", "TITLE_ASC", "TITLE_DESC"]);
  assert.deepEqual(screen.availableLibrarySortOptions("TRAKT"), ["DEFAULT", "ADDED_DESC", "ADDED_ASC", "TITLE_ASC", "TITLE_DESC"]);
  assert.deepEqual(screen.availableLibrarySortOptions("SIMKL"), screen.availableLibrarySortOptions("TRAKT"));
  assert.deepEqual(screen.availableLibrarySortOptions("MDBLIST"), [...screen.LIBRARY_SORT_OPTIONS]);
  assert.equal(screen.effectiveLibrarySortOption("DEFAULT", "LOCAL"), "ADDED_DESC");
  assert.equal(screen.effectiveLibrarySortOption("RELEASED_DESC", "TRAKT"), "DEFAULT");
  assert.equal(screen.effectiveLibrarySortOption("RELEASED_DESC", "MDBLIST"), "RELEASED_DESC");
  assert.equal(screen.effectiveLibrarySortOption("TITLE_DESC", "LOCAL"), "TITLE_DESC");
});

test("LIB-12: Simkl status lists use the localized status titles", () => {
  assert.deepEqual(
    ["simkl:status:watching", "simkl:status:plantowatch", "simkl:status:hold", "simkl:status:completed", "simkl:status:dropped"].map(
      (type) => en[screen.librarySectionTitleKey(type)],
    ),
    ["Watching", "Plan to Watch", "On Hold", "Completed", "Dropped"],
  );
  assert.equal(screen.librarySectionTitleKey("movie"), "media_movies");
  assert.equal(screen.librarySectionTitleKey("watchlist"), null);
});

test("LIB-15: the View All catalog subtitle follows the source", () => {
  assert.deepEqual(
    SOURCES.map((source) => en[screen.librarySectionSubtitleKey(source)]),
    ["Library", "Trakt Library", "Simkl Watchlist", "MDBList Library"],
  );
});

test("LIB-07: Library posters never draw the in-library badge", () => {
  const view = read("views/LibraryView.svelte");
  // Horizontal shelves: `HomePosterCard(isInLibrary = false)` (`LibraryScreen.kt:1321`).
  const shelves = block(view, '{#if layoutMode === "HORIZONTAL"}\n        {#each horizontalDisplaySections', "{:else}");
  assert.match(shelves, /isInLibrary=\{false\}/);
  // Vertical grid: `LibraryMembershipLookup.NONE` (`LibrarySavedContent.kt:210`).
  const grid = block(view, "items={verticalDisplayEntries.map", "/>");
  assert.match(grid, /\binLibraryView\b/);
  assert.match(read("lib/home/HomeCatalogRowSection.svelte"), /\{isInLibrary\}/);
  assert.match(read("lib/home/VirtualShelf.svelte"), /\{isInLibrary\}/);
  assert.match(read("lib/home/HomePosterCard.svelte"), /isInLibrary \?\? libraryContains/);
});

test("LIB-11: the Saved skeleton also covers a remote source loading with no lists", () => {
  assert.equal(screen.showLibrarySkeleton({ isLoaded: false, isLoading: false, sectionCount: 0 }), true);
  assert.equal(screen.showLibrarySkeleton({ isLoaded: true, isLoading: true, sectionCount: 0 }), true);
  assert.equal(screen.showLibrarySkeleton({ isLoaded: true, isLoading: true, sectionCount: 2 }), false);
  assert.equal(screen.showLibrarySkeleton({ isLoaded: true, isLoading: false, sectionCount: 0 }), false);
});

test("LIB-08: Retry pulls the source; back online pulls a remote source once", () => {
  const view = read("views/LibraryView.svelte");
  assert.match(block(view, "function retryLibraryLoad()", "\n  }"), /libraryPull\(true\)/);
  assert.match(read("lib/api.ts"), /invoke<void>\("library_pull", \{ userInitiated \}\)/);
  let observed = false;
  const step = (condition, remote) => {
    const next = screen.libraryNetworkTransition(observed, condition, remote);
    observed = next.observedOffline;
    return next.pull;
  };
  assert.equal(step("Online", true), false, "online from the start: no pull");
  assert.equal(step("NoInternet", true), false);
  assert.equal(step("Checking", true), false);
  assert.equal(step("Online", true), true, "back online with a remote source");
  assert.equal(step("Online", true), false, "only once");
  assert.equal(step("ServersUnreachable", false), false);
  assert.equal(step("Online", false), false, "the local source is not pulled");
});

test("LIB-08: library_pull refreshes the active provider or pulls the Nuvio library", () => {
  const cloud = fs.readFileSync(path.join(root, "apps/desktop/src-tauri/src/cloud.rs"), "utf8");
  const command = block(cloud, "pub fn library_pull(", "\n}\n");
  for (const provider of ["trakt_library", "mdblist_library", "simkl_library"]) {
    assert.match(command, new RegExp(`crate::${provider}::spawn_refresh\\(&app, user_initiated\\)`));
  }
  assert.match(command, /pull_library\(&app, &accounts, &api, &token\)/);
  const main = fs.readFileSync(path.join(root, "apps/desktop/src-tauri/src/main.rs"), "utf8");
  assert.match(main, /cloud::library_pull,/);
});

test("LIB-09: shelf headers keep the invisible pill; Library titles are not clickable", () => {
  const section = read("lib/home/HomeCatalogRowSection.svelte");
  assert.match(section, /<span class="view-all placeholder" aria-hidden="true"><\/span>/);
  assert.match(block(section, ".view-all.placeholder {", "}"), /visibility: hidden/);
  assert.match(section, /\{#if onViewAll && titleClickable\}/);
  const view = read("views/LibraryView.svelte");
  assert.match(block(view, "{#each horizontalDisplaySections", "{/each}"), /titleClickable=\{false\}/);
});

test("LIB-10: the Saved/Cloud chips have no layout border (30 dp tall)", () => {
  const view = read("views/LibraryView.svelte");
  const chip = block(view, "  .library-chip {", "}");
  assert.match(chip, /padding: 8px 14px/);
  assert.match(chip, /border: 0/);
  assert.match(chip, /line-height: calc\(14px \* var\(--nuvio-font-scale\)\)/);
  assert.match(block(view, "  .library-chip.selected {", "}"), /box-shadow: inset 0 0 0 1px/);
});

test("LIB-18: Servers shelves use the page padding for the width", () => {
  assert.deepEqual([600, 768, 1023, 1024, 1439, 1440, 2560].map(screen.homeSectionHorizontalPadding), [16, 24, 24, 28, 28, 32, 32]);
  assert.match(read("views/LibraryView.svelte"), /padX=\{homeSectionHorizontalPadding\(width\)\}/);
});

test("LIB-19: Cloud rows follow CloudLibraryRow / CloudLibraryFilePicker", () => {
  const view = read("views/LibraryView.svelte");
  assert.doesNotMatch(block(view, "function cloudSubtitle(", "\n  }"), /cloud_library_no_files_title/);
  assert.match(block(view, "function cloudStatusLine(", "\n  }"), /cloud_library_no_playable_files/);
  assert.match(block(view, "  .cloud-row {", "}"), /background: #1d1b20/);
  assert.doesNotMatch(block(view, "  .cloud-row:disabled {", "}"), /opacity/);
  const play = block(view, "  .cloud-row-play {", "}");
  assert.match(play, /width: 48px/);
  assert.match(play, /color: var\(--nuvio-text\)/);
  assert.match(block(view, "  .cloud-picker {", "}"), /gap: 12px/);
  assert.match(block(view, "  .cloud-file-row {", "}"), /background: rgb\(43 41 48 \/ 58%\)/);
  assert.match(view, /<path d="M6 2c-1\.1 0-1\.99\.9-1\.99 2L4 20c0 1\.1\.89 2 2 2h12c1\.1 0 2-\.9 2-2V8l-6-6H6zm7 7V3\.5L18\.5 9H13z" \/>/);
});

test("LIB-20: the Cloud search field is an OutlinedTextField", () => {
  const view = read("views/LibraryView.svelte");
  const field = block(view, "  .cloud-search {", "}");
  assert.match(field, /box-shadow: inset 0 0 0 1px var\(--nuvio-border\)/);
  assert.match(field, /background: transparent/);
  assert.match(block(view, "  .cloud-search:focus-within {", "}"), /inset 0 0 0 2px var\(--nuvio-accent\)/);
  assert.match(block(view, "  .cloud-search input {", "}"), /font-size: calc\(15px \* var\(--nuvio-font-scale\)\);\n    line-height: calc\(22px \* var\(--nuvio-font-scale\)\)/);
  assert.match(block(view, "  .cloud-search-clear {", "}"), /width: 48px/);
});

test("LIB-22: the Cloud skeleton has no extra toolbar padding and 4 dp line gaps", () => {
  const view = read("views/LibraryView.svelte");
  assert.match(block(view, "  .cloud-skeleton-toolbar {", "}"), /padding: 0 16px;/);
  assert.match(block(view, "  .cloud-skeleton-copy {", "}"), /gap: 4px/);
  assert.equal((view.match(/\{@render cloudLibrarySkeleton\(\)\}/g) ?? []).length, 2);
});

test("LIB-13: the vertical Type facet reads the provider's media category", () => {
  assert.equal(screen.libraryItemCategory({ type: "series", mediaCategory: "anime" }), "anime");
  assert.equal(screen.libraryItemCategory({ type: " Movie " }), "movie");
  assert.equal(screen.libraryItemCategory({ type: "series", mediaCategory: null }), "series");
  assert.match(read("views/LibraryView.svelte"), /const typeOf = libraryItemCategory;/);
  assert.match(read("lib/api.ts"), /mediaCategory\?: string;/);
});

test("LIB-14: provider orders are observed for the selected list in the vertical layout", () => {
  const types = ["watchlist", "list:1", "list:2"];
  assert.deepEqual(screen.libraryProviderOrderListKeys("Saved", "HORIZONTAL", types, "list:1"), types);
  assert.deepEqual(screen.libraryProviderOrderListKeys("Saved", "VERTICAL", types, "list:1"), ["list:1"]);
  assert.deepEqual(screen.libraryProviderOrderListKeys("Saved", "VERTICAL", types, "gone"), ["watchlist"]);
  assert.deepEqual(screen.libraryProviderOrderListKeys("Saved", "VERTICAL", [], null), []);
  assert.deepEqual(screen.libraryProviderOrderListKeys("Cloud", "HORIZONTAL", types, null), []);
  const refresh = block(read("views/LibraryView.svelte"), "async function refreshProviderOrders()", "\n  }\n");
  assert.doesNotMatch(refresh, /layoutMode === "HORIZONTAL"/);
  assert.match(refresh, /libraryProviderOrderListKeys\(/);
});

test("LIB-16: genre, year and watched filters survive leaving the tab", () => {
  const view = read("views/LibraryView.svelte");
  const module = block(view, '<script lang="ts" module>', "</script>");
  for (const name of ["savedLibraryGenre", "savedLibraryYear", "savedLibraryWatchedFilter"]) assert.match(module, new RegExp(`let ${name}`));
  assert.match(view, /let selectedGenre = \$state<string \| null>\(savedLibraryGenre\);/);
  assert.match(view, /savedLibraryWatchedFilter = watchedFilter;/);
});

test("LIB-17: shelves remember their scroll; re-selecting Library scrolls to the top", () => {
  const view = read("views/LibraryView.svelte");
  assert.match(block(view, "{#each horizontalDisplaySections", "{/each}"), /scrollKey=\{`library:\$\{librarySource\}:\$\{display\.type\}`\}/);
  assert.match(view, /scrollKey=\{`library-server:/);
  const app = read("App.svelte");
  const nav = block(app, "function navigateTab(next: Route)", "\n  }");
  assert.match(nav, /resolveRootTabClick\(route, next, tabsActive\)/);
  assert.match(nav, /action === "homeScrollToTop" \|\| action === "libraryScrollToTop"\) \{\s*window\.scrollTo\(\{ top: 0, behavior: "smooth" \}\);/);
});

test("RLIB-01: the saved Library state and the row scroll belong to one profile and account", () => {
  const view = read("views/LibraryView.svelte");
  const module = block(view, '<script lang="ts" module>', "</script>");
  const claim = block(module, "function claimSavedLibraryState(owner: string)", "\n  }");
  for (const reset of ['savedLibrarySourceMode = "Saved"', "savedCloudProviderId = null", "savedCloudType = null",
    "savedSelectedCloudItemKey = null", 'savedCloudSearchQuery = ""', "savedLibraryGenre = null", "savedLibraryYear = null",
    'savedLibraryWatchedFilter = "ALL"']) {
    assert.ok(claim.includes(reset), reset);
  }
  // The owner is claimed before the first saved value is read.
  const claimAt = view.indexOf('claimSavedLibraryState(`${session.status?.scope ?? ""}:${session.profile}`);');
  assert.ok(claimAt > 0 && claimAt < view.indexOf("$state<\"Saved\" | \"Cloud\" | \"Servers\">(savedLibrarySourceMode)"));
  const scroll = read("lib/home/homeRowScroll.ts");
  assert.match(scroll, /const owner = `\$\{session\.status\?\.scope \?\? ""\}:\$\{session\.profile\}`;/);
  assert.match(scroll, /scrollPositions\.clear\(\);/);
  // The definition and the three reads/writes.
  assert.equal((scroll.match(/ownedPositions\(\)/g) ?? []).length, 4);
});
