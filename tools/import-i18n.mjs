// Imports the NuvioDesktop Compose string resources (`3bc13a527`) into the desktop UI JSON
// dictionaries (`apps/desktop/ui/public/i18n/<language>.json`).
//
// Usage: node tools/import-i18n.mjs [upstreamRepoPath] [commit] [language]

import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const upstream = process.argv[2] ?? resolve("..", "NuvioDesktop");
const commit = process.argv[3] ?? "9419c682c";
const onlyLanguage = process.argv[4] ?? null;

const LANGUAGES = {
  ar: "values-ar",
  bn: "values-bn",
  bg: "values-bg",
  hr: "values-hr",
  cs: "values-cs",
  nl: "values-nl",
  en: "values",
  fr: "values-fr",
  de: "values-de",
  el: "values-el",
  he: "values-he",
  hu: "values-hu",
  id: "values-id",
  it: "values-it",
  pl: "values-pl",
  "pt-BR": "values-pt-rBR",
  pt: "values-pt",
  ro: "values-ro",
  ru: "values-ru",
  sk: "values-sk",
  es: "values-es",
  tr: "values-tr",
  uk: "values-uk",
  ur: "values-ur",
  nb: "values-nb",
  ja: "values-ja",
  vi: "values-vi",
  zh: "values-zh",
  "zh-Hant": "values-b+zh+Hant",
  ta: "values-ta",
};

function gitShow(path) {
  try {
    return execFileSync("git", ["show", `${commit}:${path}`], {
      cwd: upstream,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    });
  } catch {
    return null;
  }
}

function gitList(directory) {
  try {
    return execFileSync(
      "git",
      ["ls-tree", "--name-only", commit, `composeApp/src/commonMain/composeResources/${directory}/`],
      { cwd: upstream, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
    )
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.endsWith(".xml"));
  } catch {
    return [];
  }
}

function decodeXml(value) {
  let text = value;
  const numeric = /&#(x?)([0-9a-fA-F]+);/g;
  text = text.replace(numeric, (_, hex, digits) =>
    String.fromCodePoint(Number.parseInt(digits, hex ? 16 : 10)),
  );
  text = text
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, "&");
  // Compose resources use XML; Android-style backslash escapes appear in a few strings.
  text = text
    .replace(/\\'/g, "'")
    .replace(/\\"/g, '"')
    .replace(/\\n/g, "\n")
    .replace(/\\t/g, "\t")
    .replace(/\\u([0-9a-fA-F]{4})/g, (_, hex) =>
      String.fromCharCode(Number.parseInt(hex, 16)),
    );
  return text;
}

function parseStrings(xml) {
  const result = {};
  const stringPattern = /<string\s+name="([^"]+)"[^>]*>([\s\S]*?)<\/string>/g;
  for (const match of xml.matchAll(stringPattern)) {
    result[match[1]] = decodeXml(match[2]);
  }
  const pluralPattern = /<plurals\s+name="([^"]+)"[^>]*>([\s\S]*?)<\/plurals>/g;
  for (const match of xml.matchAll(pluralPattern)) {
    const forms = {};
    const itemPattern = /<item\s+quantity="([^"]+)"[^>]*>([\s\S]*?)<\/item>/g;
    for (const item of match[2].matchAll(itemPattern)) {
      forms[item[1]] = decodeXml(item[2]);
    }
    result[match[1]] = forms;
  }
  return result;
}

// Port-only English strings with no upstream key, kept by every regeneration; the other locales
// fall back to English. Each one is recorded in PARITY_LEDGER.md.
const PORT_ONLY_EN = {
  // Destructive operations audit fixes (2026-12-18): sign-out / account deletion confirmations.
  settings_account_downloads_deleted_warning: "The downloaded videos on this device will be deleted.",
};

// English strings upstream added after the reference commit (`1e3982b6a`, PR #1221) and the port
// already uses. No locale translates them yet. Drop this once the reference includes them.
const NEWER_UPSTREAM_EN = {
  settings_advanced_section_window_behavior: "WINDOW BEHAVIOR",
  settings_advanced_close_to_tray: "Close to system tray",
  settings_advanced_close_to_tray_description:
    "Keep Nuvio running in the Windows system tray when you close its window.",
  desktop_tray_open: "Open Nuvio",
  desktop_tray_quit: "Quit Nuvio",
  // `7ecfd69ec`, PR #3007.
  settings_mdb_rating_order_description:
    "First 3 enabled and available ratings are shown on the home hero. Drag the handle to change their order.",
  settings_mdb_rating_reorder: "Reorder rating provider",
  // Library statuses (PR #3021).
  library_added_toast: "Added to library",
  library_added_to_status: "Added to %1$s",
  library_removed_toast: "Removed from library",
  // `7ecfd69ec`, PRs #2844 and #3055.
  settings_tracking_completion_title: "Watched threshold",
  settings_tracking_completion_subtitle:
    "Playback percentage required to mark a title as watched. End-credits markers take priority when available.",
  settings_tracking_completion_value: "%1$s%",
  settings_debrid_formatter_detailed_title: "Detailed preset",
  settings_debrid_formatter_detailed_subtitle: "Fill both templates with one line for each kind of detail: title, source, audio and languages, size, service, indexer and group.",
  settings_debrid_formatter_detailed_action: "Apply",
  settings_debrid_format_server_results: "Use for media servers",
  settings_debrid_format_server_results_description: "Show media server results with these templates instead of their usual details.",
  usenet_stream_formatter: "Use Debrid formatting",
  usenet_stream_formatter_description: "Show each result with the templates from Connected Services → Formatting, like Debrid sources, instead of its usual details.",
};

const outDir = resolve("apps/desktop/ui/public/i18n");
mkdirSync(outDir, { recursive: true });

for (const [code, directory] of Object.entries(LANGUAGES)) {
  if (onlyLanguage !== null && code !== onlyLanguage) continue;
  const files = gitList(directory).sort();
  const strings = {};
  for (const file of files) {
    const xml = gitShow(file);
    if (xml) Object.assign(strings, parseStrings(xml));
  }
  if (code === "en") Object.assign(strings, PORT_ONLY_EN, NEWER_UPSTREAM_EN);
  writeFileSync(
    resolve(outDir, `${code}.json`),
    `${JSON.stringify(strings, null, 0)}\n`,
    "utf8",
  );
  console.log(`${code}: ${Object.keys(strings).length} strings`);
}
