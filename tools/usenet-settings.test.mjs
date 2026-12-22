// Built-in Usenet settings against upstream NuvioDesktop 5e5ed53cd (`UsenetSettingsPage.kt`,
// `UsenetSourceSheets.kt`, `UsenetNoticeDialog.kt`, `IntegrationsSettingsPage.kt`,
// `SettingsModels.kt`, `SettingsSearch.kt`, `LicensesAttributionsPage.kt`), plus the no-presets
// rule: configuration stays strictly generic.
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ui = path.join(root, "apps/desktop/ui/src");
const read = (file) => fs.readFileSync(path.join(ui, file), "utf8");
const page = () => read("views/settings/usenet/UsenetSettingsPage.svelte");

function filesUnder(dir, extensions) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...filesUnder(full, extensions));
    else if (extensions.some((ext) => entry.name.endsWith(ext))) out.push(full);
  }
  return out;
}

test("Usenet is listed in Integrations directly after Debrid, where an engine runs", () => {
  const view = read("views/SettingsView.svelte");
  const debrid = view.indexOf('onclick={() => openPage("debrid")}');
  const usenet = view.indexOf('onclick={() => openPage("usenet")}');
  assert.ok(debrid > 0 && usenet > debrid, "Usenet row follows Debrid");
  // `UsenetRepository.isSupported`, which in the port also needs the engine file (RUS-02).
  assert.match(view, /const usenetAvailable = \$derived\(usenetSupported\(\)\);/);
  assert.match(view.slice(debrid, usenet), /\{#if usenetAvailable\}/);
  assert.match(view, /id: "usenet",\s*titleKey: "compose_settings_page_usenet",\s*category: "services",\s*parent: "integrations"/);
  for (const sub of ["usenet", "usenetSorting", "usenetDiagnostics", "usenetStats"]) {
    assert.match(view, new RegExp(`\\{:else if page === "${sub}" && usenetAvailable\\}`));
  }
  assert.match(view, /\(!usenetAvailable &&\s*\(target === "usenet"/);
  assert.match(view, /usenetSupported: usenetAvailable/);
  const search = read("lib/settingsSearch.ts");
  assert.match(
    search,
    /if \(APP_FEATURE_POLICY\.usenetEnabled && options\.usenetSupported\) \{\s*addPage\("usenet", "usenet", pageTitle\("usenet"\), t\("settings_integrations_usenet_description"\)\)/,
  );
});

test("Usenet is hidden everywhere when this build has no engine (RUS-02)", () => {
  const store = read("lib/usenet/usenet.svelte.ts");
  assert.match(store, /APP_FEATURE_POLICY\.usenetEnabled && current\?\.supported === true/);
  const panel = read("views/StreamsPanel.svelte");
  assert.match(panel, /\(streamIsUsenet\(stream\) && usenetSupported\(\)\) \|\|/);
  assert.match(panel, /void ensureUsenetLoaded\(\)/);
  const licences = read("views/settings/LicensesAttributionsPage.svelte");
  assert.match(licences, /\.\.\.\(usenetSupported\(\)\s*\?/);
  assert.match(read("views/settings/AddonsPage.svelte"), /!state\?\.supported/);
  assert.match(read("views/settings/PlaybackStreamsPage.svelte"), /usenet\.state\?\.supported &&/);
});

test("the first switch-on in a profile asks first and remembers the answer", () => {
  const source = page();
  assert.match(source, /if \(value && !sources\.firstUseAccepted\) showNotice = true;/);
  assert.match(source, /enabled: true, firstUseAccepted: true/);
  const notice = read("lib/usenet/UsenetNoticeDialog.svelte");
  assert.match(notice, /t\("usenet_notice_title"\)/);
  assert.match(notice, /t\("usenet_notice_body"\)/);
  assert.match(notice, /t\("usenet_notice_turn_on"\)/);
});

test("the page keeps upstream's sections, choices and order", () => {
  const source = page();
  const order = [
    "usenet_sources_title",
    "usenet_section_providers",
    "usenet_section_indexers",
    "usenet_section_search",
    "usenet_ranking_title",
    "usenet_min_resolution",
    "usenet_max_size",
    "usenet_max_age",
    "usenet_result_limit",
    "usenet_indexer_results",
    "usenet_exclude_low_quality",
    "usenet_exclude_full_disc",
    "usenet_indexer_fallback",
    "usenet_hide_duplicates",
    "usenet_show_release_names",
    "usenet_available_first",
    "usenet_progressive_results",
    "usenet_section_playback",
    "usenet_fallback",
    "usenet_profile",
    "usenet_connections",
    "usenet_read_ahead",
    "usenet_fast_mkv",
    "usenet_fast_nzb",
    "usenet_cache_nzb",
    "usenet_prefetch_results",
    "usenet_prewarm",
    "usenet_self_hosted",
    "usenet_hole_filling",
    "usenet_search_user_agent",
    "usenet_download_user_agent",
  ];
  let last = -1;
  for (const key of order) {
    const at = source.indexOf(`t("${key}")`, last + 1);
    assert.ok(at > last, `${key} after the previous row`);
    last = at;
  }
  assert.match(source, /const MIN_RESOLUTIONS = \[0, 480, 720, 1080, 2160\];/);
  assert.match(source, /const MAX_SIZES_GB = \[0, 2, 5, 10, 20, 40, 80\];/);
  assert.match(source, /const MAX_AGES_DAYS = \[0, 30, 90, 365, 1000, 3000\];/);
  assert.match(source, /const RESULT_LIMITS = \[25, 50, 100, 200, 500, UNLIMITED_RESULTS\];/);
  assert.match(source, /const MAX_CONNECTIONS = \[0, 10, 20, 30, 50, 100\];/);
  assert.match(source, /const READ_AHEAD_SEGMENTS = \[0, 2, 4, 8, 16, 24, 32, 48, 64, 96, 128, 256, 512\];/);
});

test("the sheets edit credentials in secret fields and test before saving", () => {
  const provider = read("views/settings/usenet/UsenetProviderSheet.svelte");
  assert.match(provider, /bind:value=\{password\} label=\{t\("usenet_provider_password"\)\} secret/);
  assert.match(provider, /if \(value && port === "119"\) port = "563";/);
  assert.match(provider, /usenetTestProvider\(provider, allowPrivateNetwork\)/);
  const indexer = read("views/settings/usenet/UsenetIndexerSheet.svelte");
  assert.match(indexer, /bind:value=\{apiKey\} label=\{t\("usenet_indexer_key"\)\} secret/);
  assert.match(indexer, /initial\.apiPath \|\| \(existing == null \? DEFAULT_API_PATH : ""\)/);
  assert.match(indexer, /const FETCH_CHOICES: \(number \| null\)\[\] = \[null, \.\.\.INDEXER_RESULT_CHOICES, 0\];/);
});

test("no Usenet presets: no service hosts, URLs or lists in the Usenet code", () => {
  const files = [
    ...filesUnder(path.join(ui, "lib/usenet"), [".ts", ".svelte"]),
    ...filesUnder(path.join(ui, "views/settings/usenet"), [".svelte"]),
    ...filesUnder(path.join(root, "crates/nuvio-engines/src/usenet"), [".rs"]),
    path.join(root, "apps/desktop/src-tauri/src/usenet.rs"),
    path.join(root, "apps/desktop/src-tauri/src/usenet_storage.rs"),
  ];
  // Only reserved names (RFC 2606 / RFC 6761) and loopback may appear in examples and tests.
  // The engine's loopback patterns escape their dots.
  const allowed = /^(?:[a-z0-9-]+\.)*(?:example|invalid|test|localhost)\.?$|^127(?:\\?\.0){2}\\?\.1$|^\[::1\]$/i;
  // The one exception, by the user's decision of 2026-12-19 to port the provider tuner 1:1:
  // upstream's `TEST_NZB_URL` constant, on its own line of the tuner and nowhere else.
  const tuner = path.join(root, "crates/nuvio-engines/src/usenet/nntp/tuner.rs");
  const testNzb = /^pub const TEST_NZB_URL: &str = "https:\/\/[^"\s]+";$/gm;
  assert.equal([...fs.readFileSync(tuner, "utf8").matchAll(testNzb)].length, 1, "the tuner keeps upstream's TEST_NZB_URL");
  for (const file of files) {
    let source = fs.readFileSync(file, "utf8");
    if (file === tuner) source = source.replace(testNzb, "");
    for (const match of source.matchAll(/\b(?:https?|nntps?):\/\/([^\s/"'`?#)]+)/g)) {
      const authority = match[1].split("@").pop();
      const host = authority.startsWith("[") ? authority.slice(0, authority.indexOf("]") + 1) : authority.split(":")[0];
      // Placeholders and single labels (no public name) are not services.
      if (host.includes("{") || host.includes("$") || !/[.:]/.test(host)) continue;
      assert.ok(allowed.test(host), `${path.relative(root, file)} names the host ${host}`);
    }
  }
});

test("built-in Usenet sits among the addons as BuiltInUsenetOrder places it", async () => {
  const { stripTypeScriptTypes } = await import("node:module");
  const source = stripTypeScriptTypes(read("lib/usenet/usenetOrder.ts")).replace(/export /g, "");
  const { usenetIndex, moveUsenetRow } = new Function(`${source}; return { usenetIndex, moveUsenetRow };`)();
  const addons = ["https://a.example/", "https://b.example", "https://c.example"];
  assert.equal(usenetIndex(addons, null), 3);
  assert.equal(usenetIndex(addons, ["HTTPS://B.example/"]), 2);
  assert.equal(usenetIndex(addons, ["https://gone.example"]), 0);
  assert.deepEqual(moveUsenetRow(["a", "b"], 2, null, -1), { addonUrls: ["a", "b"], addonsAbove: ["a"] });
  assert.deepEqual(moveUsenetRow(["a", "b"], 1, "b", -1), { addonUrls: ["a", "b"], addonsAbove: ["a", "b"] });
  assert.equal(moveUsenetRow(["a", "b"], 0, null, -1), null);
  const page = read("views/settings/AddonsPage.svelte");
  assert.match(page, /if \(enabled && !usenetSources\.firstUseAccepted\) showUsenetNotice = true;/);
  assert.match(page, /sources\.providers\.length > 0 && sources\.indexers\.length > 0 \? sources : null/);
  assert.match(page, /onCommit: \(from, to\) => \{\s*void reorderRows\(from, to\);/);
});

test("a built-in release is kept for reuse by its NZB and shown lists follow outcomes", () => {
  const panel = read("views/StreamsPanel.svelte");
  // `UsenetPlayback.rememberForReuse` on auto-play and on a manual play, never the engine link.
  assert.match(panel, /if \(streamIsUsenet\(selected\)\) void rememberUsenetForReuse\(selected\);\s*else void saveLinkForReuse\(stream, sourceUrl\);/);
  assert.match(panel, /if \(saveForReuse\) void rememberUsenetForReuse\(opened\.current\);/);
  // `prepareWithFallback` on a manual play, over the releases shown after it.
  assert.match(panel, /usenetPrepareWithFallback\(\s*requestId,[\s\S]*?filteredGroups\.flatMap\(\(group\) => group\.streams\)/);
  assert.match(panel, /usenetFallbackMessage = usenetNextReleaseMessage\(payload\.attempt, payload\.reason\)/);
  // `restoreForReuse`: a kept NZB opens again in the engine, and is forgotten when it fails.
  assert.match(panel, /if \(cached\.nzbUrl\?\.trim\(\)\) \{\s*await openRestoredUsenet\(cached\);\s*return false;/);
  assert.match(panel, /void streamLinkCacheRemove\(linkCacheTarget\(\)\)/);
  // `outcomeChanges`: the built-in group is arranged again on screen.
  assert.match(panel, /listen\(EVENT_USENET_OUTCOMES, \(\) => void arrangeUsenetOutcomes\(\)\)/);
});

test("fallback messages word the reason, the attempt and exhaustion as upstream", async () => {
  const { stripTypeScriptTypes } = await import("node:module");
  const strings = JSON.parse(fs.readFileSync(new URL("../apps/desktop/ui/public/i18n/en.json", import.meta.url), "utf8"));
  const format = (text, args) => text.replace(/%(\d+)\$[sd]/g, (_, index) => String(args[Number(index) - 1]));
  const t = (key, ...args) => format(typeof strings[key] === "string" ? strings[key] : key, args);
  const source = stripTypeScriptTypes(read("lib/usenet/usenetText.ts"))
    .replace(/^import[\s\S]*?;\n/gm, "")
    .replace(/export /g, "");
  const api = { usenetNextReleaseMessage: null, usenetFailureMessage: null };
  const fns = new Function(
    "t",
    "localizeMessage",
    "USENET_BADGE_AVAILABLE",
    "USENET_BADGE_SEASON_PACK",
    "USENET_BADGE_UNAVAILABLE",
    `${source}; return { usenetNextReleaseMessage, usenetFailureMessage };`,
  )(t, (text) => text.replace(/\u0002([^\u0002\u0003]*)\u0003/g, (_, body) => t(...body.split("\u001f"))), "AVAILABLE", "SEASON PACK", "UNAVAILABLE");
  Object.assign(api, fns);
  assert.equal(
    api.usenetNextReleaseMessage(2, { key: "usenet_reason_missing_article", text: null }),
    "Articles missing on your providers. Trying next release (attempt 2)…",
  );
  assert.equal(api.usenetNextReleaseMessage(1, null), "Trying next release (attempt 1)…");
  assert.equal(
    api.usenetFailureMessage({ message: "\u0002usenet_preparation_timed_out\u0003", failure: null }),
    "The Usenet stream could not be opened: Usenet source preparation timed out",
  );
  assert.equal(
    api.usenetFailureMessage({ exhausted: true, lastFailure: { message: "x", failure: "invalid-article" }, budgetExhausted: false }),
    `${strings.usenet_fallback_exhausted}\n${strings.usenet_error_damaged_parts}`,
  );
  assert.equal(
    api.usenetFailureMessage({ exhausted: true, lastFailure: null, budgetExhausted: true }),
    `${strings.usenet_fallback_exhausted}\n${strings.usenet_preparation_budget_exhausted}`,
  );
});

test("the provider tuner names the saved provider and follows ProviderTuneDialog", () => {
  const api = read("lib/usenet/usenetApi.ts");
  // Only the provider's id and the run cross to the backend, which reads the stored credentials (RUS-04).
  assert.match(api, /invoke<TuneOutcome \| null>\("usenet_tune_provider", \{ providerId, run \}\)/);
  assert.match(api, /invoke<void>\("usenet_tune_stop", \{ run \}\)/);
  const dialog = read("views/settings/usenet/UsenetProviderTuneDialog.svelte");
  assert.match(dialog, /usenetTuneProvider\(provider\.id, run\)/);
  assert.doesNotMatch(dialog, /password|username/);
  // Nothing is saved until Apply, which stores the measured port, TLS and allowance.
  assert.match(dialog, /port: result\.port,\s*tls: result\.tls,\s*connections: result\.connections,/);
  assert.match(dialog, /onDismissRequest=\{\(\) => \(running \? stop\(\) : onDismiss\(\)\)\}/);
  assert.match(dialog, /\{#if running\}[\s\S]*?usenet_provider_tune_stop[\s\S]*?\{:else if canApply\}[\s\S]*?usenet_provider_tune_apply[\s\S]*?\{:else if outcome != null \|\| stopped\}[\s\S]*?usenet_provider_tune_again[\s\S]*?\{:else\}[\s\S]*?usenet_provider_tune_start/);
  const sheet = read("views/settings/usenet/UsenetProviderSheet.svelte");
  // Tuning measures the saved provider, so it is offered once the provider exists.
  assert.match(sheet, /\{#if existing != null\}\s*<button type="button" class="outlined" disabled=\{testing\} onclick=\{\(\) => \(tuning = true\)\}>/);
  assert.match(sheet, /usenet\.state\?\.sources\.providers\.find\(\(saved\) => saved\.id === initial\.id\)/);
  const strings = JSON.parse(fs.readFileSync(new URL("../apps/desktop/ui/public/i18n/en.json", import.meta.url), "utf8"));
  for (const key of [...dialog.matchAll(/t\("(usenet_provider_tune[a-z_]*)"/g)].map((match) => match[1])) {
    assert.equal(typeof strings[key], "string", key);
  }
});

test("the source sheets scroll like verticalScroll and keep their rows whole (TST-25)", () => {
  for (const file of ["UsenetProviderSheet.svelte", "UsenetIndexerSheet.svelte"]) {
    const source = read(`views/settings/usenet/${file}`);
    const rule = source.slice(source.indexOf("  .sheet {"), source.indexOf("}", source.indexOf("  .sheet {")));
    assert.match(rule, /overflow-y: auto;/, `${file}: the column scrolls`);
    assert.match(rule, /min-height: 0;/, `${file}: the column may be shorter than its rows`);
    assert.match(source, /\.sheet > \* \{\s*flex-shrink: 0;/, `${file}: rows never shrink`);
  }
  // A text field at any depth keeps its line whole under the Windows and Linux text trim.
  const css = read("app.css");
  assert.match(
    css,
    /:root:is\(\[data-platform="linux"\], \[data-platform="windows"\]\) :has\(:is\(input, textarea, select\)\) \{\s*text-box: normal;/,
  );
});
