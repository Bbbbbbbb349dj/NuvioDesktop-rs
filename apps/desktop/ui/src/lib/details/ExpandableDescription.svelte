<script lang="ts">
  import { t } from "../i18n.svelte";

  // `ExpandableDescription`: the text clipped to `collapsedMaxLines`; when it overflows, a click
  // toggles the full text and "Show More ▾" / "Show Less" appears 4 dp below (bodyMedium, muted).
  let {
    text,
    collapsedMaxLines,
    lineHeight,
    fontSize = 14,
    color = "var(--nuvio-text)",
  }: {
    text: string;
    collapsedMaxLines: number;
    lineHeight: number;
    fontSize?: number;
    color?: string;
  } = $props();

  let expanded = $state(false);
  let canExpand = $state(false);
  let element = $state<HTMLSpanElement | null>(null);
  let width = $state(0);

  $effect(() => {
    const current = element;
    void text;
    void width;
    if (current && !expanded) {
      requestAnimationFrame(() => {
        canExpand = current.scrollHeight > current.clientHeight + 1;
      });
    }
  });
</script>

<button
  type="button"
  class="expandable"
  class:clickable={canExpand}
  disabled={!canExpand}
  bind:clientWidth={width}
  onclick={() => (expanded = !expanded)}
>
  <span
    class="text"
    bind:this={element}
    style:color
    style:font-size="calc({fontSize}px * var(--nuvio-font-scale))"
    style:line-height="calc({lineHeight}px * var(--nuvio-font-scale))"
    style:-webkit-line-clamp={expanded ? "none" : collapsedMaxLines}
    style:line-clamp={expanded ? "none" : collapsedMaxLines}
    class:expanded>{text}</span
  >
  {#if canExpand}
    <span class="toggle">
      <span>{expanded ? t("details_show_less") : t("details_show_more").trimEnd().replace(/▾$/, "").trimEnd()}</span>
      <svg class="expand-arrow" viewBox="0 0 24 24" aria-hidden="true">
        <path d={expanded ? "M7.41 15.41 12 10.83l4.59 4.58L18 14l-6-6-6 6z" : "M7.41 8.59 12 13.17l4.59-4.58L18 10l-6 6-6-6z"} />
      </svg>
    </span>
  {/if}
</button>

<style>
  .expandable {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    text-align: left;
    cursor: default;
  }

  .expandable.clickable {
    cursor: pointer;
  }

  .expandable:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  .text {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
    white-space: pre-line;
  }

  .text.expanded {
    display: block;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 5px;
    width: 100%;
    min-height: 32px;
    padding: 0 12px;
    box-sizing: border-box;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: start;
  }

  .expand-arrow {
    width: 20px;
    height: 20px;
    flex: 0 0 auto;
    fill: currentColor;
  }
</style>
