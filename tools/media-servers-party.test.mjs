// Regression tests of the 2026-12-18 media servers payload and Watch Party writes audit
// (docs/audits/2026-12-18-media-servers-party.md, MSP-xx). They run the real functions of
// `StreamsPanel.svelte` and `lib/cloud.svelte.ts`, cut out of the sources and type-stripped,
// against recording stubs. No network, no app data.
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";
import { fileURLToPath } from "node:url";
import { createSelectionGuard } from "../apps/desktop/ui/src/lib/streamSelection.ts";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (relative) => fs.readFileSync(path.join(root, relative), "utf8");
const panelSource = read("apps/desktop/ui/src/views/StreamsPanel.svelte");
const apiSource = read("apps/desktop/ui/src/lib/api.ts");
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
  "streamNeedsLocalDebridResolve",
  "streamIsAddonDebridCandidate",
  "streamIsDirectDebrid",
  "streamIsInstalledAddon",
  "streamNeedsTorrentEngine",
  "streamIsUsenet",
  "isValidInfoHash",
  "streamP2pInfoHash",
  "streamP2pFileIdx",
];

function stream(overrides = {}) {
  return {
    name: "Shared",
    title: null,
    description: "1080p",
    url: "https://cdn.example.test/video.mkv",
    infoHash: null,
    fileIdx: null,
    externalUrl: null,
    ytId: null,
    sources: [],
    sourceName: null,
    addonName: "Host addon",
    addonId: "addon.host",
    addonLogo: null,
    streamType: null,
    behaviorHints: {
      filename: "video.mkv",
      videoSize: 1000,
      bingeGroup: "group",
      proxyHeaders: { request: { Authorization: "Bearer host-fixture" }, response: {} },
      clearKeys: null,
    },
    serverTarget: null,
    externalSubtitles: [],
    badges: [],
    ...overrides,
  };
}

/** `play` and `saveLinkForReuse` of the panel, with the panel state stubbed. */
function panel() {
  const calls = [];
  const scope = {
    selection: createSelectionGuard(),
    isSelectable: () => true,
    debridResolvePlayable: async () => null,
    showToast: () => {},
    load: () => {},
    requestOrOpenP2pStream: () => calls.push("p2p"),
    prepareServerStream: async (item) => item,
    serverResumePosition: async () => null,
    openExternalUrl: async () => calls.push("external"),
    openInPlayer: async (item, url) => calls.push(["player", url]),
    streamLinkCacheSave: async (target, entry) => calls.push(["save", target, entry]),
    linkCacheTarget: () => ({ kind: "movie", videoId: "tt0000001", parentMetaId: "tt0000001", season: null, episode: null }),
    t: (key) => key,
    calls,
  };
  const body = `
    let activeDebridToken = null;
    let resolvingDebrid = false;
    let preparingServerStream = false;
    let debridCanResolve = false;
    let autoPlaySettings = { reuseLastLinkEnabled: true };
    let pendingForcedPlayer = null;
    const forcedPlayerByToken = new Map();
    ${stripTypeScriptTypes(apiFunctions.map((name) => cut(apiSource, name)).join("\n"))}
    ${stripTypeScriptTypes(["saveLinkForReuse", "play"].map((name) => cut(script, name)).join("\n"))}
    return { play };
  `;
  const factory = new Function(...Object.keys(scope), body);
  return { ...factory(...Object.values(scope)), calls };
}

// ---- MSP-01: the library switch flips one library of the stored list ----

test("the library switch calls servers_set_library_selected, not a whole-list update", () => {
  const page = read("apps/desktop/ui/src/views/settings/MediaServerPage.svelte");
  assert.match(page, /serversSetLibrarySelected\(connection\.id, libraryId, selected\)/);
  assert.doesNotMatch(page, /libraries:\s*connection\.libraries\.map/);
  assert.doesNotMatch(read("apps/desktop/ui/src/lib/api.ts"), /libraries\?: ServerLibrary\[\];\n\};/);
});

// ---- MSP-02: a pull that changed the media servers reaches the screens ----

test("a servers-only pull bumps the servers revision", () => {
  const source = read("apps/desktop/ui/src/lib/cloud.svelte.ts");
  const captured = {};
  const module = new Function(
    "captured",
    `
    const $state = (value) => value;
    const $effect = () => {};
    const listen = (name, callback) => { captured[name] = callback; return Promise.resolve(() => {}); };
    ${stripTypeScriptTypes(source.replace(/^import .*$/gm, "")).replace(/^export /gm, "")}
    return { startCloudEvents, cloudRevision };
  `,
  )(captured);
  module.startCloudEvents();
  assert.ok(captured["cloud-sync"], "startCloudEvents did not subscribe to cloud-sync");
  captured["cloud-sync"]({
    payload: { profile: 1, addons: false, library: false, home: false, settings: false, progress: false, watched: false, servers: true },
  });
  assert.deepEqual({ ...module.cloudRevision }, { addons: 0, library: 0, home: 0, settings: 0, servers: 1, addonState: 0 });
});

test("the screens that show media servers reload on a servers pull", () => {
  for (const file of [
    "apps/desktop/ui/src/views/settings/MediaServersPage.svelte",
    "apps/desktop/ui/src/views/settings/MediaServerPage.svelte",
    "apps/desktop/ui/src/views/LibraryView.svelte",
  ]) {
    assert.match(read(file), /onCloudChange\(\["servers"\], \(\) =>/, file);
  }
  assert.match(read("apps/desktop/ui/src/views/HomeView.svelte"), /onCloudChange\(\["addons", "home", "servers"\], \(\) => void load\(\)\)/);
});

// ---- MSP-03 / STR-16: the host's shared stream is never this profile's last link ----

test("the shared-stream card plays without saving for reuse", () => {
  assert.match(
    panelSource,
    /class="stream-card shared-stream"[\s\S]{0,200}onclick=\{\(\) => play\(sharedStreamItem, false\)\}/,
  );
});

test("a shared stream played with saveForReuse off is not saved for reuse", async () => {
  // Upstream `StreamDestination.kt:1024`: `saveForReuse = stream != sharedStream?.stream`.
  const { play, calls } = panel();
  await play(stream(), false);
  assert.deepEqual(calls.filter((call) => Array.isArray(call) && call[0] === "save"), []);
  assert.deepEqual(calls.filter((call) => Array.isArray(call) && call[0] === "player").length, 1);
});

test("a stream the user picks is still saved for reuse", async () => {
  const { play, calls } = panel();
  await play(stream({ name: "Own", behaviorHints: { filename: "own.mkv", videoSize: 1, bingeGroup: null, proxyHeaders: null, clearKeys: null } }));
  assert.equal(calls.filter((call) => Array.isArray(call) && call[0] === "save").length, 1);
});
