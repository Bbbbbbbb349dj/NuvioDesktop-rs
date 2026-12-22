// Static guard for the Details page fixes (audit "Details page", 2026-12-18, DET-01..DET-25)
// against upstream 9419c682c (`MetaDetailsScreen.kt`, `DesktopDetailHero.kt`,
// `DetailActionButtons.kt`, `DetailSeriesContent.kt`, `DetailAdditionalInfoSection.kt`,
// `MetaDetailsRepository.kt`). The Chromium measurement lives in
// tools/review-details-chromium.mjs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const ui = join(root, "apps/desktop/ui/src");
const read = (path) => readFileSync(join(ui, path), "utf8");
const view = read("views/DetailsView.svelte");

test("DET-01: the streams panel gets the episode for every episodic type", () => {
  assert.ok(!view.includes('item.type === "series" ? episode : null'), "episode is gated on the route type");
  assert.match(view, /<StreamsPanel[\s\S]*?\{episode\}/);
  // Play and the primary target follow `(meta.type == "series" || hasEpisodes) && seriesAction`.
  assert.match(view, /const seriesPlayAction = \$derived\(isSeriesLike \? \(primaryAction\?\.series \?\? null\) : null\)/);
  assert.ok(!/primary(VideoId|Season|EpisodeNumber) = \$derived\(\s*item\.type === "series"/.test(view));
  assert.match(view, /episode = seriesActionEpisode\(\);/);
});

const series = read("lib/details/DetailSeriesContent.svelte");

test("DET-02: the series opens on the series action's season and episode", () => {
  assert.match(series, /const preferred = focusedSeason \?\? preferredSeasonNumber;/);
  assert.match(series, /season !== preferredSeasonNumber\) return;/);
  assert.match(view, /preferredSeasonNumber=\{primaryAction\?\.series\?\.seasonNumber \?\? null\}/);
  assert.match(view, /preferredEpisodeNumber=\{primaryAction\?\.series\?\.episodeNumber \?\? null\}/);
});

test("DET-03: unaired or unavailable episodes show the UNAVAILABLE badge", () => {
  assert.match(series, /if \(!video\.available\) return true;/);
  assert.match(series, /return releaseMs !== null && releaseMs > Date\.now\(\);/);
  assert.match(series, /t\("episodes_unavailable"\)\.toLocaleUpperCase\(\)/);
  // Horizontal cards: top end, top start when watched; List cards: bottom start, 24 dp over progress.
  assert.match(series, /\$\{watchState\?\.watched \? "left" : "right"\}:\$\{card\.pad\}px/);
  assert.match(series, /bottom:\$\{progress !== null \? 24 : 8\}px/);
  assert.match(series, /background: rgb\(93 64 55 \/ 80%\);/);
});

test("DET-04: only numbered videos make episodes", () => {
  assert.match(view, /const hasEpisodes = \$derived\(\s*meta\?\.videos\.some\(\(video\) => video\.season !== null \|\| video\.episode !== null\) \?\? false,/);
  assert.match(view, /case "EPISODES":[\s\S]{0,140}current\.videos\.some\(\(video\) => video\.season !== null \|\| video\.episode !== null\)/);
  assert.ok(!view.includes("{#if meta.videos.length > 0}"));
  assert.ok(!view.includes("return current.videos.length > 0;"));
});

test("DET-05: loading shows the loading indicator and the Back button", () => {
  assert.ok(!view.includes('<div class="hero skeleton"></div>'));
  assert.match(view, /\{#if loading\}\s*<!--[^>]*-->\s*<div class="state">\s*<NuvioLoadingIndicator \/>/);
  assert.match(view, /\{#if !meta \|\| loading \|\| error\}[\s\S]{0,200}<button type="button" class="back"/);
});

test("DET-06: the error screen uses the upstream strings, never the raw error", () => {
  assert.ok(!view.includes("Could not load {item.name}"));
  assert.ok(!view.includes("<p>{error}</p>"));
  assert.match(view, /t\("details_failed_to_load"\)/);
  for (const key of ["details_check_connection", "details_servers_unreachable", "details_no_addon_meta", "details_load_failed_all_addons"]) {
    assert.ok(view.includes(`t("${key}")`), key);
  }
  const api = readFileSync(join(root, "apps/desktop/src-tauri/src/api.rs"), "utf8");
  const metaFetch = api.slice(api.indexOf("pub async fn meta_fetch("));
  assert.match(metaFetch, /let mut last_error = META_NO_ADDON_CODE\.to_string\(\);/);
  assert.match(metaFetch, /last_error = META_ALL_ADDONS_FAILED_CODE\.to_string\(\);/);
  assert.match(api, /pub\(crate\) const META_NO_ADDON_CODE: &str = "NO_ADDON_META";/);
});

const actions = read("lib/details/DetailActions.svelte");

test("DET-10: an active shuffle is pinned next to Play", () => {
  assert.match(actions, /const shufflePinned = \$derived\(!!onShuffleClick && shuffleEnabled\);/);
  assert.match(actions, /\{#if shufflePinned\}\s*<button\s+type="button"\s+class="icon-action pinned active"/);
  assert.match(actions, /\{#if onShuffleClick && !shuffleEnabled\}/);
});

test("DET-14: a fixed 12 dp spacer follows Play before the secondary actions", () => {
  assert.match(actions, /\.secondary \{\s*margin-left: 12px;/);
});

test("DET-15: the saved icon is the Material Check", () => {
  assert.match(actions, /const CHECK_PATH = "M9 16\.17 4\.83 12l-1\.42 1\.41L9 19 21 7l-1\.41-1\.41z";/);
});

test("DET-16: action circles and the season chip follow the background mode", () => {
  assert.match(actions, /\.actions:not\(\.on-backdrop\) \.icon-action \{\s*background: var\(--nuvio-surface-card\);/);
  assert.match(actions, /\.actions:not\(\.on-backdrop\) \.more \{\s*background: color-mix\(in srgb, var\(--nuvio-surface-card\) 82%, transparent\);/);
  assert.match(series, /\.series\.on-backdrop \.season-chip\.selected \{\s*background: color-mix\(in srgb, var\(--nuvio-text\) 8%, transparent\);/);
  assert.equal((view.match(/\{onBackdrop\}/g) ?? []).length >= 2, true);
});

test("DET-11: the episode menu offers Play manually while auto-play is on", () => {
  assert.match(view, /if \(showManualPlayOption\) \{\s*actions\.push\(\{\s*icon: "playArrow",\s*label: t\("play_manually"\),\s*onSelected: \(\) => playEpisode\(video, \{ manual: true \}\),/);
});

test("DET-12: no invented Content Advisory row on Details", () => {
  assert.ok(!view.includes("Content Advisory"));
  assert.ok(!view.includes("parentalGuideFetch"));
});

const apiRs = readFileSync(join(root, "apps/desktop/src-tauri/src/api.rs"), "utf8");
const metaFetchRs = apiRs.slice(apiRs.indexOf("pub async fn meta_fetch("), apiRs.indexOf("pub async fn meta_fetch(") + 6000);

test("DET-07: meta_fetch returns the base meta; More Like This arrives through meta_related", () => {
  assert.ok(!metaFetchRs.slice(0, metaFetchRs.indexOf("\n}\n")).includes("related::apply"));
  assert.match(apiRs, /pub async fn meta_related\([\s\S]{0,800}crate::related::apply\(&state, meta, &kind, &id\)\.await/);
  assert.match(view, /void metaRelated\(item\.type, item\.id, \$state\.snapshot\(loaded\) as MetaDetails\)/);
  assert.match(view, /loaded\.moreLikeThis = result\.moreLikeThis;\s*loaded\.moreLikeThisSource = result\.moreLikeThisSource;/);
});

test("DET-08: series metadata is resolved across addons", () => {
  assert.match(metaFetchRs, /crate::meta_resolve::MetaResolver::new\(&kind\)/);
  assert.match(apiRs, /crate::meta_resolve::MetaResolver::new\(kind\)/);
});

test("DET-09: Back shows the cached meta at its previous scroll offset", () => {
  assert.match(metaFetchRs, /if for_details \{[\s\S]{0,300}\.or_else\(\|\| state\.cached_meta\(&kind, &id\)\)\s*\{\s*return Ok\(meta\);/);
  const app = read("App.svelte");
  assert.match(app, /\{ kind: "details", item: selected, scrollY: window\.scrollY \}/);
  assert.match(app, /detailsRestoreScrollY = previous\.scrollY;/);
  assert.match(app, /key\.startsWith\("details:"\) \? \(detailsRestoreScrollY \?\? 0\)/);
});

test("DET-21: Trakt connection and MDBList changes re-enrich the shown meta", () => {
  assert.match(view, /if \(modeChanged\) refreshRelated\(\);/);
  assert.match(view, /listen\("mdblist-auth-changed", \(\) => refreshMdbListRatings\(\)\)/);
});

test("DET-13: status and release date are localized and formatted", () => {
  assert.match(view, /localizedMediaStatusLabel\(meta\.status, isSeriesLike\)/);
  assert.match(view, /formatReleaseDateForDisplay\(meta\.releaseInfo\)/);
});

test("DET-17: Show More is a label plus a chevron icon, and the height animates", () => {
  assert.match(view, /t\("details_show_more"\)\.trimEnd\(\)\.replace\(\/\\u25be\$\/, ""\)\.trimEnd\(\)/);
  assert.match(view, /<Icon name=\{descriptionExpanded \? "keyboardArrowUp" : "keyboardArrowDown"\} size=\{20\} \/>/);
  assert.match(view, /\.show-more \{[^}]*gap: 5px;[^}]*min-height: 32px;[^}]*padding: 0 12px;/);
  assert.match(view, /descriptionSize\.animateTo\(to, spring\(400, 1, 1\)\)/);
});

test("DET-18: episode titles and codes come from the string resources", () => {
  assert.match(series, /t\("streams_episode_fallback_title"\)/);
  assert.match(series, /t\("compose_player_episode_code_full", video\.season, video\.episode\)/);
  assert.match(series, /t\("compose_player_episode_code_episode_only", video\.episode\)/);
  assert.ok(!series.includes("`S${video.season} E${video.episode}`"));
});

test("DET-19: a tab group opened on an episode starts on Episodes and crossfades", () => {
  const tabs = read("lib/details/TabbedSectionGroup.svelte");
  assert.match(tabs, /tabs\.findIndex\(\(tab\) => tab\.key === initialKey\)/);
  assert.match(tabs, /transition:fade=\{\{ duration: 200 \}\}/);
  assert.match(view, /initialKey=\{focusedEpisode && unit\.keys\.includes\("EPISODES"\) \? "EPISODES" : null\}/);
});

test("DET-20: episode ratings wait for the deferred work and the ratings setting", () => {
  assert.match(view, /if \(!deferredMetaWorkAllowed \|\| \(metaScreen\?\.episodeRatingsVisibility \?\? "SHOW_ALL"\) === "HIDE_EPISODES"\)/);
  assert.match(view, /extractImdbId\(current\.id\) \?\? extractImdbId\(item\.id\) \?\? current\.imdbId \?\? null/);
});

test("DET-22: the library gets the loaded meta, and a failure shows a toast", () => {
  assert.match(view, /posterShape: "poster",/);
  // RTW-03: a bare string rejection (an i18n key such as `library_server_title_unsupported`) is shown too.
  assert.match(view, /String\(failure instanceof Error \? failure\.message : failure\)\.trim\(\)/);
  assert.match(view, /showToast\(message \? localizeMessage\(message\) : t\("tracking_lists_update_failed"\)\)/);
  assert.match(view, /openListPicker\(libraryPreview\(\), refreshSaved\)/);
  assert.ok(!view.includes("libraryAdd(previewToLibrary(item))"));
});

test("DET-23: shuffle is offered only for series/tv/show/tvshow", () => {
  assert.match(view, /isEpisodicType\(meta\?\.type, false\) &&\s*\(savedShuffle\.enabled \|\| hasShuffleEpisodes\)/);
});

test("DET-24: 32 dp below the last section", () => {
  assert.match(view, /padding: 0 var\(--page-pad\) 32px;/);
});

test("DET-25: a season change fades and slides like AnimatedContent", () => {
  assert.match(series, /duration: 220,[\s\S]{0,120}translateX\(\$\{\(1 - t\) \* direction \* 20\}%\)/);
  assert.match(series, /duration: 170,[\s\S]{0,120}translateX\(\$\{\(1 - t\) \* -direction \* 20\}%\)/);
  assert.match(series, /\{#key currentSeason\}\s*<div class="season-content" in:seasonIn out:seasonOut>/);
});

// RDET-01: Back to a details page shows the enriched page (`metaScreenMeta`) at once while the
// settings fingerprint is unchanged, and `meta_related` answers from it without a new request.
// Behaviour: the `meta_screen_cache_tests` Rust tests.
test("RDET-01: details reuse the enriched page under the same settings fingerprint", () => {
  const api = readFileSync(join(root, "apps/desktop/src-tauri/src/api.rs"), "utf8");
  const metaFetch = api.slice(api.indexOf("pub async fn meta_fetch("), api.indexOf("let token = state.begin_request", api.indexOf("pub async fn meta_fetch(")));
  assert.match(metaFetch, /\.cached_meta_screen\(&kind, &id, fingerprint\)\s*\.or_else\(\|\| state\.cached_meta\(&kind, &id\)\)/);
  const related = api.slice(api.indexOf("pub async fn meta_related("), api.indexOf("fn meta_screen_fingerprint("));
  assert.match(related, /if let Some\(cached\) = state\.cached_meta_screen\(&kind, &id, fingerprint\)/);
  assert.match(related, /state\.cache_meta_screen\(&kind, &id, fingerprint, &enriched\)/);
  const fingerprint = api.slice(api.indexOf("fn meta_screen_fingerprint("));
  for (const part of ["mdblist.enabled", "enabled_providers_in_priority_order", "account_scope", "more_like_this_source", "trakt::is_connected", "tmdb.use_more_like_this", "tmdb.language"]) {
    assert.ok(fingerprint.slice(0, 1500).includes(part), part);
  }
});
