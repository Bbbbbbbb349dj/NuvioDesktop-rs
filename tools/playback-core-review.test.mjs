// Regression tests of the 2026-12-18 playback-core fix review (docs/audits.md, RSTR-01).
// Runs the real functions of `StreamsPanel.svelte` and `lib/api.ts`, cut out of the sources and
// type-stripped, against a recording `invoke`. No network, no app data. Upstream: NuvioDesktop
// 9419c682c.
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
const rust = (file) => fs.readFileSync(path.join(root, "apps/desktop/src-tauri/src", file), "utf8");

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

function harness({ functions, prelude, scope, exports }) {
  const calls = [];
  const body = `
    const $state = { snapshot: (value) => structuredClone(value) };
    const t = (key, ...args) => (args.length ? key + "(" + args.join(",") + ")" : key);
    let pendingForcedPlayer = null;
    const forcedPlayerByToken = new Map();
    ${prelude}
    ${stripTypeScriptTypes(apiFunctions.map((name) => cut(apiSource, name)).join("\n"))}
    ${stripTypeScriptTypes(functions.map((name) => cut(script, name)).join("\n"))}
    return { ${exports.join(", ")} };
  `;
  const factory = new Function(...Object.keys(scope), "calls", body);
  return { ...factory(...Object.values(scope), calls), calls };
}

const HASH = "0123456789abcdef0123456789abcdef01234567";

function torrent() {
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

function cachedTorrent() {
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

/** The panel's P2P open path with P2P on; every IPC call lands in `calls`. */
function panelP2p() {
  return harness({
    functions: [
      "openP2pStream",
      "requestOrOpenP2pStream",
      "openCachedLink",
      "openInPlayer",
      "canOpenExternally",
      "externalPlayerUsable",
      "externalHeadersFor",
      "externalAcceptsHeaders",
      "openExternally",
      "externalProgressSession",
      "saveLinkForReuse",
      "linkCacheTarget",
      "playbackImdbId",
    ],
    prelude: `
      let reuseNavigated = false;
      let serverMetaImdbId = null;
      let pendingP2pStream = null;
      let pendingP2pAutoPlay = false;
      let pendingP2pToken = null;
      const showToast = (message) => calls.push(["toast", message]);
      const closePanel = () => calls.push(["closePanel"]);
      const cancelLoading = () => calls.push(["cancelLoading"]);
      const skipAutoPlayStream = () => calls.push(["skip"]);
      const call = (command, args) => { calls.push([command, args]); return Promise.resolve(null); };
      const externalPlayerOpen = (request) => call("external_player_open", { request });
      const playerOpen = (request) => call("player_open", { request });
      const streamLinkCacheSave = (target, entry) => call("stream_link_cache_save", { target, entry });
      const metaFetch = (kind, id) => call("meta_fetch", { kind, id });
    `,
    scope: {
      selection: createSelectionGuard(),
      APP_FEATURE_POLICY: { externalPlayerSupported: true, p2pEnabled: true, usenetEnabled: false, downloadsEnabled: true },
      usenetSupported: () => false,
      externalPlayerEnabled: false,
      externalPlayerApp: null,
      p2pAvailable: true,
      p2pEnabled: true,
      resume: null,
      decoderPriority: "auto",
      rtxSuperResolution: false,
      rtxHdr: false,
      meta: { id: "tt0000001", type: "movie", name: "Fixture", description: null, logo: null, poster: null, background: null },
      episode: null,
      title: "Fixture",
      logo: null,
      poster: null,
      background: null,
      targetId: "tt0000001",
      autoPlaySettings: { reuseLastLinkEnabled: true },
    },
    exports: ["openP2pStream", "openCachedLink"],
  });
}

// RSTR-01: upstream never marks a torrent as an auto-selected source. `openP2pStream` builds the
// `PlayerLaunch` without `sourceAutoSelected` (`StreamDestination.kt:185-265`, default `false`), and
// `switchToP2pEpisodeStream` calls `restartSourceFallback(activeSourceUrl, autoSelection = null)`
// ("A torrent is never an auto-selected source here", `PlayerScreenRuntimeSourceActions.kt:323-324`).
// So `tryFallbackToNextSourceAfterError` (and the STR-06 startup timer) never replace a torrent.
test("rstr01_auto_play_torrent_is_not_an_auto_selected_source", async () => {
  const view = panelP2p();
  await view.openP2pStream(torrent(), true);
  const open = view.calls.find(([command]) => command === "player_open");
  assert.ok(open, "the torrent opens in the player");
  assert.ok(open[1].request.torrent, "as a torrent");
  assert.equal(open[1].request.sourceAutoSelected, false, "a torrent is never an auto-selected source");
});

test("rstr01_reused_torrent_is_not_an_auto_selected_source", async () => {
  const view = panelP2p();
  await view.openCachedLink(cachedTorrent());
  await new Promise((resolve) => setTimeout(resolve, 0));
  const open = view.calls.find(([command]) => command === "player_open");
  assert.ok(open, "the reused torrent opens in the player");
  assert.equal(open[1].request.sourceAutoSelected, false, "a torrent is never an auto-selected source");
});

// Same rule for the next episode: the request of a torrent episode is not auto-selected. The rule
// itself is the unit test `torrent_episode_is_not_an_auto_selected_source` of
// `next_episode_auto_play.rs`; this guards that the request uses it.
test("rstr01_next_episode_torrent_is_not_an_auto_selected_source", () => {
  const autoPlay = rust("player_host/next_episode_auto_play.rs");
  assert.match(autoPlay, /let selection = AutoSelection::for_episode\(torrent\.is_some\(\), tried, attempts\);/);
  const start = autoPlay.lastIndexOf("let request = PlayerOpenRequest {");
  const request = autoPlay.slice(start, autoPlay.indexOf("};", start));
  assert.match(request, /\btorrent,/);
  assert.match(request, /source_auto_selected: selection\.auto_selected,/);
  assert.match(request, /source_fallback_tried: selection\.tried,/);
  assert.match(request, /source_fallback_attempts: selection\.attempts,/);
  assert.doesNotMatch(
    request,
    /source_auto_selected: true,/,
    "the torrent episode is flagged as an auto-selected source",
  );
});

// Control: a direct link auto-played from the panel stays an auto-selected source (upstream
// `StreamDestination.kt:696`), so the fallback still applies there.
test("rstr01_control_direct_auto_play_is_an_auto_selected_source", () => {
  const runAutoPlay = cut(script, "runAutoPlay");
  assert.match(runAutoPlay, /await openInPlayer\(\s*stream,\s*sourceUrl,[\s\S]*?undefined,\s*true,\s*serverResumeMs,\s*false,\s*token,?\s*\)/);
});
