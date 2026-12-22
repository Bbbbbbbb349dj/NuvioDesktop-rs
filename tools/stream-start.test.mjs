// Regression tests of the 2026-12-18 stream selection and playback start audit
// (docs/audits/2026-12-18-stream-start.md, STR-xx). They run the real functions of
// `StreamsPanel.svelte` and `lib/api.ts`, cut out of the sources and type-stripped, against a
// recording `invoke`. No network, no app data.
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";
import { fileURLToPath } from "node:url";
import { createSelectionGuard } from "../apps/desktop/ui/src/lib/streamSelection.ts";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const panelSource = fs.readFileSync(path.join(root, "apps/desktop/ui/src/views/StreamsPanel.svelte"), "utf8");
const apiSource = fs.readFileSync(path.join(root, "apps/desktop/ui/src/lib/api.ts"), "utf8");
const script = panelSource.slice(panelSource.indexOf("<script"), panelSource.indexOf("</script>"));

/** The whole `function name(...) {...}` declaration, braces balanced, strings and comments skipped. */
function cut(source, name) {
  const match = new RegExp(`(?:export\\s+)?(?:async\\s+)?function\\s+${name}\\s*\\(`).exec(source);
  assert.ok(match, `function ${name} not found`);
  let index = match.index + match[0].length;
  let depth = 1;
  while (depth > 0) {
    const ch = source[index++];
    if (ch === "(") depth++;
    else if (ch === ")") depth--;
  }
  index = source.indexOf("{", index);
  const start = match.index;
  depth = 0;
  let quote = null;
  for (; index < source.length; index++) {
    const ch = source[index];
    if (quote) {
      if (ch === "\\") index++;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === "/" && source[index + 1] === "/") index = source.indexOf("\n", index);
    else if (ch === "/" && source[index + 1] === "*") index = source.indexOf("*/", index) + 1;
    else if (ch === '"' || ch === "'" || ch === "`") quote = ch;
    else if (ch === "{") depth++;
    else if (ch === "}" && --depth === 0) break;
  }
  return source.slice(start, index + 1).replace(/^export\s+/, "");
}

const apiFunctions = [
  "streamIsPlayable",
  "streamDirectPlaybackUrl",
  "streamPlayableDirectUrl",
  "streamExternalOpenUrl",
  "streamIsUsenet",
  "streamIsDirectDebrid",
  "streamIsInstalledAddon",
  "streamNeedsTorrentEngine",
  "streamNeedsLocalDebridResolve",
  "streamIsAddonDebridCandidate",
  "isValidInfoHash",
  "streamP2pInfoHash",
  "streamP2pFileIdx",
  "streamP2pTrackers",
  "streamHeaderPairs",
];

/**
 * Evaluates `functions` of the panel (plus the api helpers) after `prelude`, with `scope` as the
 * component state; returns what `exports` names.
 */
function harness({ functions, prelude, scope, exports }) {
  const calls = [];
  const body = `
    const $state = { snapshot: (value) => structuredClone(value) };
    const t = (key, ...args) => (args.length ? key + "(" + args.join(",") + ")" : key);
    let pendingForcedPlayer = null;
    const forcedPlayerByToken = new Map();
    // TST-09: the external launch listens for the subtitle overlay steps while it runs.
    const EVENT_EXTERNAL_PLAYER_OVERLAY = "external-player-overlay";
    const listen = async () => () => {};
    // TST-18 diagnostics timings: silent here.
    const createUiTiming = () => () => {};
    const tick = async () => {};
    const requestAnimationFrame = () => 0;
    ${["destroyed = false", "preparingSources = true", "showAutoPlayOverlay = false", "overlayMessage = null"]
      .filter((declaration) => {
        const name = declaration.split(" ")[0];
        return !(name in scope) && !new RegExp(`\\b${name}\\s*=`).test(prelude);
      })
      .map((declaration) => `let ${declaration};`)
      .join("\n")}
    ${prelude}
    ${stripTypeScriptTypes(apiFunctions.map((name) => cut(apiSource, name)).join("\n"))}
    ${stripTypeScriptTypes(functions.map((name) => cut(script, name)).join("\n"))}
    return { ${exports.join(", ")} };
  `;
  const factory = new Function(...Object.keys(scope), "calls", body);
  return { ...factory(...Object.values(scope), calls), calls };
}

const HASH = "0123456789abcdef0123456789abcdef01234567";

// ---- STR-05: Reuse Last Link of a torrent when P2P cannot open it ----

function panelLoad({ cached, p2pAvailable, p2pEnabled, embedded = null }) {
  return harness({
    functions: [
      "load",
      "resetAutoPlay",
      "clearAutoPlayTimers",
      "linkCacheTarget",
      "openCachedLink",
      "requestOrOpenP2pStream",
      "dismissP2pConsent",
      "skipAutoPlayStream",
      "consumeAutoPlay",
      "sameStream",
      "orderAddonStreams",
    ],
    prelude: `
      let generation = 0;
      let autoPlaySettings = null;
      let reuseHandled = false;
      let reuseNavigated = false;
      let autoPlayHandled = false;
      let persistedBingeGroup = null;
      let isDirectAutoPlayFlow = false;
      let showAutoPlayOverlay = false;
      let overlayMessage = null;
      let autoPlayStream = null;
      let autoPlayCandidates = [];
      let autoPlayTimers = [];
      let autoSelectTriggered = false;
      let timeoutElapsed = false;
      let autoPlayQueue = Promise.resolve();
      let groups = [];
      let sourcesEmptyReason = null;
      let installedAddonNames = [];
      let installedAddonIds = new Set();
      const BUILT_IN_USENET_GROUP_ID = "builtin:usenet";
      const shownStreamText = (text) => text;
      let addonRequestIds = [];
      let pendingP2pStream = null;
      let pendingP2pAutoPlay = false;
      let pendingP2pToken = null;
      const ensurePluginsStarted = async () => {};
      const findPlayableDownload = async () => null;
      const openDownloadedItem = async () => false;
      const closePanel = () => calls.push(["closePanel"]);
      const streamAutoPlayContext = async () => ({
        settings: { reuseLastLinkEnabled: true, mode: "FIRST_STREAM", timeoutSeconds: 3, source: "ALL_SOURCES" },
        autoPlayEnabled: true,
        persistedBingeGroup: null,
      });
      const streamLinkCacheGet = async () => reusedLink;
      const streamsSources = async (...args) => {
        calls.push(["streams_sources", args]);
        return {
          sources: [{ addonId: "addon:fixture:http://127.0.0.1:9/manifest.json", addonName: "Fixture addon", addonLogo: null, preferred: false }],
          emptyReason: null,
          embedded,
        };
      };
      const enabledPluginScrapers = async () => [];
      const buildPluginProviderGroups = () => [];
      const pluginsStore = { state: { repositories: [], groupStreamsByRepository: false } };
      const queueAutoPlayUpdate = () => {};
      const startAutoPlayTimeout = () => {};
      const streamsSearch = async (...args) => {
        calls.push(["streams_search", args]);
      };
      const sortStreamsForGroupedDisplay = (streams) => streams;
      const serverFailureText = () => null;
      const isCancelledFailure = () => false;
      const publishAddonGroup = () => {};
      const prepareDebridStreams = async () => {};
      const settleAutoPlay = () => {};
      const evaluateAutoPlay = async () => ({ stream: null, readyStreams: [], hasPendingDebridCandidate: false });
      const openP2pStream = async (stream) => calls.push(["open_p2p", stream.infoHash]);
      const openInPlayer = async () => calls.push(["player_open"]);
    `,
    scope: {
      selection: createSelectionGuard(),
      APP_FEATURE_POLICY: { externalPlayerSupported: true, p2pEnabled: true, usenetEnabled: false, downloadsEnabled: true, pluginsEnabled: false },
      usenetSupported: () => false,
      manualSelection: false,
      p2pAvailable,
      p2pEnabled,
      meta: { id: "tt0000001", type: "movie" },
      episode: null,
      targetId: "tt0000001",
      requestId: "streams:movie:tt0000001",
      reusedLink: cached,
      embedded,
      playerPreferenceLoad: Promise.resolve(),
    },
    exports: [
      "load",
      "dismissP2pConsent",
      "pending: () => pendingP2pStream",
      "overlay: () => showAutoPlayOverlay",
      "groups: () => groups",
      "directFlow: () => isDirectAutoPlayFlow",
    ],
  });
}

function cachedTorrentLink() {
  return {
    url: "",
    streamName: "Fixture 1080p",
    addonName: "Fixture addon",
    addonId: "addon:fixture:http://127.0.0.1:9/manifest.json",
    cachedAtMs: 1,
    requestHeaders: {},
    responseHeaders: {},
    filename: "Fixture.mkv",
    videoHash: null,
    videoSize: null,
    infoHash: HASH,
    fileIdx: 0,
    sources: [],
    bingeGroup: null,
    streamType: null,
    contentLanguage: null,
    addonLogo: null,
    streamDescription: null,
    clearKeys: null,
  };
}

// `StreamDestination.kt:395-423, 966-970, 1052-1058`: the reused torrent asks for consent while
// `StreamsRepository.load` still runs, and the overlay hides once the reuse is handled.
test("str05_reused_torrent_with_p2p_off_still_searches_the_sources", async () => {
  const view = panelLoad({ cached: cachedTorrentLink(), p2pAvailable: true, p2pEnabled: false });
  await view.load();
  assert.ok(view.pending(), "the P2P consent dialog opens");
  assert.ok(view.calls.some(([command]) => command === "streams_sources"), "the list is searched behind it");
  assert.equal(view.overlay(), false, "the opening overlay does not hide the list");
  view.dismissP2pConsent();
  assert.equal(view.pending(), null);
});

test("str05_reused_torrent_without_the_engine_still_searches_the_sources", async () => {
  const view = panelLoad({ cached: cachedTorrentLink(), p2pAvailable: false, p2pEnabled: false });
  await view.load();
  assert.ok(view.calls.some(([command]) => command === "streams_sources"));
});

test("str05_reused_torrent_with_p2p_on_opens", async () => {
  const view = panelLoad({ cached: cachedTorrentLink(), p2pAvailable: true, p2pEnabled: true });
  await view.load();
  assert.ok(view.calls.some(([command]) => command === "open_p2p"), JSON.stringify(view.calls));
});

test("str05_no_reused_link_searches", async () => {
  const view = panelLoad({ cached: null, p2pAvailable: true, p2pEnabled: false });
  await view.load();
  assert.ok(view.calls.some(([command]) => command === "streams_sources"));
  assert.equal(view.overlay(), true, "FIRST_STREAM still shows the auto-play overlay");
});

// The decisions wait for the player preferences (P2P / Debrid / external player state).
test("str05_load_waits_for_the_player_preferences", async () => {
  let release;
  const preferences = new Promise((resolve) => (release = resolve));
  const view = harness({
    functions: ["load", "resetAutoPlay", "clearAutoPlayTimers"],
    prelude: `
      let generation = 0;
      let autoPlayTimers = [];
      let autoSelectTriggered = false, timeoutElapsed = false, autoPlayHandled = false;
      let isDirectAutoPlayFlow = false, showAutoPlayOverlay = false, overlayMessage = null;
      let autoPlayStream = null, autoPlayCandidates = [];
      const ensurePluginsStarted = async () => {};
      const findPlayableDownload = async () => null;
      const streamAutoPlayContext = async () => { calls.push(["context"]); throw new Error("stop"); };
    `,
    scope: {
      APP_FEATURE_POLICY: { pluginsEnabled: false, downloadsEnabled: true },
      manualSelection: false,
      meta: { id: "tt0000001", type: "movie" },
      episode: null,
      targetId: "tt0000001",
      playerPreferenceLoad: preferences,
    },
    exports: ["load"],
  });
  const loading = view.load().catch(() => {});
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(view.calls, [], "nothing is decided before the preferences load");
  release();
  await loading;
  assert.deepEqual(view.calls.map(([command]) => command), ["context"]);
});

// ---- STR-04: a torrent resolved by Debrid plays as the resolved stream ----

/** `play()` with the given state; every IPC call lands in `calls`. */
function panelPlay({
  externalPlayerEnabled = true,
  debridCanResolve = true,
  invoke,
  autoPlaySettings = null,
  meta = { id: "tt0000001", type: "movie", name: "Fixture", description: null, logo: null, poster: null, background: null },
}) {
  return harness({
    functions: [
      "play",
      "openInPlayer",
      "playbackImdbId",
      "canOpenExternally",
      "externalPlayerUsable",
      "externalHeadersFor",
      "externalAcceptsHeaders",
      "openExternally",
      "externalProgressSession",
      "isSelectable",
      "serverResumePosition",
      "saveLinkForReuse",
      "linkCacheTarget",
      "prepareServerStream",
      "openFromContextMenu",
    ],
    prelude: `
      let activeDebridToken = null;
      let resolvingDebrid = false;
      let preparingServerStream = false;
      const showToast = (message) => calls.push(["toast", message]);
      const closePanel = () => calls.push(["closePanel"]);
      const requestOrOpenP2pStream = (stream) => calls.push(["p2p", stream]);
      const load = () => calls.push(["reload"]);
      const call = (command, args) => { calls.push([command, args]); return Promise.resolve(invoke(command, args)); };
      const debridResolvePlayable = (stream, season, episode, forceRefresh = false) =>
        call("debrid_resolve_playable", { stream, season, episode, forceRefresh });
      const externalPlayerOpen = (request) => call("external_player_open", { request });
      const playerOpen = (request) => call("player_open", { request });
      const openExternalUrl = (url) => call("open_external_url", { url });
      const streamLinkCacheSave = (target, entry) => call("stream_link_cache_save", { target, entry });
      const serversNewerResumePosition = (url, savedAtEpochMs) => call("servers_newer_resume_position", { url, savedAtEpochMs });
      const serversPrepareStream = (stream) => call("servers_prepare_stream", { stream });
      const isCancelledFailure = () => false;
      const serverPlaybackFailureText = () => null;
      let serverMetaImdbId = null;
      const metaFetch = (kind, id) => call("meta_fetch", { kind, id });
    `,
    scope: {
      selection: createSelectionGuard(),
      APP_FEATURE_POLICY: { externalPlayerSupported: true, p2pEnabled: true, usenetEnabled: false, downloadsEnabled: true },
      usenetSupported: () => false,
      externalPlayerEnabled,
      externalPlayerApp: { id: "player", supportedHeaders: ["User-Agent", "Referer"] },
      debridCanResolve,
      p2pAvailable: true,
      resume: null,
      startFromBeginning: false,
      decoderPriority: "auto",
      rtxSuperResolution: false,
      rtxHdr: false,
      meta,
      episode: null,
      title: "Fixture",
      logo: null,
      poster: null,
      background: null,
      targetId: "tt0000001",
      autoPlaySettings,
      invoke,
    },
    exports: ["play", "canOpenExternally", "openFromContextMenu"],
  });
}

function torrentFromAddon() {
  return {
    name: "Fixture 1080p",
    title: null,
    description: "fixture torrent",
    url: null,
    infoHash: HASH,
    fileIdx: 0,
    externalUrl: null,
    sources: [],
    sourceName: null,
    addonName: "Fixture addon",
    addonId: "addon:fixture:http://127.0.0.1:9/manifest.json",
    addonLogo: null,
    behaviorHints: { bingeGroup: null, notWebReady: false, videoHash: null, videoSize: null, filename: "Fixture.mkv", proxyHeaders: null, clearKeys: null },
    clientResolve: null,
    debridCacheStatus: null,
    externalSubtitles: [],
    badges: [],
    serverTarget: null,
  };
}

/** `withResolvedDebridUrl`: the same stream with the provider link and `debridResolved`. */
function resolved(stream) {
  return {
    ...structuredClone(stream),
    url: "http://127.0.0.1:9/resolved/Fixture.Resolved.mkv",
    debridResolved: true,
    behaviorHints: { ...stream.behaviorHints, filename: "Fixture.Resolved.mkv", videoSize: 1234 },
  };
}

const resolvingInvoke = (extra = () => null) => (command, args) =>
  command === "debrid_resolve_playable"
    ? { result: { status: "success", stream: resolved(args.stream) }, toast: null }
    : extra(command, args);

// `StreamDestination.kt:809-826, 948-957`.
test("str04_debrid_resolved_torrent_opens_in_the_external_player", async () => {
  const view = panelPlay({ invoke: resolvingInvoke((command) => (command === "external_player_open" ? "opened" : null)) });
  await view.play(torrentFromAddon());
  const commands = view.calls.map(([command]) => command);
  assert.ok(commands.includes("debrid_resolve_playable"));
  assert.ok(commands.includes("external_player_open"), commands.join(", "));
  assert.ok(!commands.includes("player_open"), commands.join(", "));
});

test("str04_http_stream_opens_in_the_external_player", async () => {
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  const view = panelPlay({ invoke: (command) => (command === "external_player_open" ? "opened" : null) });
  await view.play(stream);
  const commands = view.calls.map(([command]) => command);
  assert.ok(commands.includes("external_player_open") && !commands.includes("player_open"), commands.join(", "));
});

// TST-06: the stream context menu opens the other player than the Player Preference
// (`StreamsScreen.kt:1198-1213` → `openSelectedStream(forceExternal, forceInternal)`).
test("tst06_context_menu_forces_the_external_player_when_the_preference_is_internal", async () => {
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  const view = panelPlay({ externalPlayerEnabled: false, invoke: (command) => (command === "external_player_open" ? "opened" : null) });
  await view.openFromContextMenu(stream);
  const open = view.calls.find(([command]) => command === "external_player_open");
  assert.ok(open && !view.calls.some(([command]) => command === "player_open"), view.calls.map(([c]) => c).join(", "));
  assert.equal(open[1].request.forceExternal, true);
  // The next plain pick follows the preference again.
  await view.play(stream);
  assert.ok(view.calls.some(([command]) => command === "player_open"));
});

test("tst06_context_menu_forces_the_internal_player_when_the_preference_is_external", async () => {
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  const view = panelPlay({ externalPlayerEnabled: true, invoke: (command) => (command === "external_player_open" ? "opened" : null) });
  await view.openFromContextMenu(stream);
  const commands = view.calls.map(([command]) => command);
  assert.ok(commands.includes("player_open") && !commands.includes("external_player_open"), commands.join(", "));
});

// `PlayerLaunch.stream` and the Reuse Last Link entry come from the resolved stream (`:893-945`).
test("str04_internal_player_and_reuse_get_the_resolved_stream", async () => {
  const view = panelPlay({
    externalPlayerEnabled: false,
    autoPlaySettings: { reuseLastLinkEnabled: true },
    invoke: resolvingInvoke(),
  });
  await view.play(torrentFromAddon());
  const open = view.calls.find(([command]) => command === "player_open");
  assert.ok(open, "the internal player opens");
  assert.equal(open[1].request.source, "http://127.0.0.1:9/resolved/Fixture.Resolved.mkv");
  assert.equal(open[1].request.stream.url, "http://127.0.0.1:9/resolved/Fixture.Resolved.mkv");
  const saved = view.calls.find(([command]) => command === "stream_link_cache_save");
  assert.ok(saved, "the link is kept for reuse");
  assert.equal(saved[1].entry.url, "http://127.0.0.1:9/resolved/Fixture.Resolved.mkv");
  assert.equal(saved[1].entry.filename, "Fixture.Resolved.mkv");
  assert.equal(saved[1].entry.videoSize, 1234);
});

// ---- RTW-02 (2026-12-18 review): a media-server title keeps the meta's IMDb id ----

// `snapshotTrackingScrobbleItemInputs` reads `(metaUiState.meta ?: playerMeta)?.imdbId`, and the
// player loads the meta of the parent id whatever screen opened it (`PlayerScreenRuntimeEffects.kt:98-107`):
// Continue Watching opens Streams without the IMDb id, so the server meta is loaded once.
test("rtw02_server_title_from_continue_watching_gets_the_meta_imdb_id", async () => {
  const serverMeta = { id: "srv1:fixture:item", type: "movie", name: "Fixture", imdbId: null, description: null, logo: null, poster: null, background: null };
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  const view = panelPlay({
    externalPlayerEnabled: false,
    meta: serverMeta,
    invoke: (command, args) =>
      command === "meta_fetch" ? { ...serverMeta, id: args.id, imdbId: "tt0111161" } : null,
  });
  await view.play(stream);
  await view.play(stream);
  const opens = view.calls.filter(([command]) => command === "player_open");
  assert.equal(opens.length, 2);
  for (const [, { request }] of opens) assert.equal(request.progress.imdbId, "tt0111161");
  assert.equal(view.calls.filter(([command]) => command === "meta_fetch").length, 1, "loaded once");
});

test("rtw02_only_tt_ids_of_the_same_server_meta_are_kept", async () => {
  const serverMeta = { id: "srv1:fixture:item", type: "movie", name: "Fixture", imdbId: null, description: null, logo: null, poster: null, background: null };
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  for (const loaded of [
    { ...serverMeta, imdbId: "12345" },
    { ...serverMeta, id: "srv1:fixture:other", imdbId: "tt0111161" },
  ]) {
    const view = panelPlay({ externalPlayerEnabled: false, meta: serverMeta, invoke: (command) => (command === "meta_fetch" ? loaded : null) });
    await view.play(stream);
    const [, { request }] = view.calls.find(([command]) => command === "player_open");
    assert.equal(request.progress.imdbId, null);
  }
  // A failed load still opens the player, without an IMDb id.
  const failing = panelPlay({
    externalPlayerEnabled: false,
    meta: serverMeta,
    invoke: (command) => {
      if (command === "meta_fetch") return Promise.reject(new Error("offline"));
      return null;
    },
  });
  await failing.play(stream);
  const [, { request }] = failing.calls.find(([command]) => command === "player_open");
  assert.equal(request.progress.imdbId, null);
});

test("rtw02_addon_titles_are_not_looked_up", async () => {
  const stream = { ...torrentFromAddon(), infoHash: null, url: "http://127.0.0.1:9/direct/Fixture.mkv" };
  const view = panelPlay({ externalPlayerEnabled: false, invoke: () => null });
  await view.play(stream);
  assert.ok(!view.calls.some(([command]) => command === "meta_fetch"));
  const [, { request }] = view.calls.find(([command]) => command === "player_open");
  assert.equal(request.progress.imdbId, null);
});

// ---- STR-03: the meta video's own streams (`StreamsRepository.kt:161-182`) ----

test("str03_embedded_streams_are_the_only_group_with_no_addon_search_or_auto_play", async () => {
  const stream = { name: "Embedded", url: "http://127.0.0.1:9/embedded.mp4", addonName: "Fixture" };
  const view = panelLoad({
    cached: null,
    p2pAvailable: false,
    p2pEnabled: false,
    embedded: { addonName: "Fixture", streams: [stream] },
  });
  await view.load();
  const [group] = view.groups();
  assert.equal(view.groups().length, 1);
  assert.equal(group.addonId, "embedded");
  assert.equal(group.addonName, "Fixture");
  assert.equal(group.isLoading, false);
  assert.deepEqual(group.streams, [stream]);
  assert.ok(!view.calls.some(([command]) => command === "streams_search"), "no addon is asked");
  assert.equal(view.directFlow(), false, "no auto-play");
  assert.equal(view.overlay(), false);
  const [, args] = view.calls.find(([command]) => command === "streams_sources");
  assert.equal(args[4], "tt0000001", "the title's meta id is sent to find the embedded streams");
});

test("str03_without_embedded_streams_the_addons_are_asked", async () => {
  const view = panelLoad({ cached: null, p2pAvailable: false, p2pEnabled: false });
  await view.load();
  assert.ok(view.calls.some(([command]) => command === "streams_search"));
});

// ---- STR-17: the Reuse Last Link entry (`StreamDestination.kt:893-912`, `StreamModels.kt:54-55`) ----

test("str17_reuse_entry_keeps_the_stream_label_and_type", async () => {
  const direct = (name) => ({
    ...torrentFromAddon(),
    name,
    infoHash: null,
    url: "http://127.0.0.1:9/direct/Fixture.mkv",
    streamType: "http",
  });
  for (const [name, expected] of [
    ["  Fixture 1080p ", "  Fixture 1080p "],
    ["   ", "Stream"],
    [null, "Stream"],
  ]) {
    const view = panelPlay({
      externalPlayerEnabled: false,
      autoPlaySettings: { reuseLastLinkEnabled: true },
      invoke: () => null,
    });
    await view.play(direct(name));
    const saved = view.calls.find(([command]) => command === "stream_link_cache_save");
    assert.ok(saved, "the link is kept for reuse");
    assert.equal(saved[1].entry.streamName, expected);
    assert.equal(saved[1].entry.streamType, "http");
  }
});

// ---- STR-14: waiting states (`StreamLoadingScreen.kt:29-38`, `StreamDestination.kt:503, 563-572, 786-808`) ----

test("str14_debrid_and_server_waits_use_the_loading_screen_message", () => {
  assert.doesNotMatch(panelSource, /Resolving debrid stream\.\.\./);
  assert.match(panelSource, /\{#if showAutoPlayOverlay \|\| resolvingDebrid \|\| preparingServerStream\}/);
  const message = (state) =>
    harness({
      functions: ["streamLoadingMessage"],
      prelude: "",
      scope: {
        showPlayerLoadingStatus: true,
        overlayMessage: null,
        autoPlayStream: null,
        usenetFallbackMessage: null,
        ...state,
      },
      exports: ["streamLoadingMessage"],
    }).streamLoadingMessage();
  assert.equal(message({ resolvingDebrid: true, preparingServerStream: false }), "debrid_resolving_stream");
  assert.equal(message({ resolvingDebrid: false, preparingServerStream: true }), "player_loading_preparing");
  // `preparingMessage = usenetFallbackMessage`: a Usenet release being opened says what it does.
  assert.equal(
    message({ resolvingDebrid: false, preparingServerStream: true, usenetFallbackMessage: "Opening" }),
    "Opening",
  );
  assert.equal(message({ resolvingDebrid: false, preparingServerStream: false }), "streams_finding_source");
  assert.equal(
    message({ resolvingDebrid: true, preparingServerStream: false, showPlayerLoadingStatus: false }),
    null,
  );
});

function serverStream(name) {
  return {
    ...torrentFromAddon(),
    name,
    infoHash: null,
    url: null,
    addonId: "server:fixture",
    serverTarget: { serverId: "fixture", itemId: name },
  };
}

test("str14_a_manual_server_pick_ignores_other_picks_until_it_is_prepared", async () => {
  let release;
  const prepared = new Promise((resolve) => (release = resolve));
  const view = panelPlay({
    externalPlayerEnabled: false,
    invoke: (command, args) =>
      command === "servers_prepare_stream"
        ? prepared.then(() => ({ ...args.stream, url: "http://127.0.0.1:9/server/first.mkv" }))
        : null,
  });
  const first = view.play(serverStream("first"));
  await new Promise((resolve) => setTimeout(resolve, 0));
  await view.play(serverStream("second"));
  release();
  await first;
  const prepares = view.calls.filter(([command]) => command === "servers_prepare_stream");
  assert.equal(prepares.length, 1, "the second pick is ignored while the first is prepared");
  const open = view.calls.find(([command]) => command === "player_open");
  assert.equal(open[1].request.source, "http://127.0.0.1:9/server/first.mkv");
});

function autoPlayServer({ hasNext }) {
  const selected = serverStream("auto");
  const view = harness({
    functions: ["runAutoPlay", "prepareServerStream"],
    prelude: `
      let overlayMessage = null;
      let autoPlayStream = selected;
      let autoPlayHandled = false;
      const showToast = (message) => calls.push(["toast", message]);
      const skipAutoPlayStream = () => { calls.push(["skip"]); return hasNext; };
      const serversPrepareStream = () => Promise.reject(new Error("server failed"));
      const isCancelledFailure = () => false;
      const serverPlaybackFailureText = () => "servers_failure_unreachable";
    `,
    scope: {
      selected,
      hasNext,
      manualSelection: false,
      reuseNavigated: false,
      debridCanResolve: false,
      selection: createSelectionGuard(),
      episode: null,
    },
    exports: ["runAutoPlay"],
  });
  return { view, selected };
}

test("str14_auto_play_server_failure_toasts_only_without_another_candidate", async () => {
  for (const hasNext of [true, false]) {
    const { view, selected } = autoPlayServer({ hasNext });
    await view.runAutoPlay(selected);
    const toasts = view.calls.filter(([kind]) => kind === "toast");
    assert.ok(view.calls.some(([kind]) => kind === "skip"));
    assert.deepEqual(toasts, hasNext ? [] : [["toast", "servers_failure_unreachable"]]);
  }
});

// ---- STR-11: the search waits for `effectiveVideoId` (`StreamDestination.kt:105-156`) ----

test("str11_episode_launch_resolves_the_meta_video_id_before_searching", async () => {
  const resolveWith = (answer, episode) => {
    const view = harness({
      functions: ["resolveEffectiveVideoId"],
      prelude: `
        let effectiveVideoId = null;
        const streamEffectiveVideoId = (kind, parentMetaId, season, episodeNumber) => {
          calls.push(["stream_effective_video_id", { kind, parentMetaId, season, episode: episodeNumber }]);
          return Promise.resolve(answer);
        };
      `,
      scope: { answer, episode, meta: { id: "tt0000001", type: "series" } },
      exports: ["resolveEffectiveVideoId", "resolved: () => effectiveVideoId"],
    });
    return view;
  };
  const episode = { id: "legacy:1:2", season: 1, episode: 2 };
  const found = resolveWith("tt0000001:1:2", episode);
  await found.resolveEffectiveVideoId();
  assert.equal(found.resolved(), "tt0000001:1:2");
  assert.deepEqual(found.calls[0][1], { kind: "series", parentMetaId: "tt0000001", season: 1, episode: 2 });
  const movie = resolveWith("unused", null);
  await movie.resolveEffectiveVideoId();
  assert.equal(movie.calls.length, 0, "a movie keeps its id without a lookup");
  assert.match(script, /const targetId = \$derived\(effectiveVideoId \?\? episode\?\.id \?\? meta\.id\);/);
  assert.match(script, /resolveEffectiveVideoId\(\)\.then\(\(\) => \{\s*if \(destroyed\) return;\s*void loadResume\(\);\s*void load\(\);/);
});

// ---- STR-09: the Streams screen joins the shared source search (`StreamSearchSessions.kt`) ----

/**
 * `load()` with a recording `streamsSearch` that replays `events` (`StreamsRepository.kt:470-531`):
 * addon and server groups replace their placeholder, plugin scrapers merge into their group, and
 * the end of the search settles every group still loading.
 */
function panelSearch(events, { pluginGroups = [] } = {}) {
  return harness({
    functions: [
      "load",
      "resetAutoPlay",
      "clearAutoPlayTimers",
      "publishAddonGroup",
      "orderAddonStreams",
    ],
    prelude: `
      let generation = 0;
      let autoPlaySettings = null;
      let reuseHandled = false;
      let reuseNavigated = false;
      let autoPlayHandled = false;
      let persistedBingeGroup = null;
      let isDirectAutoPlayFlow = false;
      let showAutoPlayOverlay = false;
      let overlayMessage = null;
      let autoPlayStream = null;
      let autoPlayCandidates = [];
      let autoPlayTimers = [];
      let autoSelectTriggered = false;
      let timeoutElapsed = false;
      let autoPlayQueue = Promise.resolve();
      let groups = [];
      let sourcesEmptyReason = null;
      let installedAddonNames = [];
      let installedAddonIds = new Set();
      const BUILT_IN_USENET_GROUP_ID = "builtin:usenet";
      const shownStreamText = (text) => text;
      let addonRequestIds = [];
      const ensurePluginsStarted = async () => {};
      const findPlayableDownload = async () => null;
      const streamAutoPlayContext = async () => ({
        settings: { reuseLastLinkEnabled: false, mode: "MANUAL", timeoutSeconds: 3, source: "ALL_SOURCES" },
        autoPlayEnabled: false,
        persistedBingeGroup: null,
      });
      const streamsSources = async () => ({
        sources: [
          { addonId: "addon:first:http://127.0.0.1:9/a/manifest.json", addonName: "First", addonLogo: null, preferred: false },
          { addonId: "addon:second:http://127.0.0.1:9/b/manifest.json", addonName: "Second", addonLogo: null, preferred: false },
          { addonId: "server:box", addonName: "Box", addonLogo: null, preferred: false },
        ],
        emptyReason: null,
        embedded: null,
      });
      const enabledPluginScrapers = async () => [];
      const buildPluginProviderGroups = () => pluginGroups;
      const pluginsStore = { state: { repositories: [], groupStreamsByRepository: true } };
      const queueAutoPlayUpdate = () => {};
      const startAutoPlayTimeout = () => {};
      const streamsSearch = async (...args) => {
        calls.push(["streams_search", args.slice(0, 6)]);
        const onEvent = args[6];
        for (const event of events) {
          onEvent(event);
          calls.push(["groups", structuredClone(groups)]);
        }
      };
      const sortStreamsForGroupedDisplay = (streams) =>
        [...streams].sort((left, right) => left.name.localeCompare(right.name));
      const serverFailureText = (error) => (error === "UNREACHABLE" ? "server unreachable" : null);
      const prepareDebridStreams = async () => calls.push(["prepare_debrid"]);
      const settleAutoPlay = () => {};
      const evaluateAutoPlay = async () => ({ stream: null, readyStreams: [], hasPendingDebridCandidate: false });
    `,
    scope: {
      APP_FEATURE_POLICY: { externalPlayerSupported: true, p2pEnabled: true, usenetEnabled: false, downloadsEnabled: false, pluginsEnabled: true },
      usenetSupported: () => false,
      manualSelection: false,
      p2pAvailable: false,
      p2pEnabled: false,
      meta: { id: "tt0000001", type: "series" },
      episode: { season: 1, episode: 2 },
      targetId: "tt0000001:1:2",
      requestId: "streams:series:tt0000001:1:2",
      playerPreferenceLoad: Promise.resolve(),
      pluginGroups,
      events,
    },
    exports: ["load", "groups: () => groups", "requestIds: () => addonRequestIds"],
  });
}

const fixtureStream = (addonId, name) => ({ name, url: `http://127.0.0.1:9/${name}.mkv`, addonId, addonName: addonId });

test("str09_the_panel_joins_one_shared_search_instead_of_asking_each_addon", async () => {
  const view = panelSearch([
    { kind: "addon", addonId: "addon:second:http://127.0.0.1:9/b/manifest.json", streams: [fixtureStream("b", "second-1080p")], error: null },
  ]);
  await view.load(true);
  await new Promise((resolve) => setTimeout(resolve, 0));
  const searches = view.calls.filter(([command]) => command === "streams_search");
  assert.equal(searches.length, 1, "one search for every source");
  assert.deepEqual(searches[0][1], ["series", "tt0000001:1:2", 1, 2, "streams:series:tt0000001:1:2:search", true]);
  assert.deepEqual(view.requestIds(), ["streams:series:tt0000001:1:2:search"], "leaving cancels the listener");
  // The answered group shows at once while the others still load.
  const [, partial] = view.calls.find(([command]) => command === "groups");
  assert.deepEqual(
    partial.map((group) => [group.addonName, group.isLoading, group.streams.length]),
    [["First", true, 0], ["Second", false, 1], ["Box", true, 0]],
  );
  // The search ended: sources it never reported stop loading (`withoutPendingGroups`).
  assert.ok(view.groups().every((group) => !group.isLoading));
  assert.ok(view.calls.some(([command]) => command === "prepare_debrid"));
});

test("str09_server_failures_and_plugin_scrapers_land_in_their_groups", async () => {
  const pluginGroups = [{ addonId: "plugin-repo:repo", addonName: "Repo", scrapers: [{ id: "one" }, { id: "two" }] }];
  const view = panelSearch(
    [
      { kind: "addon", addonId: "server:box", streams: [], error: "UNREACHABLE" },
      { kind: "plugin", addonId: "plugin-repo:repo", streams: [fixtureStream("plugin-repo:repo", "zeta")], error: null },
      { kind: "plugin", addonId: "plugin-repo:repo", streams: [fixtureStream("plugin-repo:repo", "alpha")], error: null },
    ],
    { pluginGroups },
  );
  await view.load();
  await new Promise((resolve) => setTimeout(resolve, 0));
  const snapshots = view.calls.filter(([command]) => command === "groups").map(([, groups]) => groups);
  const repo = (groups) => groups.find((group) => group.addonId === "plugin-repo:repo");
  assert.equal(snapshots[0].find((group) => group.addonId === "server:box").error, "server unreachable");
  assert.equal(repo(snapshots[1]).isLoading, true, "one scraper still running");
  assert.deepEqual(repo(snapshots[2]).streams.map((stream) => stream.name), ["alpha", "zeta"]);
  assert.equal(repo(snapshots[2]).isLoading, false);
});

// ---- Built-in Usenet releases are selectable where Usenet runs (`StreamModels.kt:223-230`) ----

test("isSelectable: a Usenet release is selectable only when Usenet is supported", () => {
  const selectable = (supported) =>
    harness({
      functions: ["isSelectable"],
      prelude: "",
      scope: {
        APP_FEATURE_POLICY: { p2pEnabled: true, usenetEnabled: true },
        usenetSupported: () => supported,
        p2pAvailable: false,
        debridCanResolve: false,
      },
      exports: ["isSelectable"],
    }).isSelectable;
  const release = { name: "Release", nzbUrl: "https://indexer.example/get?id=1", url: null };
  assert.equal(selectable(true)(release), true, "a Usenet release opens in the engine");
  assert.equal(selectable(false)(release), false, "no engine, no Usenet playback");
  assert.equal(selectable(false)({ name: "Direct", url: "https://cdn.example/video.mkv" }), true);
});

// ---- Initial loading state before async source discovery settles (`StreamsRepository.kt:270-275`, `StreamsScreen.kt:845-865`) ----

test("streams panel stays in loading state while sources prepare so No streams found never flashes", async () => {
  // Template guards: loading block covers `preparingSources`, and `isAnyLoading` includes `preparingSources`.
  assert.match(panelSource, /let preparingSources = \$state\(true\);/);
  assert.match(panelSource, /const isAnyLoading = \$derived\(preparingSources \|\| groups\.some\(\(group\) => group\.isLoading\)\);/);
  assert.match(panelSource, /\{#if \(preparingSources \|\| \(hasGroups && anyLoading\)\) && !hasAnyStreams\}/);

  let releaseSources;
  const sourcesGate = new Promise((resolve) => (releaseSources = resolve));
  let nextSourcesResponse = {
    sources: [{ addonId: "addon:fixture:http://127.0.0.1:9/manifest.json", addonName: "Fixture", addonLogo: null, preferred: false }],
    emptyReason: null,
    embedded: null,
  };
  let gateActive = true;
  const view = harness({
    functions: ["load", "resetAutoPlay", "clearAutoPlayTimers", "orderAddonStreams"],
    prelude: `
      let generation = 0;
      let autoPlaySettings = null;
      let reuseHandled = false;
      let reuseNavigated = false;
      let autoPlayHandled = false;
      let persistedBingeGroup = null;
      let isDirectAutoPlayFlow = false;
      let showAutoPlayOverlay = false;
      let overlayMessage = null;
      let autoPlayStream = null;
      let autoPlayCandidates = [];
      let autoPlayTimers = [];
      let autoSelectTriggered = false;
      let timeoutElapsed = false;
      let autoPlayQueue = Promise.resolve();
      let groups = [];
      let preparingSources = true;
      let sourcesEmptyReason = null;
      let installedAddonNames = [];
      let installedAddonIds = new Set();
      const BUILT_IN_USENET_GROUP_ID = "builtin:usenet";
      const shownStreamText = (text) => text;
      let addonRequestIds = [];
      const ensurePluginsStarted = async () => {};
      const findPlayableDownload = async () => null;
      const streamAutoPlayContext = async () => ({
        settings: { reuseLastLinkEnabled: false, mode: "MANUAL", timeoutSeconds: 3, source: "ALL_SOURCES" },
        autoPlayEnabled: false,
        persistedBingeGroup: null,
      });
      const streamsSources = async () => {
        if (getGateActive()) await sourcesGate;
        return getNextSourcesResponse();
      };
      const enabledPluginScrapers = async () => [];
      const buildPluginProviderGroups = () => [];
      const pluginsStore = { state: { repositories: [], groupStreamsByRepository: false } };
      const queueAutoPlayUpdate = () => {};
      const startAutoPlayTimeout = () => {};
      const streamsSearch = async () => {};
      const sortStreamsForGroupedDisplay = (streams) => streams;
      const serverFailureText = () => null;
      const publishAddonGroup = () => {};
      const prepareDebridStreams = async () => {};
      const settleAutoPlay = () => {};
      const evaluateAutoPlay = async () => ({ stream: null, readyStreams: [], hasPendingDebridCandidate: false });
    `,
    scope: {
      APP_FEATURE_POLICY: { externalPlayerSupported: true, p2pEnabled: false, usenetEnabled: false, downloadsEnabled: false, pluginsEnabled: false },
      usenetSupported: () => false,
      manualSelection: true,
      p2pAvailable: false,
      p2pEnabled: false,
      meta: { id: "tt0000001", type: "movie" },
      episode: null,
      targetId: "tt0000001",
      requestId: "streams:movie:tt0000001",
      playerPreferenceLoad: Promise.resolve(),
      sourcesGate,
      getGateActive: () => gateActive,
      getNextSourcesResponse: () => nextSourcesResponse,
    },
    exports: [
      "load",
      "preparing: () => preparingSources",
      "groups: () => groups",
      "emptyReason: () => sourcesEmptyReason",
    ],
  });

  // Before `streamsSources` resolves, `preparingSources` stays true while `groups` is empty.
  assert.equal(view.preparing(), true);
  const firstLoad = view.load();
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(view.preparing(), true, "still preparing while streams_sources is in flight");
  assert.equal(view.groups().length, 0);

  // Once sources resolve, `preparingSources` clears and loading placeholder groups take over seamlessly.
  releaseSources();
  await firstLoad;
  assert.equal(view.preparing(), false);
  assert.equal(view.groups().length, 1);
  assert.equal(view.groups()[0].isLoading, true);

  // Refresh with no addons clears stale groups, sets `preparingSources`, then settles to NoAddonsInstalled.
  gateActive = false;
  nextSourcesResponse = { sources: [], emptyReason: "NoAddonsInstalled", embedded: null };
  await view.load(true);
  assert.equal(view.preparing(), false);
  assert.equal(view.groups().length, 0);
  assert.equal(view.emptyReason(), "NoAddonsInstalled");
});
