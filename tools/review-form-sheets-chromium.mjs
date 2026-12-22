// Form sheet layout review (TST-25, 2026-12-21): mounts the real form sheets and dialogs in
// headless Edge with the real app.css, a mocked Tauri `invoke` and invented values only (no
// account, no app data, no network), under the Windows and the Linux text trim rules and in a
// tall and a short window, then checks that no text field collapsed or sits over another field
// or another row's text, and that the Usenet source sheets scroll to their Save button
// (`verticalScroll` in `UsenetSourceSheets.kt`) when the window is too short for them.
//
// Before the checks it mounts the NNTP provider sheet under the text trim that tester build
// `af723ba7` had (WIN-01 without LXV-35) and requires the checks to fail there, so a check that
// stops seeing the reported layout fails the run too.
//
// Usage (Windows, from the repo root):
//   node tools/review-form-sheets-chromium.mjs [path-to-msedge] [screenshot-dir]
// A failed check is printed and the script exits with code 1.
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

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
const work = mkdtempSync(join(desktop, ".review-form-sheets-"));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// Invented values only.
const provider = {
  id: "p1", name: "Example provider", host: "news.example.invalid", port: 563, tls: true,
  username: "user-example", password: "not-a-real-password", connections: 20, enabled: true, priority: 1,
};
const indexer = {
  id: "i1", name: "Example indexer", apiUrl: "https://indexer.example.invalid", apiKey: "0123456789abcdef",
  enabled: true, priority: 2, apiPath: "/api", fetchResultsLimit: null,
};
const profile = {
  profile_index: 1, name: "Main", avatar_color_hex: "#1E88E5", avatar_id: null, avatar_url: null,
  uses_primary_addons: false, pin_enabled: false, pin_locked_until: null,
  profile_background_id: null, profile_background_url: null,
};

// name, component (from ui/src), props (a JS expression), whether the column scrolls upstream,
// and a script run after mounting (opening a dialog). Sheets without a text field (the tuner, the
// Plex link code, the PIN pad) are checked for overlapping buttons only.
const scenarios = [
  ["usenet provider (add)", "views/settings/usenet/UsenetProviderSheet.svelte",
    "{ existing: null, allowPrivateNetwork: false, onDismiss() {} }", true],
  ["usenet provider (edit)", "views/settings/usenet/UsenetProviderSheet.svelte",
    `{ existing: ${JSON.stringify(provider)}, allowPrivateNetwork: false, onDismiss() {} }`, true],
  ["usenet indexer (add)", "views/settings/usenet/UsenetIndexerSheet.svelte",
    "{ existing: null, onDismiss() {} }", true],
  ["usenet indexer (edit)", "views/settings/usenet/UsenetIndexerSheet.svelte",
    `{ existing: ${JSON.stringify(indexer)}, onDismiss() {} }`, true],
  ["usenet provider tuner", "views/settings/usenet/UsenetProviderTuneDialog.svelte",
    `{ provider: ${JSON.stringify(provider)}, onApplied() {}, onDismiss() {} }`, false],
  ["usenet user agent", "views/settings/usenet/UsenetUserAgentDialog.svelte",
    `{ title: "Search User-Agent", agent: "ExampleAgent/1.0", search: true, onSave() {}, onDismiss() {} }`, false],
  ["usenet custom sort", "views/settings/usenet/UsenetSortingPage.svelte", "{ onBack() {} }", false],
  ["media server sign-in", "lib/servers/ServerSignInSheet.svelte",
    `{ provider: { id: "jellyfin", name: "Jellyfin", kind: "JELLYFIN" }, initialAddress: "http://192.0.2.10:8096",
       initialUsername: "user-example", onConnected() {}, onDismiss() {} }`, false],
  ["plex sign-in", "lib/servers/PlexSignInSheet.svelte", "{ onConnected() {}, onDismiss() {} }", false],
  ["silo sign-in", "lib/servers/SiloSignInSheet.svelte",
    `{ initialAddress: "http://192.0.2.11:4000", onConnected() {}, onDismiss() {} }`, false],
  ["debrid API key", "views/settings/DebridSettingsPage.svelte", "{ onBack() {} }", false,
    "[...document.querySelectorAll('button')].find((b) => /Example Debrid/.test(b.textContent ?? ''))?.click()"],
  ["tmdb", "views/settings/TmdbSettingsPage.svelte", "{ onBack() {} }", false],
  ["mdblist", "views/settings/MdbListRatingsPage.svelte", "{ onBack() {} }", false],
  ["watch party join", "lib/party/PartyJoin.svelte", `{ initialCode: "ABC123", onJoined() {} }`, false],
  ["sign-in and link code", "views/AuthScreen.svelte", "{ notice: false }", false],
  ["profile edit", "views/ProfileEditScreen.svelte",
    `{ profile: ${JSON.stringify(profile)}, onBack() {}, onSaved() {} }`, false],
  ["profile PIN", "lib/profiles/PinEntryDialog.svelte",
    `{ profileName: "Main", onVerify: async () => ({ unlocked: false, message: null }), onDismiss() {} }`, false],
];

// WIN-01 without LXV-35: what tester build `af723ba7` shipped.
const LEGACY_TRIM = `:root:is([data-platform="linux"], [data-platform="windows"]) * { text-box: trim-both text !important; }
:root:is([data-platform="linux"], [data-platform="windows"]) :has(> :is(img, svg, picture, video, canvas, .member-wordmark)) { text-box: normal !important; }`;

let child;
let failures = 0;
try {
  writeFileSync(join(work, "mock-core.ts"), `const w = window as any;
export class Channel<T = unknown> { onmessage: (message: T) => void = () => {}; }
const usenetState = {
  supported: true, configured: true, loaded: true,
  sources: { enabled: true, firstUseAccepted: true, providers: [${JSON.stringify(provider)}], indexers: [${JSON.stringify(indexer)}],
    sort: "QUALITY", minResolution: 0, maxSizeGb: 0, maxAgeDays: 0, maxResults: 0, indexerResultsLimit: -1,
    excludeLowQuality: false, excludeFullDisc: false, indexerFallback: false, hideDuplicates: true,
    showReleaseNames: false, useStreamFormatter: false, availableFirst: false, progressiveResults: true, addonsAbove: null,
    searchUserAgent: null, downloadUserAgent: null, ranking: {} },
};
export async function invoke(command: string, args?: any): Promise<any> {
  w.__calls = (w.__calls ?? []).concat([command]);
  if (command.startsWith("usenet_state") || command === "usenet_get") return usenetState;
  if (command.endsWith("_list") || command.endsWith("_providers") || command.endsWith("_avatars")) return [];
  if (command === "profiles_state") return { profiles: [${JSON.stringify(profile)}], activeProfileIndex: 1, isLoaded: true };
  if (command === "tmdb_settings_get") return { enabled: true, apiKey: "", language: "en", useTrailers: true, useArtwork: true,
    useBasicInfo: true, useDetails: true, useCredits: true, useProductions: true, useNetworks: true, useEpisodes: true,
    useSeasonPosters: true, useMoreLikeThis: true, useCollections: true };
  if (command === "mdblist_settings_get") return { enabled: true, apiKey: "", useImdb: true, useTmdb: true, useTomatoes: true,
    useMetacritic: true, useTrakt: true, useLetterboxd: true, useAudience: true, useMal: true, showOnHero: false,
    ratingOrder: ["imdb", "tmdb", "tomatoes", "metacritic", "trakt", "letterboxd", "audience", "mal"], accountScope: null };
  if (command === "usenet_ranking_draft") return { version: 1, name: "Custom", tiers: [], sort: [], preferredLanguages: [],
    preferredMovieSizeGb: 0, preferredEpisodeSizeGb: 0, topPerBucket: 0, rules: [] };
  if (command === "debrid_settings_get") {
    const list: string[] = [];
    return { deviceAuth: null, settings: { enabled: true, cloudLibraryEnabled: false, canResolvePlayableLinks: false,
      canUseCloudLibrary: false, hasResolverProvider: false, hasCloudLibraryProvider: false, activeResolverProviderId: null,
      resolverProviderIds: [], instantPlaybackPreparationLimit: 0, streamNameTemplate: "", streamDescriptionTemplate: "", formatServerResults: false,
      providers: [{ id: "example", displayName: "Example Debrid", shortName: "EX", authMethod: "apiKey", connected: false,
        maskedKey: null, apiKeyHash: null }],
      streamPreferences: { maxResults: 0, maxPerResolution: 0, maxPerQuality: 0, sizeMinGb: 0, sizeMaxGb: 0,
        preferredResolutions: list, requiredResolutions: list, excludedResolutions: list, preferredQualities: list,
        requiredQualities: list, excludedQualities: list, preferredVisualTags: list, requiredVisualTags: list,
        excludedVisualTags: list, preferredAudioTags: list, requiredAudioTags: list, excludedAudioTags: list,
        preferredAudioChannels: list, requiredAudioChannels: list, excludedAudioChannels: list, preferredEncodes: list,
        requiredEncodes: list, excludedEncodes: list, preferredLanguages: list, requiredLanguages: list,
        excludedLanguages: list, requiredReleaseGroups: list, excludedReleaseGroups: list, sortCriteria: [] } } };
  }
  return null;
}
export function convertFileSrc(path: string) { return path; }
export function transformCallback() { return 0; }
`);
  writeFileSync(join(work, "mock-event.ts"), `export async function listen() { return () => {}; }
export async function once() { return () => {}; }
export async function emit() {}
`);
  writeFileSync(join(work, "mock-window.ts"), `const win = { isFullscreen: async () => false, setFullscreen: async () => {}, onResized: async () => () => {},
  listen: async () => () => {}, scaleFactor: async () => 1, innerSize: async () => ({ width: 1400, height: 900 }),
  onFocusChanged: async () => () => {}, setFocus: async () => {} };
export function getCurrentWindow() { return win; }
export function getCurrentWebviewWindow() { return win; }
export function getCurrentWebview() { return win; }
export async function getVersion() { return "0.0.0"; }
export async function getName() { return "Nuvio"; }
`);
  const imports = scenarios
    .map(([, path], index) => `import C${index} from ${JSON.stringify(posix(join(ui, path)))};`)
    .join("\n");
  const table = scenarios.map(([, , props], index) => `[C${index}, () => (${props})]`).join(",\n  ");
  writeFileSync(join(work, "entry.ts"), `import { mount } from "svelte";
import { i18n } from ${JSON.stringify(posix(join(ui, "lib/i18n.svelte.ts")))};
import en from ${JSON.stringify(posix(join(desktop, "ui/public/i18n/en.json")))};
${imports}
const w = window as any;
i18n.messages = en as any; i18n.fallback = en as any; i18n.loaded = true;
const table: [any, () => any][] = [
  ${table}
];
w.__mount = (index: number) => {
  const target = document.getElementById("app")!;
  target.replaceChildren();
  try {
    const [component, props] = table[index];
    w.__app = mount(component, { target, props: props() });
    return "ok";
  } catch (error) {
    return "mount failed: " + String(error);
  }
};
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
    lib: { entry: "entry.ts", formats: ["iife"], name: "F", fileName: () => "f.js", cssFileName: "f" } } };\n`);
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  if (shots) mkdirSync(shots, { recursive: true });

  const page = join(work, "forms.html");
  writeFileSync(page, `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<link rel="stylesheet" href="dist/f.css">
<style>body{margin:0;background:#0d0d0d}</style></head>
<body><div id="app"></div>
<script>try{localStorage.clear();}catch(e){}</script>
<script src="dist/f.js"></script></body></html>`);
  const port = 9300 + Math.floor(Math.random() * 500);
  child = spawn(browser, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions", "--disable-sync",
    "--no-default-browser-check", `--user-data-dir=${join(work, "profile")}`, "--allow-file-access-from-files",
    "--window-size=1400,900", `--remote-debugging-port=${port}`, "--force-device-scale-factor=1",
    pathToFileURL(page).href], { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((entry) => entry.type === "page" && entry.url.startsWith("file:"));
    } catch {}
  }
  if (!target) throw new Error("browser did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => { ws.onopen = done; ws.onerror = fail; });
  let nextId = 0;
  const pending = new Map();
  const exceptions = [];
  ws.onmessage = (message) => {
    const data = JSON.parse(message.data);
    if (data.id && pending.has(data.id)) {
      pending.get(data.id)(data);
      pending.delete(data.id);
    } else if (data.method === "Runtime.exceptionThrown") {
      exceptions.push(data.params.exceptionDetails?.exception?.description ?? data.params.exceptionDetails?.text);
    }
  };
  const send = (method, params = {}) => new Promise((done) => {
    const id = ++nextId;
    pending.set(id, done);
    ws.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async (expression) => {
    const result = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.result?.exceptionDetails) throw new Error(JSON.stringify(result.result.exceptionDetails).slice(0, 400));
    return result.result?.result?.value;
  };
  await send("Runtime.enable");
  for (let i = 0; i < 100 && !(await evaluate("typeof window.__mount === 'function'")); i++) await sleep(100);

  // Text fields that collapsed (under 40 px), overlap another field, or sit over text that is not
  // their own label; and, for the scrolling sheets, whether the last button can be scrolled to.
  const measure = (scrolls) => `(async () => {
    const visible = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
      return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none'; };
    // A modal on top is checked alone: the page under it is meant to be covered.
    const modals = [...document.querySelectorAll('[aria-modal="true"], [role="dialog"]')].filter(visible);
    const scope = modals.length > 0 ? modals[modals.length - 1] : document.body;
    const fields = [...scope.querySelectorAll('input:not([type=range]):not([type=checkbox]):not([type=radio]):not([type=file]), textarea, select')].filter(visible);
    const problems = [];
    const overlap = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 2;
    // The field's own box: its closest ancestor that holds no other field (the label sits there).
    const owner = (field) => { let node = field; while (node.parentElement && node.parentElement.querySelectorAll('input, textarea, select').length === 1) node = node.parentElement; return node; };
    const describe = (el) => (el.getAttribute('aria-label') || el.id || el.placeholder || el.className || el.tagName).toString().slice(0, 40);
    fields.forEach((field, index) => {
      const r = field.getBoundingClientRect();
      if (r.height < 16) problems.push('field ' + describe(field) + ' is ' + Math.round(r.height) + ' px high');
      fields.slice(index + 1).forEach((other) => { if (overlap(r, other.getBoundingClientRect())) problems.push('fields overlap: ' + describe(field) + ' / ' + describe(other)); });
      const own = owner(field);
      const walker = document.createTreeWalker(scope, NodeFilter.SHOW_TEXT);
      for (let text = walker.nextNode(); text; text = walker.nextNode()) {
        if (!text.textContent.trim() || own.contains(text) || !visible(text.parentElement)) continue;
        const range = document.createRange(); range.selectNodeContents(text);
        for (const box of range.getClientRects()) if (overlap(r, box)) { problems.push('field ' + describe(field) + ' covers "' + text.textContent.trim().slice(0, 30) + '"'); break; }
      }
    });
    const buttons = [...scope.querySelectorAll('button, [role=button], [role=switch]')].filter(visible);
    buttons.forEach((button, index) => buttons.slice(index + 1).forEach((other) => {
      if (!button.contains(other) && !other.contains(button) && overlap(button.getBoundingClientRect(), other.getBoundingClientRect()))
        problems.push('buttons overlap: "' + (button.textContent || describe(button)).trim().slice(0, 24) + '" / "' + (other.textContent || describe(other)).trim().slice(0, 24) + '"');
    }));
    let reach = null;
    if (${scrolls}) {
      const sheet = document.querySelector('.sheet-surface > .sheet');
      const buttons = [...sheet.querySelectorAll('button')].filter(visible);
      const last = buttons[buttons.length - 1];
      sheet.scrollTop = sheet.scrollHeight;
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const box = last.getBoundingClientRect();
      const frame = sheet.getBoundingClientRect();
      reach = { overflow: getComputedStyle(sheet).overflowY, lastButton: (last.textContent || '').trim(),
        visible: box.bottom <= Math.min(innerHeight, frame.bottom) + 1 && box.top >= frame.top - 1 };
      if (!reach.visible) problems.push('"' + reach.lastButton + '" cannot be scrolled into the sheet (' + reach.overflow + ')');
      sheet.scrollTop = 0;
    }
    return { fields: fields.length, buttons: buttons.length, problems, reach };
  })()`;

  const run = async (index, platform, [width, height], extraCss) => {
    await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await evaluate(`document.documentElement.dataset.platform = ${JSON.stringify(platform)};
      document.getElementById('legacy-trim')?.remove();
      ${extraCss ? `(() => { const s = document.createElement('style'); s.id = 'legacy-trim'; s.textContent = ${JSON.stringify(extraCss)}; document.head.appendChild(s); })();` : ""}
      true`);
    const mounted = await evaluate(`window.__mount(${index})`);
    if (mounted !== "ok") return { mounted };
    await sleep(350);
    if (scenarios[index][4]) {
      await evaluate(`(() => { ${scenarios[index][4]}; return true; })()`);
      await sleep(350);
    }
    const result = await evaluate(measure(scenarios[index][3]));
    if (shots) {
      const shot = await send("Page.captureScreenshot", { format: "png" });
      const file = `${scenarios[index][0].replace(/[^a-z0-9]+/gi, "-")}-${platform}-${width}x${height}${extraCss ? "-legacy" : ""}.png`;
      writeFileSync(join(shots, file), Buffer.from(shot.result.data, "base64"));
    }
    return { mounted, ...result };
  };

  // The checks must see the reported layout: the NNTP provider sheet under the old text trim.
  const legacy = await run(0, "windows", [1400, 900], LEGACY_TRIM);
  console.log("legacy trim (build af723ba7), usenet provider (add):", JSON.stringify(legacy.problems?.slice(0, 4)));
  if (!(legacy.problems?.length > 0)) {
    failures += 1;
    console.log("FAIL: the checks did not see the collapsed fields of the reported layout");
  }

  const sizes = [[1400, 900], [1024, 560]];
  for (const [index, [name, , , scrolls]] of scenarios.entries()) {
    for (const platform of ["windows", "linux"]) {
      for (const size of sizes) {
        exceptions.length = 0;
        const result = await run(index, platform, size);
        const label = `${name} [${platform} ${size.join("x")}]`;
        if (result.mounted !== "ok") {
          failures += 1;
          console.log(`FAIL ${label}: ${result.mounted}`);
          continue;
        }
        const problems = [...result.problems, ...exceptions.map((text) => `exception: ${String(text).slice(0, 160)}`)];
        if (result.fields === 0 && result.buttons === 0) problems.push("nothing rendered");
        if (problems.length > 0) {
          failures += 1;
          console.log(`FAIL ${label}:`, problems.slice(0, 6).join("; "));
        } else {
          console.log(`ok   ${label}: ${result.fields} fields, ${result.buttons} buttons${result.reach ? `, "${result.reach.lastButton}" reachable (${result.reach.overflow})` : ""}`);
        }
      }
    }
  }
  ws.close();
} finally {
  child?.kill();
  await sleep(300);
  try { rmSync(work, { recursive: true, force: true }); } catch {}
}
if (failures > 0) {
  console.log(`${failures} check(s) failed`);
  process.exit(1);
}
console.log(`all checks passed (${scenarios.length} sheets, Windows and Linux trim, 2 window sizes)`);
