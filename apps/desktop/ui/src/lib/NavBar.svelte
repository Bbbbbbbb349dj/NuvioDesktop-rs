<script lang="ts">
  import { onMount } from "svelte";
  import type { Route } from "./routes";
  import type { NavBarStyleKey } from "./theme";
  import { t } from "./i18n.svelte";
  import ActiveProfileMiniAvatar from "./profiles/ActiveProfileMiniAvatar.svelte";
  import ProfileSwitcherPopup from "./profiles/ProfileSwitcherPopup.svelte";
  import {
    profileStore,
    requestProfileSelection,
    requestProfileSwitch,
    type NuvioProfile,
  } from "./profiles.svelte";
  import { showAlreadyActiveProfileToast } from "./toast/toast.svelte";
  import { fastOutSlowInEasing, standardEasing } from "./motion";
  import { JellyMotion, jellyPillPathData, jellyPillRect, type JellyFrame } from "./jellyMotion";

  let {
    current,
    onNavigate,
    style = "adaptive",
    glow = true,
    heroEnabled = true,
  }: {
    current: Route;
    onNavigate: (route: Route) => void;
    style?: NavBarStyleKey;
    glow?: boolean;
    heroEnabled?: boolean;
  } = $props();

  // `MainTabsDestination.kt`: Home uses `Icons.Filled.Home`, Search and Library the
  // `sidebar_search` / `sidebar_library` vectors, and the desktop last tab is the profile
  // switcher (the M2 profile avatar); its preview form uses `Icons.Default.Person`.
  interface NavItem {
    route: Route;
    labelKey: string;
    viewBox: string;
    paths: string[];
  }

  const items: NavItem[] = [
    {
      route: "home",
      labelKey: "compose_nav_home",
      viewBox: "0 0 24 24",
      paths: ["M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z"],
    },
    {
      route: "search",
      labelKey: "compose_nav_search",
      viewBox: "0 0 20 20",
      paths: [
        "M4,9a5,5 0,1 1,10 0A5,5 0,0 1,4 9zm5,-7a7,7 0,1 0,4.2 12.6 0.999,0.999 0,0 0,0.093 0.107l3,3a1,1 0,0 0,1.414 -1.414l-3,-3a0.999,0.999 0,0 0,-0.107 -0.093A7,7 0,0 0,9 2z",
      ],
    },
    {
      route: "library",
      labelKey: "compose_nav_library",
      viewBox: "0 0 24 24",
      paths: [
        "M8.50989,2.00001H15.49C15.7225,1.99995 15.9007,1.99991 16.0565,2.01515C17.1643,2.12352 18.0711,2.78958 18.4556,3.68678H5.54428C5.92879,2.78958 6.83555,2.12352 7.94337,2.01515C8.09917,1.99991 8.27741,1.99995 8.50989,2.00001Z",
        "M6.31052,4.72312C4.91989,4.72312 3.77963,5.56287 3.3991,6.67691C3.39117,6.70013 3.38356,6.72348 3.37629,6.74693C3.77444,6.62636 4.18881,6.54759 4.60827,6.49382C5.68865,6.35531 7.05399,6.35538 8.64002,6.35547L8.75846,6.35547L15.5321,6.35547C17.1181,6.35538 18.4835,6.35531 19.5639,6.49382C19.9833,6.54759 20.3977,6.62636 20.7958,6.74693C20.7886,6.72348 20.781,6.70013 20.773,6.67691C20.3925,5.56287 19.2522,4.72312 17.8616,4.72312H6.31052Z",
        "M8.67239,7.54204H15.3276C18.7024,7.54204 20.3898,7.54204 21.3377,8.52887C22.2855,9.5157 22.0625,11.0403 21.6165,14.0896L21.1935,16.9811C20.8437,19.3724 20.6689,20.568 19.7717,21.284C18.8745,22 17.5512,22 14.9046,22H9.09536C6.44881,22 5.12553,22 4.22834,21.284C3.33115,20.568 3.15626,19.3724 2.80648,16.9811L2.38351,14.0896C1.93748,11.0403 1.71447,9.5157 2.66232,8.52887C3.61017,7.54204 5.29758,7.54204 8.67239,7.54204ZM8,18.0001C8,17.5859 8.3731,17.2501 8.83333,17.2501H15.1667C15.6269,17.2501 16,17.5859 16,18.0001C16,18.4144 15.6269,18.7502 15.1667,18.7502H8.83333C8.3731,18.7502 8,18.4144 8,18.0001Z",
      ],
    },
    {
      route: "settings",
      labelKey: "compose_nav_settings",
      viewBox: "0 0 24 24",
      paths: [
        "M12 12c2.21 0 4-1.79 4-4s-1.79-4-4-4-4 1.79-4 4 1.79 4 4 4zm0 2c-2.67 0-8 1.34-8 4v2h16v-2c0-2.66-5.33-4-8-4z",
      ],
    },
  ];

  // `ProfileSwitcherTab` on the last tab: a click opens Settings; holding it opens the popup and
  // releasing over a profile picks it (`detectDragGesturesAfterLongPress`, 500 ms on desktop).
  const LONG_PRESS_MS = 500;
  const TOUCH_SLOP = 18;
  const profileState = $derived(profileStore.state);
  let showPopup = $state(false);
  let popupVisible = $state(false);
  let anchor = $state<DOMRect | null>(null);
  let pinProfile = $state<NuvioProfile | null>(null);
  let dragTarget = $state<number | null>(null);
  let bubbles = new Map<number, HTMLElement>();
  let press: { id: number; x: number; y: number; timer: number; dragging: boolean } | null = null;
  let suppressClick = false;

  function openPopup(trigger: HTMLElement) {
    if (!profileState?.profiles.length) return;
    anchor = trigger.getBoundingClientRect();
    pinProfile = null;
    dragTarget = null;
    popupVisible = true;
    showPopup = true;
  }

  function closePopup() {
    showPopup = false;
  }

  /** `dismissPopup`: back out of the PIN step first. */
  function dismissPopup() {
    if (pinProfile) pinProfile = null;
    else closePopup();
  }

  /** `chooseProfile` (`routeProfileSelection` with the popup's active profile). */
  function chooseProfile(profile: NuvioProfile) {
    const active = profileStore.state?.activeProfile?.profile_index ?? null;
    if (profile.profile_index === active) {
      showAlreadyActiveProfileToast(profile.name);
      closePopup();
    } else if (profile.pin_enabled) {
      pinProfile = profile;
    } else {
      closePopup();
      requestProfileSwitch(profile);
    }
  }

  function updateDragTarget(x: number, y: number) {
    if (pinProfile) return;
    let next: number | null = null;
    for (const [index, node] of bubbles) {
      const rect = node.getBoundingClientRect();
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) next = index;
    }
    dragTarget = next;
  }

  function onPointerDown(event: PointerEvent, trigger: HTMLElement) {
    if (!profileState || event.button !== 0) return;
    const timer = window.setTimeout(() => {
      if (!press) return;
      press.dragging = true;
      suppressClick = true;
      openPopup(trigger);
      // The switcher's drag takes the gesture over (`change.isConsumed && !claimed`): the pill
      // goes back to the selected tab.
      motion.cancel(selectedIndex);
      kick();
    }, LONG_PRESS_MS);
    press = { id: event.pointerId, x: event.clientX, y: event.clientY, timer, dragging: false };
  }

  function onPointerMove(event: PointerEvent) {
    if (!press || event.pointerId !== press.id) return;
    if (press.dragging) {
      updateDragTarget(event.clientX, event.clientY);
    } else if (Math.hypot(event.clientX - press.x, event.clientY - press.y) > TOUCH_SLOP) {
      clearTimeout(press.timer);
      press = null;
    }
  }

  function endPress(event: PointerEvent, cancelled: boolean) {
    if (!press || event.pointerId !== press.id) return;
    clearTimeout(press.timer);
    const dragging = press.dragging;
    press = null;
    if (!dragging) return;
    const target = cancelled ? null : profileState?.profiles.find((profile) => profile.profile_index === dragTarget);
    dragTarget = null;
    if (target) chooseProfile(target);
  }

  function onItemClick(route: Route) {
    if (route === "settings" && suppressClick) {
      suppressClick = false;
      return;
    }
    onNavigate(route);
  }

  let width = $state(1280);
  let scrollY = $state(0);
  let hovered = $state(false);
  let navWidth = $state(1280);

  // `iconSize = 26.dp` below 800, `30.dp` above 1600, else `28.dp`.
  const iconSize = $derived(width < 800 ? 26 : width > 1600 ? 30 : 28);
  const isHome = $derived(current === "home");
  const isSettings = $derived(current === "settings");
  // `scrollThreshold = if (isSettingsSelected) 70f else 35f`.
  const scrollThreshold = $derived(isSettings ? 70 : 35);
  const scrolledAwayFromTop = $derived(scrollY > scrollThreshold);

  // `isFrosted` in DesktopNavigationBar.kt.
  const frosted = $derived(
    hovered || showPopup || ((isHome || isSettings) && scrolledAwayFromTop),
  );

  // `desktopNavigationLabelFraction` (target of the 320 ms FastOutSlowIn `animateFloatAsState`).
  const labelFractionTarget = $derived(
    style === "expanded"
      ? 1
      : style === "compact"
        ? 0
        : hovered || showPopup
          ? 1
          : isHome && heroEnabled
            ? 0
            : isHome && scrolledAwayFromTop
              ? 0
              : 1,
  );

  // `DesktopNavLabelExpansion = 64dp` (3cc5b1dd1): labels are measured at full expansion width
  // and clipped by the animating item; the label itself is never constrained to the current width.
  const DESKTOP_NAV_LABEL_EXPANSION = 64;
  // `JellyTabContent` (horizontal): 8 dp side padding, a 6 dp gap after the icon box, and the
  // label measured against `maxWidth + 64.dp * (1 - fraction) - icon - gap`. With the slot
  // `iconSize + 20 + 64 * fraction` wide that is a constant 62 dp.
  const LABEL_GAP = 6;
  const LABEL_MAX_WIDTH = 4 + DESKTOP_NAV_LABEL_EXPANSION - LABEL_GAP;

  const selectedIndex = $derived(items.findIndex((item) => item.route === current));

  // `animateFloatAsState` tweens: the label fraction (320 ms FastOutSlowIn) and the glow
  // strength (420 ms `NuvioTokens.Motion.standard`). Both restart from the current value.
  interface Tween {
    from: number;
    to: number;
    start: number;
    duration: number;
    easing: (t: number) => number;
  }
  const tweenValue = (tween: Tween, now: number) => {
    const t = tween.duration <= 0 ? 1 : Math.min(1, Math.max(0, (now - tween.start) / tween.duration));
    return tween.from + (tween.to - tween.from) * tween.easing(t);
  };
  let labelFraction = $state(1);
  let glowStrength = $state(1);
  let labelTween: Tween | null = null;
  let glowTween: Tween | null = null;
  let tweensReady = false;

  // svelte-ignore state_referenced_locally
  const motion = new JellyMotion(Math.max(0, selectedIndex), items.length);
  let frame = $state.raw<JellyFrame>(motion.frame);
  let raf = 0;
  let lastFrameAt: number | null = null;

  function step(now: number) {
    raf = 0;
    if (lastFrameAt !== null) motion.advance((now - lastFrameAt) / 1000);
    lastFrameAt = now;
    if (labelTween) {
      labelFraction = tweenValue(labelTween, now);
      if (now - labelTween.start >= labelTween.duration) labelTween = null;
    }
    if (glowTween) {
      glowStrength = tweenValue(glowTween, now);
      if (now - glowTween.start >= glowTween.duration) glowTween = null;
    }
    motion.resize(trackWidth, trackHeight, items.length);
    frame = motion.frame;
    if (motion.running || labelTween || glowTween) raf = requestAnimationFrame(step);
    else lastFrameAt = null;
  }

  function kick() {
    if (!raf) raf = requestAnimationFrame(step);
  }

  $effect(() => {
    const target = labelFractionTarget;
    if (!tweensReady) {
      labelFraction = target;
      return;
    }
    if (target === (labelTween?.to ?? labelFraction)) return;
    labelTween = { from: labelFraction, to: target, start: performance.now(), duration: 320, easing: fastOutSlowInEasing };
    kick();
  });

  $effect(() => {
    const target = glow ? 1 : 0;
    if (!tweensReady) {
      glowStrength = target;
      return;
    }
    if (target === (glowTween?.to ?? glowStrength)) return;
    glowTween = { from: glowStrength, to: target, start: performance.now(), duration: 420, easing: standardEasing };
    kick();
  });

  // `LaunchedEffect(visualSelectedIndex) { motion.select(visualSelectedIndex) }`.
  $effect(() => {
    motion.select(selectedIndex);
    kick();
  });

  // `trackWidth = ((iconSize + 20.dp + DesktopNavLabelExpansion * labelFraction) * items.size + 8.dp)
  //  .coerceAtMost(maxWidth)`, `height(iconSize + 20.dp)`.
  const trackWidth = $derived(
    Math.min(
      (iconSize + 20 + DESKTOP_NAV_LABEL_EXPANSION * labelFraction) * items.length + 8,
      Math.max(0, navWidth - 32),
    ),
  );
  const trackHeight = $derived(iconSize + 20);
  const slotWidth = $derived((trackWidth - 8) / items.length);

  $effect(() => {
    motion.resize(trackWidth, trackHeight, items.length);
    frame = motion.frame;
  });

  onMount(() => {
    width = window.innerWidth;
    scrollY = window.scrollY;
    tweensReady = true;
    const onResize = () => (width = window.innerWidth);
    const onScroll = () => (scrollY = window.scrollY);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll);
      if (raf) cancelAnimationFrame(raf);
    };
  });

  // `JellyTabContent`: the content box is the icon box plus the faded label, clipped.
  let labelWidths = $state<number[]>([]);
  const contentWidth = (index: number) =>
    Math.min(iconSize + ((labelWidths[index] ?? 0) + LABEL_GAP) * labelFraction, Math.max(0, slotWidth - 16));

  // `jellyPillPath` and the `ClipOp.Difference` clip of the inactive row.
  const pill = $derived(jellyPillPathData(jellyPillRect(frame, items.length, trackWidth, trackHeight)));
  const outsidePill = $derived(
    `path(evenodd, "M0 0H${trackWidth}V${trackHeight}H0Z${pill}")`,
  );

  // `drawJellyGlow`: a 300 dp radial accent at the press point, 15 % at the centre and 43 % of
  // that at 45 %, scaled by the press glow and the glow setting.
  const glowAlpha = $derived(0.15 * frame.glowOpacity * glowStrength);
  const glowBackground = (dx: number, dy: number) =>
    glowAlpha <= 0
      ? "none"
      : `radial-gradient(circle 300px at ${frame.originX + dx}px ${frame.glowY + dy}px, ` +
        `color-mix(in srgb, var(--nuvio-accent) ${glowAlpha * 100}%, transparent) 0%, ` +
        `color-mix(in srgb, var(--nuvio-accent) ${glowAlpha * 43}%, transparent) 45%, transparent 100%)`;

  // `detectJellyTabGestures`: a press moves the pill under the pointer, a drag slides it, and the
  // release selects the tab under the pill. Mouse clicks are handled here; `onclick` only takes
  // keyboard and controller activation (`detail === 0`).
  let trackEl = $state<HTMLElement | null>(null);
  let gesture: { id: number; x: number; y: number } | null = null;

  const local = (event: PointerEvent) => {
    const rect = trackEl!.getBoundingClientRect();
    return { x: event.clientX - rect.left, y: event.clientY - rect.top };
  };

  function onTrackPointerDown(event: PointerEvent) {
    if (event.button !== 0 || gesture || !trackEl) return;
    const point = local(event);
    const slot = (event.target as HTMLElement).closest<HTMLElement>("[data-route]");
    const route = (slot?.dataset.route as Route | undefined) ?? null;
    gesture = { id: event.pointerId, x: point.x, y: point.y };
    try {
      trackEl.setPointerCapture(event.pointerId);
    } catch {
      /* not capturable */
    }
    motion.begin(point.x, point.y);
    kick();
    if (route === "settings" && profileState !== null && slot) onPointerDown(event, slot);
  }

  function onTrackPointerMove(event: PointerEvent) {
    if (!gesture || event.pointerId !== gesture.id) return;
    onPointerMove(event);
    if (!motion.dragging) return;
    const point = local(event);
    const dx = point.x - gesture.x;
    const dy = point.y - gesture.y;
    motion.drag(dx, dy);
    frame = motion.frame;
    kick();
  }

  function onTrackPointerUp(event: PointerEvent) {
    if (!gesture || event.pointerId !== gesture.id) return;
    const start = gesture;
    gesture = null;
    endPress(event, false);
    if (!motion.dragging) {
      // The profile switcher took the press over; its release already picked a profile.
      suppressClick = false;
      kick();
      return;
    }
    const point = local(event);
    motion.drag(point.x - start.x, point.y - start.y);
    const index = motion.finish();
    kick();
    const route = items[index]?.route;
    if (route) onItemClick(route);
  }

  function onTrackPointerCancel(event: PointerEvent) {
    if (!gesture || event.pointerId !== gesture.id) return;
    gesture = null;
    endPress(event, true);
    motion.cancel(selectedIndex);
    kick();
  }

  function onSlotClick(event: MouseEvent, index: number) {
    if (event.detail !== 0) return;
    motion.select(index);
    kick();
    onItemClick(items[index].route);
  }
</script>

<nav class="nav" aria-label="Main navigation" data-nav-zone="topbar" bind:clientWidth={navWidth}>
  <div
    class="track"
    bind:this={trackEl}
    style:width={`${trackWidth}px`}
    style:height={`${trackHeight}px`}
    style:--icon-size={`${iconSize}px`}
    style:--label-fraction={labelFraction}
    style:--label-max={`${LABEL_MAX_WIDTH}px`}
    role="none"
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
    onpointerdown={onTrackPointerDown}
    onpointermove={onTrackPointerMove}
    onpointerup={onTrackPointerUp}
    onpointercancel={onTrackPointerCancel}
  >
    <div class="layer" style:transform={`scale(${frame.trackScale})`}>
      <div
        class="layer"
        style:transform-origin={`${frame.originX}px 50%`}
        style:transform={`translateY(${frame.trackOffsetY}px) scaleX(${frame.trackScaleX})`}
      >
        <div class="layer" style:transform={`translateX(${frame.panelOffset}px)`}>
          <div class="surface" class:frosted class:glass-surface={frosted}>
            <span class="sheen" aria-hidden="true"></span>
            <span class="glow" style:background={glowBackground(0, 0)} aria-hidden="true"></span>
          </div>

          <div class="row inset" style:clip-path={selectedIndex >= 0 ? outsidePill : "none"} aria-hidden="true">
            {#each items as item, index (item.route)}
              {@render slotContent(item, index, false)}
            {/each}
          </div>

          {#if selectedIndex >= 0}
            <div class="pill" style:clip-path={`path("${pill}")`} aria-hidden="true">
              <span class="pill-fill"></span>
              <span class="glow" style:background={glowBackground(48, 16)}></span>
              <div class="row inset">
                {#each items as item, index (item.route)}
                  <div class="slot-scale" style:transform={`scale(${frame.contentScale})`}>
                    {@render slotContent(item, index, true)}
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          <div class="row targets">
            {#each items as item, index (item.route)}
              {@const switcher = item.route === "settings" && profileState !== null}
              <button
                type="button"
                class="target"
                data-route={item.route}
                aria-label={t(item.labelKey)}
                aria-current={current === item.route ? "page" : undefined}
                onclick={(event) => onSlotClick(event, index)}
              >
                {#if switcher}
                  {@const coverage = Math.min(1, Math.max(0, 1 - Math.abs(frame.position - index)))}
                  <span
                    class="content"
                    style:width={`${contentWidth(index)}px`}
                    style:transform={`scale(${1 + (frame.contentScale - 1) * coverage})`}
                  >
                    <span class="icon-box">
                      <ActiveProfileMiniAvatar
                        profile={profileState?.activeProfile ?? null}
                        selected={current === "settings"}
                        size={iconSize}
                      />
                    </span>
                    <span class="label transparent">{t(item.labelKey)}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        </div>
      </div>
    </div>
  </div>
</nav>

{#snippet slotContent(item: NavItem, index: number, active: boolean)}
  {@const switcher = item.route === "settings" && profileState !== null}
  <div class="slot" class:active>
    <span class="content" style:width={`${contentWidth(index)}px`}>
      <span class="icon-box">
        {#if !switcher}
          <svg viewBox={item.viewBox} aria-hidden="true">
            {#each item.paths as path}
              <path d={path} fill-rule="evenodd" />
            {/each}
          </svg>
        {/if}
      </span>
      {#if active}
        <span class="label">{t(item.labelKey)}</span>
      {:else}
        <span class="label" bind:offsetWidth={labelWidths[index]}>{t(item.labelKey)}</span>
      {/if}
    </span>
  </div>
{/snippet}

{#if popupVisible && anchor && profileState?.profiles.length}
  <ProfileSwitcherPopup
    {anchor}
    open={showPopup}
    hoveredIndex={dragTarget}
    {pinProfile}
    onProfileSelected={chooseProfile}
    onAddProfileRequested={() => {
      closePopup();
      requestProfileSelection();
    }}
    onPinCancelled={() => (pinProfile = null)}
    onPinVerified={(profile) => {
      const active = profileStore.state?.activeProfile?.profile_index ?? null;
      if (showPopup && pinProfile?.profile_index === profile.profile_index && profile.profile_index !== active) {
        requestProfileSwitch(profile);
        closePopup();
      }
    }}
    onDismissRequest={dismissPopup}
    onClosed={() => {
      popupVisible = false;
      pinProfile = null;
      dragTarget = null;
    }}
    onBubbles={(next) => (bubbles = next)}
  />
{/if}

<style>
  /* `DesktopNavigationBar` is drawn over the tab content (aligned TopCenter), not in its flow;
     the screens below reserve `topChromePadding` (112 dp) themselves. */
  .nav {
    position: fixed;
    top: 0;
    top: var(--title-bar-top, 0px);
    left: 0;
    right: 0;
    z-index: 30;
    display: flex;
    justify-content: center;
    padding: 10px 16px 8px;
    pointer-events: none;
  }

  .track {
    position: relative;
    flex: none;
    pointer-events: auto;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }

  .layer,
  .row,
  .pill,
  .surface {
    position: absolute;
    inset: 0;
  }

  /* The surface box clipped to `RoundedCornerShape(50)`: the colour animates 320 ms
     (`0x0F0F11` at 20 % → `0x1C1C1E` at 30 % while frosted), the haze blur switches on with it and
     `DesktopNavTopSheenBrush` (white 14 % → 3 % → transparent) fades in. */
  .surface {
    overflow: hidden;
    border-radius: 999px;
    background-color: rgb(15 15 17 / 20%);
    transition: background-color 320ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .surface.frosted {
    background-color: rgb(28 28 30 / 30%);
    backdrop-filter: blur(14px);
  }

  .sheen,
  .glow,
  .pill-fill {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .sheen {
    background: linear-gradient(180deg, rgb(255 255 255 / 14%), rgb(255 255 255 / 3%) 50%, transparent);
    opacity: 0;
    transition: opacity 320ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .surface.frosted .sheen {
    opacity: 1;
  }

  /* `drawJellyPill` fills 48 dp past the sides and 16 dp past the top and bottom, so the pill
     grown by a press (1.3x) is not cut by the track box. */
  .pill > .pill-fill,
  .pill > .glow {
    inset: -16px -48px;
  }

  /* `selectedSurface = accent.copy(alpha = Opacity.selected)` (0.15) inside the pill path. */
  .pill-fill {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
  }

  .row {
    display: flex;
    align-items: center;
    pointer-events: none;
  }

  /* `JellyTabRow`: `padding(4.dp)`; `JellyTabTargets`: `padding(horizontal = 4.dp)`. */
  .row.inset {
    padding: 4px;
  }

  .row.targets {
    padding: 0 4px;
  }

  .slot,
  .slot-scale,
  .target {
    display: flex;
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    align-items: center;
    justify-content: center;
  }

  .slot-scale > .slot {
    flex: 1 1 0;
  }

  /* `iconTint = if (active) Color.White else textMuted`; labels are textMuted / textPrimary. */
  .slot {
    color: var(--nuvio-text-muted);
  }

  .slot.active {
    color: var(--nuvio-text);
  }

  .slot.active svg {
    fill: #ffffff;
  }

  .target {
    position: relative;
    box-sizing: border-box;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: inherit;
    cursor: pointer;
    pointer-events: auto;
  }

  /* `Modifier.padding(horizontal = 8.dp).clipToBounds()` around the icon box and the label. */
  .content {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin: 0 8px;
    overflow: hidden;
  }

  .icon-box {
    display: grid;
    flex: none;
    width: var(--icon-size);
    height: var(--icon-size);
    place-items: center;
  }

  /* Horizontal labels draw the icon at `iconSize - 10.dp`. */
  .icon-box svg {
    width: calc(var(--icon-size) - 10px);
    height: calc(var(--icon-size) - 10px);
    fill: currentColor;
  }

  /* `labelLarge` (14 / 20) with FontWeight.Medium, one line, ellipsized at the measured width. */
  .label {
    flex: none;
    max-width: var(--label-max);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    opacity: var(--label-fraction);
  }

  .label.transparent {
    color: transparent;
  }
</style>
