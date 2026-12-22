<script lang="ts">
  // `UsenetChip` (`UsenetSourceSheets.kt`): a Material 3 `FilterChip` whose selected state is
  // accent with onAccent — 32 dp tall, 8 dp corners, a 1 dp outline when unselected.
  let { label, selected, onclick }: { label: string; selected: boolean; onclick: () => void } = $props();
</script>

<button type="button" class="chip" class:selected aria-pressed={selected} {onclick}>{label}</button>

<style>
  .chip {
    height: 32px;
    padding: 0 16px;
    border: 1px solid var(--nuvio-border-strong);
    border-radius: 8px;
    background: transparent;
    color: var(--nuvio-text-secondary);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
  }

  .chip.selected {
    border-color: transparent;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  :root:not([data-nav-active="true"]) .chip:not(.selected):hover {
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }
</style>
