<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { USENET_PRIORITIES } from "../../../lib/usenet/usenetApi";
  import UsenetChip from "./UsenetChip.svelte";

  // `UsenetPriorityChips` (`UsenetSourceSheets.kt`): the title, its hint, and one chip per priority.
  let { selected, hint, onSelect }: { selected: number; hint: string; onSelect: (value: number) => void } = $props();
</script>

<div class="priority">
  <span class="label">{t("usenet_priority")}</span>
  <span class="hint">{hint}</span>
  <div class="chips">
    {#each USENET_PRIORITIES as value (value)}
      <UsenetChip label={String(value)} selected={selected === value} onclick={() => onSelect(value)} />
    {/each}
  </div>
</div>

<style>
  .priority {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .label {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
  }

  .hint {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
