<script lang="ts" module>
  import type { IconName } from "./icons";

  /** `PosterZoomOverlayExitAnimation`. */
  export type PosterZoomExit = "collapse" | "disintegrate";

  /** `PosterZoomOverlayAction`. */
  export interface PosterZoomAction {
    icon: IconName;
    label: string;
    isDestructive?: boolean;
    /** Defaults to `disintegrate` for destructive actions, else `collapse`. */
    exitAnimation?: PosterZoomExit;
    onSelected: () => void;
  }

  /**
   * `PosterZoomAnchor` with its `PosterLiftSource`: the pressed card's artwork element, its
   * corner radius and image. The element itself is lifted (hidden in place and drawn by the
   * overlay) while the overlay is open.
   */
  export interface PosterZoomAnchor {
    element: HTMLElement;
    imageUrl: string | null;
    cornerRadius: number;
  }
</script>

<script lang="ts">
  import { modalFocus } from "./modalFocus";
  import { useBackHandler } from "./backHandler.svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import { buildAshField, drawAsh } from "./disintegration";
  import { Animatable, delay, fastOutSlowInEasing, spring, standardEasing, tween } from "./motion";
  import { drawCssLinearGradient, objectFitRect } from "./posterCapture";
  import { hidePosterZoomOverlay, showPosterZoomOverlay } from "./posterZoomCoordinator.svelte";

  // `NuvioPosterZoomActionOverlay`: the pressed poster lifts off its shelf and springs to the
  // centre, the app behind is blurred (36 dp) and dimmed (black 45 %), and the title, subtitle
  // and an action menu cascade in under it. Tapping outside, Escape or a non-destructive action
  // zooms the poster back to the card (re-measured, as `returnBounds`) before the action runs;
  // a destructive action burns the centred poster away (`DisintegratingContainer`).
  let {
    title,
    subtitle = null,
    anchor,
    actions,
    onDismissed,
  }: {
    title: string;
    subtitle?: string | null;
    anchor: PosterZoomAnchor;
    actions: PosterZoomAction[];
    onDismissed: () => void;
  } = $props();

  // A context menu shows a snapshot of the moment it was invoked.
  const frozenActions = untrack(() => actions.slice());

  let zoomValue = $state(0);
  let scrimValue = $state(0);
  let menuValue = $state(0);
  let shadowValue = $state(1);
  const zoom = new Animatable(0, () => (zoomValue = zoom.value));
  const scrim = new Animatable(0, () => (scrimValue = scrim.value));
  const menu = new Animatable(0, () => (menuValue = menu.value));
  const shadowFade = new Animatable(1, () => (shadowValue = shadowFade.value));

  const expandSpring = spring(340, 1, 0.0005);
  const collapseSpring = spring(460, 1, 0.0005);
  const menuSpring = spring(420, 0.8, 0.01);

  let phase = $state<"open" | "closing" | "disintegrating">("open");
  let viewport = $state({ width: window.innerWidth, height: window.innerHeight });
  const startRect = untrack(() => anchor.element.getBoundingClientRect());
  let start = $state({ left: startRect.left, top: startRect.top, width: startRect.width, height: startRect.height });
  let slotElement = $state<HTMLDivElement | null>(null);
  let slot = $state<{ left: number; top: number; width: number; height: number } | null>(null);
  let liftHost = $state<HTMLDivElement | null>(null);
  let ashCanvas = $state<HTMLCanvasElement | null>(null);
  let showAsh = $state(false);
  let destroyed = false;

  // `BoxWithConstraints` sizing: the anchor's aspect, 80 % (landscape) or 60 % of the width,
  // at most 44 % of the height; the menu is 280 dp (or the width less 48 dp).
  const aspect = startRect.height > 0 ? startRect.width / startRect.height : 0.675;
  const layout = $derived.by(() => {
    const maxPosterWidth = aspect >= 1 ? viewport.width * 0.8 : viewport.width * 0.6;
    const posterHeight = Math.min(maxPosterWidth / aspect, viewport.height * 0.44);
    const posterWidth = posterHeight * aspect;
    const menuWidth = Math.min(280, viewport.width - 48);
    return { posterWidth, posterHeight, menuWidth, columnWidth: Math.max(posterWidth, menuWidth) };
  });

  const lerp = (from: number, to: number, fraction: number) => from + (to - from) * fraction;
  const clamp01 = (value: number) => Math.min(1, Math.max(0, value));

  const posterTransform = $derived.by(() => {
    if (!slot || slot.width <= 0) return null;
    const progress = zoomValue;
    return {
      x: lerp(start.left, slot.left, progress),
      y: lerp(start.top, slot.top, progress),
      scaleX: lerp(start.width / slot.width, 1, progress),
      scaleY: lerp(start.height / slot.height, 1, progress),
      elevation: 24 * clamp01(progress) * shadowValue,
    };
  });

  function measureSlot() {
    if (!slotElement) return;
    const rect = slotElement.getBoundingClientRect();
    slot = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
  }

  function onResize() {
    viewport = { width: window.innerWidth, height: window.innerHeight };
    requestAnimationFrame(measureSlot);
  }

  onMount(() => {
    // `PosterLiftSource.lift`: the card is drawn by the overlay, not in place.
    const clone = anchor.element.cloneNode(true) as HTMLElement;
    // Inherited custom properties (the card's radius) stay on the card's parent: keep the
    // resolved corners on the clone.
    const computed = getComputedStyle(anchor.element);
    clone.removeAttribute("id");
    clone.setAttribute("aria-hidden", "true");
    Object.assign(clone.style, {
      position: "absolute",
      left: "0",
      top: "0",
      margin: "0",
      width: `${startRect.width}px`,
      height: `${startRect.height}px`,
      transformOrigin: "0 0",
      outline: "none",
      visibility: "visible",
      borderRadius: computed.borderRadius,
      overflow: "hidden",
    });
    liftHost?.appendChild(clone);
    anchor.element.style.visibility = "hidden";
    showPosterZoomOverlay();
    measureSlot();
    window.addEventListener("resize", onResize);
    void scrim.animateTo(1, tween(260, standardEasing));
    void zoom.animateTo(1, expandSpring);
    void delay(60).then(() => {
      if (!destroyed && phase === "open") void menu.animateTo(1, menuSpring);
    });
  });

  onDestroy(() => {
    destroyed = true;
    for (const animatable of [zoom, scrim, menu, shadowFade]) animatable.stop();
    window.removeEventListener("resize", onResize);
    // `PosterLiftSource.land`.
    anchor.element.style.visibility = "";
    hidePosterZoomOverlay();
  });

  // The clone keeps the card's size; the travelling box scales it to the slot.
  const cloneScale = $derived(
    slot ? `scale(${slot.width / startRect.width}, ${slot.height / startRect.height})` : "none",
  );
  $effect(() => {
    const clone = liftHost?.firstElementChild as HTMLElement | null;
    if (clone) clone.style.transform = cloneScale;
  });
  // `DisintegratingContainer` stops drawing its content once the ash field exists: from then on
  // only `drawAsh` paints the poster (its intact part clipped by the front). The clone carries
  // its own `visibility`, so it is hidden itself; the lift host keeps the fading shadow.
  $effect(() => {
    const clone = liftHost?.firstElementChild as HTMLElement | null;
    if (clone) clone.style.visibility = showAsh ? "hidden" : "visible";
  });

  // `PosterZoomActionOverlay.kt:296`: `PlatformBackHandler(enabled = true) { dismiss() }`.
  useBackHandler(() => true, () => void close());

  async function close(afterClose?: () => void) {
    if (phase !== "open") return;
    // `returnBounds = source.bounds`: the card may have moved while the overlay was open.
    const rect = anchor.element.isConnected ? anchor.element.getBoundingClientRect() : null;
    if (rect && rect.width > 0) start = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
    phase = "closing";
    await Promise.all([
      menu.animateTo(0, tween(140)),
      delay(80).then(() => scrim.animateTo(0, tween(260, standardEasing))),
      zoom.animateTo(0, collapseSpring),
    ]);
    if (destroyed) return;
    onDismissed();
    afterClose?.();
  }

  function select(action: PosterZoomAction) {
    if (phase !== "open") return;
    const exit = action.exitAnimation ?? (action.isDestructive ? "disintegrate" : "collapse");
    if (exit === "disintegrate") {
      phase = "disintegrating";
      void menu.animateTo(0, tween(160));
      void shadowFade.animateTo(0, tween(350));
      void disintegrate(action);
    } else {
      void close(action.onSelected);
    }
  }

  function scaledRect(
    element: Element,
    rootRect: DOMRect,
    logicalWidth: number,
    logicalHeight: number,
  ): { x: number; y: number; width: number; height: number } {
    const rect = element.getBoundingClientRect();
    return {
      x: ((rect.left - rootRect.left) / Math.max(1, rootRect.width)) * logicalWidth,
      y: ((rect.top - rootRect.top) / Math.max(1, rootRect.height)) * logicalHeight,
      width: (rect.width / Math.max(1, rootRect.width)) * logicalWidth,
      height: (rect.height / Math.max(1, rootRect.height)) * logicalHeight,
    };
  }

  async function decodeImage(source: string | null | undefined): Promise<HTMLImageElement | null> {
    if (!source) return null;
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.src = source;
    try {
      await image.decode();
    } catch {
      // A broken/unavailable layer is skipped; the remaining layers still match the clone.
    }
    return image.naturalWidth > 0 ? image : null;
  }

  function drawImageFit(
    context: CanvasRenderingContext2D,
    image: HTMLImageElement,
    rect: { x: number; y: number; width: number; height: number },
    fit: string,
    position: string | null | undefined,
  ) {
    const destination = objectFitRect(
      image.naturalWidth,
      image.naturalHeight,
      rect.x,
      rect.y,
      rect.width,
      rect.height,
      fit,
      position,
    );
    context.save();
    context.beginPath();
    context.rect(rect.x, rect.y, rect.width, rect.height);
    context.clip();
    context.drawImage(image, destination.x, destination.y, destination.width, destination.height);
    context.restore();
  }

  /**
   * The lifted clone painted in DOM paint order (surface, poster, scrim, logo, title,
   * watched/in-library badge), matching `drawLiftedPoster`'s real lifted layer.
   */
  async function captureBitmap(width: number, height: number): Promise<HTMLCanvasElement | null> {
    const ratio = window.devicePixelRatio || 1;
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(width * ratio));
    canvas.height = Math.max(1, Math.round(height * ratio));
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return null;
    const clone = liftHost?.firstElementChild as HTMLElement | null;
    if (!clone) return canvas;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    // The lifted layer is the card clipped to its rounded shape, scaled to the slot.
    const radius = anchor.cornerRadius * (width / Math.max(1, startRect.width));
    context.beginPath();
    context.roundRect(0, 0, width, height, radius);
    context.clip();
    const rootRect = clone.getBoundingClientRect();
    const cloneStyle = getComputedStyle(clone);
    // 1. Surface background colour.
    context.fillStyle =
      cloneStyle.backgroundColor && cloneStyle.backgroundColor !== "rgba(0, 0, 0, 0)"
        ? cloneStyle.backgroundColor
        : "#000";
    context.fillRect(0, 0, width, height);
    // 2. Poster image using the img's computed object-fit / object-position.
    const poster = clone.querySelector<HTMLImageElement>(":scope > img") ??
      clone.querySelector<HTMLImageElement>("img:not(.logo)");
    if (poster) {
      const posterRect = scaledRect(poster, rootRect, width, height);
      const posterStyle = getComputedStyle(poster);
      const image = await decodeImage(poster.currentSrc || poster.src);
      if (image) {
        drawImageFit(
          context,
          image,
          posterRect,
          posterStyle.objectFit,
          posterStyle.objectPosition,
        );
      }
    }
    // 3. Scrim computed linear-gradient.
    const scrim = clone.querySelector(".scrim");
    if (scrim) {
      const scrimRect = scaledRect(scrim, rootRect, width, height);
      const scrimStyle = getComputedStyle(scrim);
      if (
        !drawCssLinearGradient(
          context,
          scrimStyle.backgroundImage,
          scrimRect.x,
          scrimRect.y,
          scrimRect.width,
          scrimRect.height,
        ) &&
        scrimStyle.backgroundColor &&
        scrimStyle.backgroundColor !== "rgba(0, 0, 0, 0)"
      ) {
        context.fillStyle = scrimStyle.backgroundColor;
        context.fillRect(scrimRect.x, scrimRect.y, scrimRect.width, scrimRect.height);
      }
    }
    // 4. Clearlogo img at its rect with computed contain/left-center.
    const logo = clone.querySelector<HTMLImageElement>(".logo");
    if (logo) {
      const logoRect = scaledRect(logo, rootRect, width, height);
      const logoStyle = getComputedStyle(logo);
      const image = await decodeImage(logo.currentSrc || logo.src);
      if (image) {
        drawImageFit(context, image, logoRect, logoStyle.objectFit, logoStyle.objectPosition);
      }
    }
    // 5. Fallback overlay title text with computed font.
    const overlayTitle = clone.querySelector(".overlay-title");
    if (overlayTitle) {
      const titleRect = scaledRect(overlayTitle, rootRect, width, height);
      const titleStyle = getComputedStyle(overlayTitle);
      const text = overlayTitle.textContent ?? "";
      context.save();
      context.font = `${titleStyle.fontStyle} ${titleStyle.fontWeight} ${titleStyle.fontSize} ${titleStyle.fontFamily}`;
      context.fillStyle = titleStyle.color;
      context.textBaseline = "middle";
      const letterSpacing = titleStyle.letterSpacing;
      if (letterSpacing && "letterSpacing" in context) {
        (context as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing =
          letterSpacing;
      }
      context.fillText(text, titleRect.x, titleRect.y + titleRect.height / 2);
      context.restore();
    }
    // 6. Watched / in-library badge: circle background + serialized SVG.
    const badge = clone.querySelector(".watched-badge");
    if (badge) {
      const badgeRect = scaledRect(badge, rootRect, width, height);
      const badgeStyle = getComputedStyle(badge);
      context.save();
      context.beginPath();
      context.arc(
        badgeRect.x + badgeRect.width / 2,
        badgeRect.y + badgeRect.height / 2,
        Math.min(badgeRect.width, badgeRect.height) / 2,
        0,
        Math.PI * 2,
      );
      context.clip();
      if (
        !drawCssLinearGradient(
          context,
          badgeStyle.backgroundImage,
          badgeRect.x,
          badgeRect.y,
          badgeRect.width,
          badgeRect.height,
        )
      ) {
        context.fillStyle = badgeStyle.backgroundColor;
        context.fillRect(badgeRect.x, badgeRect.y, badgeRect.width, badgeRect.height);
      }
      context.restore();
      const svg = badge.querySelector("svg");
      if (svg) {
        const svgRect = scaledRect(svg, rootRect, width, height);
        const svgClone = svg.cloneNode(true) as SVGElement;
        svgClone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
        svgClone.style.color = badgeStyle.color;
        svgClone.style.fill = badgeStyle.color;
        const serialized = new XMLSerializer().serializeToString(svgClone);
        const image = await decodeImage(
          `data:image/svg+xml;charset=utf-8,${encodeURIComponent(serialized)}`,
        );
        if (image) {
          context.drawImage(image, svgRect.x, svgRect.y, svgRect.width, svgRect.height);
        }
      }
    }
    return canvas;
  }

  /** `DisintegratingContainer` (1500 ms, `FastOutSlowInEasing`), then the scrim fades (300 ms). */
  async function disintegrate(action: PosterZoomAction) {
    const width = layout.posterWidth;
    const height = layout.posterHeight;
    const bitmap = await captureBitmap(width, height);
    const field = bitmap ? buildAshField(bitmap, Math.floor(Math.random() * 2 ** 31)) : null;
    if (destroyed) return;
    action.onSelected();
    if (field && ashCanvas) {
      const ratio = window.devicePixelRatio || 1;
      // Room for the grains to rise and drift outside the poster.
      ashCanvas.width = Math.round(width * 3 * ratio);
      ashCanvas.height = Math.round(height * 3 * ratio);
      const context = ashCanvas.getContext("2d")!;
      showAsh = true;
      const progress = new Animatable(0, () => {
        context.setTransform(1, 0, 0, 1, 0, 0);
        context.clearRect(0, 0, ashCanvas!.width, ashCanvas!.height);
        context.setTransform(ratio, 0, 0, ratio, width * ratio, height * ratio);
        drawAsh(context, field, progress.value, width, height);
      });
      await progress.animateTo(1, tween(1500, fastOutSlowInEasing));
    }
    if (destroyed) return;
    await scrim.animateTo(0, tween(300, standardEasing));
    if (!destroyed) onDismissed();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<!-- `PosterZoomActionOverlay.kt:573-579`: the action rows are Overlay-zone nodes, so arrows stay in
     the overlay and the first row takes focus while navigating (`ControllerFocusEngine.kt:518-531`);
     closing hands focus back to the card. -->
<div
  class="overlay"
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex="-1"
  use:modalFocus={{ overlay: true }}
  onclick={() => close()}
  oncontextmenu={(event) => event.preventDefault()}
>
  <div class="haze glass-surface" style:opacity={clamp01(scrimValue)}></div>
  <div class="dim" style:background={`rgb(0 0 0 / ${45 * clamp01(scrimValue)}%)`}></div>

  <div class="column" style:width="{layout.columnWidth}px">
    <!-- Invisible slot marking where the zoomed poster comes to rest. -->
    <div
      class="slot"
      bind:this={slotElement}
      style:width="{layout.posterWidth}px"
      style:height="{layout.posterHeight}px"
    ></div>

    <div
      class="heading"
      style:width="{layout.columnWidth}px"
      style:opacity={clamp01(menuValue)}
      style:transform={`translateY(${(1 - clamp01(menuValue)) * 10}px)`}
    >
      <span class="title">{title}</span>
      {#if subtitle?.trim()}
        <span class="subtitle">{subtitle}</span>
      {/if}
    </div>

    <div
      class="menu"
      style:width="{layout.menuWidth}px"
      style:opacity={clamp01(menuValue)}
      style:transform={`scale(${0.62 + 0.38 * menuValue})`}
    >
      {#each frozenActions as action, index (index)}
        {@const stagger = index * 0.07}
        {@const rowProgress = clamp01((clamp01(menuValue) - stagger) / (1 - stagger))}
        {#if index > 0}<span class="divider"></span>{/if}
        <button
          type="button"
          class="row"
          class:destructive={action.isDestructive}
          disabled={phase !== "open"}
          style:opacity={rowProgress}
          style:transform={`translateY(${(1 - rowProgress) * 8}px)`}
          onclick={(event) => {
            event.stopPropagation();
            select(action);
          }}
        >
          <span class="row-label">{action.label}</span>
          <Icon name={action.icon} size={20} />
        </button>
      {/each}
    </div>
  </div>

  <!-- The travelling poster, drawn above the slot column. -->
  <div
    class="poster"
    style:width="{layout.posterWidth}px"
    style:height="{layout.posterHeight}px"
    style:opacity={posterTransform ? 1 : 0}
    style:transform={posterTransform
      ? `translate(${posterTransform.x}px, ${posterTransform.y}px) scale(${posterTransform.scaleX}, ${posterTransform.scaleY})`
      : "none"}
  >
    <div
      class="lift"
      bind:this={liftHost}
      style:box-shadow={posterTransform && posterTransform.elevation > 0
        ? `0 ${posterTransform.elevation / 2}px ${posterTransform.elevation}px rgb(0 0 0 / 40%)`
        : "none"}
      style:border-radius="{anchor.cornerRadius * (slot ? slot.width / startRect.width : 1)}px"
    ></div>
    <canvas
      class="ash"
      class:hidden={!showAsh}
      bind:this={ashCanvas}
      style:width="{layout.posterWidth * 3}px"
      style:height="{layout.posterHeight * 3}px"
      style:left="{-layout.posterWidth}px"
      style:top="{-layout.posterHeight}px"
    ></canvas>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 900;
    display: grid;
    place-items: center;
  }

  /* `hazeEffect`: the app behind, blurred 36 dp, faded in with the scrim. */
  .haze {
    /* A separate 45% black scrim is already drawn above this layer. */
    --linux-glass-fill: rgb(0 0 0 / 48%);
    position: absolute;
    inset: 0;
    backdrop-filter: blur(36px);
  }

  .dim {
    position: absolute;
    inset: 0;
  }

  .column {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
  }

  .slot {
    flex: 0 0 auto;
  }

  /* `Space.s18` under the poster; `titleMedium` SemiBold, `bodyMedium` muted, 12 dp in. */
  .heading {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    margin-top: 18px;
    pointer-events: none;
  }

  .title {
    padding: 0 12px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .subtitle {
    max-width: 100%;
    padding: 0 12px;
    box-sizing: border-box;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* 14 dp below the heading; `surfaceElevated`, 20 dp corners, scaled from the top centre. */
  .menu {
    display: flex;
    flex-direction: column;
    margin-top: 14px;
    border-radius: 20px;
    overflow: hidden;
    background: var(--nuvio-surface);
    transform-origin: 50% 0;
  }

  .divider {
    height: 0.5px;
    background: color-mix(in srgb, var(--nuvio-text) 8%, transparent);
  }

  /* `PosterZoomMenuRow`: 18 × 16 dp padding, 12 dp gap, `bodyLarge` Medium, 20 dp icon. */
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 18px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .row:hover:not(:disabled),
  .row:focus-visible {
    background: var(--nuvio-overlay-hover);
    outline: none;
  }

  .row:disabled {
    cursor: default;
  }

  .row.destructive {
    color: var(--nuvio-danger);
  }

  .row-label {
    flex: 1 1 auto;
    min-width: 0;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }


  .poster {
    position: fixed;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    pointer-events: none;
  }

  .lift {
    position: absolute;
    inset: 0;
  }

  .ash {
    position: absolute;
  }

  .hidden {
    visibility: hidden;
  }
</style>
