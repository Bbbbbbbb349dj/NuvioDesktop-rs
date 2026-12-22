// Home screen review (2026-12-18): mounts the real `HomeView` in headless Edge with the real
// app.css, a mocked Tauri `invoke` and fake catalogs (no account, no app data, no network), then
// measures the hero, the rows and the empty/loading states for comparison with the upstream dp
// values read from `HomeHeroSection.kt`, `HomeCatalogSection.kt`, `HomeSkeletonLoading.kt`.
//
// Usage (Windows, from the repo root):
//   node tools/review-home-chromium.mjs [path-to-msedge] [screenshot-dir]
// Each scenario's `expect` lists the regression checks of the HOME-xx fixes; a failed check is
// printed and the script exits with code 1.
import { dragScrollChecks, heroSwipeChecks, measureDragScroll, measureHeroSwipe } from "./review-drag-scroll.mjs";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { crc32, deflateSync } from "node:zlib";
import { dialogWheelChecks, insertDialogExpression, wheelOverDialog } from "./review-hero-dialog-wheel.mjs";

import { heroWindow, heroUrl, measureHeroWindow, mockSwatch, setupHeroWindow, tintChecks, visualStyle } from "./review-hero-visual.mjs";

const root = resolve(import.meta.dirname, "..");
const desktop = join(root, "apps/desktop");
const ui = join(desktop, "ui/src");
const vite = join(desktop, "node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser =
  process.argv[2] && process.argv[2] !== "-"
    ? process.argv[2]
    : "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const shots = process.argv[3];
const posix = (path) => path.replaceAll("\\", "/");
const work = mkdtempSync(join(desktop, ".review-home-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const svg = (w, h, fill) =>
  "data:image/svg+xml;base64," +
  Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="${fill}"/></svg>`).toString("base64");
const BANNER = svg(1280, 720, "#3a5a7a");
const LOGO = svg(800, 300, "#e0c060");
const POSTER = svg(300, 450, "#556677");

function fakeItems(prefix, type, count, withArt = true) {
  return Array.from({ length: count }, (_, index) => ({
    id: `${prefix}${index}`, type, name: `${type === "movie" ? "Movie" : "Series"} ${prefix.toUpperCase()}${index}`,
    poster: POSTER, banner: withArt ? BANNER : null, logo: index % 2 === 0 ? LOGO : null, posterShape: "poster",
    description: "An invented description that is long enough to wrap over several lines in the hero block of the home screen, so the four-line limit and the spacing can be measured against the upstream values.",
    releaseInfo: "2021", rawReleaseDate: null, imdbRating: "7.4", genres: ["Drama", "Thriller"], landscapePoster: null,
    runtime: "1h 52m", status: null, ageRating: null, language: "en",
  }));
}
const catalog = (type, id, name) => ({ type, id, name, extra: [{ name: "skip", isRequired: false, options: [], optionsLimit: 1 }] });
function addon(id, catalogs) {
  return { manifestUrl: `http://local/${id}/manifest.json`, userSetName: null, enabled: true, isRefreshing: false, errorMessage: null,
    manifest: { id, name: `Addon ${id}`, description: "", version: "1.0.0", logoUrl: null, resources: [], types: ["movie", "series"], idPrefixes: [],
      catalogs, behaviorHints: { configurable: false, configurationRequired: false, adult: false, p2p: false }, transportUrl: `http://local/${id}/manifest.json` } };
}
// 14 catalogs, more than the port's MAX_SHELVES (10).
const MANY = addon("a", Array.from({ length: 14 }, (_, i) => catalog(i % 2 ? "series" : "movie", `c${i}`, `Catalog ${i}`)));
const settings = (items, extra = {}) => ({ heroEnabled: true, showCatalogType: true, hideUnreleasedContent: false, followAddonsOrder: true, items, ...extra });

const base = {
  addons: [MANY], settings: settings([]), collections: [], servers: [],
  pageSize: 20, catalogDelayMs: {}, catalogFail: [], noArt: false,
};
const scenarios = {
  "hero-visual": { ...base, ...heroWindow, cwRow: true, chart: heroUrl },
  "hero-expanded": { ...base, ...heroWindow, sidebar: "expanded", chart: heroUrl },
  "hero-direct": { ...base, ...heroWindow, cwRow: true, chart: "https://local.invalid/w1280/local-chart.png" },
  "rows-1600x900": { ...base, width: 1600, height: 900 },
  "rows-1280x800": { ...base, width: 1280, height: 800 },
  "rows-2560x1080": { ...base, width: 2560, height: 1080 },
  "rows-1200x500": { ...base, width: 1200, height: 500 },
  "slow-catalog": { ...base, width: 1600, height: 900, catalogDelayMs: { c5: 6000 }, measureAt: 2500 },
  "hero-off": { ...base, width: 1600, height: 900, settings: settings([], { heroEnabled: false }) },
  // TST-02: frame capture across two slide changes in the Dominant Color mode, with slides with
  // and without a logo, one logo that answers after 1.5 s and banners that answer after 300 ms.
  "hero-flicker": { ...base, width: 1600, height: 900, flicker: true, swatchDelayMs: 150 },
  // TST-03: a mouse drag over the hero text and over a row's text selects nothing.
  "drag-select": { ...base, width: 1600, height: 900, dragSelect: true },
  // TST-10/11: mouse and touch drags scroll the Home list with a decaying fling; rows, clicks
  // and the wheel keep working.
  "drag-scroll": { ...base, width: 1600, height: 900, dragScroll: true },
  // TCH-01: the hero turns with the mouse, a finger and a pen.
  "hero-swipe": { ...base, width: 1600, height: 900, heroSwipe: true },
  "no-addons": { ...base, width: 1600, height: 900, addons: [] },
  "all-fail": { ...base, width: 1600, height: 900, catalogFail: Array.from({ length: 14 }, (_, i) => `c${i}`) },
  "short-catalogs": { ...base, width: 1600, height: 900, pageSize: 6 },
  "landscape": { ...base, width: 1600, height: 900, landscape: true },
  // A Home layout pull while Home is shown (scrolled to 700 px): `onCloudChange(["addons", "home"])`.
  "cloud-reload": { ...base, width: 1600, height: 900, reload: true, catalogDelayMs: Object.fromEntries(Array.from({ length: 14 }, (_, i) => [`c${i}`, 400])) },
  "scrolled-320": { ...base, width: 1600, height: 900, scrollTo: 320 },
  "hero-stretch": { ...base, width: 1600, height: 900, heroStretch: true },
  "hero-stretch-impact": { ...base, width: 1600, height: 900, scrollTo: 400, heroStretchImpact: true },
  "hero-stretch-flick": { ...base, width: 1600, height: 900, scrollTo: 400, heroStretchFlicks: true },
  "hero-under-rows": { ...base, width: 1600, height: 900, cwRow: true, heroUnderRows: [300, 600, 900] },
  // RHOME-01: pixels behind the Continue Watching row and the first catalog header at scroll 0, 300
  // and 600, against the upstream frame (900 px, 300 px bottom fade, squared scroll fade).
  "hero-fade-samples": { ...base, width: 1600, height: 900, cwRow: true, heroFadeSamples: [0, 300, 600] },
  // RHS-01: Home kept mounted but inactive (`screenActive = false`) under the Continue Watching
  // streams panel (a `role="dialog"` layer with its own list), page at the top.
  "home-inactive-under-panel": { ...base, width: 1600, height: 900, screenActive: false, dialogWheel: { notches: 5 } },
  "hero-trailer": { ...base, width: 1600, height: 900, trailer: true, measureAt: 4000 },
  // Hero source = a catalog whose row is disabled; every other catalog is not a hero source.
  "hero-disabled-source": { ...base, width: 1600, height: 900, settings: settings(
    Array.from({ length: 14 }, (_, i) => ({ key: `a:${i % 2 ? "series" : "movie"}:c${i}`, customTitle: "", enabled: i !== 0, heroSourceEnabled: i === 0, order: i })),
    { followAddonsOrder: false }) },
  // A collection row (poster + landscape folder) whose folder catalog is not a Home row.
  "collection": { ...base, width: 1600, height: 900, settings: settings([], { heroEnabled: false }), click: ".folder-card",
    collections: [{ id: "col1", title: "My Collection", backdropImageUrl: null, pinToTop: true, viewMode: "TABBED_GRID", showAllTab: true, folders: [
      { id: "f1", title: "Folder One", coverImageUrl: null, focusGifUrl: null, focusGifEnabled: false, mobileFocusGifEnabled: false, coverEmoji: null, tileShape: "POSTER", hideTitle: false,
        sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "zz" }], catalogSources: [{ addonId: "a", type: "movie", catalogId: "zz" }] },
      { id: "f2", title: "Folder Two", coverImageUrl: null, focusGifUrl: null, focusGifEnabled: false, mobileFocusGifEnabled: false, coverEmoji: null, tileShape: "LANDSCAPE", hideTitle: false,
        sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "c0" }], catalogSources: [{ addonId: "a", type: "movie", catalogId: "c0" }] },
    ] }] },
};
// RHOME-02: the network drops and comes back while a slow first load runs, so
// `refreshHomeAfterReconnect` calls `load(true)` with the same request key; the mock cancels a
// catalog request when another one with the same request id starts, like `begin_request`.
scenarios["reconnect-during-load"] = { ...base, width: 1600, height: 900, cancelSameRequestId: true, measureAt: 200,
  reconnectAfterMs: 300, settleMs: 9000, catalogDelayMs: Object.fromEntries(Array.from({ length: 14 }, (_, i) => [`c${i}`, 1200])) };
scenarios["collection-landscape"] = { ...scenarios.collection, landscape: true, click: null };
// No catalog is a hero source: the hero comes from the collection folder sources, or stays as
// reserved space when there is no collection either.
const noHeroSources = settings(Array.from({ length: 14 }, (_, i) => ({ key: `a:${i % 2 ? "series" : "movie"}:c${i}`, customTitle: "", enabled: true, heroSourceEnabled: false, order: i })), { followAddonsOrder: false });
scenarios["hero-collection-fallback"] = { ...base, width: 1600, height: 900, settings: noHeroSources, collections: [{ ...scenarios.collection.collections[0], folders: [
  { ...scenarios.collection.collections[0].folders[0], sources: [{ provider: "addon", addonId: "a", type: "series", catalogId: "c3" }], catalogSources: [] }] }] };
scenarios["hero-reserved"] = { ...base, width: 1600, height: 900, settings: noHeroSources };
// A catalog that answers 100 items at once: the desktop row keeps the first 64.
scenarios["big-page"] = { ...base, width: 1600, height: 900, pageSize: 100 };
// Every catalog slow: the hero skeleton first (measured at 1 s), then the hero under its fade-out.
scenarios["skeleton-hero"] = { ...base, width: 1600, height: 900, catalogDelayMs: Object.fromEntries(Array.from({ length: 14 }, (_, i) => [`c${i}`, 1500])), measureAt: 1000 };
scenarios["skeleton-hero-out"] = { ...scenarios["skeleton-hero"], measureAt: 2500 };
// Catalogs without `skip`: six items stay under the preview limit (no "View all"), thirty do not.
const NO_SKIP = addon("a", Array.from({ length: 14 }, (_, i) => ({ ...catalog(i % 2 ? "series" : "movie", `c${i}`, `Catalog ${i}`), extra: [] })));
scenarios["no-skip-short"] = { ...base, width: 1600, height: 900, addons: [NO_SKIP], pageSize: 6 };
scenarios["no-skip-long"] = { ...base, width: 1600, height: 900, addons: [NO_SKIP], pageSize: 30 };
// `FolderDetailRoute` itself: a folder with two catalog sources and a missing addon.
const folderCollection = (viewMode) => [{ id: "col1", title: "My Collection", backdropImageUrl: null, pinToTop: false, viewMode, showAllTab: true, folders: [
  { id: "f1", title: "Folder One", coverImageUrl: null, focusGifUrl: null, focusGifEnabled: false, mobileFocusGifEnabled: false, coverEmoji: null, tileShape: "POSTER", hideTitle: false,
    sources: [{ provider: "addon", addonId: "a", type: "movie", catalogId: "c0" }, { provider: "addon", addonId: "a", type: "series", catalogId: "c1" },
      { provider: "addon", addonId: "gone", type: "movie", catalogId: "x" }], catalogSources: [] }] }];
scenarios["folder-tabs"] = { ...base, width: 1600, height: 900, folderView: true, collections: folderCollection("TABBED_GRID"), pageSize: 6 };
scenarios["folder-rows"] = { ...base, width: 1600, height: 900, folderView: true, collections: folderCollection("ROWS"), pageSize: 30 };
// TMDB and Trakt folder sources (`TmdbCollectionSourceResolver`, `TraktPublicListSourceResolver`)
// next to an addon catalog; `sourcePages` is how many pages the mocked resolver has.
const TMDB_SOURCE = { provider: "tmdb", tmdbSourceType: "DISCOVER", title: "Top Action", mediaType: "MOVIE", sortBy: "popularity.desc",
  filters: { withGenres: "28", voteAverageGte: 7.0 } };
const TRAKT_SOURCE = { provider: "trakt", title: "Weekend Watch", traktListId: 42, mediaType: "TV", sortBy: "rank", sortHow: "asc" };
const directCollection = (viewMode, sources, showAllTab = true) => [{ ...folderCollection(viewMode)[0], showAllTab,
  folders: [{ ...folderCollection(viewMode)[0].folders[0], sources }] }];
scenarios["folder-direct-tabs"] = { ...base, width: 1600, height: 900, folderView: true, pageSize: 6, sourcePages: 3,
  collections: directCollection("TABBED_GRID", [TMDB_SOURCE, TRAKT_SOURCE, { provider: "addon", addonId: "a", type: "movie", catalogId: "c0" }]) };
scenarios["folder-direct-rows"] = { ...base, width: 1600, height: 900, folderView: true, pageSize: 30, sourcePages: 3,
  collections: directCollection("ROWS", [TMDB_SOURCE, TRAKT_SOURCE]), click: ".folder .rows .view-all:not(.placeholder)" };
scenarios["folder-direct-error"] = { ...base, width: 1600, height: 900, folderView: true, pageSize: 6, sourceFail: true,
  collections: directCollection("TABBED_GRID", [TRAKT_SOURCE], false) };
// No catalog hero source: the hero falls back to the folder's TMDB and Trakt sources.
scenarios["hero-direct-fallback"] = { ...base, width: 1600, height: 900, settings: noHeroSources, pageSize: 6, sourcePages: 1,
  collections: [{ ...scenarios.collection.collections[0], folders: [{ ...scenarios.collection.collections[0].folders[0],
    sources: [TMDB_SOURCE, TRAKT_SOURCE], catalogSources: [] }] }] };

// Regression checks (upstream values from `HomeRepository.kt`, `HomeScreen.kt`, `HomeHeroSection.kt`).
const EXPECT = {
  "hero-expanded": ({ visual: v }) => [
    ["HVP-06 always-expanded Home stays transparent", v.hero[0] === 227 && v.rail === "rgba(0, 0, 0, 0)" && v.left[0] > 18],
    ["HVP-06 full frame with expanded sidebar", v.art.join() === "0,0,1917,1020"],
  ],
  "hero-direct": ({ visual: v }) => [
    ["HVP-05 keep a non-TMDB banner unchanged", v.source.endsWith("https://local.invalid/w1280/local-chart.png") && v.image.join() === "1280,720"],
    ["HVP-05 lower-resolution control loses fine detail", v.contrast < 60],
  ],
  "hero-visual": ({ visual: v }) => [
    ["HVP-05 TMDB original without proxy resize", v.source.endsWith("/t/p/original/local-chart.png") && v.image.join() === "3840,2160"],
    ["HVP-05 preserve two-pixel bars at desktop zoom", v.contrast > 80],
    ["HVP-02 crop with vertical bias -0.6", Math.abs(v.markerY - (1917 * 9 / 16 * 0.25 - (1917 * 9 / 16 - 1020) * 0.2)) <= 1],
    ...tintChecks(v),
    ["HVP-06 resting Home rail is transparent", v.rail === "rgba(0, 0, 0, 0)"],
    ["HVP-06 hovering the adaptive rail covers the art", v.hoverRail === "rgb(13, 13, 13)"],
    ["HVP-04 fill width remains tight beyond 760 dp", Math.abs(v.copy[2] - (v.hero[2] - (33 + 32) * v.zoom) * 0.58) <= 1],
    ["HVP-04 two description lines with the button anchored", v.lines === 2 && v.button[1] === 653],
    ["HVP-04 logo and metadata move down one line", v.logo[1] === 338 && v.meta[1] === 494],
    ["HVP-03 hero keeps its calculated slot", v.hero[3] === 759],
    ["HVP-03 first title centred in 40 dp after listGap", Math.abs(v.cw[1] + v.cw[3] / 2 - (v.hero[3] + 32 * v.zoom)) <= 1],
    ["HVP-03 first card follows listGap, 40 dp header and 10 dp gap", Math.abs(v.card[1] - (v.hero[3] + 62 * v.zoom)) <= 1],
    ["HVP-02 backdrop fills the client under the sidebar", v.art.join() === "0,0,1917,1020"],
    ["HVP-02 centre marker and end-aligned content", Math.abs(v.centerX - 958.5) <= 1 && v.hero[0] === 80 && v.copy[0] === 119],
  ],
  "rows-1600x900": (r) => [["HOME-01 14 rows", r.rows === 14], ["HOME-01 14 fetches", r.calls.filter((c) => c.endsWith(":0")).length === 14], ["HOME-11 eight hero slides", r.heroSlides === 8],
    // 20-item pages: skip 0, 20, 40 and 60 (four pages), the last one cut to 4 items.
    ["HOME-09 rows load four pages", ["c0", "c13"].every((id) => ["0", "20", "40", "60"].every((skip) => r.calls.includes(`catalog_fetch:${id}:${skip}`))) && !r.calls.some((c) => c.endsWith(":80"))],
    // `VirtualShelf` lays the row out as n × (card + gap) plus the paddings.
    ["HOME-09 first row holds 64 items", r.firstRowScrollWidth === 32 * 2 + 64 * (176 + 10)],
    // R11-02: listGap (12 dp) between consecutive catalog rows, on top of each row's own padding.
    ["R11-02 12 px between consecutive rows", r.rowGaps.length === 3 && r.rowGaps.every((gap) => gap === 12)],
    ["R11-02 12 px between the first two catalog shelves", r.shelfGap === 12],
    ["R11-02 the virtual window counts the gaps", r.rowTopMismatches === 0]],
  "short-catalogs": (r) => [["HOME-09 six-item pages stop at four pages", r.calls.filter((c) => c.startsWith("catalog_fetch:c0:")).length === 4 && r.firstRowScrollWidth === 32 * 2 + 24 * (176 + 10)]],
  // `HomeHeroTrailerLayer` inside the backdrop box: under the three fades, at the backdrop height.
  "hero-trailer": (r) => [
    ["HOME-07 trailer inside the backdrop, under the fades", r.trailer?.insideArt === true && r.trailer?.fadesAfter === true && r.trailer?.fadesInsideArt === 3],
    ["HOME-07 trailer at the backdrop height", r.trailer?.box.y === 0 && r.trailer?.box.h === r.trailer?.artBox && r.trailer?.artBox === 900],
  ],
  // 320 px down a 640 px hero with a 900 px backdrop: +121.6 px, × 1.032, fade 0.25.
  "scrolled-320": (r) => [
    ["HOME-08 backdrop parallax and scale", r.backdropTransform === "matrix(1.032, 0, 0, 1.032, 0, 121.6)"],
    ["HOME-08 background scroll fade", Math.abs((r.scrollFade ?? 0) - 0.25) < 0.001],
  ],
  "hero-stretch": (r) => {
    const scaleOf = (transform) => {
      const match = String(transform ?? "").match(/matrix\(([^)]+)\)/);
      return match ? Number.parseFloat(match[1].split(",")[0]) : 1;
    };
    const during = r.heroStretch?.during;
    const after = r.heroStretch?.after;
    return [
      ["HERO-STRETCH wheel up grows the backdrop transform", Boolean(during) && scaleOf(during.transform) > 1.05],
      ["HERO-STRETCH hero and backdrop heights grow", Boolean(during && after) && during.heroH > after.heroH && during.heroArtH > after.heroArtH],
      ["HERO-STRETCH springs back to identity", Boolean(after) && Math.abs(scaleOf(after.transform) - 1) < 0.001 && after.heroH === 640 && after.heroArtH === 900],
      ["HERO-STRETCH never moves the page scroll", Boolean(during && after) && during.scrollY === 0 && after.scrollY === 0],
    ];
  },
  "hero-stretch-impact": (r) => {
    const scaleOf = (transform) => {
      const match = String(transform ?? "").match(/matrix\(([^)]+)\)/);
      return match ? Number.parseFloat(match[1].split(",")[0]) : 1;
    };
    const during = r.heroStretchImpact?.during;
    const after = r.heroStretchImpact?.after;
    return [
      ["HERO-STRETCH impact grows the hero after reaching the top", Boolean(during) && scaleOf(during.transform) > 1.01],
      ["HERO-STRETCH impact resolves to identity", Boolean(after) && Math.abs(scaleOf(after.transform) - 1) < 0.001 && after.heroH === 640 && after.heroArtH === 900],
      ["HERO-STRETCH impact never scrolls past the top", Boolean(during && after) && during.scrollY === 0 && after.scrollY === 0],
    ];
  },
  "hero-stretch-flick": (r) => {
    const flicks = r.heroStretchFlicks ?? {};
    const has = (n) => Boolean(flicks[n]);
    const near = (n, expected, tolerance) =>
      has(n) && Math.abs(flicks[n].peakH - expected) <= tolerance;
    return [
      ["HERO-STRETCH flick 1 notch leaves the hero at rest", has(1) && flicks[1].peakH <= 641 && flicks[1].settledH === 640],
      ["HERO-STRETCH flick 3 notches matches the Compose model (642.75)", near(3, 642.75, 5) && flicks[3].settledH === 640],
      ["HERO-STRETCH flick 5 notches matches the Compose model (751.47)", near(5, 751.47, 20) && flicks[5].settledH === 640],
      ["HERO-STRETCH flick scroll never goes negative", [1, 3, 5].every((n) => has(n) && flicks[n].minScrollY >= 0 && flicks[n].lastScrollY >= 0)],
    ];
  },
  "home-inactive-under-panel": (r) => dialogWheelChecks("RHS-01 Home inactive under a panel", r.dialogWheel),
  "hero-under-rows": (r) => {
    const samples = r.heroUnderRows ?? [];
    const isBackground = (pixel) => Boolean(pixel) && pixel.r <= 17 && pixel.g <= 17 && pixel.b <= 17;
    const pointCount = samples.reduce((count, sample) => count + sample.points.length, 0);
    return [
      ["HERO-UNDER-ROWS sampled all scroll positions", samples.length === 3],
      // Scroll 900: the 900 px backdrop frame has left the window, nothing of it stays behind the rows.
      ["HERO-UNDER-ROWS behind rows is the page background at 900",
        pointCount >= 6 && samples.filter((s) => s.scrollY === 900).every((s) => s.points.length >= 1 && s.points.every((p) => !p.visible || isBackground(p.pixel)))],
      // RHOME-01: `DesktopHomeHeroFrame` is the backdrop height and clips there; the hero slot does not.
      ["HERO-UNDER-ROWS backdrop frame clips at its own bottom, with the bottom fade",
        samples.length === 3 && samples.every((s) => s.heroOverflow === "visible" && s.artOverflow === "hidden" && s.contentOverflow === "hidden" && s.artBottomOffset === 0)],
    ];
  },
  // RHOME-01: behind the rows the backdrop follows the upstream frame (900 px at 1600x900, bottom
  // fade from 600 to 900, scroll fade (scroll / 640)^2): faded art under the Continue Watching title,
  // the page background at the first catalog header, also at its left edge by the sidebar.
  "hero-fade-samples": (r) => {
    const samples = r.heroFadeSamples ?? [];
    const point = (s, name) => s.points.find((p) => p.name === name);
    const expectedBlue = (scrollY, y) => {
      const frameY = y + scrollY;
      const bottomFade = Math.min(1, Math.max(0, (frameY - 600) / 300));
      const scrollFade = Math.min(1, scrollY / 640) ** 2;
      return 13 + (1 - bottomFade) * (1 - scrollFade) * (122 - 13);
    };
    return [
      ["RHOME-01 sampled scroll 0, 300 and 600", samples.length === 3],
      ["RHOME-01 Continue Watching title line follows the upstream fades (±4)",
        samples.every((s) => { const p = point(s, "cw-title-line"); return p && Math.abs(p.pixel[2] - expectedBlue(s.scrollY, p.y)) <= 4; })],
      ["RHOME-01 first catalog header is the page background (±3), no art and no edge by the sidebar",
        samples.filter((s) => s.scrollY > 0).every((s) => ["catalog-header-line", "catalog-header-left"].every((name) => {
          const p = point(s, name);
          return p && p.pixel.every((c) => Math.abs(c - 13) <= 3);
        }))],
    ];
  },
  "no-skip-short": (r) => [["HOME-10 no View all on a short unpaged row", r.shelves.length > 0 && r.shelves.every((s) => s.viewAll === null && s.titleTag === "H2")]],
  "no-skip-long": (r) => [["HOME-10 View all past the preview limit", r.shelves.length > 0 && r.shelves.every((s) => s.viewAll !== null && s.titleTag === "BUTTON")]],
  "skeleton-hero": (r) => [["HOME-14 hero skeleton at the top", r.skeletonHero?.y === 0 && r.homePaddingTop === "0px"]],
  "skeleton-hero-out": (r) => [["HOME-14 the skeleton fades out over the hero for 320 ms", r.heroArrival?.skeletonPresent === true && r.heroArrival?.skeletonAfterHero === true && r.heroArrival?.sameCell === true && r.heroArrival?.fadeMs.includes(320)]],
  "big-page": (r) => [["HOME-09 a 100-item first page is cut to 64", r.firstRowScrollWidth === 32 * 2 + 64 * (176 + 10) && r.calls.every((c) => c.endsWith(":0"))]],
  // `padding(start = pad, end = 32).fillMaxWidth(0.58f)`: 0.58 × (W − pad − 32).
  "rows-2560x1080": (r) => [
    ["HVP-04 ultrawide padding before fill", Math.abs(r.heroCopy.w - (2560 - r.heroCopy.x - 32) * 0.58) <= 1],
  ],
  "rows-1280x800": (r) => [["HOME-12 hero block 0.58 × (1280 − 28 − 32)", r.heroCopy?.w === Math.round((1280 - 28 - 32) * 0.58)]],
  // Ultrawide in a 500 px window: the hero keeps its 640 baseline; pad 60 (60.2 upstream).
  "rows-1200x500": (r) => [["HOME-13 hero not below its baseline", r.hero?.h === 640 && r.heroArt?.h === 640],
    ["HOME-12 hero block 0.58 × (1200 − 60 − 32)", r.heroCopy?.w === Math.round((1200 - 60 - 32) * 0.58)]],
  "slow-catalog": (r) => [["HOME-02 rows shown while one catalog loads", r.rows >= 4], ["HOME-02 trailing skeleton row", r.skeletonRows === 1], ["HOME-02 no hero skeleton once hero sources answered", r.skeletonHero === null]],
  // RHOME-02: every enabled row is on screen once the forced reload after the reconnect ends.
  "reconnect-during-load": (r) => [["RHOME-02 all 14 rows after a reconnect during a slow load", r.rows === 14]],
  "cloud-reload": (r) => [["HOME-03 rows kept on reload", r.rows === 14], ["HOME-03 no skeleton on reload", r.skeletonRows === 0 && r.skeletonHero === null]],
  // `CollectionFolderCard`: poster 176 × 0.675, landscape 288 × 1.77, 10 dp apart, titleLarge
  // 18/24 sp (19.44/25.92 px with fontScale 1.08) SemiBold in a 40 dp header; every folder opens `FolderDetailRoute` with its title.
  "collection": (r) => [
    ["HOME-05 poster folder 176 wide", r.collection?.cards[0]?.box.w === 176 && r.collection?.cards[0]?.cover.h === Math.round(176 / 0.675)],
    ["HOME-05 landscape folder 288 wide", r.collection?.cards[1]?.box.w === 288 && r.collection?.cards[1]?.cover.h === Math.round(288 / 1.77)],
    ["HOME-05 10 px between folders", r.collection?.gap === 10],
    ["HOME-05 titleLarge 18/24 sp x 1.08 (SC-01), 600, in a 40 px header", r.collection?.title.style.fontSize === "19.44px" && r.collection?.title.style.lineHeight === "25.92px" && r.collection?.title.style.fontWeight === "600" && r.collection?.head.h === 40],
    ["HOME-05 label 6 px under the card", r.collection?.cards[0]?.labelGap === 6],
    ["HOME-06 every folder opens its folder route", JSON.stringify(r.folders) === JSON.stringify([
      { collectionId: "col1", folderId: "f1", title: "Folder One" }, { collectionId: "col1", folderId: "f2", title: "Folder Two" }])],
  ],
  "folder-tabs": (r) => [
    ["HOME-06 folder header", r.folder?.title === "Folder One" && r.folder?.header.y === 0],
    ["HOME-06 All tab first, then one tab per source", JSON.stringify(r.folder?.tabs) === JSON.stringify(["All", "Catalog 0 - Movies", "Catalog 1 - Series", "x - Movies"])],
    ["HOME-06 All tab merges both sources", r.folder?.cells >= 12 && r.folder?.cellWidth === 176],
    ["HOME-06 only the resolved sources load", JSON.stringify(r.calls.slice(0, 2)) === JSON.stringify(["catalog_fetch:c0:0", "catalog_fetch:c1:0"]) && !r.calls.some((c) => c.includes(":x:"))],
    // Six-item pages fill the screen, so the All tab pages every source (`lastVisible >= total - 6`).
    ["HOME-06 the All tab pages every source", r.calls.includes("catalog_fetch:c0:6") && r.calls.includes("catalog_fetch:c1:6")],
  ],
  "folder-rows": (r) => [
    ["HOME-06 rows mode: one row per loaded source", JSON.stringify(r.folder?.rows) === JSON.stringify(["Catalog 0 - Movies", "Catalog 1 - Series"])],
    ["HOME-06 rows mode: View all only past the preview limit", r.folder?.rowViewAll.every(Boolean)],
  ],
  "folder-direct-tabs": (r) => [
    ["sources: All tab, then TMDB, Trakt and addon tabs", JSON.stringify(r.folder?.tabs) === JSON.stringify(["All", "Top Action", "Weekend Watch", "Catalog 0 - Movies"])],
    ["sources: TMDB and Trakt load their first page", r.calls.includes("collection_source_page:tmdb:1") && r.calls.includes("collection_source_page:trakt:1")],
    ["sources: the All tab merges TMDB, Trakt and addon items", ["Movie TMDB_1_0", "Series TRAKT_1_0", "Movie C0_0_0"].every((name) => r.folder?.cellNames.some((cell) => cell.startsWith(name + " ")))],
    ["sources: the All tab pages the direct sources by page number", r.calls.includes("collection_source_page:tmdb:2") && r.calls.includes("collection_source_page:trakt:2")],
  ],
  "folder-direct-rows": (r) => [
    ["sources: rows mode shows the TMDB and Trakt rows", JSON.stringify(r.folder?.rows) === JSON.stringify(["Top Action", "Weekend Watch"])],
    ["sources: View all opens the source itself", JSON.stringify(r.seeAllSources) === JSON.stringify(["tmdb:Top Action", "trakt:Weekend Watch"])],
  ],
  "folder-direct-error": (r) => [
    ["sources: a failed Trakt list shows the upstream message", r.folder?.error === "Trakt list not found or not public"],
  ],
  "hero-direct-fallback": (r) => [
    ["sources: TMDB and Trakt items feed the collection hero fallback", r.heroSlides === 8 && r.heroNames.length > 0 && r.heroNames.every((name) => name.startsWith("Movie TMDB_1_") || name.startsWith("Series TRAKT_1_"))],
  ],
  "hero-disabled-source": (r) => [
    ["HOME-04 hero from the disabled row's hero source", r.heroNames.length > 0 && r.heroNames.every((name) => name.startsWith("Movie C0_0_"))],
    ["HOME-11 eight hero slides", r.heroSlides === 8],
  ],
  "hero-collection-fallback": (r) => [
    ["HOME-04 collection hero fallback", r.heroNames.length > 0 && r.heroNames.every((name) => name.startsWith("Series C3_0_")) && r.heroSlides === 8],
  ],
  "hero-reserved": (r) => [
    ["HOME-04 no hero from other rows", r.heroSlides === 0 && r.hero === null],
    ["HOME-04 reserved hero space", r.heroReserved?.h === 640],
    ["HOME-14 no top padding above the hero slot", r.heroReserved?.y === 0],
  ],
  "drag-scroll": (r) => dragScrollChecks("Home", r.dragScroll),
  "hero-swipe": (r) => heroSwipeChecks(r.heroSwipe),
  "drag-select": (r) => [
    ["TST-03 dragging the hero up across its text then sideways selects nothing", r.dragSelect?.hero === 0],
    ["TST-03 dragging a row up then sideways selects nothing", r.dragSelect?.row === 0],
  ],
  "hero-flicker": (r) => [
    ["TST-02 no theme-background flash between slides", r.flicker?.backgroundFrames === 0],
    ["TST-02 no fade colour jump above 24 per channel", r.flicker?.bigFadeJumps.length === 0],
    ["TST-02 each artwork requested once", r.flicker?.maxRequestsPerImage === 1],
    ["TST-02 no exceptions", r.exceptions?.length === 0],
  ],
  "collection-landscape": (r) => [["HOME-05 landscape mode: every folder 288 wide", r.collection?.cards.every((c) => c.box.w === 288)]],
};

function solidPng(width, height, [r, g, b]) {
  const row = Buffer.alloc(1 + width * 3);
  for (let x = 0; x < width; ++x) row.set([r, g, b], 1 + x * 3);
  const int = (n) => { const out = Buffer.alloc(4); out.writeUInt32BE(n); return out; };
  const chunk = (name, data) => { const payload = Buffer.concat([Buffer.from(name), data]); return Buffer.concat([int(data.length), payload, int(crc32(payload))]); };
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([int(width), int(height), Buffer.from([8, 2, 0, 0, 0])])),
    chunk("IDAT", deflateSync(Buffer.concat(Array.from({ length: height }, () => row)))), chunk("IEND", Buffer.alloc(0))]).toString("base64");
}

// TST-02: one sample per animation frame of the hero fade colour and of every hero text layer
// (identity, opacity, logo/title and whether the logo has pixels) across two dot clicks.
async function sampleHeroFlicker(send) {
  const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
  await evaluate(`(() => { const ids = new WeakMap(); let next = 0; window.__frames = []; const t0 = performance.now();
    const tick = () => { const hero = document.querySelector(".hero"); if (hero) {
      window.__frames.push({ t: Math.round(performance.now() - t0), fade: getComputedStyle(hero).getPropertyValue("--hero-fade-color").trim(),
        layers: [...document.querySelectorAll(".hero-copy")].map((el) => { if (!ids.has(el)) ids.set(el, ++next); const logo = el.querySelector(".hero-logo");
          return { id: ids.get(el), alpha: Number(getComputedStyle(el).opacity), active: el.classList.contains("active"),
            kind: logo ? "logo" : "title", painted: logo ? logo.complete && logo.naturalWidth > 0 : true,
            name: logo ? logo.alt : el.querySelector(".hero-title")?.textContent }; }),
        backdrops: [...document.querySelectorAll(".hero-backdrop")].map((img) => ({ alpha: Number(getComputedStyle(img).opacity), painted: img.complete && img.naturalWidth > 0 })) }); }
      if (performance.now() - t0 < 7400) requestAnimationFrame(tick); };
    requestAnimationFrame(tick); return true; })()`);
  await sleep(400);
  await evaluate(`document.querySelectorAll(".hero-dot")[1].click()`);
  await sleep(2200);
  await evaluate(`document.querySelectorAll(".hero-dot")[2].click()`);
  await sleep(2400);
  // Back to the first slide: its artwork was shown before (upstream: Coil memory cache).
  await evaluate(`document.querySelectorAll(".hero-dot")[0].click()`);
  await sleep(2600);
  const frames = await evaluate("window.__frames");
  const fades = frames.map((f) => f.fade);
  const fadeChanges = fades.filter((fade, i) => i > 0 && fade !== fades[i - 1]).length;
  // The theme background (`#0D0D0D`) blended over itself: the colour with no artwork.
  const background = fades.filter((fade) => fade === "rgb(13, 13, 13)").length;
  const blankBackdropFrames = frames.filter((f) => f.backdrops.some((b) => !b.painted && b.alpha >= 0.05)).length;
  const blankLogoFrames = frames.filter((f) => f.layers.some((l) => l.kind === "logo" && !l.painted && l.alpha >= 0.05));
  const ids = new Map();
  let remounts = 0;
  for (const f of frames) for (const l of f.layers) {
    const key = l.name + (l.active ? ":a" : "");
    if (l.active && ids.has(l.name) && ids.get(l.name) !== l.id) remounts++;
    if (l.active) ids.set(l.name, l.id);
    void key;
  }
  // A fade colour that changes after the slide settled, or jumps by a large step in one frame.
  const rgb = (v) => (v.match(/\d+/g) ?? []).slice(0, 3).map(Number);
  const jumps = fades.map((fade, i) => (i && fade !== fades[i - 1] && rgb(fade).length === 3 && rgb(fades[i - 1]).length === 3
    ? Math.max(...rgb(fade).map((c, k) => Math.abs(c - rgb(fades[i - 1])[k]))) : 0));
  return { frames: frames.length, blankBackdropFrames, fadeChanges, backgroundFrames: background, maxFadeStep: Math.max(...jumps),
    bigFadeJumps: frames.filter((_, i) => jumps[i] > 24).map((f) => ({ t: f.t, fade: f.fade, prev: fades[frames.indexOf(f) - 1] })),
    blankLogoFrames: blankLogoFrames.map((f) => ({ t: f.t, layers: f.layers.filter((l) => l.kind === "logo" && !l.painted).map((l) => ({ name: l.name, alpha: +l.alpha.toFixed(2) })) })),
    remounts, timeline: frames.filter((_, i) => i % 6 === 0).map((f) => [f.t, f.fade, f.layers.map((l) => l.kind[0] + (l.painted ? "" : "!") + l.alpha.toFixed(2)).join(" ")]) };
}

// TST-03: the tester's gesture. Press inside a draggable node below its text, move up across the
// text first (vertical, so the swipe is not claimed yet), then left past the drag slop, release
// and read the length of the document selection. Before the TST-03 fix the hero
// gesture selected 231 characters.
async function dragOverText(send) {
  const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
  const rowText = `[...document.querySelectorAll(".shelf-scroll *")].find((el) => el.children.length === 0 && el.textContent.trim() && el.getBoundingClientRect().width > 30)`;
  const targets = {
    hero: [`document.querySelector(".hero-copy.active .view-details")`, `document.querySelector(".hero-copy.active .hero-logo-slot, .hero-copy.active .hero-title")`, 300],
    row: [rowText, rowText, 260],
  };
  const out = {};
  for (const [label, [bottomFinder, topFinder, distance]] of Object.entries(targets)) {
    const path = await evaluate(`(() => { getSelection().removeAllRanges(); const low = ${bottomFinder}, high = ${topFinder}; if (!low || !high) return null;
      low.scrollIntoView({ block: "center" }); const a = low.getBoundingClientRect(), b = high.getBoundingClientRect();
      return { x: a.left + Math.min(a.width - 4, 60), y: a.bottom + 4, top: b.top + 2 }; })()`);
    if (!path) { out[label] = "not found"; continue; }
    await sleep(150);
    const move = (x, y, type = "mouseMoved") => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: path.x, y: path.y });
    await move(path.x, path.y, "mousePressed");
    for (let step = 1; step <= 10; step++) { await move(path.x - step * 0.4, path.y + ((path.top - path.y) * step) / 10); await sleep(16); }
    for (let step = 1; step <= 10; step++) { await move(path.x - 4 - (distance * step) / 10, path.top); await sleep(16); }
    await move(path.x - 4 - distance, path.top, "mouseReleased");
    await sleep(700);
    out[label] = await evaluate("getSelection().toString().length");
  }
  await evaluate("window.scrollTo(0, 0)");
  return out;
}

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([command + (command === "catalog_fetch" ? ":" + args.request.catalogId + ":" + (args.request.skip ?? 0) : "")]);
  const s = w.__scenario;
  // TST-02: the Rust quantizer behind an IPC round trip takes time in the app.
  if (command === "artwork_dominant_swatch" && s.swatchDelayMs) await sleep(s.swatchDelayMs);
  switch (command) {
    ${mockSwatch}
    case "addon_list": return s.addons;
    case "home_catalog_settings_get": return s.settings;
    case "home_catalog_settings_read": return { profile: 1, revision: "1:" + JSON.stringify(s.settings), settings: s.settings };
    case "home_catalog_settings_normalize":
    case "home_catalog_settings_update":
      return { status: "written", snapshot: { profile: 1, revision: "1:" + JSON.stringify(args.settings), settings: args.settings } };
    case "collections_list": return s.collections;
    case "servers_home_definitions": return s.servers;
    case "catalog_fetch": {
      const id = args.request.catalogId;
      if (s.cancelSameRequestId) {
        // \`ApiState::begin_request\`: a request with the same id cancels the previous one.
        w.__pendingById = w.__pendingById ?? new Map();
        const requestId = args.request.requestId;
        const previous = w.__pendingById.get(requestId);
        if (previous) previous();
        let cancel;
        const cancelled = new Promise((_, reject) => { cancel = () => reject("CANCELLED"); });
        w.__pendingById.set(requestId, cancel);
        try {
          await Promise.race([sleep(s.catalogDelayMs[id] ?? 50), cancelled]);
        } catch (failure) {
          w.__cancelled = (w.__cancelled ?? 0) + 1;
          throw failure;
        } finally {
          if (w.__pendingById.get(requestId) === cancel) w.__pendingById.delete(requestId);
        }
      } else {
        await sleep(s.catalogDelayMs[id] ?? 50);
      }
      if (s.catalogFail.includes(id)) throw "HTTP 500";
      const skip = args.request.skip ?? 0;
      const items = w.__fake(id + "_" + skip + "_", id.endsWith("1") || Number(id.slice(1)) % 2 ? "series" : "movie", s.pageSize, !s.noArt);
      if (s.flicker) items.forEach((item, index) => {
        item.banner = "https://img.local/banner-" + item.id + ".png";
        item.logo = index % 2 === 0 ? "https://img.local/logo" + (index === 2 ? "-slow-" : "-") + item.id + ".png" : null;
      });
      if (s.chart) for (const item of items) {
        item.banner = s.chart;
        item.logo = w.__fake("logo", "movie", 1)[0].logo;
        item.description = "When the snow starts to fall, a small group of explorers heads back across the mountains. Beyond the summit, they discover an old map that will change the course of their journey home through the valley.";
      }
      return { items, rawItemCount: items.length, nextSkip: skip + s.pageSize, hasMore: true };
    }
    case "collection_source_page": {
      const provider = args.source.provider;
      w.__calls = w.__calls.slice(0, -1).concat(["collection_source_page:" + provider + ":" + args.page]);
      await sleep(50);
      if (s.sourceFail) throw { key: "collections_trakt_list_not_found_or_private" };
      const items = w.__fake(provider + "_" + args.page + "_", args.source.mediaType === "TV" ? "series" : "movie", s.pageSize, !s.noArt);
      return { items, rawItemCount: items.length, nextSkip: args.page < (s.sourcePages ?? 1) ? args.page + 1 : null };
    }
    case "trailer_resolve_for_meta": return s.trailer ? { videoUrl: "http://127.0.0.1:9/never.mp4", audioUrl: null } : null;
    case "home_hero_meta": return { details: null, ratings: [] };
    case "mdblist_settings_get": return { enabled: false, showOnHero: false, apiKey: "", ratingOrder: [], accountScope: null };
    case "meta_screen_settings_get": return { showOverallRatings: true };
    case "network_probe": return w.__net ?? "Online";
    case "continue_watching_items": {
      const items = s.cwRow ? w.__fake("cw_", "movie", 6, !s.noArt).map((item, index) => ({
        parentMetaId: "tt" + index, parentMetaType: "movie", videoId: "tt" + index, title: item.name, subtitle: "",
        imageUrl: item.banner, logo: item.logo, poster: item.poster, background: item.banner,
        seasonNumber: null, episodeNumber: null, episodeTitle: null, episodeThumbnail: null,
        pauseDescription: null, released: null, isNextUp: false, isReleaseAlert: false, isNewSeasonRelease: false,
        resumePositionMs: 600000, resumeProgressFraction: 0.3, durationMs: 6000000, progressFraction: 0.3,
        shufflePlayback: false, isWatched: false, rawPosterUrl: null, rawBackgroundUrl: null,
      })) : [];
      return { items, upcoming: [], preferences: { isVisible: true, style: "WIDE", sort_mode: "DEFAULT", click_action: "RESUME", dismissedNextUpKeys: [] }, premiereNextChangeMs: null };
    }
    default: return null;
  }
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
`);
  writeFileSync(join(work, "mock-event.ts"), `export async function listen() { return () => {}; }
export async function once() { return () => {}; }
export async function emit() {}
`);
  writeFileSync(join(work, "mock-window.ts"), `const win = { listen: async () => () => {}, onResized: async () => () => {}, isFullscreen: async () => false,
  setFullscreen: async () => {}, onFocusChanged: async () => () => {}, label: "main" };
export function getCurrentWindow() { return win; }
export function getCurrentWebviewWindow() { return win; }
export function getCurrentWebview() { return win; }
export async function getVersion() { return "0.0.0"; }
export async function getName() { return "Nuvio"; }
`);
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
import { cloudRevision } from ${JSON.stringify(posix(join(ui, "lib/cloud.svelte.ts")))};
import { initDesktopPlatform } from ${JSON.stringify(posix(join(ui, "lib/desktopPlatform.ts")))};
import { requestNetworkRefresh } from ${JSON.stringify(posix(join(ui, "lib/networkStatus.svelte.ts")))};
import HomeView from ${JSON.stringify(posix(join(ui, "views/HomeView.svelte")))};
import Sidebar from ${JSON.stringify(posix(join(ui, "lib/Sidebar.svelte")))};
import FolderDetailView from ${JSON.stringify(posix(join(ui, "views/FolderDetailView.svelte")))};
const w = window as any;
// \`main.ts\`: the platform (here from the Windows user agent) picks the \`nuvio-img\` URL form; it
// resolves in a microtask, before the first image renders.
void initDesktopPlatform(navigator.userAgent);
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
w.__fake = (w as any).__fakeItems;
if (w.__scenario.zoom) mount(Sidebar, { target: document.getElementById("app")!, props: {
  current: "home", style: w.__scenario.sidebar ?? "adaptive", onNavigate: () => {},
} });
new MutationObserver(() => { const t = document.querySelector(".hero .trailer"); if (t && !w.__trailer) { const r = t.getBoundingClientRect(); const art = document.querySelector(".hero-art");
  w.__trailer = { box: { y: Math.round(r.top), h: Math.round(r.height) }, artBox: art ? Math.round(art.getBoundingClientRect().height) : null,
    afterArt: art ? !!(art.compareDocumentPosition(t) & Node.DOCUMENT_POSITION_FOLLOWING) && !art.contains(t) : null, artZ: art ? getComputedStyle(art).zIndex : null,
    insideArt: art ? art.contains(t) : null,
    fadesAfter: art ? [...art.querySelectorAll(".hero-top-fade, .hero-side-fade, .hero-bottom-fade")].every((f) => !!(t.compareDocumentPosition(f) & Node.DOCUMENT_POSITION_FOLLOWING)) : null,
    layerZ: getComputedStyle(t.parentElement!).zIndex, fadesInsideArt: art ? art.querySelectorAll(".hero-top-fade, .hero-side-fade, .hero-bottom-fade").length : 0 }; } })
  .observe(document.body, { childList: true, subtree: true });
w.__bump = () => { cloudRevision.home += 1; };
w.__netSet = (condition: string) => { w.__net = condition; requestNetworkRefresh(true); };
// When the hero first appears, whether the hero skeleton still covers it and how long it fades.
new MutationObserver(() => { if (w.__heroArrival || !document.querySelector(".hero")) return; w.__heroArrival = {};
  requestAnimationFrame(() => { const sk = document.querySelector(".skeleton-hero-frame"); const hero = document.querySelector(".hero");
    w.__heroArrival = { skeletonPresent: !!sk, skeletonAfterHero: !!(sk && hero && (hero.compareDocumentPosition(sk) & Node.DOCUMENT_POSITION_FOLLOWING)),
      fadeMs: sk ? sk.getAnimations().map((a) => a.effect?.getTiming().duration) : [], sameCell: !!(sk && hero && sk.getBoundingClientRect().top === hero.getBoundingClientRect().top) }; }); })
  .observe(document.body, { childList: true, subtree: true });
const posterStyle = { widthDp: 126, heightDp: 189, cornerRadiusDp: 12, catalogLandscapeModeEnabled: !!w.__scenario.landscape,
  hideLabelsEnabled: false, hoverPreviewEnabled: false, hoverPreviewOpenDelayMillis: 0, hoverPreviewTrailerEnabled: false,
  hoverPreviewTrailerSoundEnabled: false, hoverPreviewTrailerStartSeconds: 0, homeHeroTrailerEnabled: !!w.__scenario.trailer,
  alwaysShowLandscapeClearlogo: false, animatedArtworkMode: "Off", showLibraryBadge: true, homeBackgroundMode: w.__scenario.chart || w.__scenario.flicker ? "DominantColor" : "Normal" };
if (w.__scenario.folderView) mount(FolderDetailView, { target: document.getElementById("app")!, props: {
  collectionId: "col1", folderId: "f1", posterStyle, onBack: () => {}, onOpen: () => {}, onCatalogClick: (r: any) => { w.__seeAll = r.title;
    if (r.collectionSource) w.__seeAllSources = (w.__seeAllSources ?? []).concat([r.collectionSource.provider + ":" + r.title]); },
} as any });
else mount(HomeView, { target: document.getElementById("app")!, props: {
  posterStyle, topChromePadding: null, screenActive: w.__scenario.screenActive ?? true, onOpen: () => { w.__opened = (w.__opened ?? 0) + 1; }, onSeeAll: (r: any) => { w.__seeAll = r.title; }, onPlayContinueWatching: () => {},
  onOpenFolder: (f: any) => { w.__folders = (w.__folders ?? []).concat([f]); },
} as any });
`);
  const alias = {
    "@tauri-apps/api/core": posix(join(work, "mock-core.ts")),
    "@tauri-apps/api/event": posix(join(work, "mock-event.ts")),
    "@tauri-apps/api/window": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webviewWindow": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/webview": posix(join(work, "mock-window.ts")),
    "@tauri-apps/api/app": posix(join(work, "mock-window.ts")),
  };
  writeFileSync(join(work, "vite.config.mjs"), `import { svelte } from ${JSON.stringify(posix(join(desktop, "node_modules/@sveltejs/vite-plugin-svelte/src/index.js")))};
export default { logLevel: "warn", plugins: [svelte({ configFile: false })],
  resolve: { alias: ${JSON.stringify(alias)} },
  build: { outDir: "dist", emptyOutDir: true, minify: false, cssCodeSplit: false,
    lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js", cssFileName: "h" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });

  if (shots) mkdirSync(shots, { recursive: true });
  const measure = `(() => {
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; };
    const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const copy = q(".hero-copy.active") ?? q(".hero-copy");
    return {
      hero: box(q(".hero")), heroArt: box(q(".hero-art")), heroContent: box(q(".hero-content")),
      heroCopy: box(copy), logoSlot: box(copy?.querySelector(".hero-logo-slot")), logo: box(copy?.querySelector(".hero-logo")),
      title: copy?.querySelector(".hero-title") ? { box: box(copy.querySelector(".hero-title")), style: st(copy.querySelector(".hero-title"), ["fontSize", "lineHeight", "fontWeight"]) } : null,
      metaRows: qa(".hero-copy.active .hero-meta-row").map((el) => ({ box: box(el), text: el.textContent.replace(/\\s+/g, " ").trim(), style: st(el, ["fontSize", "lineHeight", "gap"]) })),
      description: (() => { const el = copy?.querySelector(".hero-description"); return el ? { box: box(el), style: st(el, ["fontSize", "lineHeight", "webkitLineClamp", "color"]) } : null; })(),
      viewDetails: (() => { const el = copy?.querySelector(".view-details"); return el ? { box: box(el), style: st(el, ["fontSize", "fontWeight", "borderTopLeftRadius", "paddingLeft", "backgroundColor", "color"]) } : null; })(),
      fullscreen: box(q(".hero-fullscreen")), dots: box(q(".hero-dots")), dotList: qa(".hero-dot").map(box), heroSlides: qa(".hero-dot").length,
      skeletonHero: box(q(".skeleton-hero-frame")), heroReserved: box(q(".hero-reserved")), skeletonRows: qa(".skeleton-row, .home-skeleton-row, [class*=skeleton-row]").length,
      rows: qa(".home-row").length,
      rowGaps: (() => { const rows = qa(".home-row").slice(0, 4).map((el) => el.getBoundingClientRect()); return rows.slice(1).map((r, i) => Math.round(r.top - rows[i].bottom)); })(),
      // Rows whose virtual-window top (homeRowLayoutBase) differs from where CSS puts them.
      rowTopMismatches: (() => { const list = q(".home-rows"); if (!list) return null; const origin = list.getBoundingClientRect().top;
        return qa(".home-row").filter((el) => Math.abs(el.getBoundingClientRect().top - origin - Number(el.dataset.layoutTop)) > 1).length; })(),
      shelfGap: (() => { const s = qa(".home-row .shelf").slice(0, 2).map((el) => el.getBoundingClientRect()); return s.length === 2 ? Math.round(s[1].top - s[0].bottom) : null; })(),
      firstRowScrollWidth: q(".home-row .shelf .shelf-scroll")?.scrollWidth ?? null,
      shelves: qa(".shelf").map((el) => ({ box: box(el), title: el.querySelector(".shelf-title")?.textContent, titleTag: el.querySelector(".shelf-title")?.tagName,
        viewAll: el.querySelector(".view-all:not(.placeholder)") ? box(el.querySelector(".view-all")) : null,
        cards: el.querySelectorAll(".poster-card, .home-poster-card, [data-poster-card]").length })).slice(0, 4),
      shelfTitles: qa(".shelf-title").map((e) => e.textContent),
      firstCard: (() => { const s = q(".shelf"); const c = s?.querySelector("[data-poster-card], .poster-card, .home-poster-card, .card"); return c ? box(c) : null; })(),
      empty: q(".empty-pad") ? { text: q(".empty-pad").innerText.slice(0, 200), box: box(q(".empty-pad").firstElementChild) } : null,
      calls: (window.__calls ?? []).filter((c) => c.startsWith("catalog_fetch") || c.startsWith("collection_source_page")),
      docHeight: document.documentElement.scrollHeight,
      heroNames: [...new Set(qa(".hero-copy img.hero-logo, .hero-copy .hero-title").map((e) => e.getAttribute("alt") ?? e.textContent))],
      collection: (() => { const sec = q(".collection-shelf") ?? q(".collection-section"); if (!sec) return null; const t = sec.querySelector(".shelf-title, .collection-title");
        const cards = qa(".folder-card");
        return { box: box(sec), head: box(sec.querySelector(".shelf-head")), title: { box: box(t), style: st(t, ["fontSize", "lineHeight", "fontWeight"]) },
          gap: cards.length > 1 ? Math.round(cards[1].getBoundingClientRect().left - cards[0].getBoundingClientRect().right) : null,
          firstCardX: cards[0] ? Math.round(cards[0].getBoundingClientRect().left) : null,
          cards: cards.map((c) => ({ box: box(c), cover: box(c.querySelector(".folder-cover")), coverStyle: st(c.querySelector(".folder-cover"), ["borderTopLeftRadius", "borderTopWidth", "backgroundImage", "backgroundColor"]), label: st(c.querySelector(".folder-title"), ["fontSize", "lineHeight", "fontWeight"]),
            labelGap: c.querySelector(".folder-title") ? Math.round(c.querySelector(".folder-title").getBoundingClientRect().top - c.querySelector(".folder-cover").getBoundingClientRect().bottom) : null })) }; })(),
      folders: window.__folders ?? [],
      folder: q(".folder") ? { title: q(".folder h1")?.textContent, header: box(q(".folder .header")), tabs: qa(".folder .tab").map((e) => e.textContent.trim()),
        cells: qa(".folder .grid .cell").length, cellNames: qa(".folder .grid .cell").map((e) => e.textContent.replace(/\\s+/g, " ").trim()), cellWidth: q(".folder .grid .cell .card") ? box(q(".folder .grid .cell .card")).w : null,
        rows: qa(".folder .rows .shelf-title").map((e) => e.textContent), rowViewAll: qa(".folder .rows .shelf").map((e) => !!e.querySelector(".view-all:not(.placeholder)")),
        error: q(".folder .error")?.textContent ?? null } : null,
      seeAll: window.__seeAll ?? null,
      seeAllSources: window.__seeAllSources ?? [],
      heroArrival: window.__heroArrival ?? null,
      homePaddingTop: q(".home") ? getComputedStyle(q(".home")).paddingTop : null,
      scrollY: window.scrollY,
      trailer: window.__trailer ?? null,
      backdropTransform: q(".hero-backdrop") ? getComputedStyle(q(".hero-backdrop")).transform : null,
      scrollFade: q(".hero-scroll-fade") ? Number(getComputedStyle(q(".hero-scroll-fade")).opacity) : null,
      heroArtChildren: q(".hero-art") ? [...q(".hero-art").children].map((e) => e.className + ":" + getComputedStyle(e).opacity) : null,
    };
  })()`;

  const results = {};
  let reconnectState = null;
  const only = process.env.SCENARIOS?.split(",");
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && !only.includes(name)) continue;
    const page = join(work, `${name}.html`);
    writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#0d0d0d}</style>
${scenario.zoom ? visualStyle(desktop, scenario.sidebar === "expanded" ? 192 : 68) : ""}</head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};
window.__fakeItems=${fakeItems.toString().replace(/POSTER|BANNER|LOGO/g, (m) => JSON.stringify({ POSTER, BANNER, LOGO }[m]))};</script>
<script src="dist/h.js"></script></body></html>`);
    const port = 9300 + Math.floor(Math.random() * 500);
    child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-sync", "--no-default-browser-check", `--user-data-dir=${join(work, "profile-" + name)}`,
      "--allow-file-access-from-files", `--window-size=${scenario.width},${scenario.height}`, `--remote-debugging-port=${port}`,
      "--force-device-scale-factor=1", scenario.zoom ? "about:blank" : pathToFileURL(page).href], { stdio: "ignore" });
    let target;
    for (let i = 0; i < 100 && !target; i++) {
      await sleep(100);
      try {
        const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
        target = list.find((entry) => entry.type === "page" && (scenario.zoom ? entry.url === "about:blank" : entry.url.startsWith("file:")));
      } catch {}
    }
    if (!target) throw new Error("browser did not start");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((done) => ws.addEventListener("open", done, { once: true }));
    let nextId = 0;
    const pending = new Map();
    const logs = [];
    ws.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.method === "Runtime.exceptionThrown") logs.push(message.params.exceptionDetails.exception?.description?.slice(0, 300));
      if (message.id && pending.has(message.id)) { pending.get(message.id)(message); pending.delete(message.id); }
    });
    const send = (method, params = {}) => new Promise((done) => { const id = ++nextId; pending.set(id, done); ws.send(JSON.stringify({ id, method, params })); });
    await send("Runtime.enable");
    await setupHeroWindow(ws, send, scenario);
    const fetchCounts = new Map();
    if (scenario.flicker) {
      // Solid banners (colour from the URL) after 300 ms, wide logos after 40 ms or 1.5 s.
      ws.addEventListener("message", ({ data }) => {
        const { method, params } = JSON.parse(data);
        if (method !== "Fetch.requestPaused") return;
        const url = decodeURIComponent(new URL(params.request.url).pathname);
        const logo = url.includes("/logo");
        if (url.includes("img.local")) fetchCounts.set(url, (fetchCounts.get(url) ?? 0) + 1);
        const hash = [...url].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
        const color = logo ? [240, 240, 240] : [40 + (hash % 180), 40 + ((hash >> 8) % 180), 40 + ((hash >> 16) % 180)];
        setTimeout(() => void send("Fetch.fulfillRequest", {
          requestId: params.requestId, responseCode: 200, body: solidPng(logo ? 400 : 64, logo ? 150 : 36, color),
          // The `nuvio-img` protocol answers with these headers (`image_protocol.rs`).
          responseHeaders: [{ name: "Content-Type", value: "image/png" }, { name: "Cache-Control", value: "no-store" },
            { name: "Access-Control-Allow-Origin", value: "*" }],
        }), logo ? (url.includes("-slow-") ? 1500 : 40) : 300);
      });
      await send("Fetch.enable", { patterns: [{ urlPattern: "*://nuvio-img.localhost/*" }] });
    }
    if (scenario.zoom) await send("Page.navigate", { url: pathToFileURL(page).href });
    else await send("Page.reload");
    await sleep(scenario.measureAt ?? 2500);
    if (scenario.scrollTo) { await send("Runtime.evaluate", { expression: `window.scrollTo(0, ${scenario.scrollTo})` }); await sleep(400); }
    if (scenario.reconnectAfterMs) {
      await sleep(scenario.reconnectAfterMs);
      await send("Runtime.evaluate", { expression: "window.__netSet('NoInternet')" });
      await sleep(150);
      await send("Runtime.evaluate", { expression: "window.__netSet('Online')" });
      await sleep(scenario.settleMs);
      const state = await send("Runtime.evaluate", { expression: "JSON.stringify({ cancelled: window.__cancelled ?? 0, firstPageFetches: (window.__calls ?? []).filter((c) => c.startsWith('catalog_fetch:') && c.endsWith(':0')).length })", returnByValue: true });
      reconnectState = JSON.parse(state.result.result.value);
    }
    if (scenario.reload) { await send("Runtime.evaluate", { expression: "window.scrollTo(0, 700); window.__bump()" }); await sleep(30); }
    const flicker = scenario.flicker ? await sampleHeroFlicker(send) : null;
    const dragSelect = scenario.dragSelect ? await dragOverText(send) : null;
    const dragScroll = scenario.dragScroll
      ? await measureDragScroll(send, sleep, { pointSelector: ".shelf", rowSelector: ".shelf-scroll", clickSelector: ".shelf-scroll button.card", stretchSelector: ".hero" })
      : null;
    const heroSwipe = scenario.heroSwipe ? await measureHeroSwipe(send, sleep) : null;
    if (scenario.click) { await send("Runtime.evaluate", { expression: `document.querySelectorAll(${JSON.stringify(scenario.click)}).forEach((el) => el.click())` }); await sleep(300); }
const reply = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
results[name] = reply.result.exceptionDetails ? { error: reply.result.exceptionDetails } : reply.result.result.value;
results[name].exceptions = logs;
if (dragSelect) results[name].dragSelect = dragSelect;
if (dragScroll) results[name].dragScroll = dragScroll;
if (heroSwipe) results[name].heroSwipe = heroSwipe;
if (flicker) results[name].flicker = { ...flicker, imageRequests: [...fetchCounts.values()].reduce((a, b) => a + b, 0),
  distinctImages: fetchCounts.size, maxRequestsPerImage: Math.max(0, ...fetchCounts.values()) };
if (scenario.zoom) {
  const visual = results[name].visual = await measureHeroWindow(send);
  if (name === "hero-visual") {
    const rail = 'document.querySelector(".sidebar")';
    await send("Runtime.evaluate", { expression: rail + '.dispatchEvent(new MouseEvent("mouseenter"))' });
    await sleep(350);
    const hover = await send("Runtime.evaluate", { expression: "getComputedStyle(" + rail + ").backgroundColor" });
    visual.hoverRail = hover.result.result.value;
    await send("Runtime.evaluate", { expression: rail + '.dispatchEvent(new MouseEvent("mouseleave"))' });
    await sleep(350);
  }
}
if (reconnectState) { results[name].reconnect = reconnectState; reconnectState = null; }
if (scenario.heroStretch) {
  await send("Runtime.evaluate", {
    expression: `for (let i = 0; i < 4; i += 1) window.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, deltaMode: 0, bubbles: true, cancelable: true }))`,
  });
  await sleep(30);
  const during = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
  await sleep(900);
  const after = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
  const pick = (snapshot) => {
    const value = snapshot.result.result.value;
    return {
      transform: value.backdropTransform,
      scrollY: value.scrollY,
      heroH: value.hero?.h,
      heroArtH: value.heroArt?.h,
    };
  };
  results[name].heroStretch = { during: pick(during), after: pick(after) };
}
if (scenario.heroStretchImpact) {
  const pick = (snapshot) => {
    const value = snapshot.result.result.value;
    return {
      transform: value.backdropTransform,
      scrollY: value.scrollY,
      heroH: value.hero?.h,
      heroArtH: value.heroArt?.h,
    };
  };
  const scrollY = async () => {
    const probe = await send("Runtime.evaluate", { expression: "window.scrollY", returnByValue: true });
    return probe.result.result.value;
  };
  const x = Math.floor(scenario.width / 2);
  const y = Math.floor(scenario.height / 2);
  for (let i = 0; i < 12 && (await scrollY()) > 0; i += 1) {
    await send("Input.dispatchMouseEvent", {
      type: "mouseWheel",
      x,
      y,
      deltaX: 0,
      deltaY: -120,
      pointerType: "mouse",
    });
    await sleep(50);
  }
  await sleep(30);
  const during = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
  await sleep(1500);
  const after = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
  results[name].heroStretchImpact = { during: pick(during), after: pick(after), triggeredAtScrollY: 400 };
}
if (scenario.heroStretchFlicks) {
  const x = Math.floor(scenario.width / 2);
  const y = Math.floor(scenario.height / 2);
  const flicks = {};
  for (const notches of [1, 3, 5]) {
    await send("Runtime.evaluate", { expression: "window.scrollTo(0, 400)" });
    await sleep(350);
    await send("Runtime.evaluate", {
      expression: `(() => {
        const f = { peakH: 640, peakScale: 1, peakAt: 0, minScrollY: window.scrollY, lastScrollY: window.scrollY,
          settledH: 0, settledScale: 1, frames: 0, start: performance.now() };
        window.__flick = f;
        const sample = () => {
          if (window.__flick !== f) return;
          const hero = document.querySelector(".hero");
          const backdrop = document.querySelector(".hero-backdrop");
          const h = hero ? hero.getBoundingClientRect().height : 0;
          const transform = backdrop ? getComputedStyle(backdrop).transform : "";
          const match = transform.match(/matrix\\(([^)]+)\\)/);
          const scale = match ? Number.parseFloat(match[1].split(",")[0]) : 1;
          if (h > f.peakH) { f.peakH = h; f.peakAt = Math.round(performance.now() - f.start); }
          if (scale > f.peakScale) f.peakScale = scale;
          f.minScrollY = Math.min(f.minScrollY, window.scrollY);
          f.lastScrollY = window.scrollY;
          f.lastH = h;
          f.lastScale = scale;
          f.frames += 1;
          f._raf = requestAnimationFrame(sample);
        };
        f._raf = requestAnimationFrame(sample);
      })()`,
    });
    for (let i = 0; i < notches; i += 1) {
      await send("Input.dispatchMouseEvent", {
        type: "mouseWheel",
        x,
        y,
        deltaX: 0,
        deltaY: -100,
        pointerType: "mouse",
      });
      await sleep(30);
    }
    await sleep(1300);
    const reply = await send("Runtime.evaluate", {
      expression: `(() => {
        const f = window.__flick;
        cancelAnimationFrame(f._raf);
        window.__flick = null;
        return { peakH: Number(f.peakH.toFixed(2)), peakScale: Number(f.peakScale.toFixed(5)),
          peakAt: f.peakAt, settledH: Math.round(f.lastH), settledScale: Number(f.lastScale.toFixed(4)),
          minScrollY: f.minScrollY, lastScrollY: f.lastScrollY, frames: f.frames };
      })()`,
      returnByValue: true,
    });
    flicks[notches] = reply.result.result.value;
  }
  results[name].heroStretchFlicks = flicks;
}
if (scenario.dialogWheel) {
  await send("Runtime.evaluate", { expression: insertDialogExpression(), returnByValue: true });
  await sleep(200);
  results[name].dialogWheel = await wheelOverDialog(send, sleep, { heroSelector: ".hero", ...scenario.dialogWheel });
}
if (scenario.heroFadeSamples) {
  const samples = [];
  for (const scrollY of scenario.heroFadeSamples) {
    await send("Runtime.evaluate", { expression: `window.scrollTo(0, ${scrollY})` });
    await sleep(350);
    const geometry = await send("Runtime.evaluate", {
      expression: `(() => {
        const r = (el) => el ? el.getBoundingClientRect() : null;
        const cw = document.querySelector(".home > .shelf");
        const cards = cw ? [...cw.querySelectorAll(".card")] : [];
        const title = r(cw?.querySelector(".shelf-title"));
        const header = r(document.querySelector(".home-rows .shelf .shelf-title"));
        const c0 = r(cards[0]), c1 = r(cards[1]);
        const points = [];
        const add = (name, x, y) => { if (y > 0 && y < innerHeight - 1) points.push({ name, x: Math.round(x), y: Math.round(y) }); };
        if (title) add("cw-title-line", 900, title.top + title.height / 2);
        if (c0 && c1) add("cw-card-gap", (c0.right + c1.left) / 2, (c0.top + c0.bottom) / 2);
        // With the full 40 dp Continue Watching header the first catalog is below
        // the viewport at scroll 0. Sample its centre once it scrolls into view.
        const headerY = header ? header.top + header.height / 2 : 0;
        if (header) add("catalog-header-line", 900, headerY);
        if (header) add("catalog-header-left", 8, headerY);
        return { scrollY: Math.round(scrollY), points };
      })()`,
      returnByValue: true,
    });
    const g = geometry.result.result.value;
    const shot = await send("Page.captureScreenshot", { format: "png" });
    if (shots) writeFileSync(join(shots, `hero-fade-${scrollY}.png`), Buffer.from(shot.result.data, "base64"));
    const sampled = await send("Runtime.evaluate", {
      expression: `(async () => {
        const image = new Image();
        image.src = "data:image/png;base64,${shot.result.data}";
        await image.decode();
        const canvas = document.createElement("canvas");
        canvas.width = image.width; canvas.height = image.height;
        const context = canvas.getContext("2d");
        context.drawImage(image, 0, 0);
        const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
        // Every pixel of a 9-px-high row band and its largest step between neighbours: a hard
        // edge of escaped art shows as a jump.
        return ${JSON.stringify(g.points)}.map((p) => {
          const at = (x, y) => { const o = (y * canvas.width + x) * 4; return [data[o], data[o + 1], data[o + 2]]; };
          const pixel = at(p.x, p.y);
          let maxStep = 0;
          for (let x = 1; x < canvas.width; x++) {
            const a = at(x - 1, p.y), b = at(x, p.y);
            maxStep = Math.max(maxStep, Math.abs(a[2] - b[2]));
          }
          const rowBand = [];
          for (let x = 0; x < canvas.width; x += 4) rowBand.push(at(x, p.y)[2]);
          return { ...p, pixel, maxBlueStep: maxStep, maxBlueInRow: Math.max(...rowBand) };
        });
      })()`,
      awaitPromise: true,
      returnByValue: true,
    });
    samples.push({ scrollY: g.scrollY, points: sampled.result.result.value });
  }
  results[name].heroFadeSamples = samples;
}
if (scenario.heroUnderRows) {
  const samples = [];
  for (const scrollY of scenario.heroUnderRows) {
    await send("Runtime.evaluate", { expression: `window.scrollTo(0, ${scrollY})` });
    await sleep(350);
    const geometry = await send("Runtime.evaluate", {
      expression: `(() => {
        const q = (s) => document.querySelector(s);
        const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { top: Math.round(r.top), bottom: Math.round(r.bottom), left: Math.round(r.left), right: Math.round(r.right), height: Math.round(r.height) }; };
        const hero = box(q(".hero"));
        const art = box(q(".hero-art"));
        const content = box(q(".hero-content"));
        const heroEl = q(".hero");
        const artEl = q(".hero-art");
        const contentEl = q(".hero-content");
        const bottomFade = box(q(".hero-bottom-fade"));
        const cw = box(q(".home > .shelf"));
        const rows = [...document.querySelectorAll(".home-rows .shelf")].map(box);
        const catalog = rows[0] ?? null;
        const nextCatalog = rows[1] ?? null;
        const x = Math.round(window.innerWidth / 2);
        const points = [];
        const add = (name, y) => { if (Number.isFinite(y) && y > 0 && y < window.innerHeight - 1) points.push({ name, x, y: Math.round(y) }); };
        if (hero && cw) add("below-hero", (hero.bottom + cw.top) / 2);
        if (cw && catalog) add("cw-to-catalog", (cw.bottom + catalog.top) / 2);
        if (catalog && nextCatalog) add("catalog-gap", (catalog.bottom + nextCatalog.top) / 2);
        for (let index = 0; index < rows.length - 1; index += 1) {
          add("row-gap-" + index + "-" + (index + 1), (rows[index].bottom + rows[index + 1].top) / 2);
        }
        return { scrollY: window.scrollY, hero, art, content, cw, catalog, rows, points, width: window.innerWidth, height: window.innerHeight,
          heroOverflow: heroEl ? getComputedStyle(heroEl).overflow : null,
          artOverflow: artEl ? getComputedStyle(artEl).overflow : null,
          contentOverflow: contentEl ? getComputedStyle(contentEl).overflow : null,
          artBottomOffset: bottomFade ? Math.round(art.bottom - bottomFade.bottom) : null };
      })()`,
      returnByValue: true,
    });
    const g = geometry.result.result.value;
    const shot = await send("Page.captureScreenshot", { format: "png" });
    if (shots) writeFileSync(join(shots, `hero-under-rows-${scrollY}.png`), Buffer.from(shot.result.data, "base64"));
    const sampled = await send("Runtime.evaluate", {
      expression: `(async () => {
        const image = new Image();
        image.src = "data:image/png;base64,${shot.result.data}";
        await image.decode();
        const canvas = document.createElement("canvas");
        canvas.width = image.width; canvas.height = image.height;
        const context = canvas.getContext("2d");
        context.drawImage(image, 0, 0);
        const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
        const at = (x, y) => {
          const x0 = Math.max(0, Math.min(canvas.width - 1, Math.round(x)));
          const y0 = Math.max(0, Math.min(canvas.height - 1, Math.round(y)));
          const offset = (y0 * canvas.width + x0) * 4;
          return { r: data[offset], g: data[offset + 1], b: data[offset + 2] };
        };
        return ${JSON.stringify(g.points)}.map((p) => {
          const visible = p.x > 0 && p.x < canvas.width && p.y > 0 && p.y < canvas.height;
          return { ...p, pixel: visible ? at(p.x, p.y) : null, visible };
        });
      })()`,
      awaitPromise: true,
      returnByValue: true,
    });
    samples.push({
      scrollY: g.scrollY,
      hero: g.hero,
      heroArt: g.art,
      cw: g.cw,
      catalog: g.catalog,
      points: sampled.result.result.value,
      heroOverflow: g.heroOverflow,
      artOverflow: g.artOverflow,
      contentOverflow: g.contentOverflow,
      artBottomOffset: g.artBottomOffset,
    });
  }
  results[name].heroUnderRows = samples;
}
    if (shots) {
      const shot = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(shot.result.data, "base64"));
    }
    await Promise.race([send("Browser.close"), sleep(500)]);
    ws.close();
    if (child.exitCode === null) await sleep(250);
    if (child.exitCode === null) child.kill();
    child = undefined;
    await sleep(300);
  }
  console.log(JSON.stringify(results, null, 1));
  const failures = [];
  for (const [name, check] of Object.entries(EXPECT)) {
    if (!results[name]) continue;
    for (const [label, ok] of check(results[name])) if (!ok) failures.push(`${name}: ${label}`);
  }
  if (failures.length > 0) {
    console.error("FAILED checks:\n" + failures.join("\n"));
    process.exitCode = 1;
  } else {
    console.error(`all checks passed (${Object.keys(EXPECT).filter((name) => results[name]).length} scenarios)`);
  }
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 12, retryDelay: 250 });
}
