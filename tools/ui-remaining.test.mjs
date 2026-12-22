import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

// `ActiveDownloadRow(inShowPage = false)`: the title with `episodeLabel()` under it; only the
// show page uses `episodeDisplayTitle()` and no subtitle (`DownloadRows.kt`).
test("UIX-01: root active rows show the title and the episode label", () => {
  const view = read("apps/desktop/ui/src/views/DownloadsView.svelte");
  assert.match(view, /const label = inShowPage \? null : downloadEpisodeLabel\(item\)/);
  assert.match(view, /inShowPage \? downloadEpisodeDisplayTitle\(item\) : item\.title/);
  assert.match(view, /\{@render activeRow\(item, false\)\}/);
  assert.match(view, /\{@render activeRow\(item, true\)\}/);
});

// `NuvioScreen` + `NuvioScreenHeader`, `DownloadThumbnail`, `TransferButton`, `DownloadActionSheet`.
test("UIX-02/UIX-03: Downloads uses the upstream screen, header, artwork and sheet", () => {
  const view = read("apps/desktop/ui/src/views/DownloadsView.svelte");
  assert.match(view, /padding: 10px 16px 18px;/);
  assert.doesNotMatch(view, /max-width: 820px/);
  assert.match(view, /<FullscreenActionButton size=\{48\} iconSize=\{24\} \/>/);
  assert.match(view, /font-size: calc\(38px \* var\(--nuvio-font-scale\)\);/);
  assert.match(view, /<Icon name="movie" size=\{20\} \/>/);
  assert.match(view, /width: 32px;\n    height: 32px;/);
  assert.match(view, /border: 2px solid #3a4040;/);
  assert.match(view, /<NuvioModalBottomSheet label=\{item\.title\}/);
  assert.match(read("apps/desktop/ui/src/App.svelte"), /posterStyle=\{tokens\?\.posterStyle \?\? null\}\n/);
  assert.match(read("apps/desktop/ui/src/lib/icons.ts"), /\/\/ Icons\.Rounded\.Movie\n  movie:/);
});

// `PlaybackAudioSettings.kt` on desktop: the remember-delay switch and the Downmix section, synced
// in `player_settings` (`PlayerSettingsStorage.desktop.kt`).
test("UIX-04: the Audio page has the remember-delay switch and the Downmix section", () => {
  const page = read("apps/desktop/ui/src/views/settings/PlaybackAudioPage.svelte");
  assert.match(page, /t\("settings_playback_page_audio"\)/);
  assert.doesNotMatch(page, /stream_info_section_audio/);
  assert.match(page, /t\("settings_playback_remember_audio_delay"\)/);
  assert.match(page, /t\("settings_playback_downmix_section"\)/);
  assert.match(page, /audio\?\.decoderPriority === 2/);
  const blob = read("crates/nuvio-sync/src/settings_blob.rs");
  for (const key of [
    "remember_audio_delay_per_device",
    "downmix_enabled",
    "audio_output_channels",
    "maintain_original_audio_on_downmix",
  ]) {
    assert.match(blob, new RegExp(`key: "${key}"`), key);
  }
});

test("UIX-05/UIX-06: About ends with the footer; Debrid has no icon", () => {
  const view = read("apps/desktop/ui/src/views/SettingsView.svelte");
  assert.equal(view.match(/\{@render settingsFooter\(\)\}/g)?.length, 2);
  assert.doesNotMatch(view, /settings_integrations_debrid_description"\)\}\n\s*icon=/);
});

// `DeviceLinkAuthSection.kt`: `compose_auth_link_open` on every server, `compose_auth_link_cancel`,
// the spinner while completing.
test("UIX-07: the link-code sign-in uses the upstream texts and spinner", () => {
  const auth = read("apps/desktop/ui/src/views/AuthScreen.svelte");
  assert.doesNotMatch(auth, /`Open \$\{/);
  assert.match(auth, /t\("compose_auth_link_cancel"\)/);
  assert.match(auth, /\{#if completing\}<NuvioLoadingIndicator/);
});

test("UIX-08: server switch failures map to the upstream server_error texts", () => {
  const auth = read("apps/desktop/src-tauri/src/auth.rs");
  assert.match(auth, /\.map_err\(\|error\| server_switch_error\(&error\)\)\?/);
  assert.doesNotMatch(auth, /Account service is busy/);
});
