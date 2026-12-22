// Details page review (2026-12-18): mounts the real `DetailsView` in headless Edge with the real
// app.css, a mocked Tauri `invoke` and fake metadata (no account, no app data, no network), then
// measures the hero, the sections, the series content and the loading/error states for
// comparison with the upstream Compose code (`MetaDetailsScreen.kt`, `DesktopDetailHero.kt`,
// `DetailActionButtons.kt`, `DetailSeriesContent.kt`, `DetailAdditionalInfoSection.kt`).
//
// Usage (Windows, from the repo root):
//   node tools/review-details-chromium.mjs [path-to-msedge] [screenshot-dir]
import { dragScrollChecks, measureDragScroll } from "./review-drag-scroll.mjs";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { dialogWheelChecks, heroWheelChecks, insertDialogExpression, wheelOverDialog, wheelOverHero } from "./review-hero-dialog-wheel.mjs";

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
const work = mkdtempSync(join(desktop, ".review-details-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const svg = (w, h, fill) =>
  "data:image/svg+xml;base64," +
  Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="${fill}"/></svg>`).toString("base64");
const BANNER = svg(1280, 720, "#3a5a7a");
const LOGO = svg(800, 300, "#e0c060");
const POSTER = svg(300, 450, "#556677");
const THUMB = svg(640, 360, "#665544");

const preview = (id, type) => ({
  id, type, name: `Related ${id}`, poster: POSTER, banner: BANNER, logo: null, posterShape: "poster",
  description: "Invented.", releaseInfo: "2020", rawReleaseDate: null, imdbRating: "7.0", genres: ["Drama"],
  landscapePoster: null, runtime: null, status: null, ageRating: null, language: null,
});
const trailer = (n) => ({ id: `tr${n}`, key: `key${n}`, name: `Trailer ${n}`, site: "YouTube", size: 1080, type: "Trailer",
  official: true, publishedAt: "2021-01-01", seasonNumber: null, displayName: null, iso6391: "en", url: null, thumbnail: THUMB, fromTmdb: true });
const LONG = "An invented synopsis that is long enough to wrap over several lines in the hero block of the details page. ".repeat(5);

function baseMeta(id, type) {
  return {
    id, type, name: type === "movie" ? "Invented Movie" : "Invented Show", imdbId: "tt0000001", poster: POSTER, background: BANNER, logo: LOGO,
    description: LONG, releaseInfo: "2021-05-04", status: "Released", imdbRating: "7.4", ageRating: "PG-13", runtime: "112",
    genres: ["Drama", "Thriller", "Mystery", "Crime", "Action"], director: [], writer: [], country: "US", language: "en",
    awards: null, website: null,
    cast: Array.from({ length: 8 }, (_, i) => ({ name: `Person ${i} Name`, role: i % 2 ? "Director" : "Character", photo: i % 3 ? POSTER : null, tmdbId: 100 + i })),
    productionCompanies: [{ name: "Studio One", logo: null, tmdbId: 1 }], networks: [], lastAirDate: null, hasScheduledVideos: false,
    defaultVideoId: null, moreLikeThis: Array.from({ length: 6 }, (_, i) => preview(`m${i}`, type)), moreLikeThisSource: "TMDB",
    collectionName: type === "movie" ? "Invented Collection" : null, collectionItems: type === "movie" ? [preview("c1", "movie"), preview("c2", "movie")] : [],
    trailers: [trailer(1), trailer(2)], links: [], seasonPosters: [], videos: [],
  };
}
const ep = (season, episode, released, available = true) => ({
  id: `tt0000002:${season}:${episode}`, title: `Episode ${episode}`, released, available, thumbnail: THUMB, seasonPoster: null,
  season, episode, overview: "An invented episode overview.", runtime: 45, rating: 7.5,
});
function seriesMeta(type = "series") {
  const meta = baseMeta("tt0000002", type);
  meta.videos = [
    ...Array.from({ length: 6 }, (_, i) => ep(1, i + 1, "2019-01-0" + (i + 1))),
    ...Array.from({ length: 8 }, (_, i) => ep(2, i + 1, "2020-01-0" + (i + 1))),
    ...Array.from({ length: 4 }, (_, i) => ep(3, i + 1, "2099-01-0" + (i + 1), false)),
  ];
  meta.status = "Returning Series";
  return meta;
}
const movieWithVideos = () => {
  const meta = baseMeta("tt0000003", "movie");
  meta.videos = [{ id: "tt0000003", title: "Invented Movie", released: "2021-05-04", available: true, thumbnail: null, seasonPoster: null,
    season: null, episode: null, overview: null, runtime: null, rating: null }];
  return meta;
};
const screenSettings = (extra = {}) => ({
  items: ["ACTIONS", "OVERVIEW", "EPISODES", "PRODUCTION", "CAST", "COMMENTS", "TRAILERS", "DETAILS", "COLLECTION", "MORE_LIKE_THIS"]
    .map((key, order) => ({ key, enabled: true, order, tabGroup: null })),
  backgroundMode: "DominantColor", cinematicBackground: false, heroTrailerPlayback: false, tabLayout: false,
  episodeCardStyle: "Horizontal", blurUnwatchedEpisodes: false, posterTransitionEnabled: false, showOverallRatings: true,
  episodeRatingsVisibility: "SHOW_ALL", ...extra,
});
const seriesAction = { label: "Resume S2 E5", videoId: "tt0000002:2:5", seasonNumber: 2, episodeNumber: 5, episodeTitle: "Episode 5", episodeThumbnail: null, resumePositionMs: 600000 };

const base = { width: 1600, height: 900, meta: baseMeta("tt0000001", "movie"), item: preview("tt0000001", "movie"), metaDelay: 50,
  metaError: null, settings: screenSettings(), action: { series: null, movieResume: false }, shuffle: { available: true, shows: {} }, measureAt: 2500 };
const series = { ...base, meta: seriesMeta(), item: preview("tt0000002", "series"), action: { series: seriesAction, movieResume: false } };
const scenarios = {
  "hero-visual": { ...base, ...heroWindow, meta: { ...base.meta, background: heroUrl } },
  "movie-1600x900": { ...base },
  "movie-1280x800": { ...base, width: 1280, height: 800 },
  // SC-01: the title fallback (no logo) takes `displayMd` 48 / 52 sp x fontScale 1.08 at zoom 1.
  "movie-title-fallback": { ...base, meta: { ...baseMeta("tt0000001", "movie"), logo: null }, textScale: { ".hero-title": [48, 52] } },
  "movie-normal-bg": { ...base, settings: screenSettings({ backgroundMode: "Normal" }), expand: true },
  "series-normal-bg": { ...series, settings: screenSettings({ backgroundMode: "Normal" }), shuffle: { available: true, shows: { tt0000002: { enabled: true, includeWatched: false } } } },
  "movie-scrolled-end": { ...base, scrollEnd: true },
  "movie-description-expand": { ...base, click: ".description" },
  "series-1600x900": { ...series },
  "series-upcoming": { ...series, action: { series: { ...seriesAction, label: "Play S3 E1", videoId: "tt0000002:3:1", seasonNumber: 3, episodeNumber: 1 }, movieResume: false } },
  "series-season-click": { ...series, click: ".season-chip" },
  "series-list": { ...series, settings: screenSettings({ episodeCardStyle: "List" }) },
  "series-shuffle-on": { ...series, shuffle: { available: true, shows: { tt0000002: { enabled: true, includeWatched: false } } } },
  "anime-episode-click": { ...series, meta: seriesMeta("anime"), item: preview("tt0000002", "anime"), click: "button.episode" },
  "series-play-click": { ...series, click: ".play" },
  "anime-play-click": { ...series, meta: seriesMeta("anime"), item: preview("tt0000002", "anime"), click: ".play" },
  "movie-play-click": { ...base, meta: movieWithVideos(), item: preview("tt0000003", "movie"), click: ".play" },
  "movie-with-videos": { ...base, meta: movieWithVideos(), item: preview("tt0000003", "movie"), action: { series: null, movieResume: true } },
  "loading": { ...base, metaDelay: 8000, measureAt: 1200 },
  "error": { ...base, metaError: "NO_ADDON_META" },
  "error-all-failed": { ...base, metaError: "ALL_ADDONS_FAILED" },
  // RHS-01: a scrollable dialog over Details at scroll 0, portaled to <body> or drawn inside the page.
  "dialog-over-details": { ...base, dialogWheel: { notches: 4 } },
  "dialog-inside-details": { ...base, dialogWheel: { notches: 4 }, dialogInside: "article.details" },
  // Control for RHS-01: with no dialog, the Details hero still stretches.
  "details-hero-stretch": { ...base, heroWheel: { notches: 4 } },
  // TST-12: a mouse drag that starts outside the draggable rows (section title, synopsis) and
  // crosses the episode cards and the cast row selects nothing and starts no native drag; a text
  // field keeps its selection.
  "drag-select": { ...series, dragSelect: true },
  // TST-10/11: mouse and touch drags scroll the Details page with a decaying fling; the cast row,
  // clicks, the wheel and the hero stretch keep working.
  "drag-scroll": { ...series, dragScroll: true },
  "tabs": { ...series, settings: screenSettings({ tabLayout: true, items: screenSettings().items.map((it) => ({ ...it, tabGroup: ["EPISODES", "CAST", "TRAILERS"].includes(it.key) ? 1 : null })) }), focus: { videoId: "tt0000002:2:3", seasonNumber: 2, episodeNumber: 3 } },
};

// TST-12: mouse drags through CDP (real hit testing, native selection and drag-and-drop).
async function dragSelectDetails(send) {
  const evaluate = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result?.value;
  await evaluate(`(() => { window.__dragStarts = 0; window.addEventListener("dragstart", (e) => { if (!e.defaultPrevented) window.__dragStarts++; });
    const input = document.createElement("input"); input.id = "tst12-input"; input.value = "Invented text field value";
    input.style.cssText = "position:fixed;left:40px;top:40px;width:400px;height:40px;z-index:99999;font-size:18px"; (document.querySelector("article.details") ?? document.body).append(input); return true; })()`);
  const press = (x, y) => send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 });
  const move = (x, y) => send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "left", buttons: 1 });
  const release = (x, y) => send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1 });
  const drag = async (from, to, steps = 16) => {
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x, y: from.y });
    await press(from.x, from.y);
    for (let i = 1; i <= steps; i++) { await move(from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps); await sleep(16); }
    await release(to.x, to.y);
    await sleep(400);
  };
  const out = {};
  // Episodes and cast: from the gap between the episode row and the cast row (outside every
  // draggable row), up across the episode cards, and again down across the cast avatars.
  const gap = await evaluate(`(() => { getSelection().removeAllRanges(); const ep = document.querySelector("button.episode"); const cast = document.querySelector(".cast-item");
    if (!ep || !cast) return null; ep.scrollIntoView({ block: "center" });
    const e = ep.getBoundingClientRect(), c = cast.getBoundingClientRect(); const rows = [...document.querySelectorAll(".shelf-scroll")];
    let y = Math.round((e.bottom + c.top) / 2); const x = Math.round(c.left + 6);
    for (let t = Math.round(e.bottom) + 2; t < c.top; t += 2) { const el = document.elementFromPoint(x, t); if (el && !rows.some((r) => r.contains(el))) { y = t; break; } }
    const el = document.elementFromPoint(x, y);
    return { x, y, ep: { x: e.left + e.width * 0.6, y: e.top + e.height * 0.6 }, cast: { x: c.left + 500, y: c.bottom - 4 },
      pressedOn: el ? el.tagName + "." + el.className : null, insideRow: rows.some((r) => r.contains(el)) }; })()`);
  if (!gap) return { error: "episode or cast not found" };
  out.pressedOn = gap.pressedOn;
  out.pressedInsideRow = gap.insideRow;
  await drag(gap, gap.ep, 20);
  out.episodes = await evaluate("getSelection().toString().length");
  await evaluate("getSelection().removeAllRanges()");
  await drag(gap, gap.cast, 20);
  out.cast = await evaluate("getSelection().toString().length");
  out.episodesAndCast = out.episodes + out.cast;
  await evaluate("getSelection().removeAllRanges()");
  // Inside the cast row: press on a name and drag down and sideways over the avatars.
  const cast = await evaluate(`(() => { const n = document.querySelector(".cast-item .cast-name"); const r = n.getBoundingClientRect(); return { x: r.left + 4, y: r.top + r.height / 2 }; })()`);
  await drag(cast, { x: cast.x + 30, y: cast.y + 60 }, 10);
  out.castRow = await evaluate("getSelection().toString().length");
  await evaluate("getSelection().removeAllRanges()");
  // Synopsis to the hero buttons (the hero copy is not a draggable row).
  const hero = await evaluate(`(() => { window.scrollTo(0, 0); const d = document.querySelector(".description"); if (!d) return null; const r = d.getBoundingClientRect(); return { x: r.left + 6, y: r.top + 6, x2: r.right - 10, y2: r.bottom - 6 }; })()`);
  if (hero) { await sleep(200); await drag({ x: hero.x, y: hero.y }, { x: hero.x2, y: hero.y2 }, 12); out.synopsis = await evaluate("getSelection().toString().length"); }
  await evaluate("getSelection().removeAllRanges()");
  // An episode thumbnail: dragging an image starts no native drag.
  const img = await evaluate(`(() => { const i = document.querySelector("button.episode img"); if (!i) return null; i.scrollIntoView({ block: "center" }); const r = i.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  if (img) { await sleep(200); await drag(img, { x: img.x + 3, y: img.y + 90 }, 12); }
  out.nativeDragStarts = await evaluate("window.__dragStarts");
  out.imageUserDrag = await evaluate(`getComputedStyle(document.querySelector("button.episode img") ?? document.body).webkitUserDrag`);
  // A text field keeps native selection.
  await evaluate("window.scrollTo(0, 0)");
  await sleep(150);
  await drag({ x: 50, y: 60 }, { x: 300, y: 60 }, 10);
  out.inputSelected = await evaluate(`(() => { const i = document.getElementById("tst12-input"); return i.selectionEnd - i.selectionStart; })()`);
  return out;
}

let child;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export async function invoke(command: string, args?: any): Promise<any> {
  const s = w.__scenario;
  let a = ""; try { a = JSON.stringify(args ?? {}); } catch {}
  if (command !== "meta_fetch" && command !== "details_watched_state" && command !== "details_primary_action") w.__calls = (w.__calls ?? []).concat([command + " " + a.slice(0, 160)]);
  else w.__calls = (w.__calls ?? []).concat([command]);
  switch (command) {
    ${mockSwatch}
    case "meta_fetch": await sleep(s.metaDelay); if (s.metaError) throw s.metaError; return s.meta;
    case "library_contains": return false;
    case "meta_screen_settings_get": return s.settings;
    case "tmdb_settings_get": return { enabled: true, useMoreLikeThis: true, language: "en", apiKey: "" };
    case "mdblist_settings_get": return { enabled: false, showOnHero: false, apiKey: "", ratingOrder: [], accountScope: null };
    case "mdblist_meta_ratings": return { isActive: false, ratings: [] };
    case "stream_auto_play_settings_get": return { mode: "MANUAL", reuseLastLinkEnabled: false, reuseBingeGroup: false, preferBingeGroup: false };
    case "shuffle_profile_get": return s.shuffle;
    case "trakt_auth_state": return { mode: "DISCONNECTED", commentsEnabled: false };
    case "parental_guide_fetch": return [{ label: "Violence", severity: "Moderate" }];
    case "episode_ratings_fetch": return {};
    case "playback_availability": return { canStream: true, canPlay: true };
    case "trailer_resolve_hero": return null;
    case "details_watched_state": return { posterWatched: false, episodes: s.meta.videos.map(() => ({ watched: false, progressFraction: null })) };
    case "details_primary_action": return s.action;
    case "details_reconcile_series": return null;
    case "tracking_rating_state": return { isAvailable: false };
    case "image_dominant_backdrop_color": return null;
    case "tmdb_localized_backdrop": return null;
    case "network_probe": return "Online";
    case "meta_related": await sleep(300); return { ...args.meta, moreLikeThis: args.meta.moreLikeThis.slice(0, 3), moreLikeThisSource: "TRAKT" };
    case "streams_sources": return { sources: [], emptyReason: null, embedded: null };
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
import DetailsView from ${JSON.stringify(posix(join(ui, "views/DetailsView.svelte")))};
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
w.__scenario = w.__scenarioData;
const posterStyle = { widthDp: 126, heightDp: 189, cornerRadiusDp: 12, catalogLandscapeModeEnabled: false,
  hideLabelsEnabled: false, hoverPreviewEnabled: false, hoverPreviewOpenDelayMillis: 0, hoverPreviewTrailerEnabled: false,
  hoverPreviewTrailerSoundEnabled: false, hoverPreviewTrailerStartSeconds: 0, homeHeroTrailerEnabled: false,
  alwaysShowLandscapeClearlogo: false, animatedArtworkMode: "Off", showLibraryBadge: true, homeBackgroundMode: "Off" };
mount(DetailsView, { target: document.getElementById("app")!, props: {
  item: w.__scenario.item, posterStyle, episodeFocus: w.__scenario.focus ?? null, onBack: () => { w.__back = true; },
  onOpenMeta: () => {}, onOpenPerson: () => { w.__opened = (w.__opened ?? 0) + 1; }, onOpenEntity: () => {},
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
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: Math.round(r.left), y: Math.round(r.top + window.scrollY), w: Math.round(r.width), h: Math.round(r.height) }; };
    const st = (el, props) => { if (!el) return null; const cs = getComputedStyle(el); return Object.fromEntries(props.map((p) => [p, cs[p]])); };
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const txt = (el) => el ? el.textContent.replace(/\\s+/g, " ").trim() : null;
    return {
      back: q(".back") ? { box: box(q(".back")), text: txt(q(".back")), cls: q(".back").className } : null,
      skeleton: box(q(".skeleton")), loader: !!q(".nuvio-loading, [class*=loading-indicator], [role=progressbar]"),
      error: q(".error-state") ? { text: txt(q(".error-state")), box: box(q(".error-state")), retry: st(q(".retry"), ["height", "backgroundColor", "borderTopLeftRadius"]) } : null,
      loaderBox: box(q(".state canvas")),
      hero: box(q("header.hero")), heroBody: box(q(".hero-body")), logo: box(q(".hero-logo")),
      heroTitle: st(q(".hero-title"), ["fontSize", "lineHeight"]),
      metaRow: q(".hero-meta") ? { text: txt(q(".hero-meta")), items: qa(".hero-meta > *").map((e) => e.className + ":" + txt(e)) } : null,
      genres: txt(q(".genres")), description: q(".description") ? { box: box(q(".description")), showMore: txt(q(".show-more")), showMoreChildren: q(".show-more")?.children.length ?? 0 } : null,
      actions: q(".actions") ? { box: box(q(".actions")), play: { text: txt(q(".play")), box: box(q(".play")) },
        buttons: qa(".actions > button, .actions .secondary > button").map((b) => ({ label: b.getAttribute("aria-label") ?? txt(b), w: Math.round(b.getBoundingClientRect().width), opacity: getComputedStyle(b).opacity, bg: getComputedStyle(b).backgroundColor })),
        savePath: q(".actions .secondary > button:last-child path")?.getAttribute("d")?.slice(0, 20) } : null,
      sections: qa(".detail-sections > .detail-section").map((s) => ({ h2: txt(s.querySelector("h2")), cls: s.className, box: box(s) })),
      infoRows: qa(".info-row").map((r) => txt(r.querySelector(".info-label")) + " = " + txt(r.querySelector(".info-value"))),
      tabs: qa("[role=tab]").map((t) => txt(t) + (t.getAttribute("aria-selected") === "true" ? "*" : "")),
      series: q(".series") ? {
        selectedSeason: txt(q(".season-chip.selected, .season-poster.selected .season-poster-label")),
        chipBg: q(".season-chip.selected") ? getComputedStyle(q(".season-chip.selected")).backgroundColor : null,
        sectionTitle: txt(q(".series .section-title")),
        episodeCount: qa("button.episode, button.list-card").length,
        firstEpisode: txt(q("button.episode, button.list-card")),
        rowScrollLeft: q(".episodes")?.scrollLeft ?? null,
        unavailable: qa(".series *").filter((e) => /unavailable/i.test(e.textContent ?? "") && e.children.length === 0).length,
        availabilityBadge: (() => { const b = q(".availability-badge"); if (!b) return null; const card = b.closest("button").getBoundingClientRect(); const r = b.getBoundingClientRect();
          return { text: b.textContent, dx: Math.round(card.right - r.right), dy: Math.round(r.top - card.top), h: Math.round(r.height), style: st(b, ["backgroundColor", "fontSize", "fontWeight", "paddingTop", "paddingLeft", "borderTopLeftRadius"]) }; })(),
      } : null,
      streamsPanel: !!q(".streams-panel, [class*=streams]"),
      relatedSource: txt(q(".source-label")),
      docHeight: document.documentElement.scrollHeight,
      lastSectionBottom: (() => { const s = qa(".detail-sections > .detail-section").at(-1); if (!s) return null; const r = s.getBoundingClientRect(); return Math.round(r.bottom + window.scrollY); })(),
      sectionsBox: box(q(".detail-sections")),
      calls: (window.__calls ?? []).filter((c) => /stream|episode|play|meta_fetch|parental|related/.test(c)).slice(0, 30),
      scrollY: window.scrollY,
      scrollWidth: document.documentElement.scrollWidth,
    };
  })()`;

  const results = {};
  const only = process.env.SCENARIOS?.split(",");
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && !only.includes(name)) continue;
    const page = join(work, `${name}.html`);
    writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/h.css">
<style>body{margin:0;background:#0d0d0d}</style>
${scenario.zoom ? visualStyle(desktop, 0) : ""}</head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}
window.__scenarioData=${JSON.stringify(scenario)};</script>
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
    if (scenario.zoom) await send("Page.navigate", { url: pathToFileURL(page).href });
    else await send("Page.reload");
    await sleep(scenario.measureAt);
    if (scenario.expand) { await send("Runtime.evaluate", { expression: `document.querySelector(".more")?.click()` }); await sleep(500); }
    if (scenario.scrollEnd) { await send("Runtime.evaluate", { expression: `window.scrollTo(0, document.documentElement.scrollHeight)` }); await sleep(400); }
    if (scenario.click) { await send("Runtime.evaluate", { expression: `document.querySelector(${JSON.stringify(scenario.click)})?.click()` }); await sleep(1200); }
    const reply = await send("Runtime.evaluate", { expression: measure, returnByValue: true, awaitPromise: true });
    results[name] = reply.result.exceptionDetails ? { error: reply.result.exceptionDetails } : reply.result.result.value;
    results[name].exceptions = logs;
    if (scenario.zoom) results[name].visual = await measureHeroWindow(send);
    if (scenario.dragSelect) results[name].dragSelect = await dragSelectDetails(send);
    if (scenario.dragScroll) {
      results[name].dragScroll = await measureDragScroll(send, sleep, {
        pointSelector: ".detail-sections", rowSelector: ".shelf-scroll:has(button.episode)", clickSelector: ".cast-row .cast-item", stretchSelector: "header.hero",
      });
    }
    if (scenario.textScale) {
      const expression = `(${JSON.stringify(Object.keys(scenario.textScale))}).map((s) => { const el = document.querySelector(s); if (!el) return null; const cs = getComputedStyle(el); return [parseFloat(cs.fontSize), parseFloat(cs.lineHeight)]; })`;
      const sizes = (await send("Runtime.evaluate", { expression, returnByValue: true })).result.result.value;
      results[name].textScale = Object.fromEntries(Object.entries(scenario.textScale).map(([selector, [size, line]], i) => [selector, { measured: sizes[i], upstream: [+(size * 1.08).toFixed(2), +(line * 1.08).toFixed(2)] }]));
    }
    if (scenario.heroWheel) {
      results[name].heroWheel = await wheelOverHero(send, sleep, { heroSelector: "header.hero", ...scenario.heroWheel });
    }
    if (scenario.dialogWheel) {
      await send("Runtime.evaluate", { expression: insertDialogExpression({ inside: scenario.dialogInside ?? null }), returnByValue: true });
      await sleep(200);
      results[name].dialogWheel = await wheelOverDialog(send, sleep, { heroSelector: "header.hero", ...scenario.dialogWheel });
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
  // Regression checks (only the scenarios that define them).
  const failures = [];
  for (const [name, result] of Object.entries(results)) {
    const checks = [
      ...(name === "hero-visual" ? [
        ...tintChecks(result.visual),
        ["HVP-05 Details uses the original image", result.visual.image.join() === "3840,2160"],
      ] : []),
      ...(result.dragSelect ? [
        ["TST-12 drag over the episode cards and the cast row selects nothing", result.dragSelect.episodesAndCast === 0],
        ["TST-12 drag inside the cast row selects nothing", result.dragSelect.castRow === 0],
        ["TST-12 drag over the synopsis selects nothing", result.dragSelect.synopsis === 0],
        ["TST-12 no native drag ghost from images", result.dragSelect.nativeDragStarts === 0 && result.dragSelect.imageUserDrag === "none"],
        ["TST-12 a text field still selects", result.dragSelect.inputSelected > 0],
      ] : []),
      ...(result.dragScroll ? dragScrollChecks(name, result.dragScroll) : []),
      ...(result.dialogWheel ? dialogWheelChecks(`${name} RHS-01`, result.dialogWheel) : []),
      ...(result.heroWheel ? heroWheelChecks(`${name} RHS-01`, result.heroWheel) : []),
      ...Object.entries(result.textScale ?? {}).map(([selector, { measured, upstream }]) => [
        `${name} SC-01 ${selector} ${JSON.stringify(measured)} vs upstream ${JSON.stringify(upstream)}`,
        !!measured && Math.abs(measured[0] - upstream[0]) <= 0.05 && Math.abs(measured[1] - upstream[1]) <= 0.05,
      ]),
    ];
    for (const [label, ok] of checks) if (!ok) failures.push(label);
  }
  if (failures.length > 0) {
    console.error("FAILED checks:\n" + failures.join("\n"));
    process.exitCode = 1;
  }
} finally {
  child?.kill();
  await sleep(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 12, retryDelay: 250 });
}
