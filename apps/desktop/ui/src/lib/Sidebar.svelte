<script lang="ts" module>
  /** `DesktopSidebarCollapsedWidth` / `DesktopSidebarExpandedWidth` (`AppShellComponents.kt`). */
  export const SIDEBAR_COLLAPSED_WIDTH = 68;
  export const SIDEBAR_EXPANDED_WIDTH = 192;
</script>

<script lang="ts">
  import type { Route } from "./routes";
  import type { NavBarStyleKey } from "./theme";
  import { t } from "./i18n.svelte";
  import ActiveProfileMiniAvatar from "./profiles/ActiveProfileMiniAvatar.svelte";
  import SidebarProfileSwitcherStack from "./profiles/SidebarProfileSwitcherStack.svelte";
  import {
    MAX_PROFILES,
    profileStore,
    requestProfileSelection,
    requestProfileSwitch,
  } from "./profiles.svelte";

  // Port of `DesktopHoverSidebarHost` (`MainTabsDestination.kt`) and `DesktopHoverSidebar` /
  // `DesktopSidebarItem` / `DesktopSidebarProfileTrigger` (`AppShellComponents.kt`).
  let {
    current,
    onNavigate,
    style = "adaptive",
  }: {
    current: Route;
    onNavigate: (route: Route) => void;
    style?: NavBarStyleKey;
  } = $props();

  let hovered = $state(false);
  let profileStackVisible = $state(false);
  let height = $state(0);

  // Profiles exist only with an account session; the local (unconfigured) build keeps the icon.
  const profileState = $derived(profileStore.state);
  const activeProfile = $derived(profileState?.activeProfile ?? null);
  const activeProfileName = $derived(activeProfile?.name || t("compose_nav_profile"));

  // `DesktopHoverSidebar` layout: the stack starts below the trigger (`profileTopPadding` 18 +
  // item 56 + 6 dp) and pushes the centred tab column down (44 dp rows, 4 dp gaps, 12 dp gap).
  const ITEM_HEIGHT = 56;
  const profileStackTop = 18 + ITEM_HEIGHT + 6;
  const navOffset = $derived.by(() => {
    const profiles = profileState?.profiles.length ?? 0;
    const rows = profiles + (profiles < MAX_PROFILES ? 1 : 0);
    const stackHeight = rows > 0 ? 44 * rows + 4 * (rows - 1) : 0;
    const minNavTop = profileStackVisible ? profileStackTop + stackHeight + 12 : 0;
    const navHeight = ITEM_HEIGHT * items.length;
    const centered = Math.max(0, (height - navHeight) / 2);
    const available = Math.max(0, height - navHeight - centered);
    return Math.min(Math.max(minNavTop - centered, 0), available);
  });

  function selectTab(route: Route) {
    profileStackVisible = false;
    onNavigate(route);
  }

  // `isSidebarExpanded`: EXPANDED always, COMPACT only with the profile stack, else on hover.
  const expanded = $derived(
    style === "expanded" ? true : style === "compact" ? profileStackVisible : hovered || profileStackVisible,
  );

  interface Item {
    route: Route;
    labelKey: string;
    viewBox: string;
    paths: string[];
  }

  // Home: `Icons.Filled.Home`; Search/Library: the `sidebar_search` / `sidebar_library`
  // drawables; Settings: `Icons.Rounded.Settings` with the `compose_settings_page_root` label.
  const items: Item[] = [
    { route: "home", labelKey: "compose_nav_home", viewBox: "0 0 24 24", paths: ["M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z"] },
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
        "M19.5 12c0-.23-.01-.45-.03-.68l1.86-1.41c.4-.3.51-.86.26-1.3l-1.87-3.23c-.25-.44-.79-.62-1.25-.42l-2.15.91c-.37-.26-.76-.49-1.17-.68l-.29-2.31c-.06-.5-.49-.88-.99-.88h-3.73c-.51 0-.94.38-1 .88l-.29 2.31c-.41.19-.8.42-1.17.68l-2.15-.91c-.46-.2-1-.02-1.25.42L2.41 8.62c-.25.44-.14.99.26 1.3l1.86 1.41c-.02.22-.03.44-.03.67s.01.45.03.68l-1.86 1.41c-.4.3-.51.86-.26 1.3l1.87 3.23c.25.44.79.62 1.25.42l2.15-.91c.37.26.76.49 1.17.68l.29 2.31c.06.5.49.88.99.88h3.73c.5 0 .93-.38.99-.88l.29-2.31c.41-.19.8-.42 1.17-.68l2.15.91c.46.2 1 .02 1.25-.42l1.87-3.23c.25-.44.14-.99-.26-1.3l-1.86-1.41c.03-.23.04-.45.04-.68zm-7.46 3.5c-1.93 0-3.5-1.57-3.5-3.5s1.57-3.5 3.5-3.5 3.5 1.57 3.5 3.5-1.57 3.5-3.5 3.5z",
      ],
    },
  ];

  // `Icons.Rounded.Person` (`ActiveProfileMiniAvatar` with no active profile).
  const PERSON =
    "M12 12c2.21 0 4-1.79 4-4s-1.79-4-4-4-4 1.79-4 4 1.79 4 4 4zm0 2c-2.67 0-8 1.34-8 4v1c0 .55.45 1 1 1h14c.55 0 1-.45 1-1v-1c0-2.66-5.33-4-8-4z";
</script>

<nav
  class="sidebar"
  class:expanded
  class:home={current === "home"}
  class:overArtwork={current === "home" && (style === "expanded" || !expanded)}
  style:width="{expanded ? SIDEBAR_EXPANDED_WIDTH : SIDEBAR_COLLAPSED_WIDTH}px"
  aria-label="Main"
  data-nav-zone="sidebar"
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
  bind:clientHeight={height}
>
  {#if profileState}
    <button type="button" class="profile-trigger" aria-label={activeProfileName}
      aria-expanded={profileStackVisible} onclick={() => (profileStackVisible = !profileStackVisible)}>
      <span class="row" data-focus-ring-target>
        <span class="slot"><ActiveProfileMiniAvatar profile={activeProfile} size={32} /></span>
        {#if expanded}
          <span class="label profile-label">{activeProfileName}</span>
        {/if}
      </span>
    </button>
    {#if profileStackVisible}
      <div class="profile-stack" style:top={`${profileStackTop}px`}>
        <SidebarProfileSwitcherStack
          onProfileSelected={requestProfileSwitch}
          onAddProfileRequested={requestProfileSelection}
          onDismissRequest={() => (profileStackVisible = false)}
        />
      </div>
    {/if}
  {:else}
    <div class="profile-trigger" title={t("compose_nav_profile")}>
      <div class="row">
        <span class="slot">
          <svg viewBox="0 0 24 24" class="avatar" aria-hidden="true"><path d={PERSON} /></svg>
        </span>
        {#if expanded}
          <span class="label profile-label">{t("compose_nav_profile")}</span>
        {/if}
      </div>
    </div>
  {/if}

  <div class="items" style:--nav-offset={`${navOffset}px`}>
    {#each items as item (item.route)}
      {@const selected = current === item.route}
      <button
        type="button"
        class="item"
        class:selected
        aria-current={selected ? "page" : undefined}
            aria-label={t(item.labelKey)}
        onclick={() => selectTab(item.route)}
      >
        <span class="row" data-focus-ring-target>
          <span class="slot icon-slot">
            <svg viewBox={item.viewBox} class="icon" aria-hidden="true">
              {#each item.paths as d, index (index)}<path {d} />{/each}
            </svg>
          </span>
          {#if expanded}
            <span class="label">{t(item.labelKey)}</span>
          {/if}
        </span>
      </button>
    {/each}
  </div>
</nav>

<style>
  /* `FastOutSlowInEasing` and `tween(200)`. */
.sidebar {
  position: fixed;
  inset: 0 auto 0 0;
  padding-top: var(--title-bar-top, 0px);
  box-sizing: border-box;
    z-index: 40;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
    transition: width 200ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  /* DesktopHoverSidebarHost: only Home shows the artwork through the rail.
     Its background alpha follows expansion, except in the always-expanded style. */
  .sidebar.home {
    transition-property: width, background-color;
  }

  .sidebar.overArtwork {
    background-color: transparent;
  }

  /* `profileTopPadding` = status bar (0 on desktop) + 18 dp; item height 56 dp. */
  .profile-trigger {
    position: absolute;
    top: 18px;
    left: 0;
    right: 0;
    height: 56px;
    padding: 4px 6px;
    box-sizing: border-box;
  }

  button.profile-trigger {
    display: block;
    width: 100%;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button.profile-trigger:focus-visible {
    outline: none;
  }

  button.profile-trigger:focus-visible .row {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  /* `DesktopSidebarExpandedContentWidth` 156 dp, centred, above the tab column. */
  .profile-stack {
    position: absolute;
    left: 50%;
    z-index: 2;
    width: 156px;
    transform: translateX(-50%);
  }

  .row {
    display: flex;
    align-items: center;
    height: 100%;
    padding-left: 9px;
    border-radius: 16px;
  }

  /* `DesktopSidebarIconSlotSize` 38 dp. */
  .slot {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
  }

  .avatar {
    width: 32px;
    height: 32px;
    fill: var(--nuvio-text);
  }

  .items {
    position: absolute;
    top: 50%;
    left: 0;
    right: 0;
    transform: translateY(calc(-50% + var(--nav-offset, 0px)));
    display: flex;
    flex-direction: column;
    transition: transform 200ms cubic-bezier(0.4, 0, 0.2, 1);
  }

  .item {
    height: 56px;
    padding: 4px 6px;
    border: 0;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .item:focus-visible {
    outline: none;
  }

  .item:focus-visible .row {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  .item.selected {
    color: var(--nuvio-text);
  }

  .icon-slot {
    border-radius: 14px;
  }

  .item.selected .icon-slot {
    background: var(--nuvio-accent);
  }

  /* `DesktopSidebarIconSize` = `NuvioTokens.Icon.lg` (24 dp). */
  .icon {
    width: 24px;
    height: 24px;
    fill: currentColor;
  }

  .item.selected .icon {
    fill: var(--nuvio-on-accent);
  }

  /* `MaterialTheme.typography.titleMedium`: 16 sp / 20 sp line height, SemiBold. Labels fade in
     over 160 ms after the 10 dp spacer. */
  .label {
    margin-left: 10px;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    animation: label-in 160ms ease-out;
  }

  .label.profile-label {
    color: var(--nuvio-text);
  }

  @keyframes label-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
</style>
