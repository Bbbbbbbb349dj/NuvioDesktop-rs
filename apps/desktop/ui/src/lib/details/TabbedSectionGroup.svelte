<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { fade } from "svelte/transition";
  import type { MetaScreenSectionKey } from "../api";

  // `TabbedSectionGroup`: the group's section titles in one row in the `DetailSectionTitle` style
  // (titleLarge SemiBold, 22 sp from 720 dp, else 20 sp), "|" separators at 0.45 with 10 dp
  // padding, the inactive titles at 0.55; the active section crossfades in over 200 ms. Column
  // spaced 14 dp.
  let {
    tabs,
    width,
    initialKey = null,
    content,
  }: {
    tabs: { key: MetaScreenSectionKey; title: string }[];
    width: number;
    /** `initialTab`: Episodes when the page opened on an episode (`MetaDetailsScreen.kt:2813-2820`). */
    initialKey?: MetaScreenSectionKey | null;
    content: Snippet<[MetaScreenSectionKey]>;
  } = $props();

  let selectedIndex = $state(
    untrack(() => Math.max(0, initialKey ? tabs.findIndex((tab) => tab.key === initialKey) : 0)),
  );
  const clampedIndex = $derived(Math.min(Math.max(selectedIndex, 0), tabs.length - 1));
  const activeKey = $derived(tabs[clampedIndex]?.key);
</script>

{#if tabs.length > 0}
  <div class="tabbed">
    <div class="tab-row" role="tablist" style:font-size="calc({width >= 720 ? 22 : 20}px * var(--nuvio-font-scale))">
      {#each tabs as tab, index (tab.key)}
        {#if index > 0}<span class="separator" aria-hidden="true">|</span>{/if}
        <button
          type="button"
          role="tab"
          class="tab"
          class:active={index === clampedIndex}
          aria-selected={index === clampedIndex}
          onclick={() => (selectedIndex = index)}>{tab.title}</button
        >
      {/each}
    </div>
    {#if activeKey}
      <!-- `Crossfade(tween(200))`: the old and the new section overlap while they fade. -->
      <div class="tab-stack">
        {#key activeKey}
          <div class="tab-content" transition:fade={{ duration: 200 }}>
            {@render content(activeKey)}
          </div>
        {/key}
      </div>
    {/if}
  </div>
{/if}

<style>
  .tabbed {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .tab-stack {
    display: grid;
  }

  .tab-content {
    grid-area: 1 / 1;
    min-width: 0;
  }

  .tab-row {
    display: flex;
    align-items: center;
    line-height: 1.1;
    font-weight: 600;
  }

  .separator {
    padding: 0 10px;
    color: color-mix(in srgb, var(--nuvio-text) 45%, transparent);
  }

  .tab {
    padding: 0;
    border: 0;
    background: none;
    color: color-mix(in srgb, var(--nuvio-text) 55%, transparent);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
  }

  .tab.active {
    color: var(--nuvio-text);
  }

  .tab:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
