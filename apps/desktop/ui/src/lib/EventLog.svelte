<script lang="ts">
  import { t } from "./i18n.svelte";
  import type { LogEntry, LogKind } from "./types";

  interface Props {
    entries: LogEntry[];
    onclear: () => void;
  }

  let { entries, onclear }: Props = $props();

  const kinds: LogKind[] = ["control", "playback", "state", "mpv", "info", "error"];
  let hidden = $state<Record<string, boolean>>({});

  const visible = $derived(entries.filter((entry) => !hidden[entry.kind]));

  function toggle(kind: LogKind) {
    hidden = { ...hidden, [kind]: !hidden[kind] };
  }
</script>

<section class="card glass-surface" aria-labelledby="log-title">
  <header>
    <h2 id="log-title">Player event log</h2>
    <div class="filters" role="group" aria-label="Event kinds">
      {#each kinds as kind (kind)}
        <button type="button" class="chip {kind}" aria-pressed={!hidden[kind]} onclick={() => toggle(kind)}>
          {kind}
        </button>
      {/each}
      <button type="button" class="clear" onclick={onclear}>{t("action_clear")}</button>
    </div>
  </header>

  <ol class="log" aria-live="polite">
    {#each visible as entry (entry.id)}
      <li>
        <time>{entry.time}</time>
        <span class="kind {entry.kind}">{entry.kind}</span>
        <span class="text">{entry.text}</span>
      </li>
    {:else}
      <li class="empty">No events yet. Start playback to see messages from controls.js and libmpv.</li>
    {/each}
  </ol>
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 22px;
    border: 1px solid var(--nuvio-border);
    border-radius: var(--nuvio-radius-lg);
    min-height: 0;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  h2 {
    margin: 0;
    font-size: calc(18px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip,
  .clear {
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid var(--nuvio-border);
    background: transparent;
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
    color: var(--nuvio-text-muted);
  }

  .chip[aria-pressed="true"] {
    background: var(--nuvio-focus-bg);
    color: var(--nuvio-text);
  }

  :root:not([data-nav-active="true"]) .clear:hover,
  :root:not([data-nav-active="true"]) .chip:hover {
    border-color: rgba(255, 255, 255, 0.25);
  }

  .log {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 340px;
    overflow: auto;
    font-family: var(--nuvio-mono);
    font-size: calc(12px * var(--nuvio-font-scale));
    border-top: 1px solid var(--nuvio-border);
  }

  li {
    display: grid;
    grid-template-columns: 84px 72px minmax(0, 1fr);
    gap: 10px;
    padding: 6px 2px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
  }

  li.empty {
    display: block;
    color: var(--nuvio-text-muted);
    font-family: var(--nuvio-font);
    padding: 14px 2px;
  }

  time {
    color: var(--nuvio-text-muted);
  }

  .text {
    overflow-wrap: anywhere;
  }

  .kind {
    font-weight: 700;
  }

  .kind.control {
    color: #90caf9;
  }
  .kind.playback {
    color: #a5d6a7;
  }
  .kind.state {
    color: #fff59d;
  }
  .kind.mpv {
    color: #ffcc80;
  }
  .kind.info {
    color: var(--nuvio-text-secondary);
  }
  .kind.error {
    color: #ef9a9a;
  }
</style>
