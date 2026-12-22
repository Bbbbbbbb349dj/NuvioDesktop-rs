<script lang="ts">
  import { t } from ".//i18n.svelte";

  import type { Diagnostics, NativeLibraryStatus } from "./bridge";

  interface Props {
    diagnostics: Diagnostics | null;
    error: string;
    onrefresh: () => void;
  }

  let { diagnostics, error, onrefresh }: Props = $props();

  function libraryState(status: NativeLibraryStatus): { label: string; tone: string } {
    if (status.loaded) return { label: "Loaded", tone: "ok" };
    if (status.located) return { label: "Found", tone: "info" };
    return { label: "Missing", tone: "bad" };
  }

  const shortSha = $derived(diagnostics?.playerUiUpstreamSha?.slice(0, 9) ?? "unknown");
</script>

<section class="card glass-surface" aria-labelledby="diagnostics-title">
  <header>
    <h2 id="diagnostics-title">Runtime diagnostics</h2>
    <button type="button" onclick={onrefresh}>{t("community_membership_refresh")}</button>
  </header>

  {#if error}
    <p class="error">{error}</p>
  {/if}

  {#if diagnostics}
    <dl>
      <dt>Platform</dt>
      <dd>{diagnostics.platform} · {diagnostics.arch} · v{diagnostics.appVersion}</dd>

      {#each [diagnostics.libmpv, diagnostics.nuvioEngine] as library (library.fileName)}
        {@const state = libraryState(library)}
        <dt>
          {library.fileName}
          <span class="pill {state.tone}">{state.label}</span>
        </dt>
        <dd>
          {#if library.located}
            <span class="path">{library.located.path}</span>
            <span class="meta">source: {library.located.source}{library.detail ? ` · ${library.detail}` : ""}</span>
          {:else}
            <span class="meta">{library.detail ?? "not found"}</span>
          {/if}
        </dd>
      {/each}

      <dt>Player UI</dt>
      <dd>
        <span class="path">{diagnostics.playerUiDir ?? "not found"}</span>
        <span class="meta">NuvioDesktop upstream/Dev @ {shortSha}</span>
      </dd>

      <dt>Controls page</dt>
      <dd><span class="path">{diagnostics.controlsUrl ?? "server not started"}</span></dd>

      <dt>App data</dt>
      <dd><span class="path">{diagnostics.appDataDir ?? "unknown"}</span></dd>

      {#if diagnostics.platform === "linux"}
        <dt>Overlay WebKitGTK data</dt>
        <dd>Ephemeral</dd>
      {:else}
        <dt>Overlay WebView2 data</dt>
        <dd><span class="path">{diagnostics.playerWebviewDataDir ?? "unknown"}</span></dd>
      {/if}

      <dt>Session</dt>
      <dd>
        player {diagnostics.playerActive ? "active" : "idle"} · fullscreen {diagnostics.fullscreen ? "on" : "off"} ·
        display sleep {diagnostics.displaySleepInhibited ? "inhibited" : "allowed"}
      </dd>
    </dl>
  {:else if !error}
    <p class="meta">Loading…</p>
  {/if}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 22px;
    border: 1px solid var(--nuvio-border);
    border-radius: var(--nuvio-radius-lg);
    min-width: 0;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: calc(18px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  button {
    padding: 6px 14px;
    border-radius: 999px;
    border: 1px solid var(--nuvio-border);
    background: var(--nuvio-surface);
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) button:hover {
    background: var(--nuvio-surface-hover);
  }

  dl {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    margin: 0;
  }

  dt {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-weight: 600;
    font-size: calc(13px * var(--nuvio-font-scale));
    color: var(--nuvio-text-secondary);
  }

  dd {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    min-width: 0;
  }

  .path {
    font-family: var(--nuvio-mono);
    font-size: calc(12px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }

  .meta {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }

  .pill {
    padding: 1px 8px;
    border-radius: 999px;
    font-size: calc(11px * var(--nuvio-font-scale));
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .pill.ok {
    background: rgba(67, 160, 71, 0.18);
    color: #81c784;
  }

  .pill.info {
    background: rgba(30, 136, 229, 0.18);
    color: #90caf9;
  }

  .pill.bad {
    background: rgba(229, 57, 53, 0.18);
    color: #ef9a9a;
  }

  .error {
    margin: 0;
    color: #ef9a9a;
    overflow-wrap: anywhere;
  }
</style>
