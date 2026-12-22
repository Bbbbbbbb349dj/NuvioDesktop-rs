<script lang="ts">
  import {
    HORIZONTAL_SCROLLBAR_THICKNESS,
    maxScrollLeft,
    scrollLeftFromThumbLeft,
    scrollbarThumb,
  } from "./desktopUiBehavior";
  import { t } from "./i18n.svelte";

  let { target }: { target: HTMLElement | null } = $props();
  let track = $state<HTMLDivElement | null>(null);
  let scrollable = $state(false);
  let thumbLeft = $state(0);
  let thumbWidth = $state(0);
  let rtl = $state(false);
  let dragging = $state(false);
  let dragStartX = 0;
  let dragStartLeft = 0;
  let lastScrollLeft = $state(0);
  let lastClientWidth = $state(0);
  let lastScrollWidth = $state(0);
  let targetId = $state("horizontal-scroll-target");

  function update() {
    const element = target;
    if (!element) return;
    lastScrollLeft = element.scrollLeft;
    lastClientWidth = element.clientWidth;
    lastScrollWidth = element.scrollWidth;
    rtl = getComputedStyle(element).direction === "rtl";
    scrollable = maxScrollLeft(element.scrollWidth, element.clientWidth) > 0;
    const width = track?.clientWidth ?? element.clientWidth;
    const thumb = scrollbarThumb(element.scrollLeft, element.clientWidth, element.scrollWidth, width, rtl);
    thumbLeft = thumb.left;
    thumbWidth = thumb.width;
  }

  $effect(() => {
    const element = target;
    if (!element) return;
    if (!element.id) element.id = "horizontal-scroll-target";
    targetId = element.id;
    update();
    element.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => {
      element.removeEventListener("scroll", update);
      observer.disconnect();
    };
  });

  $effect(() => {
    const element = track;
    if (!element) return;
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  });

  function setScrollFromThumb(left: number) {
    if (!target || !track) return;
    target.scrollLeft = scrollLeftFromThumbLeft(
      left,
      track.clientWidth,
      thumbWidth,
      target.clientWidth,
      target.scrollWidth,
      rtl,
    );
    update();
  }

  function onTrackPointerDown(event: PointerEvent) {
    if (!track || !target) return;
    const rect = track.getBoundingClientRect();
    const local = event.clientX - rect.left;
    const current = thumbLeft;
    if (local >= current && local <= current + thumbWidth) return;
    event.preventDefault();
    setScrollFromThumb(local - thumbWidth / 2);
  }

  function onThumbPointerDown(event: PointerEvent) {
    event.preventDefault();
    event.stopPropagation();
    dragging = true;
    dragStartX = event.clientX;
    dragStartLeft = thumbLeft;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onThumbPointerMove(event: PointerEvent) {
    if (!dragging) return;
    setScrollFromThumb(dragStartLeft + event.clientX - dragStartX);
  }

  function endDrag(event: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    const element = event.currentTarget as HTMLElement;
    if (element.hasPointerCapture(event.pointerId)) element.releasePointerCapture(event.pointerId);
  }
</script>

{#if scrollable}
  <div class="horizontal-scrollbar" style:--thickness="{HORIZONTAL_SCROLLBAR_THICKNESS}px">
    <div
      class="hscroll-track"
      bind:this={track}
      role="scrollbar"
      tabindex="-1"
      aria-controls={targetId}
      aria-label={t("action_next")}
      aria-orientation="horizontal"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(
        lastScrollWidth > lastClientWidth
          ? (rtl
              ? 100 - (Math.abs(Math.min(0, lastScrollLeft)) / (lastScrollWidth - lastClientWidth)) * 100
              : (lastScrollLeft / (lastScrollWidth - lastClientWidth)) * 100)
          : 0,
      )}
      onpointerdown={onTrackPointerDown}
    >
      <button
        type="button"
        class="hscroll-thumb"
        class:dragging
        aria-label={t("action_next")}
        style:width="{thumbWidth}px"
        style:transform="translateX({thumbLeft}px)"
        onpointerdown={onThumbPointerDown}
        onpointermove={onThumbPointerMove}
        onpointerup={endDrag}
        onpointercancel={endDrag}
      ></button>
    </div>
  </div>
{/if}

<style>
  .horizontal-scrollbar {
    padding-top: 8px;
  }

  .hscroll-track {
    position: relative;
    height: var(--thickness);
    width: 100%;
    border-radius: 100px;
    cursor: pointer;
    touch-action: none;
  }

  .hscroll-thumb {
    position: absolute;
    top: 0;
    left: 0;
    padding: 0;
    border: 0;
    height: var(--thickness);
    border-radius: 100px;
    background: color-mix(in srgb, var(--nuvio-text-muted, #a4a4a4) 34%, transparent);
    transition: background 180ms ease;
    cursor: grab;
    touch-action: none;
  }

  :root:not([data-nav-active="true"]) .hscroll-track:hover .hscroll-thumb,
  :root:not([data-nav-active="true"]) .hscroll-thumb:hover,
  .hscroll-thumb.dragging {
    background: color-mix(in srgb, var(--nuvio-accent, #ffffff) 78%, transparent);
    cursor: grabbing;
  }
</style>
