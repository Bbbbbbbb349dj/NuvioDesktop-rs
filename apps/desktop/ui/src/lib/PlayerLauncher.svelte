<script lang="ts">
  import { t } from ".//i18n.svelte";

  import type { LaunchOptions } from "./types";
  import { desktopPlatform } from "./desktopPlatform";

  interface Props {
    options: LaunchOptions;
    playerOpen: boolean;
    busy: boolean;
    status: string;
    onplay: () => void;
    onclose: () => void;
    onfullscreen: () => void;
  }

  let { options = $bindable(), playerOpen, busy, status, onplay, onclose, onfullscreen }: Props = $props();

  const canPlay = $derived(options.source.trim().length > 0 && !busy);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (canPlay) onplay();
  }
</script>

<form class="card glass-surface" onsubmit={submit}>
  <header>
    <h2>Embedded player</h2>
    <p>libmpv (<code>vo={desktopPlatform === "linux" ? "libmpv" : "gpu-next"}</code>) inside this window, with the unmodified <code>player-ui</code> HUD on top.</p>
  </header>

  <label class="field">
    <span>{t("stream_info_source")}</span>
    <input
      type="text"
      placeholder={desktopPlatform === "linux" ? "/home/user/Videos/movie.mkv or https://…" : "C:\\Videos\\movie.mkv or https://…"}
      spellcheck="false"
      autocomplete="off"
      bind:value={options.source}
    />
    <small>Paste a local path or an http(s) URL, or drop a file onto the window.</small>
  </label>

  <div class="row">
    <label class="field grow">
      <span>{t("collections_editor_trakt_sort_title")} <em>(optional)</em></span>
      <input type="text" placeholder="Shown in the player HUD" bind:value={options.title} />
    </label>
    <label class="field start">
      <span>Start at (s)</span>
      <input type="number" min="0" step="1" bind:value={options.startSeconds} />
    </label>
  </div>

  <label class="field">
    <span>Decoder priority</span>
    <select bind:value={options.decoderPriority}>
      <option value="hardwareOnly">Hardware only</option>
      <option value="auto">Hardware with software fallback</option>
      <option value="software">Software only</option>
    </select>
  </label>

  {#if desktopPlatform === "windows"}
    <div class="toggles">
      <label class="check">
        <input type="checkbox" bind:checked={options.rtxSuperResolution} />
        <span>NVIDIA RTX Video Super Resolution</span>
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={options.rtxHdr} />
        <span>NVIDIA RTX HDR</span>
      </label>
    </div>
  {/if}

  <div class="actions">
    <button type="submit" class="primary" disabled={!canPlay}>
      {busy ? "Starting…" : "Play in Embedded Player"}
    </button>
    {#if playerOpen}
      <button type="button" onclick={onfullscreen}>Toggle fullscreen</button>
      <button type="button" class="danger" onclick={onclose}>{t("compose_player_close")}</button>
    {/if}
  </div>

  {#if status}
    <p class="status" role="status">{status}</p>
  {/if}
</form>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 22px;
    border: 1px solid var(--nuvio-border);
    border-radius: var(--nuvio-radius-lg);
  }

  header h2 {
    margin: 0 0 4px;
    font-size: calc(18px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  header p {
    margin: 0;
    color: var(--nuvio-text-secondary);
  }

  code {
    font-family: var(--nuvio-mono);
    font-size: calc(12px * var(--nuvio-font-scale));
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--nuvio-focus-bg);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .field > span {
    font-weight: 600;
    font-size: calc(13px * var(--nuvio-font-scale));
    color: var(--nuvio-text-secondary);
  }

  .field em {
    font-style: normal;
    color: var(--nuvio-text-muted);
    font-weight: 400;
  }

  .field small {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  input[type="text"],
  input[type="number"],
  select {
    width: 100%;
    padding: 10px 12px;
    border-radius: var(--nuvio-radius-sm);
    border: 1px solid var(--nuvio-border);
    background: var(--nuvio-bg);
    transition: border-color 120ms ease;
  }

  :root:not([data-nav-active="true"]) input[type="text"]:hover,
  :root:not([data-nav-active="true"]) input[type="number"]:hover,
  :root:not([data-nav-active="true"]) select:hover {
    border-color: rgba(255, 255, 255, 0.22);
  }

  .row {
    display: flex;
    gap: 12px;
  }

  .grow {
    flex: 1;
  }

  .start {
    width: 120px;
  }

  .toggles {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 22px;
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .check input {
    width: 16px;
    height: 16px;
    accent-color: var(--nuvio-accent);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  button {
    padding: 10px 18px;
    border-radius: 999px;
    border: 1px solid var(--nuvio-border);
    background: var(--nuvio-surface);
    font-weight: 600;
    cursor: pointer;
    transition:
      background 120ms ease,
      transform 120ms ease;
  }

  :root:not([data-nav-active="true"]) button:hover:not(:disabled) {
    background: var(--nuvio-surface-hover);
  }

  button:active:not(:disabled) {
    transform: scale(0.98);
  }

  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .primary {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    border-color: transparent;
  }

  :root:not([data-nav-active="true"]) .primary:hover:not(:disabled) {
    background: var(--nuvio-accent-variant);
  }
  .primary:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    opacity: 1;
  }

  .danger {
    color: #ff8a80;
  }

  .status {
    margin: 0;
    font-size: calc(13px * var(--nuvio-font-scale));
    color: var(--nuvio-text-secondary);
    overflow-wrap: anywhere;
  }
</style>
