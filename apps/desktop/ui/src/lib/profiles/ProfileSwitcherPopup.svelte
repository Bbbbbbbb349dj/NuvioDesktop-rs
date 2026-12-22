<script lang="ts">
  import { modalFocus } from "../modalFocus";
  import { useBackHandler } from "../backHandler.svelte";
  import { t } from "../i18n.svelte";

  import { onMount } from "svelte";
  import Icon from "../Icon.svelte";
  import ActiveProfileMiniAvatar from "./ActiveProfileMiniAvatar.svelte";
  import CompactPinEntry from "./CompactPinEntry.svelte";
  import {
    MAX_PROFILES,
    profileLabel,
    profileStore,
    refreshAvatars,
    verifyPin,
    type NuvioProfile,
  } from "../profiles.svelte";

  // `ProfileSwitcherTab`'s popup: `ProfilePopupContent` placed by `ProfilePopupPositionProvider`
  // (16 dp margin, 18 dp gap, below the anchor unless there is more room above, right-aligned).
  // `hoveredIndex` is the long-press drag target; `pinProfile` swaps the grid for the inline PIN.
  let {
    anchor,
    open,
    hoveredIndex,
    pinProfile,
    onProfileSelected,
    onAddProfileRequested,
    onPinCancelled,
    onPinVerified,
    onDismissRequest,
    onClosed,
    onBubbles,
  }: {
    anchor: DOMRect;
    open: boolean;
    hoveredIndex: number | null;
    pinProfile: NuvioProfile | null;
    onProfileSelected: (profile: NuvioProfile) => void;
    onAddProfileRequested: () => void;
    onPinCancelled: () => void;
    onPinVerified: (profile: NuvioProfile) => void;
    onDismissRequest: () => void;
    /** The exit animation finished. */
    onClosed: () => void;
    /** Hit areas of the profile bubbles, for the drag gesture. */
    onBubbles: (bubbles: Map<number, HTMLElement>) => void;
  } = $props();

  const MARGIN = 16;
  const GAP = 18;
  const profiles = $derived(profileStore.state?.profiles ?? []);
  const activeIndex = $derived(profileStore.state?.activeProfile?.profile_index ?? null);
  const items = $derived<(NuvioProfile | null)[]>(profiles.length < MAX_PROFILES ? [...profiles, null] : profiles);
  let viewport = $state({ width: window.innerWidth, height: window.innerHeight });
  let panel = $state<HTMLDivElement | null>(null);
  let panelHeight = $state(0);
  const bubbles = new Map<number, HTMLElement>();

  const availableWidth = $derived(Math.max(0, Math.min(336, viewport.width) - 32));
  const columns = $derived.by(() => {
    const preferred = items.length === 4 ? 2 : Math.min(items.length, 3);
    return Math.min(Math.max(Math.floor((availableWidth - 24) / 80), 1), Math.max(preferred, 1));
  });
  const width = $derived.by(() => {
    const grid = Math.min(24 + 80 * columns, availableWidth);
    return profiles.some((profile) => profile.pin_enabled) ? Math.min(264, availableWidth) : grid;
  });
  const spaceAbove = $derived(anchor.top - GAP - MARGIN);
  const spaceBelow = $derived(viewport.height - anchor.bottom - GAP - MARGIN);
  const opensBelow = $derived(spaceBelow > spaceAbove ? true : spaceAbove > spaceBelow ? false : true);
  const maxHeight = $derived(
    Math.max(0, Math.min(viewport.height * 0.65, 420, opensBelow ? spaceBelow : spaceAbove)),
  );
  const left = $derived(
    Math.min(Math.max(anchor.right - width, MARGIN), Math.max(viewport.width - width - MARGIN, MARGIN)),
  );
  const top = $derived.by(() => {
    const height = Math.min(panelHeight, maxHeight);
    const y = opensBelow ? anchor.bottom + GAP : anchor.top - GAP - height;
    return Math.min(Math.max(y, MARGIN), Math.max(viewport.height - height - MARGIN, MARGIN));
  });

  onMount(() => {
    void refreshAvatars();
    const resize = () => (viewport = { width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  });

  function register(node: HTMLElement, index: number) {
    bubbles.set(index, node);
    onBubbles(bubbles);
    return {
      destroy() {
        bubbles.delete(index);
        onBubbles(bubbles);
      },
    };
  }

  // `ProfileSwitcherTab.kt:372-383`: back closes the PIN step first, then the switcher.
  useBackHandler(
    () => open,
    () => (pinProfile ? onPinCancelled() : onDismissRequest()),
  );

  function onPointerDown(event: PointerEvent) {
    if (panel && !panel.contains(event.target as Node)) onDismissRequest();
  }

  function onAnimationEnd(event: AnimationEvent) {
    if (event.animationName.endsWith("popup-out")) onClosed();
  }
</script>

<svelte:window onpointerdown={onPointerDown} />

<div
  class="panel glass-surface"
  use:modalFocus={{ overlay: true }}
  class:closing={!open}
  class:below={opensBelow}
  bind:this={panel}
  bind:clientHeight={panelHeight}
  style:left={`${left}px`}
  style:top={`${top}px`}
  style:width={`${width}px`}
  style:max-height={`${maxHeight}px`}
  role="dialog"
  aria-label={t("compose_settings_root_switch_profile_title")}
  tabindex="-1"
  onanimationend={onAnimationEnd}
>
  {#key pinProfile?.profile_index ?? null}
    <div class="content">
      {#if pinProfile}
        {@const locked = pinProfile}
        <CompactPinEntry
          variant="inline"
          profileName={locked.name}
          verifyPin={(pin) => verifyPin(locked.profile_index, pin)}
          onVerified={() => onPinVerified(locked)}
          onCancel={onPinCancelled}
        />
      {:else}
        <div class="grid" style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}>
          {#each items as profile (profile?.profile_index ?? "add")}
            {#if profile}
              {@const active = profile.profile_index === activeIndex}
              {@const hovered = !active && profile.profile_index === hoveredIndex}
              <button type="button" class="item" class:active class:hovered aria-pressed={active}
                data-default-focus={active ? "" : undefined}
                use:register={profile.profile_index} onclick={() => onProfileSelected(profile)}>
                <span class="avatar">
                  <ActiveProfileMiniAvatar {profile} selected={active || hovered} size={40} />
                  {#if active || profile.pin_enabled}
                    <span class="badge" class:active>
                      <Icon name={active ? "roundedCheck" : "lock"} size={11} />
                    </span>
                  {/if}
                </span>
                <span class="name">{profileLabel(profile)}</span>
              </button>
            {:else}
              <button type="button" class="item" onclick={onAddProfileRequested}>
                <span class="avatar add"><Icon name="roundedAdd" size={22} /></span>
                <span class="name">{t("compose_profile_add_profile")}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {/key}
</div>

<style>
  /* 22 dp corners, 12 dp shadow, the frosted nav material (24 dp blur over #1C1C1E at 55 %),
     0.5 dp `borderDefault`, 12 dp padding. Enters over 180 ms (alpha, scale 0.96 → 1) from the
     anchor side; leaves over 140 / 160 ms. */
  .panel {
    position: fixed;
    z-index: 80;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 12px;
    border: 0.5px solid var(--nuvio-border);
    border-radius: 22px;
    background: rgb(28 28 30 / 55%);
    backdrop-filter: blur(24px);
    box-shadow: 0 12px 24px rgb(0 0 0 / 40%);
    pointer-events: auto;
    transform-origin: 50% 100%;
    animation: popup-in 180ms cubic-bezier(0.4, 0, 0.2, 1) both;
    outline: none;
    scrollbar-width: none;
  }

  .panel.below {
    transform-origin: 50% 0;
  }

  .panel.closing {
    animation: popup-out 160ms cubic-bezier(0.4, 0, 0.2, 1) forwards;
    pointer-events: none;
  }

  @keyframes popup-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  @keyframes popup-out {
    to {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  /* `AnimatedContent`: fade in 180 ms after 20 ms. */
  .content {
    animation: content-in 180ms cubic-bezier(0, 0, 0.2, 1) 20ms both;
  }

  @keyframes content-in {
    from {
      opacity: 0;
    }
  }

  .grid {
    display: grid;
    gap: 4px;
  }

  /* `ProfilePopupItem`: 12 dp corners, 4 × 8 dp padding; the drag target scales to 1.04 over
     an accent wash at 14 %. */
  .item {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    padding: 8px 4px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    cursor: pointer;
    transition:
      scale 90ms linear,
      background 90ms linear;
  }

  :root:not([data-nav-active="true"]) .item:hover {
    background: var(--nuvio-overlay-hover);
  }

  .item.hovered {
    scale: 1.04;
    background: color-mix(in srgb, var(--nuvio-accent) 14%, transparent);
  }

  .item.active,
  .item.hovered {
    color: var(--nuvio-text);
  }

  .item:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  .avatar {
    position: relative;
    width: 40px;
    height: 40px;
  }

  .avatar.add {
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  .badge {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  .badge.active {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  /* 6 dp, then labelSmall (11 / 16): SemiBold when active, Medium otherwise; two lines. */
  .name {
    display: -webkit-box;
    width: 100%;
    margin-top: 6px;
    overflow: hidden;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    font-weight: 500;
    text-align: center;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .active .name {
    font-weight: 600;
  }
</style>
