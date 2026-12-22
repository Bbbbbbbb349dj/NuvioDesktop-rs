// TST-09: the external player settings as `PlayerSettingsRepository` publishes them on desktop,
// and setters that write only their own value.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { effectivePlayerSettings } from "../apps/desktop/ui/src/lib/externalPlayerSettings.ts";

const ui = resolve(import.meta.dirname, "../apps/desktop/ui/src");
const vlc = { id: "vlc", name: "VLC", supportsPlaybackOptions: true, supportedHeaders: ["user-agent"] };
const wmp = { id: "app-1", name: "Windows Media Player", supportsPlaybackOptions: false, supportedHeaders: [] };
const stored = (extra) => ({ externalPlayerEnabled: true, externalPlayerForwardSubtitles: true, externalPlayerId: "vlc", ...extra });

test("forwarding counts only for a player with playback options", () => {
  assert.equal(effectivePlayerSettings(stored(), [vlc, wmp]).externalPlayerForwardSubtitles, true);
  assert.equal(effectivePlayerSettings(stored({ externalPlayerId: "app-1" }), [vlc, wmp]).externalPlayerForwardSubtitles, false);
  // No player installed: `externalPlayerApp?.supportsPlaybackOptions != false` keeps the stored value.
  assert.equal(effectivePlayerSettings(stored(), []).externalPlayerForwardSubtitles, true);
});

test("a stored player that is not installed turns the preference off and falls back to the first", () => {
  const effective = effectivePlayerSettings(stored({ externalPlayerId: "gone" }), [wmp, vlc]);
  assert.equal(effective.externalPlayerEnabled, false);
  assert.equal(effective.externalPlayerId, "app-1");
  assert.equal(effective.externalPlayerForwardSubtitles, false);
  assert.equal(effectivePlayerSettings(stored({ externalPlayerId: "gone" }), []).externalPlayerId, null);
});

test("the player page stores each choice over the stored settings, never the shown ones", () => {
  const page = readFileSync(resolve(ui, "views/settings/PlaybackPlayerPage.svelte"), "utf8");
  assert.match(page, /playerSettingsSet\(\{ \.\.\.stored, \.\.\.patch \}\)/);
  assert.doesNotMatch(page, /externalPlayerForwardSubtitles:\s*\n?\s*selected\?\.supportsPlaybackOptions/);
  assert.match(page, /save\(\{ externalPlayerId: playerId \}\)/);
  assert.match(page, /save\(\{ externalPlayerForwardSubtitles: checked \}\)/);
});

test("the Streams screen shows the subtitle steps of an external launch", () => {
  const panel = readFileSync(resolve(ui, "views/StreamsPanel.svelte"), "utf8");
  for (const key of ["streams_loading_subtitles", "player_external_loading_subtitles", "player_external_downloading_subtitles"]) {
    assert.ok(panel.includes(`t("${key}")`), key);
  }
  assert.match(panel, /listen<string \| null>\(EVENT_EXTERNAL_PLAYER_OVERLAY/);
});
