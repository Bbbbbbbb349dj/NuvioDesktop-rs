// Finds UI text in the Svelte/TS sources that is still hardcoded in English and matches an
// upstream English string from `en.json`. Internal values (route ids, enum-like tokens, etc.)
// belong in `EXCEPTIONS` with a short reason. Run: `node tools/check-hardcoded-ui.mjs`.

import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const en = JSON.parse(
  fs.readFileSync(path.join(root, "apps/desktop/ui/public/i18n/en.json"), "utf8"),
);
const englishValues = new Set();
for (const value of Object.values(en)) {
  if (typeof value === "string") englishValues.add(value);
  else if (value && typeof value === "object") {
    for (const form of Object.values(value)) {
      if (typeof form === "string") englishValues.add(form);
    }
  }
}

// Non-screen values that happen to match an upstream English string. Keep this list small and
// explain each entry; only route/state tokens, icon keys, or similar internal identifiers.
//
// Baseline of the 2026-12-18 i18n coverage audit (docs/audits/2026-12-18-i18n.md): besides
// internal tokens, the list holds the class (b) texts that upstream also shows in hard-coded
// English, kept 1:1. Anything else that matches an upstream string fails the check.
const EXCEPTIONS = [
  // File paths are relative to apps/desktop/ui/src.
  {
    file: "App.svelte",
    values: ["Player", "Streams", "Catalog", "Back", "Exit", "Poster"],
    reason:
      "(b) controller screen contexts: ControllerScreenType tokens and the hard-coded upstream select/back labels (ControllerNavigationHost.kt:70-130); posterShape token",
  },
  {
    file: "lib/controller.svelte.ts",
    values: [
      "Home",
      "Search",
      "Library",
      "Settings",
      "Catalog",
      "Details",
      "Streams",
      "Player",
      "Close",
      "Back",
      "Tabs",
      "Reload",
      "Audio",
      "Subtitles",
    ],
    reason:
      "(b) ControllerScreenType tokens and the controller hint labels upstream hard-codes in English (ControllerHintToolbar.kt:183-262)",
  },
  {
    file: "lib/usenet/usenetApi.ts",
    values: ["AUDIO", "Built-in Usenet", "UNAVAILABLE", "AVAILABLE", "SEASON PACK", "SOURCE"],
    reason:
      "StreamRankingField token stored in sorting profiles (StreamRanking.kt:116); the built-in group's name, untranslated like an addon's (UsenetStreams.kt:13), and the badge names it keeps in English to tell them apart (UsenetStreams.kt:19-25, shown translated by usenetBadgeText); UsenetFailureScope token (UsenetPlatform.kt:35)",
  },
  {
    file: "lib/usenet/rankingEditing.ts",
    values: ["AUDIO"],
    reason: "StreamRankingField token stored in sorting profiles (StreamRanking.kt:116)",
  },
  {
    file: "views/settings/usenet/UsenetSortingPage.svelte",
    values: ["Unknown"],
    reason: "the release quality names the sorting editor shows in English in every language (UsenetSortingPage.kt qualityName)",
  },
  {
    file: "views/settings/PlaybackAudioPage.svelte",
    values: ["7.0"],
    reason: "AudioOutputChannels.settingValue token, shown as the option label as upstream (PlaybackAudioSettings.kt)",
  },
  {
    file: "lib/ControllerHintToolbar.svelte",
    values: ["Player"],
    reason: "ControllerScreenType token",
  },
  {
    file: "lib/collection/folderDetail.ts",
    values: ["TV", "TMDB", "Trakt"],
    reason: "media type token; (b) source tab fallbacks hard-coded upstream (FolderDetailRepository.kt:156,184)",
  },
  {
    file: "lib/collection/sourceEditor.ts",
    values: ["TV"],
    reason: "TmdbCollectionMediaType token stored in the source's mediaType (CollectionModels.kt:96-108)",
  },
  {
    file: "views/settings/CollectionsPage.svelte",
    values: ["TV", "GB", "9715", "420"],
    reason:
      "TmdbCollectionMediaType token; quick-chip filter values (country / watch region code, keyword and company ids) sent to TMDB as upstream (CollectionEditorScreen.kt:1376-1546)",
  },
  {
    file: "lib/home/collectionFolderCard.ts",
    values: ["Poster", "Square"],
    reason: "collection cover shape tokens",
  },
  {
    file: "lib/library/libraryScreen.ts",
    values: ["Saved", "Cloud", "Servers"],
    reason: "LibraryViewMode tokens",
  },
  {
    file: "lib/library/trackingMembership.ts",
    values: ["Trakt", "Simkl", "MDBList"],
    reason: "(b) TrackingProviderId.displayName brand names, not resources upstream",
  },
  {
    file: "views/HomeView.svelte",
    values: ["Off"],
    reason: "AnimatedArtworkMode token",
  },
  {
    file: "views/StreamsPanel.svelte",
    values: ["Stream"],
    reason: "(b) streamLabel fallback hard-coded upstream (StreamModels.kt:55)",
  },
  {
    file: "App.svelte",
    values: ["Home", "Search", "Library", "Settings", "Details", "Sidebar", "Downloads"],
    reason: "Discord RPC snapshot tab/kind tokens and navigation-layout/route identifiers",
  },
  {
    file: "lib/api.ts",
    values: [
      "TMDB",
      "SEARCH",
      "Normal",
      "Cinematic",
      "Card",
      "Wide",
      "Poster",
      "OVERVIEW",
      "Horizontal",
      "List",
      "Usenet",
      "File",
      "Home",
      "Search",
      "Library",
      "Settings",
      "Details",
    ],
    reason: "API enum/type-union/serde tokens and Discord snapshot identifiers",
  },
  {
    file: "lib/home/homeBackdrop.ts",
    values: ["Normal", "Cinematic", "DominantColor", "dominant_color", "dominantcolor", "normal", "cinematic"],
    reason: "MetaScreenBackgroundMode wire/token strings and CSS mode values",
  },
  {
    file: "lib/home/HomeBackdrop.svelte",
    values: ["Normal", "Cinematic", "DominantColor", "dominant_color", "dominantcolor", "normal", "cinematic", "none", "next", "image/png"],
    reason: "Background mode tokens, object-fit tokens and canvas mime type",
  },
  {
    file: "lib/profiles.svelte.ts",
    values: ["Created", "Failed", "LimitReached", "SignInRequired"],
    reason: "ProfileCreationResult enum tokens",
  },
  {
    file: "lib/profiles/rememberedStartup.ts",
    values: ["None", "Enter", "Unlock"],
    reason: "RememberedStartup discriminator tokens",
  },
  {
    file: "SessionRoot.svelte",
    values: ["None", "Enter", "Unlock"],
    reason: "RememberedStartup discriminator tokens",
  },
  {
    file: "lib/cloudLibrary.svelte.ts",
    values: ["Premiumize"],
    reason: "provider brand/display fallback name, not translatable copy",
  },
  {
    file: "lib/controller.svelte.ts",
    values: ["Downloads"],
    reason: "ControllerScreenType token",
  },
  {
    file: "lib/downloads.svelte.ts",
    values: ["Completed", "Failed"],
    reason: "DownloadStatus wire enum values",
  },
  {
    file: "lib/details/DetailRatingsRow.svelte",
    values: ["rating"],
    reason: "internal style/rating token",
  },
  {
    file: "lib/details/DetailSeriesContent.svelte",
    values: ["Horizontal", "List", "Posters", "Text"],
    reason: "MetaEpisodeCardStyle/SeasonViewMode/localStorage state values",
  },
  {
    file: "lib/details/metaScreenSettings.ts",
    values: ["OVERVIEW", "Normal", "Cinematic", "Horizontal", "List"],
    reason: "MetaScreenSectionKey/BackgroundMode/EpisodeCardStyle serialization identifiers",
  },
  {
    file: "lib/home/HomeContinueWatchingSection.svelte",
    values: ["Card", "Wide", "Poster"],
    reason: "ContinueWatchingSectionStyle state values",
  },
  {
    file: "lib/networkStatus.svelte.ts",
    values: ["Unknown"],
    reason: "NetworkCondition state token",
  },
  {
    file: "lib/pluginStreams.ts",
    values: ["Stream"],
    reason: "streamLabel fallback from upstream StreamModels.kt:55, model value not localizable copy",
  },
  {
    file: "lib/profiles/CompactPinEntry.svelte",
    values: ["Backspace", "Delete"],
    reason: "KeyboardEvent.key values",
  },
  {
    file: "lib/profiles/PinEntryDialog.svelte",
    values: ["Backspace", "Delete"],
    reason: "KeyboardEvent.key values",
  },
  {
    file: "lib/servers/PlexSignInSheet.svelte",
    values: ["SERVERS", "PIN"],
    reason: "internal step state values",
  },
  {
    file: "lib/servers/SiloSignInSheet.svelte",
    values: ["PIN", "UNAVAILABLE"],
    reason: "internal phase/step state values",
  },
  {
    file: "lib/settingsSearch.ts",
    values: ["Player", "Audio", "Subtitles", "Video"],
    reason: "internal section id segments; visible titles come from pageTitle()",
  },
  {
    file: "lib/theme.ts",
    values: ["Sidebar", "Always", "Off"],
    reason: "DesktopNavigationLayout/AnimatedArtworkMode persisted union values",
  },
  {
    file: "lib/trailer/TrailerPlayer.svelte",
    values: ["Space"],
    reason: "KeyboardEvent.code value",
  },
  {
    file: "views/DetailsView.svelte",
    values: ["Normal", "List", "Cinematic", "Horizontal", "TMDB", "ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"],
    reason: "background/card/more-like-this serialized mode values",
  },
  {
    file: "views/HomeView.svelte",
    values: ["Card"],
    reason: "Continue Watching layout style value",
  },
  {
    file: "views/DownloadsView.svelte",
    values: ["Completed", "Failed"],
    reason: "DownloadStatus comparison values",
  },
  {
    file: "views/LibraryView.svelte",
    values: ["Saved", "Cloud", "Servers", "Usenet", "File"],
    reason: "sourceMode/cloud type enum values",
  },
  {
    file: "views/settings/ContinueWatchingPage.svelte",
    values: ["Card", "Wide", "Poster"],
    reason: "STYLES enum/preview comparison values",
  },
  {
    file: "views/settings/DebridSettingsPage.svelte",
    values: ["AUDIO"],
    reason: "SortProfile enum literal/value/comparison",
  },
  {
    file: "views/settings/MetaScreenSettingsPage.svelte",
    values: ["Horizontal"],
    reason: "MetaEpisodeCardStyle enum comparison in preview",
  },
  {
    file: "views/settings/PosterCardStylePage.svelte",
    values: ["Always", "Off"],
    reason: "animatedArtworkMode enum values paired with labelKeys",
  },
  {
    file: "views/settings/TrackingSettingsPage.svelte",
    values: ["TMDB"],
    reason: "MoreLikeThisSource enum value paired with labelKey",
  },
  {
    file: "views/SettingsView.svelte",
    values: ["Sidebar"],
    reason: "DesktopNavigationLayout token",
  },
];

function exceptionReason(file, value) {
  const rel = path.relative(path.join(root, "apps/desktop/ui/src"), file).replace(/\\/g, "/");
  const found = EXCEPTIONS.find(
    (entry) =>
      entry.file === rel &&
      (entry.value === value || (entry.values ?? []).includes(value)),
  );
  return found?.reason ?? null;
}

function stripNoise(source) {
  // Preserve line count so reported lines stay useful.
  const blank = (text) => text.replace(/[^\n]/g, " ");
  let result = source.replace(/<style[\s\S]*?<\/style>/g, blank);
  result = result.replace(/<!--[\s\S]*?-->/g, blank);
  // Strip // and /* */ comments outside quoted strings (simple scanner).
  let out = "";
  let i = 0;
  let quote = null;
  while (i < result.length) {
    const ch = result[i];
    const next = result[i + 1];
    if (quote) {
      out += ch;
      if (ch === "\\") {
        out += next ?? "";
        i += 2;
        continue;
      }
      if (ch === quote) quote = null;
      i++;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === "`") {
      quote = ch;
      out += ch;
      i++;
      continue;
    }
    if (ch === "/" && next === "/") {
      while (i < result.length && result[i] !== "\n") {
        out += " ";
        i++;
      }
      continue;
    }
    if (ch === "/" && next === "*") {
      out += "  ";
      i += 2;
      while (i < result.length && !(result[i] === "*" && result[i + 1] === "/")) {
        out += result[i] === "\n" ? "\n" : " ";
        i++;
      }
      if (i < result.length) {
        out += "  ";
        i += 2;
      }
      continue;
    }
    out += ch;
    i++;
  }
  return out;
}

function lineOf(source, index) {
  return source.slice(0, index).split("\n").length;
}

function walk(directory) {
  const files = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const filePath = path.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...walk(filePath));
    else if (/\.(svelte|ts)$/.test(entry.name) && !entry.name.endsWith(".d.ts")) {
      files.push(filePath);
    }
  }
  return files;
}

const srcRoot = path.join(root, "apps/desktop/ui/src");
const findings = [];
for (const file of walk(srcRoot)) {
  if (path.relative(srcRoot, file).replace(/\\/g, "/") === "lib/i18n.svelte.ts") continue;
  const raw = fs.readFileSync(file, "utf8");
  const source = stripNoise(raw);
  const seen = new Set();
  const record = (value, index) => {
    if (!englishValues.has(value)) return;
    if (value.length < 2) return;
    const key = `${index}:${value}`;
    if (seen.has(key)) return;
    seen.add(key);
    const reason = exceptionReason(file, value);
    if (reason) return;
    findings.push({
      file: path.relative(srcRoot, file).replace(/\\/g, "/"),
      line: lineOf(source, index),
      value,
    });
  };

  // Quoted literals in scripts, template expressions and attributes.
  const literalRe = /"((?:[^"\\\n]|\\.)*)"|'((?:[^'\\\n]|\\.)*)'/g;
  for (const match of source.matchAll(literalRe)) {
    const rawValue = match[1] ?? match[2];
    const value = rawValue
      .replace(/\\n/g, "\n")
      .replace(/\\t/g, "\t")
      .replace(/\\"/g, '"')
      .replace(/\\'/g, "'")
      .replace(/\\\\/g, "\\");
    record(value, match.index);
  }

  // Static template text nodes.
  if (file.endsWith(".svelte")) {
    const masked = source.replace(/<script[\s\S]*?<\/script>/g, (m) =>
      m.replace(/[^\n]/g, " "),
    );
    const textRe = />([^<>{}]+)</g;
    for (const match of masked.matchAll(textRe)) {
      const text = match[1].trim().replace(/\s+/g, " ");
      record(text, match.index);
    }
  }
}

const byFile = new Map();
for (const finding of findings) {
  if (!byFile.has(finding.file)) byFile.set(finding.file, []);
  byFile.get(finding.file).push(finding);
}
const ordered = [...byFile.entries()].sort((a, b) => b[1].length - a[1].length);
for (const [file, items] of ordered) {
  console.log(`${items.length}\t${file}`);
}
console.log(`hardcoded UI matches: ${findings.length} in ${byFile.size} files`);
if (process.argv.includes("--details")) {
  for (const finding of findings) {
    console.log(`${finding.file}:${finding.line}\t${JSON.stringify(finding.value)}`);
  }
}
if (findings.length > 0) process.exitCode = 1;
