<script lang="ts">
  // `NuvioDesktopVerticalScrollbar` (`DesktopScrollbar.desktop.kt`): Compose's desktop
  // `VerticalScrollbar` laid over the right edge of a scroll container, with
  // `nuvioDesktopScrollbarStyle`: a 6 dp fully rounded thumb at least 48 dp tall, no track,
  // `onSurfaceVariant` at 34 % (`primary` at 78 % while hovered or dragged, over 180 ms). Over a
  // known `backgroundColor` the thumb is black or white by the 0.179 luminance split, at 72 % / 94 %.
  // Dragging the thumb scrolls; pressing the track pages towards the press, again after 300 ms and
  // every 100 ms while held. The thumb is hidden when everything fits.
  let {
    target = null,
    top = 8,
    bottom = 8,
    end = 4,
    backgroundColor = null,
  }: {
    /** The scrolling element; `null` follows the document (window) scroll. */
    target?: HTMLElement | null;
    top?: number;
    bottom?: number;
    end?: number;
    backgroundColor?: string | null;
  } = $props();

  const THICKNESS = 6;
  const MINIMAL_HEIGHT = 48;

  let frame = $state({ left: 0, top: 0, height: 0 });
  let metrics = $state({ scrollTop: 0, scrollHeight: 0, clientHeight: 0 });
  let hovered = $state(false);
  let dragging = $state(false);

  function scroller(): HTMLElement {
    return target ?? (document.scrollingElement as HTMLElement) ?? document.documentElement;
  }

  function measure() {
    const element = scroller();
    const rect = target
      ? target.getBoundingClientRect()
      : { left: 0, top: 0, width: document.documentElement.clientWidth, height: window.innerHeight };
    frame = {
      left: rect.left + rect.width - end - THICKNESS,
      top: rect.top + top,
      height: Math.max(0, rect.height - top - bottom),
    };
    metrics = {
      scrollTop: element.scrollTop,
      scrollHeight: element.scrollHeight,
      clientHeight: target ? element.clientHeight : window.innerHeight,
    };
  }

  const thumbHeight = $derived(
    metrics.scrollHeight > 0
      ? Math.max((frame.height * metrics.clientHeight) / metrics.scrollHeight, MINIMAL_HEIGHT)
      : 0,
  );
  const maxScroll = $derived(Math.max(0, metrics.scrollHeight - metrics.clientHeight));
  // At Linux's fractional page zoom a container that exactly fills the window reports a
  // `scrollHeight` rounded one pixel above its `clientHeight`; Compose sees no overflow there and
  // hides the thumb, so a single pixel does not count on Linux (LXV-26).
  const scrollSlack = document.documentElement.dataset.platform === "linux" ? 1 : 0;
  const visible = $derived(maxScroll > scrollSlack && thumbHeight < frame.height);
  const thumbOffset = $derived(
    maxScroll > 0 ? (metrics.scrollTop / maxScroll) * (frame.height - thumbHeight) : 0,
  );

  // `EqualBlackWhiteContrastLuminance`: Compose's `luminance()` of the backdrop.
  const adaptiveThumb = $derived.by(() => {
    const match = backgroundColor?.match(/^#([0-9a-f]{6})/i);
    if (!match) return null;
    const value = Number.parseInt(match[1], 16);
    const linear = (channel: number) => {
      const c = channel / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    };
    const luminance =
      0.2126 * linear((value >> 16) & 0xff) +
      0.7152 * linear((value >> 8) & 0xff) +
      0.0722 * linear(value & 0xff);
    return luminance > 0.179 ? "0 0 0" : "255 255 255";
  });

  function scrollTo(offset: number) {
    scroller().scrollTop = Math.min(Math.max(offset, 0), maxScroll);
  }

  let dragStartY = 0;
  let dragStartScroll = 0;

  function onThumbPointerDown(event: PointerEvent) {
    event.preventDefault();
    event.stopPropagation();
    dragging = true;
    dragStartY = event.clientY;
    dragStartScroll = metrics.scrollTop;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onThumbPointerMove(event: PointerEvent) {
    if (!dragging) return;
    const travel = frame.height - thumbHeight;
    if (travel <= 0) return;
    scrollTo(dragStartScroll + ((event.clientY - dragStartY) / travel) * maxScroll);
  }

  function onThumbPointerUp(event: PointerEvent) {
    dragging = false;
    (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
  }

  let trackTimer: ReturnType<typeof setTimeout> | null = null;

  function stopTrackScrolling() {
    if (trackTimer !== null) clearTimeout(trackTimer);
    trackTimer = null;
  }

  // `TrackPressScroller`: one viewport towards the press, while the thumb has not reached it.
  function pageTowards(pressY: number) {
    const thumbTop = frame.top + thumbOffset;
    const direction = pressY < thumbTop ? -1 : pressY > thumbTop + thumbHeight ? 1 : 0;
    if (direction === 0) return false;
    scrollTo(metrics.scrollTop + direction * metrics.clientHeight);
    measure();
    return true;
  }

  function onTrackPointerDown(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const pressY = event.clientY;
    if (!pageTowards(pressY)) return;
    const repeat = () => {
      trackTimer = pageTowards(pressY) ? setTimeout(repeat, 100) : null;
    };
    trackTimer = setTimeout(repeat, 300);
  }

  $effect(() => {
    const element = target;
    measure();
    const scrollSource: HTMLElement | Window = element ?? window;
    scrollSource.addEventListener("scroll", measure, { passive: true });
    window.addEventListener("resize", measure);
    const observer = new ResizeObserver(measure);
    observer.observe(element ?? document.documentElement);
    const content = element ? element.firstElementChild : document.body;
    if (content) observer.observe(content);
    const mutations = new MutationObserver(measure);
    mutations.observe(element ?? document.body, { childList: true, subtree: true });
    window.addEventListener("pointerup", stopTrackScrolling);
    return () => {
      scrollSource.removeEventListener("scroll", measure);
      window.removeEventListener("resize", measure);
      window.removeEventListener("pointerup", stopTrackScrolling);
      observer.disconnect();
      mutations.disconnect();
      stopTrackScrolling();
    };
  });
</script>

{#if visible}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="scrollbar"
    data-drag-scroll-ignore
    style:left="{frame.left}px"
    style:top="{frame.top}px"
    style:height="{frame.height}px"
    style:--adaptive-thumb={adaptiveThumb}
    class:adaptive={adaptiveThumb !== null}
    class:highlighted={hovered || dragging}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}
    onpointerdown={onTrackPointerDown}
  >
    <div
      class="thumb"
      style:height="{thumbHeight}px"
      style:transform="translateY({thumbOffset}px)"
      onpointerdown={onThumbPointerDown}
      onpointermove={onThumbPointerMove}
      onpointerup={onThumbPointerUp}
      onpointercancel={onThumbPointerUp}
    ></div>
  </div>
{/if}

<style>
  .scrollbar {
    position: fixed;
    z-index: 40;
    width: 6px;
  }

  .thumb {
    width: 100%;
    border-radius: 999px;
    background: rgb(150 156 163 / 34%);
    transition: background-color 180ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .scrollbar.highlighted .thumb {
    background: color-mix(in srgb, var(--nuvio-accent) 78%, transparent);
  }

  .scrollbar.adaptive .thumb {
    background: rgb(var(--adaptive-thumb) / 72%);
  }

  .scrollbar.adaptive.highlighted .thumb {
    background: rgb(var(--adaptive-thumb) / 94%);
  }
</style>
