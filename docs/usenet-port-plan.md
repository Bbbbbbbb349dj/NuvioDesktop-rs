# Built-in Usenet port plan

> Historical notes for the retired desktop client. See the [GPUI build guide](../apps/desktop-gpui/README.md) for the current app.

Port of NuvioDesktop's built-in Usenet (`841a190fb`, PR #1440, merged in `f12021ddc`) to
NuvioDesktop-rs, 1:1. Upstream reference for Usenet: `upstream/Dev` @ `5e5ed53cd`.

The shared Usenet code (`commonMain`, `jvmSharedMain`) is identical at `9419c682c` (the port's
usual reference) and `5e5ed53cd`: only six commits separate them, and the Usenet ones touch only
`desktopMain`, `build.gradle.kts`, `DesktopStorage.clear()` and `AppFeaturePolicy.desktop.kt`. The
port already carries the stream, player and settings code of `9419c682c` with every Usenet branch
off (`AppFeaturePolicy.usenetEnabled = false`, `UsenetPlatform.isSupported = false`). This port
turns those branches on and adds what they call.

Hard rules (from the task, [archived plan](archive/PLAN.md) §1.2 and AGENTS.md): no Usenet presets (no indexer or provider
lists, hosts, URLs, logos or per-service links, also not in tests or docs); never read or use real
credentials; tests use local mocks only (fake Newznab HTTP server, fake NNTP server, stub engine);
never name external addons; no real app data.

## What upstream does on the desktop

- **Engine**: the Go engine `NuvioMedia/nuvio-usenet-engine`, release `usenet-desktop-7aa1cabcf859a259`,
  one executable per target (`nuvio-usenet-windows-x64.exe`, `-linux-x64`, `-macos-arm64`,
  `-macos-x64`). Gradle downloads it during a build (never at configuration time), checks its
  SHA-256 and packages it (Windows/Linux: inside the jar under `native/<os>/`, copied to the cache
  before it starts; macOS: in the bundle's resources). `-Dnuvio.usenet.engine=/path` overrides it.
  Usenet exists only where an engine exists: Windows and Linux on x64, and macOS.
- **Host** (`UsenetEngineHost.desktop.kt`): starts the executable as a child process, writes the
  bootstrap JSON line to stdin and keeps stdin open (the engine stops when the pipe closes, even if
  the app dies), reads the readiness line `{"protocol":1,"port":N}` from stdout within 15 s, drains
  and discards stderr (no credentials in logs). Stop: close stdin, wait 2 s, then kill. NZB cache in
  `<cache>/usenet-nzb`. No certificates passed (the engine reads the system trust store).
- **Sidecar protocol** (`UsenetSidecar.kt`): bootstrap `{token, nzbCacheDir, memoryMiB, certificates}`
  (token = two random UUIDs in hex); control requests on `http://127.0.0.1:<port>` with
  `Authorization: Bearer <token>`: `POST /sessions` (open), `DELETE /sessions/<id>` (close, answers
  the providers' report), `GET /sessions/<id>/diagnostics`; failures carry `X-Usenet-Failure` and
  `X-Usenet-Providers`. Stream URL `/stream/<id>/...`, subtitles `/subtitle/<id>/<n>/<file>`. One
  session at a time, prefetch, retirement retries, idle stop after 30 s (2 min after a prewarm for
  sources), memory profile restarts.
- **Storage** (`UsenetStorage.desktop.kt`): plain stores in the app data directory, like the
  desktop's other credentials: `nuvio_usenet_sources` (`profile_<id>` → sources JSON, credentials
  included), `nuvio_usenet_performance` (device-wide engine settings), `nuvio_usenet_indexer_state`,
  `nuvio_usenet_unplayable_releases`, `nuvio_usenet_source_stats`, and the startup report store.
- **Sync**: nothing Usenet is synced. Sources (providers, indexers, keys, passwords, sorting,
  filters, the place among addons) are profile-local and device-local; engine settings, indexer
  state, outcomes and statistics are device-wide. Deleting a profile removes its sources; an account
  reset (`LocalAccountDataCleaner`) clears every Usenet store.

## Where each piece lands

Crates stay free of tauri/wry/tao. The engine logic lives in `crates/nuvio-engines/src/usenet/`;
the Tauri shell glue in `apps/desktop/src-tauri/src/usenet*.rs`; screens in Svelte.

| Upstream (`composeApp/src/...`) | Port |
| --- | --- |
| `commonMain/.../usenet/UsenetSources.kt`, `UsenetEngineSettings.kt` | `nuvio-engines/src/usenet/model.rs` |
| `UsenetValidation.kt`, `UsenetUrls.kt`, `UsenetText.kt` (+ `jvmSharedMain/UsenetText.jvm.kt`) | `usenet/validation.rs`, `usenet/urls.rs`, `usenet/text.rs` |
| `UsenetXml.kt` | `usenet/xml.rs` |
| `NewznabProtocol.kt`, `NewznabClient.kt`, `NewznabIndexerState.kt`, `NewznabDates.kt` | `usenet/newznab/{protocol,client,state,dates}.rs` |
| `StreamRanking.kt`, `StreamRankingEngine.kt`, `StreamRankingEditing.kt`, `RankingPreviewer.kt` | `usenet/ranking/*.rs` |
| `UsenetReleaseLabels.kt`, `UsenetBadgeText.kt`, `UsenetStreams.kt` (constants) | `usenet/labels.rs`, `usenet/streams.rs` |
| `UnplayableReleases.kt` | `usenet/unplayable.rs` |
| `UsenetSourceStats.kt`, `UsenetStatsModels.kt` | `usenet/stats.rs`, `usenet/stats_models.rs` |
| `UsenetStartupReport.kt`, `UsenetStartupReports.kt` | `usenet/startup_report.rs` |
| `UsenetEngineUrls.kt`, `UsenetPreparationException.kt`, `UsenetSidecar.kt` | `usenet/engine_urls.rs`, `usenet/sidecar.rs` |
| `desktopMain/.../UsenetEngineHost.desktop.kt` | `usenet/engine_host.rs` (process host + binary resolution) |
| `BuiltInUsenetService.kt`, `BuiltInUsenetVideoIds.kt`, `UsenetMetadata.kt` | `usenet/service.rs`, `usenet/video_ids.rs`, `usenet/metadata.rs` |
| `UsenetFallback.kt`, `UsenetKeptLinks.kt`, `BuiltInUsenetOrder.kt`, `UsenetPlayback.kt` | `usenet/fallback.rs`, `usenet/kept_links.rs`, `usenet/order.rs`, shell `usenet.rs` |
| `ProviderTuning.kt`, `jvmSharedMain/NntpProviderTester.kt`, `NntpProviderTuner.kt` | `usenet/tuning.rs`, `usenet/nntp/{tester,tuner}.rs` |
| `UsenetPlatform.kt` + `desktopMain/UsenetPlatform.desktop.kt`, `UsenetRepository.kt` | shell `src-tauri/src/usenet.rs` (state, commands, events) |
| `desktopMain/UsenetStorage.desktop.kt` | shell `src-tauri/src/usenet_storage.rs` over `ApiState::store_*` (the port's `DesktopStorage.store`) |
| `AppFeaturePolicy.desktop.kt` (`usenetEnabled = true`) | `nuvio-core/src/app_feature_policy.rs`, `ui/src/lib/appFeaturePolicy.ts` (only where an engine exists) |
| `build.gradle.kts` (`downloadUsenetEngine`, packaging) | `tools/usenet-engine-pin.json` + `apps/desktop/src-tauri/build.rs` (download to `target/usenet-engine/...`, SHA-256) + `tauri.release.conf.json` |
| `native/usenet/licenses/*` (packaged under `licenses/usenet-engine`) | `apps/desktop/src-tauri/resources/licenses/usenet-engine/` |
| `settings/UsenetSettingsPage.kt`, `UsenetSourceSheets.kt` | `ui/src/views/settings/usenet/UsenetSettingsPage.svelte`, `UsenetSourceSheets.svelte` |
| `settings/UsenetSortingPage.kt` | `ui/src/views/settings/usenet/UsenetSortingPage.svelte` |
| `settings/UsenetStatsPage.kt`, `UsenetDiagnosticsPage.kt`, `UsenetProviderTuneDialog.kt` | `ui/src/views/settings/usenet/*.svelte` |
| `UsenetNoticeDialog.kt` | `ui/src/views/settings/usenet/UsenetNoticeDialog.svelte` |
| `SettingsScreen.kt`, `SettingsModels.kt`, `SettingsSearch.kt`, `IntegrationsSettingsPage.kt`, `PlaybackStreamSettings.kt`, `LicensesAttributionsPage.kt` (Usenet rows) | existing settings views |
| `AddonListRows.kt`, `AddonsScreen.kt` (built-in Usenet row, place among addons) | `ui/src/views/settings/AddonsPage.svelte` |
| `StreamSearchSessions.kt` (`usenetSource` target, `usenet:<configurationKey>` key) | `src-tauri/src/stream_search.rs` (STR-09 sessions) |
| `StreamsRepository.kt` (group, order, auto-play ids, outcome rearrangement) | `src-tauri/src/api.rs` stream loading + `stream_search.rs` |
| `StreamAutoPlaySelector.kt`, `StreamModels.kt` (`isUsenet` selectable) | `nuvio-core/src/stream_auto_play`, `nuvio-core/src/streams.rs` |
| `StreamLinkCacheRepository.kt` (Reuse Last Link of a built-in release) | `src-tauri/src/stream_auto_play.rs` / link cache |
| `PlaybackAvailability.kt` | `src-tauri/src/api.rs` (`can_stream`) |
| `StreamBadgeChip.kt`, `StreamCard.kt` (label badges) | `ui/src/views/StreamsPanel.svelte` |
| `StreamDestination.kt` (prepare before play, notices, fallback) | `src-tauri/src/source_coordinator.rs` + `StreamsPanel.svelte` |
| `PlayerStreamsRepository.kt`, `PlayerScreenRuntime*.kt`, `PlayerNextEpisodeAutoPlay.kt` | `src-tauri/src/player_host/{sources,source_fallback,next_episode_auto_play}.rs`, `player_host.rs` |
| `ProfileRepository.kt` (remove profile), `LocalAccountDataCleaner.kt`, `MainAppContent.kt` (foreground/background) | `profiles.rs`, `account_wipe.rs`, `main.rs` window focus |

## Slices

Each slice: one or a few commits, local-mock tests, one `PARITY_LEDGER.md` line per deviation,
full checks before each push.

1. **Engine host and pinned prebuilt.** Pin file, build-time download + SHA-256 check, binary
   resolution (override env var, bundle, dev target dir), process host (stdin bootstrap, stdout
   readiness, stderr drained, stop), licences, release bundle entry. Tests: a stub engine
   executable (built from a test-only Rust binary) for start/readiness/stop/early exit/timeout.
2. **Data model and storage.** Sources and engine settings (serde as upstream's JSON), validation,
   server URL, storage over the global store, profile removal, account reset, repository state.
3. **Settings UI.** Usenet settings page, provider/indexer sheets, notice dialog, entries in
   Settings, Integrations, Playback and Addons, licences row.
4. **Indexer search.** XML parser, Newznab protocol/client/state/dates, release labels, ranking
   engine, `BuiltInUsenetService.search`, indexer/provider tests (NNTP tester). Tests against a
   fake Newznab HTTP server and a fake NNTP server.
5. **Streams integration.** `UsenetStreamSource` in STR-09 search sessions, group placement among
   addons, sorting/filters/dedup, outcome labels and rearrangement, auto-play, Reuse Last Link,
   binge group, availability.
6. **Playback.** Sidecar sessions (prepare, prefetch, release, retirement), player handoff
   (engine URL, subtitles, first frame, failures), automatic fallback, notices.
7. **The rest.** Statistics page, sorting editor and preview, diagnostics and startup report,
   provider tuner, app foreground/background hooks.

## Status

- [x] Slice 1 — engine host and pinned prebuilt (`195fc955`)
- [x] Slice 2 — data model and storage (`61ae734d`)
- [x] Slice 3 — settings UI (sorting, diagnostics and statistics rows and the tuner come with their pages in slice 7; the built-in row of the Addons page and the auto-play addon list in slice 5)
- [x] Slice 4 — indexer search (the search glue is wired to the stream search in slice 5)
- [x] Slice 5 — streams integration: search in the shared sessions, placement, loading updates, outcome arrangement, Streams screen, auto-play selectability, the Addons page row, the auto-play addon list, Reuse Last Link of a built-in release and live outcome re-arrangement
- [x] Slice 6 — playback: engine sessions, prepare before Play (manual and auto-play), release on close, first frame, foreground/background, exit, automatic fallback on the Streams screen and in the player, prefetch, the player's Sources/Episodes panels and source fallback, and the engine's failure kinds during playback (read with a probe)
- [x] Slice 7 — the rest: startup diagnostics, source statistics, the custom sorting editor and the provider tuner (ported 1:1 with upstream's test NZB URL, by the user's decision of 2026-12-19)

## What is left (in order)

1. Linux packaging (since the Linux port merged into `main`, `76b377ee`; review RUS-02): `build.rs`
   downloads and verifies the pinned `linux-x64` engine and sets its executable bit, and the `.deb`
   ships it as `binaries/nuvio-usenet` (`tauri.linux.conf.json`); the flatpak test bundle copies it
   and refuses a `.deb` whose engine is missing or not executable. Not yet checked on Linux: that
   the installed file keeps its executable bit (upstream extracts it and sets the bit itself); see
   "Live validation". macOS has no bundle configuration yet, so a macOS build only has the engine
   its debug build downloaded.
   Independently, `is_supported` needs the engine file this build found at start-up
   (`usenet_platform::install`), so a build without one (a macOS release, or a Linux package that
   lost it) hides Usenet everywhere: Settings row, pages and search entry, Licences, the Addons
   row, Allowed addons, the stream search, auto-play and the Streams and player rows. Before this,
   `is_supported` checked only the platform and architecture, as upstream, and such a build showed
   and searched Usenet but could not play it.

## Live validation (user only, with real accounts)

- Linux (RUS-02): after `apt install ./Nuvio-rs_*_amd64.deb`, `/usr/lib/Nuvio-rs/binaries/nuvio-usenet`
  exists with mode 755, Settings → Integrations lists Usenet and a release plays; a build without
  the engine shows no Usenet anywhere.
- Slice 1: the Windows installer starts `binaries/nuvio-usenet.exe` from the install folder (no
  console window) and the engine stops when the app quits, including after a crash (Task
  Manager shows no leftover `nuvio-usenet.exe`).
- Slice 4: "Test connection" on a real provider (TLS on 563 and plain on 119; wrong password
  gives the sign-in message; a busy account gives the refused message), "Test indexer" on a real
  Newznab indexer (good key passes; a wrong key fails and the indexer row shows the sign-in
  problem); the indexer row shows "API hits left" when the indexer reports it.
- Slice 6, fallback: with "Automatic Usenet fallback" on, Play a release whose articles are missing
  while later releases are fine: the loading screen says "Articles missing on your providers.
  Trying next release (attempt 1)…" and the next release plays; with every release bad the toast
  says "No other Usenet release opened…". With "Prefetch" on, Play on the first release starts
  noticeably faster after the list has been open for a few seconds.
- Slice 6, player: while a non-Usenet source plays, pick a built-in Usenet release in the
  player's Sources panel: it opens and plays (a "Trying next release" toast appears only when
  fallback moves on); the rows show whole-season sizes in the app language.
- Slice 6, in-player fallback: with "Automatic Usenet fallback" on, a release whose articles go
  missing during playback (the engine gives up) moves on to the next release from the same
  position, with a "Trying next release" toast; with fallback off the error shows, and the
  release is listed UNAVAILABLE on the next search.
- Slice 5, reuse: with Reuse Last Link on, play a built-in release, go back and open the same
  title again: it opens directly ("Opening…") with the same release; after it fails (or the
  provider changes so it cannot open) the list shows instead.
- Slices 5–6: a movie and an episode with a real indexer and provider list built-in results
  where Built-in Usenet sits among the addons; Play opens the release ("Opening…" then the
  player), subtitles shipped in the release appear, leaving the player frees the session, and a
  release with missing articles shows the plain "missing parts" message and is listed last with
  UNAVAILABLE on the next search; a played release shows AVAILABLE.
- Slice 7, provider tuner: on a saved provider, "Tune connections" with a real account over TLS
  (563) and plain (119): the limit line, the readings, the recommendation and the data used
  (often more than 1 GB) appear; Apply stores the port and allowance, the sheet shows them, and
  they are still there after an app restart. A wrong password gives the sign-in message; a busy
  account (all slots in use on another device) gives the refused message or a lower limit; Stop
  in the middle says "Stopped. Nothing was changed." and the provider's dashboard shows no
  connection left open; Run again after Stop starts cleanly.
