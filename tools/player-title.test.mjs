import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

// `PlayerLaunch(title = launch.title)` / `PlayerScreenArgs.title`: the series name, also for an
// episode, on every launch and in-player switch; the episode goes to `episodeText`
// (`PlayerScreenRuntimeUi.kt:221-230`, `S1 E1 • <episode title>`, empty without an episode title).
test("TST-04: player launches send the series name as the HUD title", () => {
  const panel = read("apps/desktop/ui/src/views/StreamsPanel.svelte");
  assert.match(panel, /const playerTitle = title;/);
  for (const file of ["episodes.rs", "sources.rs", "next_episode_auto_play.rs"]) {
    const source = read(`apps/desktop/src-tauri/src/player_host/${file}`);
    assert.doesNotMatch(source, /title = Some\(match/, `${file}: no episode code in the title`);
    assert.doesNotMatch(source, /title: Some\(format!\(/, `${file}: no "series — episode" title`);
  }
  const host = read("apps/desktop/src-tauri/src/player_host.rs");
  assert.match(host, /`episodeText`: only with a season, an episode and a title\./);
});
