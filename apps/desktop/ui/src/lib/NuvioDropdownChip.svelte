<script lang="ts" module>
  export interface DropdownOption {
    key: string;
    label: string;
  }
</script>

<script lang="ts">
  import { modalFocus } from "./modalFocus";
  import { useBackHandler } from "./backHandler.svelte";
  // `NuvioDropdownChip` on desktop: a surface chip (radius 12, 12 × 8 dp padding, labelLarge,
  // 18 dp arrow) opening a `DropdownMenu` (surfacePopover, radius 12, 180–360 dp wide) whose items
  // show an accent check on the selected key. The menu is positioned against the window so the
  // horizontally scrolling filter row cannot clip it.

  let {
    title,
    label,
    selectedKey,
    options,
    enabled = true,
    fillWidth = false,
    onSelected,
  }: {
    title: string;
    label: string;
    selectedKey: string | null;
    options: DropdownOption[];
    enabled?: boolean;
    /** The chip fills its slot and the label takes the remaining width. */
    fillWidth?: boolean;
    onSelected: (option: DropdownOption) => void;
  } = $props();

  let open = $state(false);
  let chip = $state<HTMLButtonElement | null>(null);
  let menu = $state<HTMLDivElement | null>(null);
  let position = $state({ left: 0, top: 0, maxHeight: 400 });

  function toggle() {
    if (!enabled) return;
    if (open) {
      open = false;
      return;
    }
    const rect = chip?.getBoundingClientRect();
    if (rect) {
      position = {
        left: Math.max(8, Math.min(rect.left, window.innerWidth - 368)),
        top: rect.bottom,
        maxHeight: Math.max(160, window.innerHeight - rect.bottom - 16),
      };
    }
    open = true;
  }

  function select(option: DropdownOption) {
    onSelected(option);
    open = false;
  }

  function onWindowPointerDown(event: PointerEvent) {
    const target = event.target as Node;
    if (open && !chip?.contains(target) && !menu?.contains(target)) open = false;
  }

  useBackHandler(() => open, () => (open = false));
</script>

<svelte:window
  onpointerdown={onWindowPointerDown}
  onscroll={() => (open = false)}
  onresize={() => (open = false)}
/>

<button
  type="button"
  class="chip"
  class:fill={fillWidth}
  bind:this={chip}
  disabled={!enabled}
  aria-haspopup="menu"
  aria-expanded={open}
  aria-label={title}
  onclick={toggle}
>
  <span class="label">{label}</span>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <path
      d="M8.12 9.29 12 13.17l3.88-3.88a.996.996 0 1 1 1.41 1.41l-4.59 4.59a.996.996 0 0 1-1.41 0L6.7 10.7a.996.996 0 0 1 0-1.41c.39-.38 1.03-.39 1.42 0z"
    />
  </svg>
</button>

{#if open}
  <!-- `DropdownChip.kt`: the items are Overlay-zone nodes, focused while navigating. -->
  <div
    class="menu"
    role="menu"
    use:modalFocus={{ overlay: true }}
    bind:this={menu}
    style:left="{position.left}px"
    style:top="{position.top}px"
    style:max-height="{position.maxHeight}px"
  >
    <!-- `DropdownChip.kt:240` lists the options without keys: two options may share a key (the same
         addon installed twice), so the rows are keyed by position. -->
    {#each options as option, index (index)}
      <button
        type="button"
        class="item"
        role="menuitemradio"
        aria-checked={option.key === selectedKey}
        onclick={() => select(option)}
      >
        <span class="item-label">{option.label}</span>
        {#if option.key === selectedKey}
          <svg class="check" viewBox="0 0 24 24" aria-hidden="true">
            <path
              d="M9 16.17 5.53 12.7a.996.996 0 0 0-1.41 0c-.39.39-.39 1.02 0 1.41l4.18 4.18c.39.39 1.02.39 1.41 0L20.29 7.71c.39-.39.39-1.02 0-1.41a.996.996 0 0 0-1.41 0L9 16.17z"
            />
          </svg>
        {/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .chip {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .chip.fill {
    width: 100%;
  }

  .chip.fill .label {
    flex: 1;
    text-align: left;
  }

  :root:not([data-nav-active="true"]) .chip:not(:disabled):hover {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  .chip:disabled {
    color: var(--nuvio-text-disabled);
    cursor: default;
  }

  .chip:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  .label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chip svg {
    flex: none;
    width: 18px;
    height: 18px;
    fill: var(--nuvio-text-muted);
  }

  .chip:disabled svg {
    fill: var(--nuvio-border);
  }

  /* Material 3 `DropdownMenu`: 8 dp vertical padding, 48 dp items with 12 dp side padding. */
  .menu {
    position: fixed;
    z-index: 60;
    min-width: 180px;
    max-width: 360px;
    padding: 8px 0;
    overflow-y: auto;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    box-shadow: 0 2px 6px rgb(0 0 0 / 30%);
  }

  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 48px;
    padding: 0 12px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .item:hover {
    background: rgb(245 247 248 / 8%);
  }

  .item-label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .check {
    flex: none;
    width: 20px;
    height: 20px;
    fill: var(--nuvio-accent);
  }
</style>
