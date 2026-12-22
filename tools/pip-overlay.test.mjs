import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import {
  nativePlayerState,
  pipPlaceholderVisible,
  playerBackdropVisible,
} from "../apps/desktop/ui/src/lib/pipOverlay.ts";
import {
  accentGradientStops,
  playerControlsThemeOverrides,
  withAlpha,
} from "../apps/desktop/ui/src/lib/playerControlsTheme.ts";

test("PiP placeholder is shown only while the player is open and in PiP", () => {
  assert.equal(pipPlaceholderVisible(true, true), true);
  assert.equal(pipPlaceholderVisible(true, false), false);
  assert.equal(pipPlaceholderVisible(false, true), false);
  assert.equal(pipPlaceholderVisible(false, false), false);
});

// TST-35: the native player is a transparent HUD over the video. A source that gives no frame left
// the Streams panel showing through it; upstream's player route is black.
test("the app window is black behind the native player unless it is in PiP", () => {
  assert.equal(playerBackdropVisible(true, false), true);
  assert.equal(playerBackdropVisible(true, true), false);
  assert.equal(playerBackdropVisible(false, false), false);
  assert.equal(playerBackdropVisible(false, true), false);
});

test("a source switch keeps the player screen until the host reports its outcome", () => {
  const state = (open, reason, inPip = false) => nativePlayerState({ open, reason, inPip });
  assert.deepEqual(state(true, "opened"), { open: true, inPip: false });
  assert.deepEqual(state(false, "replaced"), { open: true, inPip: false });
  assert.deepEqual(state(false, "replaced", true), { open: true, inPip: true });
  assert.deepEqual(state(false, "open-failed"), { open: false, inPip: false });
  assert.deepEqual(state(false, "back", true), { open: false, inPip: false });
  assert.deepEqual(nativePlayerState({ open: false }), { open: false, inPip: false });

  // The host side of that contract: once "replaced" was sent, a failed open says so.
  const host = readFileSync(new URL("../apps/desktop/src-tauri/src/player_host.rs", import.meta.url), "utf8");
  const replaced = host.indexOf("self.close(app, CLOSE_REASON_REPLACED);");
  const opened = host.indexOf('self.emit_state(app, session, true, "opened", None);', replaced);
  assert.ok(replaced > 0 && opened > replaced);
  const between = host.slice(replaced, opened);
  assert.doesNotMatch(between, /\?;/, "an early return would leave the app window black");
  const returns = [...between.matchAll(/\breturn Err\(/g)];
  assert.equal(returns.length, 1);
  assert.match(between, /self\.abandon_failed_open\(app, session\);\s*return Err\(/);
});

test("App.svelte draws the backdrop opaque and over every app layer", () => {
  const app = readFileSync(new URL("../apps/desktop/ui/src/App.svelte", import.meta.url), "utf8");
  assert.match(
    app,
    /\{:else if playerBackdropVisible\(nativePlayerOpen, nativePlayerInPip\)\}\s*<div class="player-backdrop" aria-hidden="true"><\/div>/,
  );
  const rule = app.match(/\n {2}\.player-backdrop \{([^}]*)\}/)?.[1] ?? "";
  assert.match(rule, /position: fixed;/);
  assert.match(rule, /inset: 0;/);
  assert.match(rule, /z-index: 2147483647;/);
  assert.match(rule, /background: #000;/);
});

test("player controls theme follows the app palette like PlayerScreenRuntimeUi", () => {
  const overrides = playerControlsThemeOverrides({
    "--nuvio-accent": "#F5F5F5",
    "--nuvio-accent-strong": "#FFFFFF",
    "--nuvio-accent-gradient": "#F5F5F5",
    "--nuvio-on-accent": "#0D0D0F",
    "--nuvio-focus-ring": "#F5F5F5",
    "--nuvio-bg-elevated": "#151515",
    "--nuvio-surface-card": "#1C1C1E",
    "--nuvio-text": "#F5F7F8",
    "--nuvio-text-secondary": "#B8BEC5",
    "--nuvio-text-muted": "#969CA3",
    "--nuvio-border": "#252A2A",
    "--nuvio-danger": "#E36A8A",
  });
  assert.equal(overrides.themeAccentColor, "#F5F5F5");
  assert.equal(overrides.themeAccentStrongColor, "#FFFFFF");
  assert.equal(overrides.themeOnAccentColor, "#0D0D0F");
  assert.equal(overrides.themeFocusColor, "#F5F5F5");
  assert.equal(overrides.themeTimelineFillColor, "#F5F5F5");
  assert.equal(overrides.themeBufferingColor, "#F5F5F5");
  assert.equal(overrides.themeTimelineTrackColor, "rgba(255, 255, 255, 0.3)");
  assert.equal(overrides.themeControlForegroundColor, "#ffffff");
  assert.equal(overrides.themeSelectedSurfaceColor, "rgba(245, 245, 245, 0.24)");
  assert.equal(overrides.themeSelectedSurfaceHoverColor, "rgba(245, 245, 245, 0.34)");
  assert.equal(overrides.themeSelectedRingColor, "rgba(245, 245, 245, 0.35)");
  assert.equal(overrides.themeBufferingTrackColor, "rgba(245, 245, 245, 0.35)");
  assert.equal(overrides.themeSurfaceElevatedColor, "#151515");
  assert.equal(overrides.themeSurfaceCardColor, "#1C1C1E");
  assert.equal(overrides.themeSurfacePopoverColor, "#1C1C1E");
  assert.equal(overrides.themeTextPrimaryColor, "#F5F7F8");
  assert.equal(overrides.themeTextSecondaryColor, "#B8BEC5");
  assert.equal(overrides.themeTextMutedColor, "#969CA3");
  assert.equal(overrides.themeBorderDefaultColor, "#252A2A");
  assert.equal(overrides.themeDangerColor, "#E36A8A");
  assert.deepEqual(overrides.themeAccentGradientColors, []);
});

test("gradient accents are forwarded as semantic stops and colours get alpha", () => {
  assert.deepEqual(accentGradientStops("linear-gradient(90deg, #AA0000, #00AA00)"), [
    "#AA0000",
    "#00AA00",
  ]);
  assert.equal(withAlpha("#FFFFFF", 0.5), "rgba(255, 255, 255, 0.5)");
  assert.equal(withAlpha("rgb(10, 20, 30)", 0.25), "rgba(10, 20, 30, 0.25)");
});

// The real app opens the player through `api.ts` (not the M0 `PlayerView` through `bridge.ts`).
// The PiP HUD is the same controls WebView reparented into the PiP window, so the open request
// must carry the same `PlayerControlsState.theme*` keys (`PlayerScreenRuntimeUi.kt:443-465`)
// and the localized PiP window title; otherwise controls.css falls back to #2f6fed.
test("playerOpen sends the app theme keys and PiP title to the HUD payload", async () => {
  const source = readFileSync(new URL("../apps/desktop/ui/src/lib/api.ts", import.meta.url), "utf8");
  const start = source.indexOf("export const playerOpen =");
  const end = source.indexOf("export const playerClose", start);
  assert.ok(start >= 0 && end > start, "playerOpen wrapper not found in api.ts");
  const snippet = stripTypeScriptTypes(
    source.slice(start, end).replace(/^export\s+/, ""),
  );
  const theme = playerControlsThemeOverrides({
    "--nuvio-accent": "#F5F5F5",
    "--nuvio-on-accent": "#0D0D0F",
  });
  const calls = [];
  const factory = new Function(
    "invoke",
    "streamInfoLabels",
    "t",
    "currentPlayerControlsTheme",
    `${snippet}\nreturn playerOpen;`,
  );
  const open = factory(
    (command, payload) => {
      calls.push([command, payload]);
      return Promise.resolve({ session: 1, createMs: 1 });
    },
    () => ({ playbackErrorTitle: "Error" }),
    (key) => key,
    () => theme,
  );
  await open({ source: "C:/movie.mkv" });
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], "player_open");
  const request = calls[0][1].request;
  assert.deepEqual(request.theme, theme);
  assert.equal(request.theme.themeAccentColor, "#F5F5F5");
  assert.equal(request.theme.themeOnAccentColor, "#0D0D0F");
  assert.equal(Object.keys(theme).length, 21, "all PlayerControlsState.theme* keys are present");
  assert.equal(request.pipWindowTitle, "compose_player_pip_window_title");
  assert.deepEqual(request.streamInfoLabels, { playbackErrorTitle: "Error" });

  // An explicit theme override is still forwarded unchanged.
  const custom = { themeAccentColor: "#123456" };
  await open({ source: "C:/movie.mkv", theme: custom });
  assert.equal(calls[1][1].request.theme, custom);
});
