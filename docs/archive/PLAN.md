# Technical Migration Plan — `NuvioDesktop-rs` (Parallel Rust Project)

> Historical notes for the retired desktop client. See the [GPUI build guide](../../apps/desktop-gpui/README.md) for the current app.

> **Reference baseline (read-only):** `NuvioMedia/NuvioDesktop` (`upstream/Dev` @ `9419c682c`, 2026-12-16 — 36 feature modules, ~254,000 lines relevant to Desktop).
> **Local and remote target (phase 1):** this repository → remote `origin` at `https://github.com/kernexshadow/NuvioDesktop-rs` (personal account with full write access, CI and releases; migration/transfer to `NuvioMedia` comes later, if the organization adopts it).
> **Intended audience of this document:** An executable specification for implementing the project phase by phase without architectural ambiguity.

---

## 1. Principles, Scope and Inviolable Rules

### 1.1 Two-project parallel model
- **`NuvioDesktop` (current, Compose/JVM)** stays untouched as the production application and living reference at `../NuvioDesktop`.
- **`NuvioDesktop-rs` (new, Tauri v2 + Rust + Svelte 5)** lives in a separate repository (this one), with `origin` at **`kernexshadow/NuvioDesktop-rs`** in phase 1 (without depending on write permissions in `NuvioMedia`), and ports features **by closed milestones**, not chasing daily `upstream/Dev` commits while the base is not yet stable.
- **Do not reuse** the old worktree `../NuvioDesktop-wt-rust` (`80d8ce33d`, from October 2026, 1,612 commits behind and based on Dioxus Desktop 0.7). It may only be consulted occasionally for minor `nuvio-addons` details or palettes.

### 1.2 Mandatory guardrails
1. **Never modify** `../NuvioDesktop` or `../NuvioTV`. Always read the `NuvioDesktop` reference code through `git show upstream/Dev:<path>` (after a read-only `git fetch upstream`) so an outdated local checkout is never consulted.
2. **Full runtime data isolation:** during the parallel phase, `NuvioDesktop-rs` writes **only** to its own folder (`%APPDATA%\Nuvio-rs`, `~/Library/Application Support/Nuvio-rs`, `~/.config/nuvio-rs`). Reading the current `NuvioDesktop` folder (`%APPDATA%\Nuvio`, etc.) is **strictly read-only**, for optional import.
3. **Full decoupling between domain and Tauri:** no crate under `crates/*` may depend on `tauri`, `wry` or `tao`. All Tauri glue lives exclusively in `apps/desktop/src-tauri`. If the UI ever moves to Slint/GPUI, `crates/*` stays 100% reusable.
4. **No Usenet presets and no external addon names:** never include predefined lists of Usenet indexers/providers, URLs/hosts, logos or external addon names in code, tests, comments or fixtures.
5. **Secrets out of Git:** never hardcode or commit Supabase, TMDB, Trakt, Simkl, MDBList, IntroDB, Sentry, Discord, IMDb or Premiumize keys. Use `.env.local` (in `.gitignore`) in development and environment variables/secrets in CI.
6. **Language of code and UI:** code, comments, commits, tests and the base interface texts (`en`) are always in English. Translations derive from the `NuvioDesktop` resources.

---

## 2. Technology Stack and Environment Prerequisites

| Layer | Choice | Technical reason |
|---|---|---|
| **Desktop shell** | **Tauri v2** (`tauri = "2"`) | Native installers (MSI/NSIS, DMG, Flatpak/AppImage), auto-updater, `nuvio://` deep links, single-instance, OS WebView, no JVM/JNA/AWT. |
| **Frontend UI** | **Svelte 5 (Runes) + TypeScript + Vite** | No Virtual DOM, fine-grained reactivity (`$state`/`$derived`), scoped CSS ideal for replicating `ThemeColors.kt`/`Tokens.kt` 1:1, minimal bundle, zero Rust↔DOM IPC per animation frame. |
| **Backend & domain** | **Rust (Edition 2024, `rustc >= 1.99`)** | Modular Cargo workspace, `tokio`, `reqwest` (`rustls-tls`), `serde`, `rusqlite` (WAL), `libloading`, `rquickjs`, `gilrs`. |
| **Video player** | **`libmpv`** (`vo=gpu-next`, HDR, RTX VSR/HDR) | Loaded dynamically (`libmpv-2.dll` / `libmpv.2.dylib` / `libmpv.so.2`), without rewriting the decoder. |
| **Player HUD** | **`player-ui/` synced from `NuvioDesktop`** | Directly reuses the ~11,420 lines of `controls.html`/`css`/`js`, `loading-indicator.js` and `party.css`/`js` without rewriting. |
| **Streaming engines** | **`nuvio_engine`** (P2P C/C++ via FFI) + **`nuvio-usenet-engine`** (Go HTTP sidecar) | Reuses the organization's canonical binaries without duplicating the BitTorrent or NNTP/RAR/BD protocols. |

### 2.1 Prerequisites on the current Windows machine
Audit of this machine on 2026-12-11:
- **Already installed:** `rustc 1.99.1`, `cargo 1.99.1`, `git 2.55`, `winget 1.30`, MSVC/Windows SDK (validated by earlier Rust builds), `libmpv-2.dll` (115 MB) and `nuvio_engine.dll` (11.7 MB) in `../NuvioDesktop/composeApp\src\desktopMain\native\windows\`.
- **Missing (install before Milestone 0):**
  1. **Node.js LTS** (`winget install --id OpenJS.NodeJS.LTS -e`)
  2. **pnpm** (`corepack enable` and `corepack prepare pnpm@latest --activate`)
  3. **Tauri CLI v2** (`cargo install tauri-cli --version "^2" --locked`, or through `@tauri-apps/cli` in `devDependencies`)
- **Linux (CI / dev):** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libmpv-dev`, `libx11-dev`, `libxcomposite-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.
- **macOS (CI / dev):** Xcode Command Line Tools + `libmpv.2.dylib` + the `NuvioDesktop` runtime dylibs (`arm64` / `x86_64`).

---

## 3. Repository and Crate Architecture

```text
NuvioDesktop-rs/
├── Cargo.toml                      # Rust workspace (resolver = "2", edition = "2024")
├── PARITY_LEDGER.md                # Per-module tracking against NuvioDesktop upstream/Dev
├── .env.example                    # Config variable names (no values)
├── .gitignore
├── crates/
│   ├── nuvio-core/                 # Domain models, 12 palettes + AMOLED, tokens, stream formatter/ranking
│   ├── nuvio-storage/              # SQLite (WAL) + atomic JSON + keyring + read-only DesktopStorage (.properties) importer
│   ├── nuvio-net/                  # HTTP client (reqwest + rustls), opt-in IPv4-only/first, proxy headers, rate-limit/retry
│   ├── nuvio-addons/               # Stremio protocol (transport URLs, manifest, catalogs, meta, streams, subtitles)
│   ├── nuvio-metadata/             # TMDB, IntroDB, IMDb episode ratings, trailers, parental guide
│   ├── nuvio-trackers/             # Trakt, Simkl, MDBList, watch progress, watched, calendar, shuffle, collections
│   ├── nuvio-sync/                 # Supabase Auth, profiles, PIN crypto, Cloud Sync, device session, Watch Party signaling
│   ├── nuvio-engines/              # P2P (nuvio_engine FFI), Usenet (nuvio-usenet-engine sidecar), Debrid, Servers, QuickJS (rquickjs)
│   ├── nuvio-player/               # PlayerBackend abstraction + libmpv FFI + Win/macOS/Linux bridges + controls/update state + ASR/AutoSync
│   └── nuvio-platform/             # Discord RPC, gamepad (gilrs), sleep inhibit / MPRIS (zbus on Linux), DWM chrome, external player
├── apps/
│   └── desktop/
│       ├── package.json            # pnpm + Vite + Svelte 5 + TypeScript + @tauri-apps/api
│       ├── vite.config.ts
│       ├── player-ui/              # Synced mirror of NuvioDesktop/composeApp/src/desktopMain/resources/player-ui/
│       ├── ui/                     # Svelte 5 application (Home, Search, Library, Details, Settings, Focus/Gamepad)
│       └── src-tauri/              # Tauri v2 binary, tauri.conf.json, IPC commands, events, lifecycle, packaging
└── tools/
    ├── sync-player-ui.py           # Copies player-ui/ from NuvioDesktop upstream/Dev and records the SHA
    ├── import-i18n.py              # Converts composeResources/values-*/strings.xml -> apps/desktop/ui/src/i18n/*.json
    └── dev-stage-natives.py        # Copies libmpv / nuvio_engine to apps/desktop/src-tauri/binaries/ in dev
```

### 3.1 Architecture diagram

```mermaid
flowchart TB
    subgraph Shell["apps/desktop (Tauri v2)"]
        UI["Svelte 5 UI (Main WebView)"]
        IPC["src-tauri (Tauri IPC & Window Manager)"]
        HUD["player-ui/controls.html (Transparent Overlay WebView)"]
    end

    subgraph Core["crates/ (100% Rust, no Tauri dependency)"]
        DOM["nuvio-core & nuvio-storage"]
        NET["nuvio-net, nuvio-addons, nuvio-metadata"]
        TRK["nuvio-trackers & nuvio-sync"]
        ENG["nuvio-engines (P2P / Usenet / Debrid / QuickJS)"]
        PLY["nuvio-player (libmpv + Native Host Bridge)"]
        PLT["nuvio-platform (Gamepad / Discord / MPRIS / DWM)"]
    end

    subgraph Native["Native Binaries & Services"]
        MPV["libmpv (vo=gpu-next / HDR / RTX VSR)"]
        P2P["nuvio_engine (.dll/.dylib/.so)"]
        USN["nuvio-usenet-engine (Go HTTP sidecar)"]
    end

    UI <-->|"invoke / events"| IPC
    IPC --> DOM
    IPC --> NET
    IPC --> TRK
    IPC --> ENG
    IPC --> PLY
    IPC --> PLT
    PLY <-->|"wid / properties / events"| MPV
    PLY <-->|"playerUpdate / playerControls / postMessage"| HUD
    ENG <-->|"C ABI (libloading)"| P2P
    ENG <-->|"Local HTTP"| USN
```

### 3.2 Crate boundary rules
- `nuvio-core` has no network, disk or operating system dependencies (only `serde`, `thiserror`, `chrono`/`time`, `regex`).
- `nuvio-storage` depends only on `nuvio-core`.
- `nuvio-addons`, `nuvio-metadata`, `nuvio-trackers` and `nuvio-sync` depend on `nuvio-core`, `nuvio-net` and `nuvio-storage`.
- `nuvio-player` depends only on `nuvio-core` (plus OS/FFI libraries behind `#[cfg(target_os = ...)]`).
- `apps/desktop/src-tauri` is the only composer that joins all crates and exposes them through `#[tauri::command]` commands and Tauri events.

---

## 4. Critical Player Architecture (`crates/nuvio-player`)

> [!IMPORTANT]
> **Central decision:** Do not embed `libmpv` behind Tauri's main WebView by making the whole app transparent. Instead, create a **native player host only during playback** inside the Tauri window — replicating the proven model of the current `NuvioDesktop`, which guarantees `vo=gpu-next`, real HDR, RTX VSR/HDR and 1:1 reuse of `player-ui/` without modifying `controls.js`.

### 4.1 Strategy per operating system

#### Windows (Priority 1 — Milestone 0)
Exact reference: `NuvioDesktop/composeApp/src/desktopMain/native/windows/player_bridge.cpp` (3,241 lines in `upstream/Dev`).
1. **Win32 hierarchy:**
   - The Tauri window provides the root `HWND` through `window.hwnd()`.
   - When playback opens, `nuvio-player` creates a child window `containerHwnd` (`WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS`) over the Tauri window's client area (with a dedicated Win32 UI thread + `messageHwnd`, avoiding any blocking of Tauri's main event loop).
   - `libmpv-2.dll` (loaded through `libloading`) receives `wid = containerHwnd as i64`, `vo=gpu-next`, `target-colorspace-hint=yes`, `hwdec=auto` (or `d3d11va` + `d3d11-adapter=NVIDIA` + `vf=d3d11vpp=scale=2:scaling-mode=nvidia` when RTX VSR is on; RTX HDR support and `decoderPriority` 0/1/2), `demuxer-max-bytes=150MiB`, `demuxer-max-back-bytes=50MiB` (upstream values; see `PARITY_LEDGER.md`), `hr-seek=no`, `volume-max=200`, `input-vo-keyboard=no`, `osc=no`, `keep-open=yes`.
   - On the **same `containerHwnd`**, an `ICoreWebView2Controller` is created (through the `webview2-com` + `windows` crates) with `ICoreWebView2Controller2::SetDefaultBackgroundColor({0, 0, 0, 0})`, pointed at a loopback HTTP server on `127.0.0.1:<ephemeral_port>` that serves `apps/desktop/player-ui/controls.html` and local assets (including `loading-indicator.js`, `party.css`, `party.js`).
   - **WebView2 warmup:** keep an asynchronous warmup at startup (as `startWebView2Warmup` in `player_bridge.cpp`) to avoid the delay of the first player opening.
2. **Critical invariants inherited from `NuvioDesktop` (must be preserved):**
   - **Teardown with timeout:** never block indefinitely in `Close()`/`DestroyWindow` (`UI_TASK_TIMEOUT_MS = 2000`, `SHUTDOWN_JOIN_TIMEOUT_MS = 3000`).
   - **State reads off the UI thread:** polling of `mpv` properties and `mpv_wait_event` events on a dedicated thread; the UI thread only receives a ready push for `ExecuteScript`.
   - **`pendingControlsJson` buffering:** always keep the last JSON of `window.playerControls(...)` and only inject it after `controlsReady` (and resend it on WebView reload/crash).
   - **DWM dark chrome + borderless fullscreen:** when leaving borderless fullscreen, always reapply `DWMWA_USE_IMMERSIVE_DARK_MODE`, `DWMWA_CAPTION_COLOR`, `DWMWA_BORDER_COLOR`, `DWMWA_TEXT_COLOR` so no white bar flashes.
   - **Focus and keys:** `AcceleratorKeyPressed` intercepting `VK_F11`, focus on `#playerRoot` (`focus({preventScroll:true})`), `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)` while playing.
   - **PiP (Picture-in-Picture):** `reparent_surface(new_host_hwnd)` moves `containerHwnd` (`SetParent` + `WS_CHILD` style) to a Tauri PiP window with a locked aspect ratio.

#### macOS (Milestone 3/4)
Exact reference: `NuvioDesktop/composeApp/src/desktopMain/native/macos/player_bridge.mm` (3,951 lines in `upstream/Dev`).
- **Pragmatic approach:** instead of manually translating 3,900 lines of Objective-C++ (`CAOpenGLLayer`, `CAMetalLayer`/EDR, `WKWebView`, `MPNowPlayingInfoCenter`) to `unsafe` `objc2`, compile a thin `.mm` layer through the `cc` crate in `crates/nuvio-player/build.rs` (derived from `macos/player_bridge.mm`, only replacing the JNI calls with `extern "C"` callbacks into Rust). This keeps 100% of the EDR/HDR, live-resize, titlebar drag and Now Playing support without reintroducing bugs that were already fixed.

#### Linux (Milestone 3/4 — WebKitGTK mitigation)
Exact reference: `NuvioDesktop/composeApp/src/desktopMain/native/linux/player_bridge.cpp` (2,482 lines in `upstream/Dev`).
- **Player:** reuse the proven logic of `linux/player_bridge.cpp` (X11 `wid` + offscreen WebKitGTK XComposite + asynchronous Cairo snapshot with generation stamp/watchdog -> `mpv` OSD overlay + logical HiDPI fix `#1243` + loading screen fade), compiled as a thin `.cpp` without JNI or ported to Rust `gtk`/`webkit2gtk`, **plus** pure-Rust `zbus` for MPRIS (`LinuxMprisPlayer`) and the screensaver inhibitor (`LinuxScreenSaverInhibitor`, replacing `dbus-java`).
- **Wayland:** force `GDK_BACKEND=x11` only if the player needs an X11 `wid` (or open a documented fallback mode) until stable Wayland subsurface + `mpv` support exists.

### 4.2 `PlayerBackend` trait contract in `crates/nuvio-player`
It must cover 100% of the surface of `NuvioDesktop/composeApp/src/desktopMain/kotlin/com/nuvio/app/features/player/desktop/NativePlayerBridge.kt`:

```rust
pub struct PlayerInitConfig {
    pub source_url: String,
    pub header_lines: Vec<String>,
    pub lavf_options: Option<String>, // ClearKey DRM / extra lavf opts
    pub play_when_ready: bool,
    pub initial_position_ms: i64,
    pub controls_page_url: String,
    pub decoder_priority: DecoderPriority, // HardwareOnly=0, Auto=1, Software=2
    pub nvidia_rtx_super_resolution: bool,
    pub nvidia_rtx_hdr: bool,
}

pub struct PlayerPlaybackSnapshot {
    pub duration_ms: i64,
    pub position_ms: i64,
    pub buffered_position_ms: i64,
    pub volume_level: f64, // 0.0..=2.0 (200%)
    pub paused: bool,
    pub loading: bool,
    pub ended: bool,
    pub speed: f32,
    pub audio_tracks: Vec<MpvTrack>,
    pub subtitle_tracks: Vec<MpvTrack>,
}

pub trait PlayerBackend: Send + Sync {
    fn create(host: NativeHostHandle, cfg: PlayerInitConfig, on_event: PlayerEventCallback) -> Result<Self, PlayerError> where Self: Sized;
    fn dispose(&self);
    fn update_controls_json(&self, controls_json: &str);
    fn request_focus(&self);
    fn layout_subviews(&self, width: u32, height: u32);
    fn reparent_surface(&self, new_host: NativeHostHandle) -> Result<(), PlayerError>;
    fn set_paused(&self, paused: bool);
    fn seek_to(&self, position_ms: i64);
    fn seek_by(&self, offset_ms: i64);
    fn set_speed(&self, speed: f32);
    fn set_volume(&self, level: f32);
    fn adjust_volume(&self, delta: f32);
    fn set_resize_mode(&self, mode: ResizeMode);
    fn select_audio_track(&self, track_id: i32);
    fn set_audio_languages(&self, languages_csv: &str);
    fn select_subtitle_track(&self, track_id: i32);
    fn add_subtitle_url(&self, url: &str);
    fn clear_external_subtitles(&self, select_track_id: Option<i32>);
    fn set_subtitle_visible(&self, visible: bool);
    fn set_subtitle_delay_ms(&self, delay_ms: i32);
    fn apply_subtitle_style(&self, style: &SubtitleStyle);
    fn set_subtitle_appearance(&self, appearance: &SubtitleAppearance);
    fn string_property(&self, name: &str) -> Option<String>;
    fn snapshot(&self) -> PlayerPlaybackSnapshot;
    fn set_now_playing_metadata(&self, title: &str, subtitle: &str, artwork_url: &str);
}
```

### 4.3 Bidirectional contract with `player-ui/` (zero changes to `controls.js`)
- **Native → JS (already expected by `controls.js`):**
  - `window.playerUpdate({ duration, position, bufferedPosition, volumeLevel, paused, loading, audioTracks, subtitleTracks })` — pushed every ~250–500 ms and on track/state changes.
  - `window.playerControls(nextState)` — pushed whenever the structural state changes (use structural dedup equivalent to `NativeControlsStructureKey` in `NativePlayerController.kt`).
  - `window.nuvioNativeViewportChanged()` / `window.nuvioNativeResizeEnded()` — notified on window resize.
- **JS → Native (65 events in `controls.js` + `party.js`, sent through `postMessage({ type, value })`):**
  - **Handled inside the bridge (zero latency):** `controlsReady`, `setPlaybackState`, `setPlaybackStateQuiet`, `selectSubtitleTrack`, `dragWindow`, `resizeWindow`.
  - **Forwarded to the Rust `PlayerSessionController`:** `back`, `backToEpisodes`, `toggleFullscreen`, `pictureInPicture`, `scrubChange`, `scrubFinish`, `seekBack`, `seekForward`, `setPlaybackSpeed`, `volumeChange`, `volumeChangeTemporary`, `selectAudioTrack`, `selectBuiltInSubtitleTrack`, `selectAddonSubtitle`, `selectChapter`, `selectEpisode`, `selectEpisodeStream`, `selectSource`, `sources`, `episodes`, `reloadSources`, `reloadEpisodeStreams`, `streamInfo`, `skipInterval`, `playNextEpisode`, `dismissNextEpisode`, `exitStillWatching`, `parentalGuideComplete`, `toggleChrome`, `hideChrome`, `keepChromeVisible`, `cursorActivity`, `enableP2pForPlayerControls`, `cancelP2pForPlayerControls`, `submitIntroSegment`, `submitIntroStart`, `submitIntroEnd`, `submitIntroCommit`, `subtitleVisibility`, `subtitleDelayDelta`, `subtitleDelayReset`, `subtitleCustomStyleToggle`, `subtitleFontSizeDelta`, `subtitleFont`, `subtitleFontImport`, `subtitleFontRemove`, `subtitleBoldToggle`, `subtitleTextOpacity`, `subtitleBackgroundOpacity`, `subtitleOutlineToggle`, `subtitleShadowToggle`, `subtitleShadowSizeDelta`, `subtitleShadowOpacityDelta`, `subtitleBottomOffsetDelta`, `subtitleStyleReset`, `subtitleAutoSyncCapture`, `subtitleAutoSyncCue`, `subtitleAutoSyncReload`, and Watch Party (`partyStart`, `partySwitch`, `partyCopyInvite`, `partyChatVisible`).

---

## 5. Storage, Compatibility and Configuration

### 5.1 Isolated directories during the parallel phase

| OS | Current `NuvioDesktop` *(read-only, for import)* | `NuvioDesktop-rs` *(read and write)* | `NuvioDesktop-rs` cache |
|---|---|---|---|
| **Windows** | `%APPDATA%\Nuvio` | `%APPDATA%\Nuvio-rs` | `%LOCALAPPDATA%\Nuvio-rs\Cache` |
| **macOS** | `~/Library/Application Support/Nuvio` | `~/Library/Application Support/Nuvio-rs` | `~/Library/Caches/Nuvio-rs` |
| **Linux** | `$XDG_CONFIG_HOME/nuvio` (`~/.config/nuvio`) | `$XDG_CONFIG_HOME/nuvio-rs` (`~/.config/nuvio-rs`) | `$XDG_CACHE_HOME/nuvio-rs` (`~/.cache/nuvio-rs`) |

### 5.2 Persistence architecture in `crates/nuvio-storage`
- **SQLite (`nuvio.db`, `rusqlite` with `bundled`, `WAL` mode, `foreign_keys = ON`):**
  - Tables versioned by migrations (`PRAGMA user_version`): `profiles`, `addons`, `library_items`, `watch_progress`, `watched_items`, `collections`, `search_history`, `binge_group_cache`, `stream_link_cache`, `downloads`, `calendar_cache`, `trakt_library`, `trakt_comments`, `mdblist_sync`, `simkl_sync`, `episode_notifications`.
- **Atomic settings JSON (`settings.json`):** write to `settings.json.tmp` + `sync_all()` + `rename()` (removes the cursor/corruption crashes of the `.properties` `DesktopStorage`).
- **Credentials / tokens:** stored through `keyring` (Windows Credential Manager / macOS Keychain / Linux Secret Service) with an optional encrypted fallback in the app directory when Secret Service is missing on Linux.
- **Read-only `DesktopStorage` importer:** a Java `.properties` parser (`\uXXXX`, `\:`, `\=` escapes, line continuation) that selectively reads the 58 stores of `NuvioDesktop/composeApp/src/desktopMain/kotlin/com/nuvio/app/core/storage/DesktopStorage.kt` (starting in Milestone 1 with `nuvio_addons`, `nuvio_theme_settings`, `nuvio_home_catalog_settings`, `nuvio_library`, `nuvio_watch_progress`, `nuvio_player_settings`).

### 5.3 Runtime configuration (equivalent to the 12 `*Config` of `build.gradle.kts`)
Create `crates/nuvio-core/src/config.rs`, filled through `build.rs` (in release) or `.env.local` (in debug), covering the 12 `NuvioDesktop` integrations:
`SUPABASE_URL`, `SUPABASE_ANON_KEY`, `SUPABASE_FALLBACK_URL`, `SENTRY_DESKTOP_DSN`, `SENTRY_ENVIRONMENT`, `TMDB_API_KEY`, `TRAKT_CLIENT_ID`, `TRAKT_CLIENT_SECRET`, `SIMKL_CLIENT_ID`, `SIMKL_CLIENT_SECRET`, `DISCORD_CLIENT_ID`, `MDBLIST_API_KEY`, `INTRODB_BASE_URL`, `IMDB_RATINGS_BASE_URL`, `PREMIUMIZE_CLIENT_ID`, `COMMUNITY_URLS`.

---

## 6. Design System, Svelte 5 UI, Gamepad and Linux Mitigation

### 6.1 1:1 visual fidelity
Extract the literal values from `NuvioDesktop` (`upstream/Dev`):
- **Palettes & themes:** `ThemeColors.kt` (12 official palettes + AMOLED Pure Black `#000000`) + `CustomThemeColors.kt` → CSS custom properties (`--nuvio-bg`, `--nuvio-surface`, `--nuvio-accent`, `--nuvio-on-accent`, etc.).
- **Tokens & navigation:** `Tokens.kt`, `DesktopNavigationBar.kt`, `FloatingNavigationBar.desktop.kt` (`Adaptive`, `Expanded`, `Compact` modes, accent glow, `F11` fullscreen).
- **Typography:** copy `jetbrains_sans_regular.ttf`, `jetbrains_sans_semibold.ttf`, `jetbrains_sans_bold.ttf` to `apps/desktop/ui/public/fonts/` and load them through a normal `@font-face` (never inline base64 in the `<head>`).
- **Screens and components:** keep state split into independent Svelte 5 stores (`themeStore`, `navStore`, `homeStore`, `searchStore`, `libraryStore`, `detailsStore`, `playerStore`, `settingsStore`) — never a single global object cloned on every render.

### 6.2 Mandatory performance policy on Linux (WebKitGTK)
- At startup, the Tauri backend exposes `platform: "windows" | "macos" | "linux"` and `<body>` gets `data-platform="linux"`.
- In CSS:
  ```css
  :root[data-platform="linux"] .glass-surface {
    backdrop-filter: none !important;
    -webkit-backdrop-filter: none !important;
    background: rgba(20, 20, 24, 0.92);
  }
  ```
- Every horizontal shelf and catalog/search/library grid uses **virtualization** (or windowing) + `loading="lazy"` + an HTTP/disk image cache managed in Rust (the `nuvio-img://` custom protocol with optional poster resizing, greatly reducing WebView RAM).
- Official Linux packaging: **Flatpak** (pins the WebKitGTK version across distros) + a secondary AppImage, with safe detection of a `WEBKIT_DISABLE_DMABUF_RENDERER=1` fallback when a known NVIDIA/Wayland renderer failure occurs.

### 6.3 Keyboard, gamepad and focus rings
- `crates/nuvio-platform` uses `gilrs` to read controllers (Xbox/PlayStation/Steam Deck) on a dedicated thread and emits normalized events (`Up`, `Down`, `Left`, `Right`, `Confirm`, `Back`, `ShoulderLeft`, `ShoulderRight`, `Menu`) to the UI (or to the player while it is active).
- In the Svelte 5 UI: a central spatial focus manager + focus rings with the theme accent gradient, smooth scroll animation keeping a margin from the edge, and suppression of pointer hover when the keyboard/gamepad takes control (aligned with the 2026-12-09 commits in `upstream/Dev`).

### 6.4 Internationalization (25+ languages without retranslation)
- `tools/import-i18n.py` reads `composeApp/src/commonMain/composeResources/values*/strings.xml` from `NuvioDesktop` (`upstream/Dev`) and generates `apps/desktop/ui/src/i18n/<locale>.json` files (converting the `%1$s`/`%d` placeholders to named keys).

---

## 7. Mapping of the 36 `NuvioDesktop` Modules (`upstream/Dev`)

| Module (`upstream/Dev`) | Rust crate | UI layer | Milestone | Notes / reference |
|---|---|---|---|---|
| `player` | `nuvio-player` | `player-ui/` + overlay | **Milestone 0** | `libmpv` + `controls.html` + `NativePlayerBridge.kt` + `NativePlayerController.kt` |
| `addons` | `nuvio-addons` | Settings → Addons | **Milestone 1** | `AddonTransportUrls.kt`, `AddonManifestParser.kt`, `AddonRepository.kt` |
| `home` | `nuvio-addons` + `nuvio-core` | `HomeView.svelte` | **Milestone 1** | Hero carousel + shelves + landscape/poster mode + `HomeCatalogSettingsStorage` |
| `catalog` | `nuvio-addons` | `CatalogView.svelte` | **Milestone 1** | Pagination (`skip`), genre/extra filters |
| `search` | `nuvio-addons` + `nuvio-storage` | `SearchView.svelte` | **Milestone 1** | Multi-addon search + Discover + `SearchHistoryStorage` |
| `details` | `nuvio-addons` + `nuvio-metadata` | `DetailsView.svelte` | **Milestone 1 / 2** | Meta + seasons/episodes + cast + trailers (TMDB in Milestone 2) |
| `streams` | `nuvio-core` + `nuvio-addons` | `StreamsPanel.svelte` | **Milestone 1 / 2** | Resolution, formatting/badges, filters, sorting, binge group & link cache |
| `library` | `nuvio-storage` | `LibraryView.svelte` | **Milestone 1** | Local library + display settings (sync in Milestone 2) |
| `settings` | `nuvio-core` + `nuvio-storage` | `SettingsView.svelte` | **Milestone 1–4** | 12 themes + AMOLED + NavBar + Player + Addons + Integrations (grows per milestone) |
| `auth` | `nuvio-sync` | `AuthModal.svelte` | **Milestone 2** | Supabase Auth + `DeviceSessionRegistration` + `AuthStorage` |
| `profiles` | `nuvio-sync` + `nuvio-storage` | `ProfileSwitcher.svelte` | **Milestone 2** | Multiple profiles, avatars, PIN crypto (`ProfilePinCrypto.desktop.kt`) |
| `cloud` | `nuvio-sync` | Settings → Sync | **Milestone 2** | Addons/library/progress/settings sync through Supabase |
| `watchprogress` | `nuvio-trackers` + `nuvio-storage` | Home (Continue Watching) | **Milestone 2** | Resume, thresholds, `ContinueWatchingEnrichment`, resume prompt |
| `watched` | `nuvio-trackers` + `nuvio-storage` | Details / badges | **Milestone 2** | Watched state of movies and episodes |
| `watching` | `nuvio-trackers` | Player / Details | **Milestone 2** | Active scrobbling |
| `tmdb` | `nuvio-metadata` | Details / Home / Search | **Milestone 2** | TMDB enrichment (3 s timeout + late application), ratings, cast, trailers |
| `trailer` | `nuvio-metadata` | Details | **Milestone 2** | Trailer extraction and playback |
| `trakt` | `nuvio-trackers` | Settings + Details + CW | **Milestone 2** | OAuth device flow, watched/progress/library sync, comments |
| `simkl` | `nuvio-trackers` | Settings + Details + CW | **Milestone 2** | OAuth, anime/series/movie sync |
| `mdblist` | `nuvio-trackers` | Settings + Details + Home | **Milestone 2** | Lists, ratings, first-frame cache, TMDB mapping |
| `tracking` | `nuvio-trackers` | Internal orchestrator | **Milestone 2** | Unified Trakt/Simkl/MDBList/Local coordination |
| `autosync` | `nuvio-player` | Player HUD | **Milestone 2** | Automatic subtitle sync with `mpv` + OSD indicator |
| `audiosync` | `nuvio-player` | Player HUD | **Milestone 3** | ASR (`DesktopAsrModel.kt` + `LibmpvSpotReader.kt`) + fallback |
| `debrid` | `nuvio-engines` | Settings + Streams | **Milestone 3** | Debrid service integration + `PremiumizeConfig` |
| `p2p` | `nuvio-engines` | Settings + player consent | **Milestone 3** | `nuvio_engine` FFI (`DesktopEngineLibrary.kt`, memory cache, stats) |
| `usenet` | `nuvio-engines` | Settings + Streams | **Milestone 3** | `nuvio-usenet-engine` Go sidecar *(Note: still `isSupported=false` in the current Compose Desktop — a native bonus in Rust)* |
| `servers` | `nuvio-engines` + `nuvio-storage` | Settings + Home/Streams | **Milestone 3** | Own media servers (`ServerStorage.desktop.kt`) |
| `collection` | `nuvio-trackers` + `nuvio-storage` | Home / Collections | **Milestone 3** | Custom collections and cards |
| `notifications` | `nuvio-trackers` + `nuvio-platform` | Home / OS notifications | **Milestone 3** | Episode release notifications |
| `membership` | `nuvio-sync` | Settings / badges | **Milestone 3** | Membership state and assets |
| `discordrpc` *(desktopMain)* | `nuvio-platform` | Settings → Integrations | **Milestone 3** | Local Discord IPC (`DiscordIpcClient.kt`) |
| `party` | `nuvio-sync` + `nuvio-player` | `player-ui/party.*` + modal | **Milestone 3** | Synchronized Watch Party + chat overlay |
| `downloads` | `nuvio-engines` + `nuvio-storage` | `DownloadsView.svelte` | **Milestone 3** | HTTP downloads with resume/Range validation + offline subtitles |
| `plugins` | `nuvio-engines` (`rquickjs`) | Settings → Plugins | **Milestone 3** | QuickJS runtime + crypto + plugin sandbox |
| `calendar` | `nuvio-trackers` | `CalendarView.svelte` | **Milestone 3** | Release/episode calendar |
| `shuffle` | `nuvio-trackers` | Details / Home | **Milestone 3** | Random episode (`EpisodeShuffleStorage`) |
| `updater` | `apps/desktop/src-tauri` | Settings → Updates | **Milestone 4** | `tauri-plugin-updater` + GitHub releases |

---

## 8. Detailed Plan by Milestone

### Milestone 0 — Repository Foundation + Real Player PoC (`libmpv` + `player-ui`)
**Goal:** Prove in Week 1 that technical risk #1 (**Tauri v2 + `libmpv` `vo=gpu-next`/HDR + transparent `player-ui/controls.html` + resize + borderless fullscreen + teardown without hangs**) works solidly on Windows before building dozens of screens.

**Concrete tasks:**
1. **Initialize the repository:**
   - `git init`, `.gitignore` (`target/`, `node_modules/`, `dist/`, `.env.local`, `apps/desktop/src-tauri/binaries/*`), `.env.example`, `PARITY_LEDGER.md`.
   - Root Cargo workspace with the initial crates: `nuvio-core`, `nuvio-player`, `nuvio-platform`, `apps/desktop/src-tauri`.
   - Minimal Svelte 5 + TypeScript + Vite frontend in `apps/desktop/ui/` (Milestone 0 test screen with a URL/local file input, RTX VSR/HDR toggle, decoder priority, a «Play in Embedded Player» button, and a log of the events received from the player).
2. **`tools/sync-player-ui.py` script:**
   - Extract the 6 files of `composeApp/src/desktopMain/resources/player-ui/` from `NuvioDesktop` (`upstream/Dev`) into `apps/desktop/player-ui/` and record `apps/desktop/player-ui/.upstream-sha`.
3. **`tools/dev-stage-natives.py` script:**
   - Locate `libmpv-2.dll` (and `nuvio_engine.dll`) in `NuvioDesktop` and prepare them for loading in dev (or through path resolution equal to `find_libmpv_library()`).
4. **Implement `crates/nuvio-player` (full Windows):**
   - `mpv_ffi.rs`: safe `libloading` bindings for `mpv_create`, `mpv_initialize`, `mpv_terminate_destroy`, `mpv_set_option`, `mpv_set_option_string`, `mpv_command`, `mpv_command_async`, `mpv_set_property`, `mpv_get_property`, `mpv_get_property_string`, `mpv_observe_property`, `mpv_wait_event`, `mpv_wakeup`, `mpv_free`, `mpv_error_string`.
   - `player_http.rs`: minimal loopback HTTP server (`127.0.0.1:0`) serving `apps/desktop/player-ui/` with correct MIME types and `Cache-Control: no-store`.
   - `win32_host.rs`: `containerHwnd` window + dedicated Win32 UI thread (`messageHwnd`), `mpv` with `wid = containerHwnd` and the exact options of `windows/player_bridge.cpp`, transparent `ICoreWebView2Controller` (`DefaultBackgroundColor = {0,0,0,0}`) loading `controls.html`, asynchronous warmup, `handle_web_message`, `flush_pending_controls_json`, `sync_controls` (`window.playerUpdate`), `layout_subviews` on `WM_SIZE` / Tauri window resize, focus on `#playerRoot`, timeout-bounded teardown (2 s / 3 s).
   - `win32_chrome.rs`: DWM dark titlebar (`#0D0D0D`), borderless fullscreen with DWM color restore, `SetThreadExecutionState` keep-awake.
5. **Integrate in `apps/desktop/src-tauri`:**
   - IPC commands: `player_open`, `player_close`, `player_command`, `player_toggle_fullscreen`, `player_diagnostics`.
   - A Tauri window resize/focus listener forwarding to `nuvio-player`.
   - On a `back` event from `controls.js`, close `containerHwnd` cleanly and return focus to the main Svelte 5 WebView.

**Acceptance criteria (Milestone 0):** ✅ completed on 2026-12-11 — evidence and deviations in `PARITY_LEDGER.md`.
- [x] `cargo test --workspace` passes (unit tests for JSON event parsing, `PlayerInitConfig`, `playerUpdate`/`playerControls` serialization, `mpv_ffi` discovery).
- [x] `cargo clippy --workspace --all-targets -- -D warnings` with 0 warnings.
- [x] `pnpm --dir apps/desktop check && pnpm --dir apps/desktop build` passes without errors.
- [x] Real Windows test with a local/HTTP video (e.g. 1080p/4K with multiple audio and subtitle tracks):
  - The video plays embedded in the Tauri window with `vo=gpu-next` and `hwdec`.
  - The real `controls.html` HUD appears transparent over the video (play/pause, seek, volume, audio track switch, subtitle switch, speed, `F11` borderless fullscreen, continuous resize without lag or a white bar).
  - Closing the player (`back` / `Esc`) destroys `mpv` + `containerHwnd` in < 500 ms without hangs or leaked processes/focus, returning to the main Svelte 5 UI.

---

### Milestone 1 — Daily MVP (1:1 Shell, Storage, Addons, Home, Search, Library, Details & Streams)
**Goal:** An app usable daily with the 1:1 `NuvioDesktop` look, loading real catalogs, opening details, listing streams and playing them in the real Milestone 0 player.

**Concrete tasks:**
1. **`crates/nuvio-core`:**
   - 1:1 port of the 12 official palettes (`ThemeColors.kt`), AMOLED mode, `CustomThemeColors`, `NavBarStyle`, `PosterShape`, the `AddonManifest`, `MetaPreview`, `MetaDetail`, `VideoEpisode`, `StreamItem`, `HomeCatalogSection`, `AppSettings` models.
   - Port of the release name parser/formatter and stream sorting (`StreamBadge`, resolution, HDR/DV, audio codec, size).
2. **`crates/nuvio-storage`:**
   - SQLite WAL + v1 migration (`addons`, `library_items`, `search_history`, `settings`).
   - Read-only `DesktopStorage` (`.properties`) importer to import addons, theme and library from the `%APPDATA%\Nuvio` folder if the user accepts (or fall back to the base catalog).
3. **`crates/nuvio-net` & `crates/nuvio-addons`:**
   - `reqwest` client (`rustls-tls`, gzip/brotli/deflate, timeouts, opt-in «Use IPv4 only» option, `behaviorHints.proxyHeaders.request` forwarded to `libmpv`).
   - URL normalization (`stremio://`, `/manifest.json`, query strings, percent-encoding as in `AddonTransportUrls.kt`).
   - Parallel fetch of Home catalogs, pagination (`skip`), multi-addon search, `meta` and `stream` resolution + cancellation through a `CancellationToken` when the screen changes.
4. **Image cache in Rust (`nuvio-img://` Tauri custom protocol):**
   - LRU disk cache in `cacheDir/images` to avoid re-downloads and keep WebView memory under control.
5. **Svelte 5 UI (`apps/desktop/ui/`):**
   - Local `JetBrains Sans` font, 1:1 CSS tokens, `.platform-linux` class without blur.
   - `DesktopNavBar.svelte` (floating frosted glass, Adaptive/Expanded/Compact modes, glow, `F11`).
   - `HomeView.svelte` (hero carousel with 8 s rotation, clearlogo, IMDb, genres, synopsis + horizontally virtualized shelves, shimmer skeletons, 2:3 poster vs 16:9 landscape).
   - `CatalogView.svelte` (see all with infinite pagination and genre filters).
   - `SearchView.svelte` (debounced search, All/Movies/Series filters, Discover by catalog, history).
   - `LibraryView.svelte` (local library with filters and sorting).
   - `DetailsView.svelte` (a dedicated page — not just a modal — with backdrop, synopsis, cast, season/episode selector and a streams panel grouped by addon with filters/sorting).
   - `SettingsView.svelte` (Appearance: 12 themes + AMOLED + NavBar + poster options; Addons manager; Player settings; Import from Nuvio Compose; Diagnostics).
   - Wire a stream click → `player_open` (Milestone 0) with HTTP headers, title, episode and artwork injected into `window.playerControls`.

**Acceptance criteria (Milestone 1):** ✅ completed on 2026-12-11 and re-verified on 2026-12-12 after the 1:1 re-port of every screen — evidence and deviations in `PARITY_LEDGER.md`. The idle RAM on Home (median 307 MB, with the ~120 MB floor of the WebView2 GPU process) was accepted for M1; the reduction is listed under «Future optimizations» in the ledger.
- [x] Unit tests in `nuvio-core`, `nuvio-storage` (including the `.properties` parser and the SQLite round-trip) and `nuvio-addons` (manifest/catalog/meta/stream fixtures).
- [x] Cold start < 1.2 s in a Windows release build; idle RAM on Home < 280 MB (accepted on 2026-12-12 above the target, median 307 MB; see «Future optimizations» in the ledger).
- [x] Full end-to-end flow: open the app → load catalogs from real addons → search → open a series' Details → pick an episode → pick a stream → play it in the embedded player with audio/subtitles → return to the UI without errors.

---

### Milestone 2 — Account, Profiles, Cloud Sync, Trackers, TMDB, Subtitles & AutoSync
**Goal:** User experience parity for real accounts synced across Nuvio devices (TV, Mobile, Desktop).

**Concrete tasks:**
1. **`crates/nuvio-sync`:**
   - Supabase authentication (login, secure refresh token in the keyring, `DeviceSessionRegistration`).
   - Multiple profiles (`profiles`, avatars, PIN hash/cache compatible with `ProfilePinCrypto.desktop.kt`).
   - Bidirectional Cloud Sync (addons, library, watch progress, settings) with protection against accidental overwrites.
2. **`crates/nuvio-metadata`:**
   - TMDB enrichment (opt-in / 3 s wait limit + late application without blocking the Details opening), per-episode IMDb ratings, trailers, parental guide and **IntroDB** (skip intro/recap/credits integrated with the `skipInterval` event and the `submitIntro*` submission of `controls.js`).
3. **`crates/nuvio-trackers`:**
   - `watchprogress` (local persistence + sync + Continue Watching on Home + resume over the real duration + Next Episode card + «Still Watching»).
   - `watched` & `watching` (scrobbling on play/pause/finish).
   - Full **Trakt** (OAuth device code, sync, comments), **Simkl** (OAuth, sync) and **MDBList** (lists, ratings with immediate cache, mapping by TMDB season/episode) integrations.
4. **Subtitles & AutoSync (`crates/nuvio-player` + `crates/nuvio-addons`):**
   - Subtitle search from Stremio addons (including ZIP extraction with episode matching), `add_subtitle_url`, `selectAddonSubtitle`, full subtitle styles (`apply_subtitle_style`, `set_subtitle_appearance`, custom font import).
   - `autosync` (`subtitleAutoSync*` + OSD indicator).
   - Working **PiP (Picture-in-Picture)** through `reparent_surface` + a PiP window with an aspect ratio.

**Acceptance criteria (Milestone 2):**
- [ ] Unit tests with HTTP mocks (`wiremock`) for Supabase auth/sync, TMDB, Trakt, Simkl, MDBList, IntroDB and the ZIP subtitle extractor.
- [ ] A real account syncs profiles, addons, library and Continue Watching without corrupting data on the server or in the Compose app.
- [ ] Skip intro, Next Episode, external subtitles and subtitle style changes work inside `controls.html`.

---

### Milestone 3 — Engines (`P2P`, `Usenet`, `Debrid`, `Servers`), Gamepad & i18n
**Goal:** Windows parity for streaming sources, full controller/keyboard control, internationalization and the M3 long-tail modules (Watch Party, offline downloads, JS plugins, calendar, episode shuffle and ClearKey DRM).

**Concrete tasks:**
1. **`crates/nuvio-engines`:**
   - **P2P (`nuvio_engine`):** FFI through `libloading` for `nuvio_engine.dll`/`.dylib`/`.so`, configurable memory cache, real-time stats, P2P consent flow in the player (`enableP2pForPlayerControls` / `cancelP2pForPlayerControls`).
   - **Debrid:** resolution/configuration of Debrid services + Premiumize.
   - **Servers:** support for configurable media servers (`ServerStorage`).
   - **Usenet (`nuvio-usenet-engine`):** supervision of a local Go sidecar (loopback HTTP), 100% generic configuration of Newznab indexers and NNTP servers (zero presets), search, prepare, release and statistics — bringing Usenet natively to Desktop.
2. **`crates/nuvio-platform`:**
   - **Gamepad (`gilrs`):** full UI navigation + player shortcuts + optional navigation sounds (`ControllerSound`).
   - **1:1 focus rings:** theme accent gradient, smooth scroll with margin, and mouse hover disabled while the keyboard/controller is active.
   - **Discord Rich Presence:** local IPC to Discord (`DiscordIpcClient`).
   - **Episode notifications & Collections & Membership.**
   - **AudioSync (ASR):** port of `LibmpvSpotReader` + the desktop ASR runtime.
3. **i18n (`tools/import-i18n.py`):**
   - Import of the 25+ `NuvioDesktop` languages + RTL support (`dir="rtl"`).
4. **Watch Party (`party`):** signaling in `nuvio-sync` + wiring of the 4 `party.js` events (`partyStart`, `partySwitch`, `partyCopyInvite`, `partyChatVisible`) and the `state.party` state in `controls.js`.
5. **Offline downloads (`downloads`):** HTTP download manager with validated `Range` resume, offline subtitles and local playback.
6. **JS plugins (`rquickjs`):** sandboxed QuickJS runtime + crypto + UI manager (`PluginsSettings`).
7. **Calendar, Episode Shuffle & ClearKey DRM (`lavfOptions`):** complete the last 3 `upstream/Dev` modules.

**Acceptance criteria (Milestone 3):**
- [ ] P2P playback (with stats and cleanup without leaks) and Debrid validated on Windows.
- [ ] Full Home → Details → Player → Settings navigation using only the keyboard or a gamepad.

---

### Milestone 4 — Platform Bridges, Packaging, Updater and Deep Links
**Goal:** Deliver macOS/Linux platform support, package the app, build the official installers and deliver distribution, updates and deep links on the 3 OSes.

**Concrete tasks:**
1. **Packaging, updater and deep links:**
   - `tauri-plugin-deep-link` (`nuvio://`, `stremio://`), `tauri-plugin-single-instance`, `tauri-plugin-updater` (pointed in phase 1 at the `kernexshadow/NuvioDesktop-rs` releases, configurable in `tauri.conf.json` for a future move to `NuvioMedia`).
   - CI workflows in `kernexshadow/NuvioDesktop-rs`: Windows (NSIS/MSI with `libmpv-2.dll` + `nuvio_engine.dll`), macOS (`arm64` + `x86_64` DMG with signing/notarization when configured), Linux (Flatpak + AppImage).
   - The installer is an M4 deliverable (not part of M3): the Windows NSIS/MSI bundles `libmpv-2.dll` and `nuvio_engine.dll`, and tester builds are produced only after M3 Windows parity.
   - Optional diagnostics (opt-in Sentry with PII/secret sanitization).
2. **macOS & Linux bridges in `crates/nuvio-player`:**
   - **macOS:** thin `.mm` (through `cc` in `build.rs`) derived from `macos/player_bridge.mm` with `PlayerMetalView`/EDR/`WKWebView` + `MPNowPlayingInfoCenter`.
   - **Linux:** X11 `wid` bridge + offscreen WebKitGTK/Cairo snapshot + HiDPI + `zbus` (MPRIS + screensaver inhibitor) + validation of the `.platform-linux` class without blur.

**Acceptance criteria (Milestone 4):**
- [ ] All 36 modules marked `MVP` or `1:1 Parity` in `PARITY_LEDGER.md`.
- [ ] GitHub Actions CI builds and runs tests on the 3 OSes (`windows-latest`, `macos-15`, `ubuntu-24.04`).
- [ ] Real Linux validation (X11/Wayland + Flatpak) confirming smooth scrolling on Home and a working player overlay.
- [ ] Installers generated and tested on clean machines (Windows, macOS, Linux Flatpak).
- [ ] Auto-update flow and the `nuvio://` deep link validated.

---

## 9. Execution Protocol and `PARITY_LEDGER.md`

Every task in this project follows exactly this cycle:
1. Read `PARITY_LEDGER.md` at the root of `NuvioDesktop-rs` to see the real state of each module and the active milestone.
2. In `../NuvioDesktop`, run `git fetch upstream` (read-only) and consult the reference files in `upstream/Dev` through `git show upstream/Dev:<path>`.
3. Implement **only** the scope of the assigned milestone/sub-task, keeping `crates/*` free of Tauri dependencies.
4. Before finishing each task, always run:
   ```powershell
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   pnpm --dir apps/desktop check
   pnpm --dir apps/desktop build
   ```
5. Update `PARITY_LEDGER.md` with the module's new state, the consulted `NuvioDesktop/upstream/Dev` SHA and any intentional deviations.

### Mandatory `PARITY_LEDGER.md` format
```markdown
| Module | Milestone | Status | Reference SHA (`NuvioDesktop/upstream/Dev`) | Rust Crate(s) | Notes / Deviations |
|---|---|---|---|---|---|
| `player` | M0 | In Progress | `9419c682c` | `nuvio-player` | Windows bridge first; reuses `player-ui/` |
```

---

## 10. Main Risks and Mitigations

| Risk | Impact | Planned mitigation |
|---|---|---|
| **Focus / resize / z-order conflicts between the Tauri WebView and `containerHwnd` (`mpv` + WebView2)** | High | Validated right in **Milestone 0** (before building the whole UI); `containerHwnd` only exists during playback and uses the same Win32 pattern as `windows/player_bridge.cpp`. |
| **WebKitGTK performance and bugs on Linux (NVIDIA/DMA-BUF, blur)** | Medium/High | Disable `backdrop-filter` on Linux through `[data-platform="linux"]`, list virtualization, image cache in Rust, and ship through **Flatpak**. |
| **Continuous divergence from `NuvioDesktop` (~750 commits/month)** | High | Work in closed milestones with `PARITY_LEDGER.md` (by SHA) and directly reuse `player-ui/`, `nuvio_engine`, `nuvio-usenet-engine` and `strings.xml`. |
| **Cost of rewriting `macos/player_bridge.mm` and `linux/player_bridge.cpp` in `unsafe` Rust** | Medium | Compile thin `.mm`/`.cpp` shims through `cc` in `build.rs` without JNI, keeping the orchestration in safe Rust. |
| **Corruption of the current Compose app's data during parallel testing** | High | Fully isolated write directory (`Nuvio-rs`) and a strictly read-only importer. |
| **Secret leaks or hardcoded Usenet/external addon presets** | Critical | `.env.local` in `.gitignore`, automatic review in CI, 100% generic Usenet configuration. |
