// TST-13: the pause overlay's description. The HUD (`controls.js`, byte-identical to upstream)
// shows `pauseOverlayDescription`; the host sets it to `activePauseDescription ?: activeStreamSubtitle`
// (`PlayerScreenRuntimeUi.kt:345`), and every launch carries the description upstream gives it.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("the host falls back to the stream subtitle when the description is missing", () => {
  const host = read("apps/desktop/src-tauri/src/player_host.rs");
  assert.match(host, /pause_overlay_description: pause_overlay_description\(progress\.as_ref\(\)\)/);
  assert.match(host, /\.pause_description\s*\.clone\(\)\s*\.or_else\(\|\| progress\.last_stream_subtitle\.clone\(\)\)/);
});

test("a download opened from Details or Continue Watching keeps the launch's description", () => {
  const downloads = read("apps/desktop/ui/src/lib/downloads.svelte.ts");
  assert.match(downloads, /pauseDescription\?: string \| null;/);
  assert.match(downloads, /pauseDescription: options\.pauseDescription \?\? null,/);
  const streams = read("apps/desktop/ui/src/views/StreamsPanel.svelte");
  assert.match(
    streams,
    /openDownloadedItem\(downloaded, \{\s*startFromBeginning,\s*pauseDescription: episode \? episode\.overview : meta\.description,\s*\}\)/,
  );
  // Every StreamsPanel launch sends the same description (`StreamDestination.kt:96`).
  const launches = streams.match(/pauseDescription: episode \? episode\.overview : meta\.description/g) ?? [];
  assert.equal(launches.length, 3);
});
