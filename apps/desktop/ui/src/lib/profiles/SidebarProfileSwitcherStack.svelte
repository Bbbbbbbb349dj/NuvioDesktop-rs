<script lang="ts">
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

  // `SidebarProfileSwitcherStack`: one 40 dp row per profile (the active one on `overlaySelected`,
  // locked ones with a lock), an Add row below `MAX_PROFILES`, and the compact PIN entry in place
  // of the rows for a locked profile. Escape closes the PIN step first, then the stack.
  let {
    onProfileSelected,
    onAddProfileRequested,
    onDismissRequest,
  }: {
    onProfileSelected: (profile: NuvioProfile) => void;
    onAddProfileRequested: () => void;
    onDismissRequest: () => void;
  } = $props();

  const profiles = $derived(profileStore.state?.profiles ?? []);
  const activeIndex = $derived(profileStore.state?.activeProfile?.profile_index ?? null);
  let pinProfile = $state<NuvioProfile | null>(null);

  onMount(() => void refreshAvatars());

  function choose(profile: NuvioProfile) {
    if (profile.profile_index === activeIndex) {
      onDismissRequest();
    } else if (profile.pin_enabled) {
      pinProfile = profile;
    } else {
      onProfileSelected(profile);
      onDismissRequest();
    }
  }

  // `ProfileSwitcherTab.kt:372-383`: back closes the PIN step first, then the switcher.
  useBackHandler(() => true, () => {
    if (pinProfile) pinProfile = null;
    else onDismissRequest();
  });
</script>

<div class="stack">
  {#if pinProfile}
    {@const locked = pinProfile}
    {#key locked.profile_index}
      <CompactPinEntry
        variant="sidebar"
        profileName={locked.name}
        verifyPin={(pin) => verifyPin(locked.profile_index, pin)}
        onVerified={() => {
          onProfileSelected(locked);
          pinProfile = null;
          onDismissRequest();
        }}
        onCancel={() => (pinProfile = null)}
      />
    {/key}
  {:else}
    {#each profiles as profile (profile.profile_index)}
      {@const active = profile.profile_index === activeIndex}
      <button type="button" class="row" class:active onclick={() => choose(profile)}>
        <span class="slot"><ActiveProfileMiniAvatar {profile} selected={active} size={26} /></span>
        <span class="name">{profileLabel(profile)}</span>
        {#if profile.pin_enabled}
          <span class="lock"><Icon name="lock" size={12} /></span>
        {/if}
      </button>
    {/each}
    {#if profiles.length < MAX_PROFILES}
      <button type="button" class="row" onclick={() => {
        onDismissRequest();
        onAddProfileRequested();
      }}>
        <span class="slot add"><Icon name="roundedAdd" size={16} /></span>
        <span class="name">{t("compose_profile_add_profile")}</span>
      </button>
    {/if}
  {/if}
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* 40 dp, `compactCard` 12 dp corners, 8 dp sides. */
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 8px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .row:hover {
    background: var(--nuvio-overlay-hover);
  }

  .row.active {
    background: var(--nuvio-overlay-selected);
    color: var(--nuvio-text);
  }

  .row:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
  }

  .slot {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
  }

  .slot.add {
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  /* labelMedium (12 / 14); Bold when active, Medium otherwise. */
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .active .name {
    font-weight: 700;
  }

  .lock {
    flex: none;
    color: var(--nuvio-text-muted);
  }
</style>
