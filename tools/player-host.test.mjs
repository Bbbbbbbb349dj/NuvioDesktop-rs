// Regression guards for the player host audit (2026-12-18, PLH-01..PLH-09), checked against
// NuvioDesktop 9419c682c. PLH-06 is also covered live in crates/nuvio-player/tests/player_user_agent.rs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const host = read("apps/desktop/src-tauri/src/player_host.rs");

function fnBody(source, signature) {
  const start = source.indexOf(signature);
  assert.ok(start >= 0, `missing ${signature}`);
  let depth = 0;
  for (let i = source.indexOf("{", start); i < source.length; i++) {
    if (source[i] === "{") depth++;
    if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
  }
  throw new Error(`unterminated ${signature}`);
}

const close = fnBody(host, "pub fn close(&self, app: &AppHandle, reason: &str) -> bool");
const open = fnBody(host, "pub fn open(");

test("PLH-01: only Back restores the fullscreen state the player was entered with (PlayerDestination.kt:46-58)", () => {
  assert.ok(!/set_borderless_fullscreen\(hwnd, false\)/.test(close), "close() must not leave fullscreen unconditionally");
  assert.match(close, /if is_back_close_reason\(reason\) \{\s*lock\(&self\.fullscreen_on_enter\)\.take\(\)/);
  assert.match(close, /host\.set_window_fullscreen\(&main_thread_app, initial\)/);
  const entry = open.indexOf("*lock(&self.fullscreen_on_enter) = Some(");
  const replaced = open.indexOf("self.close(app, CLOSE_REASON_REPLACED)");
  assert.ok(entry >= 0 && entry < replaced, "the entry state is recorded before a reopen replaces the session");
  assert.match(open, /if !self\.is_active\(\) \{/, "only a new player experience records the entry state");
  assert.match(open, /let is_fullscreen = Self::current_fullscreen\(app, self\.main_hwnd\(\)\);/);
  assert.match(host, /matches!\(reason, "back" \| "closed-by-ui" \| "still-watching-exit"\)/);
});

test("PLH-02: an in-player reopen keeps the PiP window and reparents the new surface (DesktopPlayerPictureInPicture.kt:42-49)", () => {
  assert.match(close, /let pip_to_close = if replaced \{\s*None\s*\} else \{\s*lock\(&self\.pip_window\)\.take\(\)\s*\};/);
  assert.match(close, /if !replaced \{\s*lock\(&self\.controls\)\.is_in_pip = false;/);
  assert.match(open, /let is_in_pip = controls\.is_in_pip && lock\(&self\.pip_window\)\.is_some\(\);/);
  assert.ok(open.indexOf("is_in_pip,") < open.indexOf("if self.is_in_pip() {"), "the PiP flag is carried before the reparent branch");
  const enter = fnBody(host, "pub fn enter_pip(&self, app: &AppHandle)");
  assert.ok(!enter.includes("focus_player"), "the PiP focus handler must not keep the first player alive");
});

test("RPLH-02: a refused or failed in-player reopen never leaves an empty PiP window or a stale fullscreen", () => {
  const replaced = open.indexOf("self.close(app, CLOSE_REASON_REPLACED)");
  for (const step of ["self.ensure_server()?", "self.ensure_libmpv()?", "native_host(&window)?", "normalize_source(&request.source)?"]) {
    const at = open.indexOf(step);
    assert.ok(at >= 0 && at < replaced, `${step} runs before the session is replaced`);
  }
  assert.match(open, /Err\(error\) => \{\s*\/\/[^\n]*\n\s*self\.abandon_failed_open\(app, session\);\s*return Err\(error\.to_string\(\)\);/);
  const abandon = fnBody(host, "fn abandon_failed_open(&self, app: &AppHandle, session: u64)");
  assert.match(abandon, /let pip = lock\(&self\.pip_window\)\.take\(\);/);
  assert.match(abandon, /lock\(&self\.controls\)\.is_in_pip = false;/);
  assert.match(abandon, /let restore_fullscreen = lock\(&self\.fullscreen_on_enter\)\.take\(\);/);
  assert.match(abandon, /host\.set_window_fullscreen\(&main_thread_app, initial\)/);
  assert.match(abandon, /self\.emit_state\(app, session, false, "open-failed", None\)/);
});

test("RPLH-01: the P2P opening texts are localized like p2pInitialLoadingMessage (PlayerScreenRuntimeUi.kt:118-160, 788-799)", () => {
  const p2p = fnBody(host, "pub fn on_p2p_state(");
  for (const literal of ["Fetching torrent metadata", "Preparing torrent stream", "Starting P2P engine", "seeds · {peers} peers", "downloaded · "]) {
    assert.ok(!p2p.includes(literal) && !host.includes(`"${literal}`), `no English literal: ${literal}`);
  }
  assert.match(p2p, /texts\.p2p_phase_label\(phase\)/);
  assert.match(p2p, /hud_labels::P2P_CONNECTING_STATUS/);
  assert.match(p2p, /hud_labels::P2P_LOADING_STATUS/);
  assert.match(open, /else if request\.torrent\.is_some\(\) \{\s*hud_texts\.text\(hud_labels::P2P_STARTING_ENGINE\)/);
  const labels = read("apps/desktop/ui/src/lib/streamInfoLabels.ts");
  for (const key of ["player_torrent_fetching_metadata", "player_torrent_preparing_stream", "player_torrent_starting_engine",
    "player_torrent_peer_info", "player_torrent_connecting_status", "player_torrent_loading_status"]) {
    assert.ok(labels.includes(`"${key}"`), `${key} is resolved by the main UI`);
  }
});

test("PLH-03: the volume is remembered, saved and applied to every new player (NativePlayerController.kt:87,451-452,772-806)", () => {
  assert.match(open, /let volume_level = self\.remembered_volume\.level\(/);
  assert.match(open, /player\.set_volume\(volume_level as f32\);/);
  assert.match(host, /"volumeChange" => host\.set_volume_level\(app, &player, value, true\)/);
  assert.match(host, /"volumeChangeTemporary" => host\.set_volume_level\(app, &player, value, false\)/);
  const controller = read("apps/desktop/src-tauri/src/controller.rs");
  assert.ok(!controller.includes("player.adjust_volume("), "the controller must go through the host volume state");
  const commands = read("apps/desktop/src-tauri/src/commands.rs");
  assert.ok(!commands.includes("player.adjust_volume(delta)"), "player_command volume must go through the host");
  const volume = read("apps/desktop/src-tauri/src/player_host/volume.rs");
  assert.match(volume, /const STORE_FILE: &str = "nuvio_player_runtime\.properties";/);
  assert.match(volume, /const VOLUME_LEVEL_KEY: &str = "volume_level";/);
  assert.match(volume, /Duration::from_millis\(250\)/);
});

test("PLH-06: the player sends the upstream default User-Agent and retries HTTP 403/428 once (NativePlayerController.kt:150-242)", () => {
  assert.match(open, /let sent_headers = self\.begin_user_agent_session\(\s*session,\s*&source,\s*&request\.headers,/);
  assert.match(open, /cfg\.header_lines = PlayerInitConfig::header_lines_from_pairs\(\s*sent_headers/);
  const fallback = read("apps/desktop/src-tauri/src/player_host/source_fallback.rs");
  const endFile = fnBody(fallback, "pub(super) fn on_end_file_error(");
  const retry = endFile.indexOf("self.try_user_agent_retry(app, session, http_status)");
  assert.ok(retry > 0, "the User-Agent retry runs on an end-file error");
  assert.ok(retry < endFile.indexOf("try_server_fallback") && retry < endFile.indexOf("try_refresh_expired_link_after_error"),
    "the retry runs before the error reaches onError (refresh, fallback, error screen)");
  assert.match(host, /host\.maybe_remember_user_agent_host\(&player\);/);
});

test("PLH-04: the HUD, opening and error texts come from the localized labels map (PlayerScreenRuntimeUi.kt:319-575)", () => {
  const labels = read("apps/desktop/src-tauri/src/player_host/hud_labels.rs");
  const ui = read("apps/desktop/ui/src/lib/streamInfoLabels.ts");
  const en = JSON.parse(read("apps/desktop/ui/public/i18n/en.json"));
  const sentKeys = new Set([...ui.matchAll(/^ {2}"([a-z0-9_]+)",$/gm)].map((match) => match[1]));
  const resources = [
    ...labels.matchAll(/\(\s*"([A-Za-z]+)",\s*"([a-z0-9_]+)",\s*"((?:[^"\\]|\\.)*)"/g),
  ].map(([, field, key, english]) => ({ field, key, english }));
  const pairs = [...labels.matchAll(/\(\s*"([a-z0-9_]+)",\s*"((?:[^"\\]|\\.)*)",?\s*\)/g)].map(([, key, english]) => ({ key, english }));
  assert.ok(resources.length >= 85, "every PlayerControlsState text is in the table");
  for (const { key, english } of [...resources, ...pairs]) {
    assert.ok(sentKeys.has(key), `${key} is not resolved by the main UI (streamInfoLabels.ts)`);
    assert.equal(JSON.parse(`"${english}"`), en[key], `${key}: the English fallback differs from en.json`);
  }
  for (const field of ["playbackErrorTitle", "playbackErrorActionLabel", "sourcesPanelTitle", "subtitlesPanelTitle",
    "audioTracksPanelTitle", "muteLabel", "volumeLevelLabelFormat", "fontRemoveLabel", "resetDefaultsLabel", "externalPlayerLabel"]) {
    assert.match(labels, new RegExp(`\\(\\s*"${field}",`), `${field} is never sent; controls.js shows its English default`);
  }
  const controls = read("apps/desktop/src-tauri/src/harness_controls.rs");
  assert.match(controls, /\.label_fields\s*\.iter\(\)\s*\.chain\(&self\.subtitle_fields\)/);
  assert.match(controls, /"resizeModeLabel": self\.resize_mode_labels\[self\.resize_mode\.as_i32\(\) as usize\]/);
  assert.match(open, /label_fields: hud_texts\.label_fields\(\),/);
  assert.match(open, /hud_texts\.loading_status\(true, true\)/);
  assert.ok(!host.includes('"Starting stream...'), "the opening message is an English literal");
  assert.ok(!host.includes('"Open in external player"'), "externalPlayerLabel is an English literal");
  assert.ok(!/format!\("(Failed to start torrent|Torrent error)/.test(host), "torrent errors are English literals");
  const errors = read("crates/nuvio-player/src/mpv_errors.rs");
  assert.match(errors, /pub fn http_status_explanation\(code: i32, texts: &PlaybackErrorTexts\) -> String/);
  assert.match(errors, /pub fn mpv_end_file_error_message\(\s*error_code: i32,\s*log_line: Option<&str>,\s*texts: &PlaybackErrorTexts,?\s*\)/);
  assert.match(errors, /&texts\.unable_to_play,/);
  const fallback = read("apps/desktop/src-tauri/src/player_host/source_fallback.rs");
  assert.match(fallback, /mpv_end_file_error_message\(code, state\.error_log\.log_line\(\), &error_texts\)/);
  const nextEpisode = read("apps/desktop/src-tauri/src/player_host/next_episode.rs")
    .split("\n")
    .filter((line) => !line.trim().startsWith("//"))
    .join("\n");
  for (const literal of ['"Next Episode"', '"Are you still watching?"', '"Finding source…"', '"Unaired"', 'format!("Stopping in']) {
    assert.ok(!nextEpisode.includes(literal), `next-episode text ${literal} is an English literal`);
  }
  const styling = read("apps/desktop/src-tauri/src/player_host/styling.rs");
  assert.ok(!styling.includes('"fontImportHint"'), "the font import hint is an English literal");
  const episodes = read("apps/desktop/src-tauri/src/player_host/episodes.rs");
  assert.ok(!episodes.includes('format!("Season {season}")') && !episodes.includes('"Specials".to_owned()'),
    "the Episodes panel season labels are English literals (buildPlayerControlSeasonItems)");
});

test("I18N-07: Debrid source-switch failures toast existing keys and unknown torrent errors use p2p_error_unknown", () => {
  const sources = read("apps/desktop/src-tauri/src/player_host/sources.rs");
  const switchBody = fnBody(sources, "pub(super) async fn switch_to_source(");
  assert.ok(!switchBody.includes("toast_message()"), "the English Debrid toast helper must not reach the player");
  assert.match(switchBody, /failure\.toast_message_key\(\)/);
  assert.match(switchBody, /crate::servers::emit_server_toast\(&app, key\)/);
  assert.match(switchBody, /if failure == DirectDebridPlayableResult::Stale \{\s*host\.load_sources\(&app, true\);/);

  const resolver = read("crates/nuvio-engines/src/debrid/direct_resolver.rs");
  const en = JSON.parse(read("apps/desktop/ui/public/i18n/en.json"));
  for (const [variant, key] of [
    ["MissingApiKey", "debrid_missing_api_key"],
    ["NotCached", "debrid_not_cached"],
    ["Stale", "debrid_stream_stale"],
    ["Error", "debrid_resolve_failed"],
  ]) {
    assert.match(resolver, new RegExp(`Self::${variant} => Some\\("${key}"\\)`), `${key} is the toast resource`);
    assert.ok(typeof en[key] === "string", `${key} exists in en.json`);
  }

  const labels = read("apps/desktop/src-tauri/src/player_host/hud_labels.rs");
  const ui = read("apps/desktop/ui/src/lib/streamInfoLabels.ts");
  assert.ok(ui.includes('"p2p_error_unknown"'), "p2p_error_unknown is resolved by the main UI");
  assert.match(labels, /P2P_ERROR_UNKNOWN: \(&str, &str\) = \("p2p_error_unknown", "Unknown torrent error"\)/);
  assert.match(labels, /fn localize_markers\(&self, text: &str\) -> String/);
  assert.match(labels, /let args: Vec<String> = args\.iter\(\)\.map\(\|arg\| self\.localize_markers\(arg\)\)\.collect\(\);/);
  const p2p = read("apps/desktop/src-tauri/src/p2p.rs");
  assert.ok(!p2p.includes('"Unknown torrent error"'), "the fallback torrent error is not an English literal");
  assert.match(p2p, /nuvio_core::ui_text::marker\("p2p_error_unknown"\)/);
  assert.ok(!host.includes("UNKNOWN_TORRENT_ERROR"), "the player host does not use an English torrent-error constant");
  assert.match(host, /hud_labels::P2P_ERROR_UNKNOWN/);
});

test("PLH-05: the subtitle style uses the shared, synced player settings (PlayerSettingsStorage.desktop.kt:56-67)", () => {
  const styling = read("apps/desktop/src-tauri/src/player_host/styling.rs");
  assert.ok(!styling.includes('profile_setting_key("subtitleStyles"'), "the style lives in a private subtitleStyles key");
  assert.ok(!/outline_size: if [^}]*\{ 2\.0 \}/.test(styling), "outline width is fixed at 2");
  assert.match(styling, /f64::from\(style\.outline_width\)/);
  assert.match(styling, /crate::subtitle_style_settings::active_store\(app\)/);
  assert.match(styling, /store\.save_plain\(&styles\[0\]\)/);
  assert.match(styling, /store\.save_ass\(&styles\[1\]\)/);
  assert.match(styling, /"subtitleStyle":style\.controls_json\(\)/);
  const core = read("crates/nuvio-core/src/subtitle_style.rs");
  const keys = ["subtitle_text_color", "subtitle_appearance", "subtitle_ass_style", "subtitle_background_color",
    "subtitle_outline_color", "subtitle_outline_enabled", "subtitle_outline_width", "subtitle_bold",
    "subtitle_font_size_sp", "subtitle_bottom_offset"];
  for (const key of keys) assert.ok(core.includes(`"${key}"`), `${key} is not a storage key`);
  const blob = read("crates/nuvio-sync/src/settings_blob.rs");
  const owned = blob.slice(blob.indexOf("pub const OWNED"), blob.indexOf("pub const PRESERVED"));
  const preserved = blob.slice(blob.indexOf("pub const PRESERVED"), blob.indexOf("pub const OWNED_PAYLOADS"));
  for (const key of [...keys, "use_libass"]) {
    assert.match(owned, new RegExp(`section: "player_settings",\\s*key: "${key}",\\s*local: "${key}"`), `${key} is not synced`);
  }
  assert.match(preserved, /key: "android_playback_engine"/);
  const settings = read("apps/desktop/src-tauri/src/subtitle_style_settings.rs");
  assert.match(settings, /const LEGACY_STYLES_KEY: &str = "subtitleStyles";/, "the one-time migration of the private key");
  const main = read("apps/desktop/src-tauri/src/main.rs");
  for (const command of ["subtitle_rendering_get", "subtitle_style_set", "subtitle_use_libass_set", "subtitle_fonts_list",
    "subtitle_font_import", "subtitle_font_remove", "subtitle_font_file"]) {
    assert.ok(main.includes(`subtitle_style_settings::${command},`), `${command} is not registered`);
  }
  const page = read("apps/desktop/ui/src/views/settings/PlaybackSubtitlesPage.svelte");
  assert.match(page, /<SubtitleRenderingSection \{externalPlayer\} \/>/);
  const section = read("apps/desktop/ui/src/views/settings/SubtitleRenderingSection.svelte");
  for (const key of ["settings_playback_section_subtitle_rendering", "subtitle_preview_text", "subtitle_outline_width",
    "subtitle_background_roundness", "subtitle_reset_appearance", "settings_playback_enable_libass", "subtitle_font_missing"]) {
    assert.ok(section.includes(`"${key}"`), `"Subtitle rendering" misses ${key}`);
  }
  const ui = read("apps/desktop/ui/src/lib/streamInfoLabels.ts");
  for (const key of ["subtitle_font_default", "subtitle_font_sans", "subtitle_font_serif", "subtitle_font_mono"]) {
    assert.ok(styling.includes(`"${key}"`) && ui.includes(`"${key}"`), `the HUD font name ${key} is not localized`);
  }
});

test("PLH-07: the end of the file reveals the controls (PlayerScreenRuntimeUi.kt:696-699)", () => {
  assert.match(host, /if \*ended \{\s*host\.reveal_controls_at_end\(\);\s*\}/);
  const reveal = fnBody(host, "fn reveal_controls_at_end(&self)");
  assert.match(reveal, /controls\.controls_visible = true;/);
  assert.match(reveal, /self\.push_controls\(false\)/);
});

test("PLH-08: fullscreen is saved on every toggle and restored at the next launch (Main.kt:92,153,161)", () => {
  const windowModel = read("crates/nuvio-core/src/desktop_window.rs");
  assert.match(windowModel, /pub was_fullscreen: Option<bool>,/);
  assert.ok(!windowModel.includes("which always ends with the player"), "the wrong comment is gone");
  const windowState = read("apps/desktop/src-tauri/src/window_state.rs");
  assert.match(windowState, /pub fn save_was_fullscreen\(&self, app: &AppHandle, fullscreen: bool\)/);
  assert.match(windowState, /self\.snapshot\(\)\.was_fullscreen\.unwrap_or\(false\)/);
  const toggle = fnBody(host, "pub fn toggle_fullscreen(&self, app: &AppHandle, exit_only: bool)");
  assert.equal((toggle.match(/save_was_fullscreen\(/g) ?? []).length, 2, "both toggle paths save the state");
  const setWindow = fnBody(host, "fn set_window_fullscreen(&self, app: &AppHandle, target: bool)");
  assert.match(setWindow, /save_was_fullscreen\(app, fullscreen\)/);
  const restore = fnBody(host, "pub fn restore_fullscreen_at_launch(&self, app: &AppHandle)");
  assert.match(restore, /host\.set_window_fullscreen\(&main_thread_app, true\)/);
  const main = read("apps/desktop/src-tauri/src/main.rs");
  const shown = main.indexOf("window.show()?;");
  assert.ok(shown > 0 && main.indexOf("host.restore_fullscreen_at_launch(app.handle());") > shown);
});

test("PLH-09: the display may sleep while the error screen is shown (PlayerScreenContent.kt:147-152)", () => {
  const showError = fnBody(host, "fn show_playback_error(&self, message: String)");
  assert.match(showError, /set_display_sleep_inhibited\(false\)/);
  assert.match(host, /set_display_sleep_inhibited\(\s*!paused && !ended && !host\.playback_error_shown\(session\),?\s*\)/);
  const fallback = read("apps/desktop/src-tauri/src/player_host/source_fallback.rs");
  assert.match(fnBody(fallback, "pub(super) fn playback_error_shown(&self, session: u64) -> bool"),
    /state\.session == session && state\.error_shown/);
});

// `PlayerScreenRuntimeUi.kt:481,1644-1651`: desktop `showExternalPlayer` is
// `canOpenExternalPlayer()` — selected/first installed player accepting the headers, minus
// party-synced, torrent, media-server source, clearKeys, separate audio URL and serverTarget.
// `desktop_external_player_enabled` is only the always-open setting.
test("HUD external-player button uses upstream eligibility and recomputes when Party sync changes", () => {
  const external = read("apps/desktop/src-tauri/src/external_player.rs");
  const canOpen = fnBody(external, "pub(crate) fn can_open_external(");
  assert.ok(!canOpen.includes("desktop_external_player_enabled"));
  assert.match(canOpen, /request_eligibility\(request, party_synced\)/);
  assert.match(external, /stream\.addon_id\.starts_with\("server:"\)/);
  assert.match(external, /provider_addon_id/);
  assert.match(external, /source_audio_url/);
  assert.match(external, /behavior_hints\.clear_keys/);
  assert.match(external, /party_synced/);

  const openHud = fnBody(host, "pub(crate) fn open_in_external_player(&self, app: &AppHandle)");
  assert.ok(!openHud.includes("desktop_external_player_enabled"));
  assert.match(openHud, /can_open_external\(app, &request, self\.is_party_synced\(\)\)/);
  assert.match(openHud, /open_external_for_player\(&after_close, &api, request\)/);
  assert.match(open, /can_open_external\(app, &request, self\.is_party_synced\(\)\)/);
  assert.match(open, /"showExternalPlayer"\.into\(\), can_open_external\.into\(\)/);

  const setSynced = fnBody(host, "pub(crate) fn set_party_synced(&self, app: &AppHandle, synced: bool)");
  assert.match(setSynced, /self\.party_synced\.swap\(synced/);
  assert.match(setSynced, /refresh_external_player_visibility\(app\)/);
  const refresh = fnBody(host, "fn refresh_external_player_visibility(&self, app: &AppHandle)");
  assert.match(refresh, /current_open_request\(session\)/);
  assert.match(refresh, /"showExternalPlayer"/);
  assert.match(refresh, /push_controls\(false\)/);

  const party = read("apps/desktop/src-tauri/src/party.rs");
  assert.match(party, /fn set_player_party_synced\(app: &AppHandle, synced: bool\)/);
  assert.match(party, /host\.set_party_synced\(app, synced\)/);
  assert.ok((party.match(/set_player_party_synced\(app, false\)/g) ?? []).length >= 2);
  assert.ok((party.match(/host\.set_party_synced\(app, false\)/g) ?? []).length >= 1);
});

// `PlayerScreenRuntimeUi.kt:282,525`: `PlayerControlsState.party = rememberPartyControlsState()`
// is part of every new PlayerScreen. `party::push_overlay` merges it into the controls
// `overrides` (also while no player exists), and `party.js` shows `#partyButton` only from
// `state.party.available`. Rebuilding the controls for a new session must keep it, otherwise the
// new HUD has no Watch Party button until a Watch Party event or a window focus pushes it again.
test("a new player session keeps the Watch Party overlay, so the HUD shows the party button", () => {
  const controls = read("apps/desktop/src-tauri/src/harness_controls.rs");
  assert.match(controls, /const APP_OVERRIDES: \[&str; 1\] = \["party"\];/);
  const beginSession = fnBody(controls, "pub fn begin_session(&mut self, next: HarnessControls)");
  assert.match(beginSession, /self\.overrides\.remove\(\*key\)/);
  assert.match(beginSession, /\*self = next;/);
  assert.match(beginSession, /self\.overrides\.entry\(key\)\.or_insert\(value\)/);
  assert.match(open, /controls\.begin_session\(HarnessControls \{/);
  assert.ok(!/\*controls = HarnessControls \{/.test(open), "open() must not replace the controls and drop the party overlay");
  const reset = open.indexOf("controls.begin_session(HarnessControls {");
  const firstPush = open.indexOf("self.push_controls(true);");
  assert.ok(reset >= 0 && reset < firstPush, "the overlay is kept before the first HUD state is pushed");

  const party = read("apps/desktop/src-tauri/src/party.rs");
  const pushOverlay = fnBody(party, "async fn push_overlay(app: &AppHandle, view: &PartyStateView)");
  assert.match(pushOverlay, /merge_controls\(json!\(\{ "party": overlay_party_value\(view, &runtime\) \}\)\)/);
  const hud = read("apps/desktop/player-ui/party.js");
  assert.match(hud, /partyButton\.hidden = !party\.available;/);
});

// TST-37 (`NativePlayerController.kt:80, 269-328`): a source picked while the last player was still
// closing got its state cleared by the end of that close, and then showed neither errors nor video.
test("TST-37: a player opens only after the last one is gone, and a late reopen is dropped", () => {
  const admitted = open.indexOf("self.admit_open(reopen.as_ref())?;");
  assert.ok(admitted > 0, "open() waits for a running teardown");
  for (const first of ["self.is_active()", "self.session.fetch_add", "self.close(app, CLOSE_REASON_REPLACED)"]) {
    assert.ok(open.indexOf(first) > admitted, `${first} comes after the wait`);
  }
  assert.match(close, /let Some\(\(player, _teardown\)\) = self\.teardowns\.begin\(\|\| lock\(&self\.player\)\.take\(\)\) else/);

  // Every reopen from inside the player names the session it replaces.
  const files = ["source_fallback", "user_agent", "server_tracks", "sources", "episodes", "next_episode_auto_play"];
  for (const name of files) {
    const source = read(`apps/desktop/src-tauri/src/player_host/${name}.rs`);
    const reopens = source.match(/\.open\(&(open_)?app, (replacement|request)\)/g)?.length ?? 0;
    const named = source.match(/reopen(:| =) Some\(super::lifecycle::Reopen/g)?.length ?? 0;
    assert.ok(reopens > 0 && reopens === named, `${name}: ${reopens} reopens, ${named} named`);
  }
});

test("TST-37: a playback error drops the link kept for Reuse Last Link (PlayerScreenRuntimeUi.kt:717-721)", () => {
  const fallback = read("apps/desktop/src-tauri/src/player_host/source_fallback.rs");
  const onError = fnBody(fallback, "pub(super) fn on_end_file_error(&self");
  assert.match(onError, /self\.show_source_error\(app, session, message\);\s*\}$/);
  assert.match(fnBody(fallback, "fn show_source_error(&self"), /remove_failed_link\(&api, &request\);[\s\S]*self\.show_playback_error\(message\);/);
});

// TST-37, deviation: a source that never showed a frame must not open by itself the next time.
test("TST-37: leaving or switching before the first frame forgets the link kept for Reuse Last Link", () => {
  assert.match(host, /fn is_user_leaving\(reason: &str\) -> bool \{\s*matches!\(reason, "back" \| "closed-by-ui" \| "window-close"\)/);
  const left = close.indexOf("self.forget_unstarted_link(app, session, &player);");
  assert.match(close, /if is_user_leaving\(reason\) \{\s*self\.forget_unstarted_link\(app, session, &player\);\s*\}/);
  assert.ok(left < close.indexOf("player.dispose();"), "libmpv still answers whether a frame was shown");
  assert.ok(left < close.indexOf("*lock(&self.source_fallback) = "), "the session's request is still known");
  assert.match(open, /self\.forget_replaced_link\([^)]*\(Ordering::SeqCst\), &player, &request\);\s*\}\s*self\.close\(app, CLOSE_REASON_REPLACED\);/);

  const fallback = read("apps/desktop/src-tauri/src/player_host/source_fallback.rs");
  const forget = fnBody(fallback, "pub(super) fn forget_unstarted_link(");
  assert.match(forget, /if self\.showed_a_frame\(session, player\) \{\s*return;/);
  assert.match(forget, /log::info!\(\s*"player session \{session\}: Reuse Last Link forgets its source, which showed no video frame"/);
  assert.match(fnBody(fallback, "pub(super) fn forget_replaced_link("), /!opens_same_source\(&request, next\)/);
});
