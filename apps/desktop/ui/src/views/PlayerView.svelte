<script lang="ts">
  import { t } from "../lib/i18n.svelte";

  import { storageKey } from "../lib/session.svelte";
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import {
    isTauri,
    onPlayerEvent,
    onPlayerState,
    playerClose,
    playerDiagnostics,
    playerOpen,
    playerToggleFullscreen,
    type Diagnostics,
    type PlayerEventPayload,
  } from "../lib/bridge";
  import { desktopPlatform } from "../lib/desktopPlatform";
  import DiagnosticsCard from "../lib/DiagnosticsCard.svelte";
  import EventLog from "../lib/EventLog.svelte";
  import PlayerLauncher from "../lib/PlayerLauncher.svelte";
  import type { LaunchOptions, LogEntry, LogKind } from "../lib/types";

  const MAX_LOG_ENTRIES = 400;
  const STORAGE_KEY = storageKey("nuvio-rs.m0.launch");

  function loadOptions(): LaunchOptions {
    const defaults: LaunchOptions = {
      source: "",
      title: "",
      startSeconds: 0,
      decoderPriority: "auto",
      rtxSuperResolution: false,
      rtxHdr: false,
    };
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      return saved ? { ...defaults, ...JSON.parse(saved) } : defaults;
    } catch {
      return defaults;
    }
  }

  let options = $state<LaunchOptions>(loadOptions());
  let playerIsOpen = $state(false);
  let busy = $state(false);
  let status = $state("");
  let diagnostics = $state<Diagnostics | null>(null);
  let diagnosticsError = $state("");
  let entries = $state<LogEntry[]>([]);
  let nextId = 0;

  $effect(() => {
    const snapshot = JSON.stringify(options);
    try {
      localStorage.setItem(STORAGE_KEY, snapshot);
    } catch {
      // Storage can be unavailable; the harness works without it.
    }
  });

  function log(kind: LogKind, text: string) {
    const time = new Date().toLocaleTimeString(undefined, { hour12: false }) + "." +
      String(Date.now() % 1000).padStart(3, "0");
    entries = [{ id: nextId++, time, kind, text }, ...entries].slice(0, MAX_LOG_ENTRIES);
  }

  function describe(payload: PlayerEventPayload): [LogKind, string] | null {
    const { event } = payload;
    switch (event.type) {
      case "control":
        if (event.name === "cursorActivity") return null;
        return ["control", `${event.name} (${event.value})`];
      case "playbackState":
        return [
          "playback",
          [event.paused ? "paused" : "playing", event.loading ? "loading" : "ready", event.ended ? "ended" : ""]
            .filter(Boolean)
            .join(" · "),
        ];
      case "log":
        return ["mpv", `[${event.prefix}] ${event.text}`];
      case "tracksChanged": {
        const selected = (tracks: { label: string; selected: boolean }[]) =>
          tracks.find((track) => track.selected)?.label ?? "off";
        return [
          "info",
          `tracks · audio ${event.audioTracks.length} (${selected(event.audioTracks)}) · ` +
            `subtitles ${event.subtitleTracks.length} (${selected(event.subtitleTracks)})`,
        ];
      }
    }
  }

  async function refreshDiagnostics() {
    if (!isTauri()) {
      diagnosticsError = "Not running inside the Tauri shell.";
      return;
    }
    try {
      diagnostics = await playerDiagnostics();
      diagnosticsError = "";
    } catch (error) {
      diagnosticsError = String(error);
    }
  }

  async function play() {
    busy = true;
    status = "Starting the embedded player…";
    log("info", `open ${options.source}`);
    try {
      const response = await playerOpen({
        source: options.source.trim(),
        title: options.title.trim() || undefined,
        decoderPriority: options.decoderPriority,
        rtxSuperResolution: desktopPlatform === "windows" && options.rtxSuperResolution,
        rtxHdr: desktopPlatform === "windows" && options.rtxHdr,
        startPositionMs: Math.max(0, Math.round((Number(options.startSeconds) || 0) * 1000)),
      });
      playerIsOpen = true;
      status = `Session ${response.session} started in ${response.createMs} ms. Press Esc or Back in the HUD to return.`;
      log("state", `session ${response.session} created in ${response.createMs} ms`);
    } catch (error) {
      status = `Could not start playback: ${error}`;
      log("error", String(error));
    } finally {
      busy = false;
      void refreshDiagnostics();
    }
  }

  async function close() {
    try {
      await playerClose();
    } catch (error) {
      log("error", String(error));
    }
  }

  async function toggleFullscreen() {
    try {
      await playerToggleFullscreen();
    } catch (error) {
      log("error", String(error));
    }
  }

  onMount(() => {
    if (!isTauri()) {
      diagnosticsError = "Open this page through the Tauri shell (pnpm tauri dev).";
      return;
    }

    const cleanups: Array<() => void> = [];
    let disposed = false;
    const keep = (promise: Promise<() => void>) => {
      promise.then((unlisten) => (disposed ? unlisten() : cleanups.push(unlisten))).catch(() => {});
    };

    keep(
      onPlayerEvent((payload) => {
        const described = describe(payload);
        if (described) log(described[0], described[1]);
      }),
    );
    keep(
      onPlayerState((payload) => {
        playerIsOpen = payload.open;
        const timing = payload.closeMs !== null ? ` in ${payload.closeMs} ms` : "";
        log("state", `session ${payload.session}: ${payload.open ? "open" : "closed"} (${payload.reason}${timing})` +
          (payload.fullscreen ? " · fullscreen" : ""));
        if (!payload.open && payload.reason !== "replaced") {
          status = `Player closed (${payload.reason})${timing}.`;
          void refreshDiagnostics();
        }
      }),
    );
    keep(
      getCurrentWebview().onDragDropEvent((event) => {
        if (event.payload.type === "drop" && event.payload.paths.length > 0) {
          options.source = event.payload.paths[0];
          log("info", `dropped ${options.source}`);
        }
      }),
    );

    void refreshDiagnostics();
    return () => {
      disposed = true;
      cleanups.forEach((unlisten) => unlisten());
    };
  });
</script>

<div class="shell">
  <header class="top">
    <div class="brand">
      <span class="logo" aria-hidden="true"></span>
      <div>
        <h1>Nuvio-rs</h1>
        <p>Milestone 0 · embedded player proof of concept</p>
      </div>
    </div>
    <span class="platform">{desktopPlatform}</span>
  </header>

  <main>
    <div class="column">
      <PlayerLauncher
        bind:options
        playerOpen={playerIsOpen}
        {busy}
        {status}
        onplay={play}
        onclose={close}
        onfullscreen={toggleFullscreen}
      />
      <EventLog {entries} onclear={() => (entries = [])} />
    </div>
    <div class="column side">
      <DiagnosticsCard {diagnostics} error={diagnosticsError} onrefresh={refreshDiagnostics} />
      <section class="card glass-surface tips">
        <h2>Shortcuts in the player</h2>
        <ul>
          <li><kbd>{t("collections_editor_tmdb_keyword_space")}</kbd> play / pause</li>
          <li><kbd>←</kbd> <kbd>→</kbd> seek 10 s</li>
          <li><kbd>↑</kbd> <kbd>↓</kbd> volume</li>
          <li><kbd>F11</kbd> borderless fullscreen</li>
          <li><kbd>Esc</kbd> leave fullscreen, then close</li>
        </ul>
      </section>
    </div>
  </main>
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    padding: 20px 28px 28px;
    gap: 20px;
    background:
      radial-gradient(1200px 500px at 85% -10%, rgba(255, 255, 255, 0.05), transparent 60%),
      var(--nuvio-bg);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .logo {
    width: 38px;
    height: 38px;
    border-radius: 11px;
    background: var(--nuvio-surface);
    border: 1px solid var(--nuvio-border);
    position: relative;
  }

  .logo::after {
    content: "";
    position: absolute;
    left: 14px;
    top: 11px;
    border-left: 13px solid var(--nuvio-text);
    border-top: 8px solid transparent;
    border-bottom: 8px solid transparent;
  }

  h1 {
    margin: 0;
    font-size: calc(22px * var(--nuvio-font-scale));
    font-weight: 800;
    letter-spacing: -0.01em;
  }

  .brand p {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
  }

  .platform {
    padding: 4px 12px;
    border-radius: 999px;
    background: var(--nuvio-surface);
    border: 1px solid var(--nuvio-border);
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
    text-transform: capitalize;
    color: var(--nuvio-text-secondary);
  }

  main {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(320px, 1fr);
    gap: 20px;
    align-items: start;
  }

  .column {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }

  .card {
    padding: 22px;
    border: 1px solid var(--nuvio-border);
    border-radius: var(--nuvio-radius-lg);
  }

  .tips h2 {
    margin: 0 0 10px;
    font-size: calc(16px * var(--nuvio-font-scale));
  }

  .tips ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 6px;
    color: var(--nuvio-text-secondary);
  }

  kbd {
    display: inline-block;
    min-width: 22px;
    padding: 1px 6px;
    border-radius: 6px;
    background: var(--nuvio-surface);
    border: 1px solid var(--nuvio-border);
    font-family: var(--nuvio-mono);
    font-size: calc(12px * var(--nuvio-font-scale));
    text-align: center;
    color: var(--nuvio-text);
  }

  @media (max-width: 900px) {
    main {
      grid-template-columns: minmax(0, 1fr);
    }

    .shell {
      padding: 16px;
    }
  }
</style>
