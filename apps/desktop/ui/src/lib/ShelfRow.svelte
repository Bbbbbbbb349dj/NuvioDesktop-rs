<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "./i18n.svelte";
  import { controllerState } from "./controller.svelte";
  import { desktopDragScroll } from "./desktopDragScroll";
  import DesktopHorizontalScrollbar from "./DesktopHorizontalScrollbar.svelte";
  import {
    shelfDirections,
    shelfPageDelta,
    shelfWheelDelta,
  } from "./desktopUiBehavior";

  let {
    rowClass = "",
    rowStyle = "",
    padX = 0,
    showScrollbar = false,
    rowElement = $bindable<HTMLDivElement | null>(null),
    onscroll = undefined,
    children,
  }: {
    rowClass?: string;
    rowStyle?: string;
    padX?: number;
    showScrollbar?: boolean;
    rowElement?: HTMLDivElement | null;
    onscroll?: () => void;
    children: Snippet;
  } = $props();

  let hovered = $state(false);
  let canScrollBackward = $state(false);
  let canScrollForward = $state(false);
  let rtl = $state(false);

  function update() {
    const element = rowElement;
    if (!element) return;
    rtl = getComputedStyle(element).direction === "rtl";
    const directions = shelfDirections(
      element.scrollLeft,
      element.clientWidth,
      element.scrollWidth,
      rtl,
    );
    canScrollBackward = directions.canScrollBackward;
    canScrollForward = directions.canScrollForward;
    onscroll?.();
  }

  $effect(() => {
    const element = rowElement;
    if (!element) return;
    update();
    element.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => {
      element.removeEventListener("scroll", update);
      observer.disconnect();
    };
  });

  function page(forward: boolean) {
    const element = rowElement;
    if (!element) return;
    element.scrollBy({
      left: shelfPageDelta(element.clientWidth, padX, forward, rtl),
      behavior: "smooth",
    });
  }

  function onArrowWheel(event: WheelEvent) {
    const element = rowElement;
    if (!element) return;
    if (Math.abs(event.deltaX) >= Math.abs(event.deltaY) && event.deltaX !== 0) {
      event.preventDefault();
      element.scrollLeft += shelfWheelDelta(event.deltaX, rtl);
      update();
    }
  }
</script>

<div
  class="shelf-wrap"
  role="group"
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
>
  <div class="shelf-stage">
    <div
      class="shelf-scroll {rowClass}"
      data-focus-row
      bind:this={rowElement}
      use:desktopDragScroll
      style={rowStyle + (padX ? `;padding-inline:${padX}px` : "")}
      onscroll={update}
    >
      {@render children()}
    </div>
    {#if hovered && !controllerState.isNavigationActive}
      {#if canScrollBackward}
        <button
          type="button"
          class="shelf-arrow"
          style={rtl ? "right:8px" : "left:8px"}
          tabindex="-1"
          aria-label={t("action_previous")}
          onclick={(event) => {
            event.stopPropagation();
            page(false);
          }}
          onwheel={onArrowWheel}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15.41 7.41 14 6l-6 6 6 6 1.41-1.41L10.83 12z" /></svg>
        </button>
      {/if}
      {#if canScrollForward}
        <button
          type="button"
          class="shelf-arrow"
          style={rtl ? "left:8px" : "right:8px"}
          tabindex="-1"
          aria-label={t("action_next")}
          onclick={(event) => {
            event.stopPropagation();
            page(true);
          }}
          onwheel={onArrowWheel}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8.59 16.59 10 18l6-6-6-6-1.41 1.41L13.17 12z" /></svg>
        </button>
      {/if}
    {/if}
  </div>
  {#if showScrollbar}
    <DesktopHorizontalScrollbar target={rowElement} />
  {/if}
</div>

<style>
  .shelf-wrap {
    position: relative;
    min-width: 0;
  }

  .shelf-stage {
    position: relative;
  }

  .shelf-scroll {
    display: flex;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }

  .shelf-scroll::-webkit-scrollbar {
    display: none;
  }

  .shelf-arrow {
    position: absolute;
    top: 50%;
    z-index: 6;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--nuvio-surface-card, #1c1c1c) 94%, transparent);
    color: var(--nuvio-text);
    cursor: pointer;
    transform: translateY(-50%);
    box-shadow: 0 2px 8px rgb(0 0 0 / 24%);
  }

  .shelf-arrow svg {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }
</style>
