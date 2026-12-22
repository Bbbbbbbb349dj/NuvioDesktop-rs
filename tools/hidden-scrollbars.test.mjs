// Static guard: Compose Desktop draws no scrollbar unless the code adds one, so the port must only
// show the scrollbars upstream (9419c682c) adds explicitly:
//   - `ShelfRow(showScrollbar = true)` only on the episode rail (`DetailSeriesContent.kt:761-763`);
//     every other shelf (Home `ShelfComponents.kt:152`, cast, comments, trailers, seasons) uses
//     the default `showScrollbar = false` (`ShelfRow.kt:51`).
//   - `NuvioDesktopVerticalScrollbar` on `NuvioScreen` (Home/Search/Library, `Components.kt:123`),
//     Catalog, MetaDetails, Person, TmdbEntityBrowse, Settings and Streams.
// Every other scroll area (native WebView2 scrollbars included) must stay hidden.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const src = join(root, "apps/desktop/ui/src");

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, out);
    else if (/\.(svelte|css|ts)$/.test(name)) out.push(path);
  }
  return out;
}

const files = walk(src).map((path) => ({
  path: relative(src, path).replaceAll("\\", "/"),
  text: readFileSync(path, "utf8"),
}));

test("only the episode rail shows the horizontal shelf scrollbar", () => {
  const users = [];
  for (const { path, text } of files) {
    if (path === "lib/ShelfRow.svelte") continue;
    for (const match of text.matchAll(/<ShelfRow\b[^>]*>/gs)) {
      if (/\bshowScrollbar\b(?!\s*=\s*\{?\s*false)/.test(match[0])) {
        const rowClass = /rowClass="([^"]*)"/.exec(match[0])?.[1] ?? "";
        users.push(`${path} ${rowClass}`);
      }
    }
  }
  assert.deepEqual(users, ["lib/details/DetailSeriesContent.svelte scroll-row episodes"]);
  const shelfRow = files.find((file) => file.path === "lib/ShelfRow.svelte").text;
  assert.match(shelfRow, /showScrollbar = false,/, "ShelfRow keeps upstream's default of no scrollbar");
});

test("DesktopHorizontalScrollbar is only drawn through ShelfRow", () => {
  const users = files
    .filter(({ text }) => /<DesktopHorizontalScrollbar\b/.test(text))
    .map(({ path }) => path);
  assert.deepEqual(users, ["lib/ShelfRow.svelte"]);
});

test("vertical scrollbars only overlay the screens where upstream draws one", () => {
  const users = files
    .filter(({ text }) => /<NuvioDesktopVerticalScrollbar\b/.test(text))
    .map(({ path }) => path)
    .sort();
  assert.deepEqual(users, [
    "App.svelte",
    "views/DetailsView.svelte",
    "views/DownloadsView.svelte",
    "views/EntityBrowseView.svelte",
    "views/PersonView.svelte",
    "views/SettingsView.svelte",
    "views/StreamsPanel.svelte",
  ]);
});

test("native scrollbars stay hidden everywhere", () => {
  const css = files.find((file) => file.path === "app.css").text;
  assert.match(css, /\*\s*\{\s*scrollbar-width:\s*none;\s*\}/, "app.css hides every native scrollbar");
  const offenders = [];
  for (const { path, text } of files) {
    for (const match of text.matchAll(/scrollbar-width:\s*([a-z-]+)/g)) {
      if (match[1] !== "none") offenders.push(`${path}: scrollbar-width: ${match[1]}`);
    }
    for (const match of text.matchAll(/scrollbar-(gutter|color):/g)) {
      offenders.push(`${path}: scrollbar-${match[1]}`);
    }
    // A styled `::-webkit-scrollbar` (any rule other than `display: none`) would draw a bar.
    for (const match of text.matchAll(/::-webkit-scrollbar[\w-]*\s*\{([^}]*)\}/g)) {
      if (!/^\s*display:\s*none;?\s*$/.test(match[1])) offenders.push(`${path}: ${match[0].trim()}`);
    }
  }
  assert.deepEqual(offenders, []);
});
