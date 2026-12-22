<script lang="ts">
  import { t } from "../i18n.svelte";

  let {
    chatSelected,
    unread,
    onSelect,
  }: {
    chatSelected: boolean;
    unread: number;
    onSelect: (chat: boolean) => void;
  } = $props();
</script>

<div class="tabs" role="tablist">
  <span class="indicator" class:chat={chatSelected}></span>
  <button
    type="button"
    class="tab"
    class:selected={!chatSelected}
    role="tab"
    aria-selected={!chatSelected}
    onclick={() => onSelect(false)}
  >
    {t("party_tab_party")}
  </button>
  <button
    type="button"
    class="tab"
    class:selected={chatSelected}
    role="tab"
    aria-selected={chatSelected}
    onclick={() => onSelect(true)}
  >
    {t("party_tab_chat")}
    {#if unread > 0}
      <span class="badge">{unread > 9 ? "9+" : unread}</span>
    {/if}
  </button>
</div>

<style>
  .tabs {
    position: relative;
    display: grid;
    grid-template-columns: 1fr 1fr;
    height: 44px;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    padding: 4px;
  }

  .indicator {
    position: absolute;
    top: 4px;
    bottom: 4px;
    left: 4px;
    width: calc(50% - 4px);
    border-radius: 999px;
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
    transition: transform 200ms ease;
  }

  .indicator.chat {
    transform: translateX(100%);
  }

  .tab {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--nuvio-text-secondary);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .tab.selected {
    color: var(--nuvio-text);
  }

  .tab:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  .badge {
    display: inline-grid;
    place-items: center;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font-size: calc(11px * var(--nuvio-font-scale));
    font-weight: 700;
    line-height: 1;
  }
</style>
