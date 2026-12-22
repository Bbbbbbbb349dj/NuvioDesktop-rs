<script lang="ts">
  import { useBackHandler } from "../lib/backHandler.svelte";
  import { untrack } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { StartupUnlockTracker } from "../lib/profiles/rememberedStartup";

  import { onDestroy, onMount } from "svelte";
  import { desktopDragScroll } from "../lib/desktopDragScroll";
  import Icon from "../lib/Icon.svelte";
  import { imageUrl } from "../lib/api";
  import MemberBrandWordmark from "../lib/MemberBrandWordmark.svelte";

  import PinEntryDialog from "../lib/profiles/PinEntryDialog.svelte";
  import { showAlreadyActiveProfileToast } from "../lib/toast/toast.svelte";
  import {
    MAX_PROFILES,
    avatarFor,
    parseHexColor,
    profileAvatarImageUrl,
    profileLabel,
    profileStore,
    refreshAvatars,
    verifyPin,
    withAlpha,
    type NuvioProfile,
  } from "../lib/profiles.svelte";

  // `ProfileSelectionScreen`: the wordmark, "Who's watching?", one card per profile and
  // "Manage Profiles", which toggles edit mode (edit badges plus an Add card while fewer than
  // `MAX_PROFILES` exist). Selecting routes through `routeProfileSelection`.
  let {
    onProfileSelected,
    onEditProfile,
    onAddProfile,
    onBack,
    interactionEnabled = true,
    activeProfileIndex = null,
    startupUnlockProfileIndex = null,
    onHoverColorChange,
  }: {
    onProfileSelected: (profile: NuvioProfile) => void;
    onEditProfile: (profile: NuvioProfile) => void;
    onAddProfile: () => void;
    onBack?: () => void;
    interactionEnabled?: boolean;
    activeProfileIndex?: number | null;
    startupUnlockProfileIndex?: number | null;
    onHoverColorChange: (color: string | null) => void;
  } = $props();

  // `AppGate.kt:668-672`: back from the picker returns to the app when it was opened from there.
  useBackHandler(() => onBack !== undefined, () => onBack?.());

  let width = $state(window.innerWidth);
  const tablet = $derived(width >= 768);
  const profiles = $derived(profileStore.state?.profiles ?? []);
  let editMode = $state(false);
  let pinProfile = $state<NuvioProfile | null>(null);
  const startupUnlockTracker = new StartupUnlockTracker();

  // Upstream LaunchedEffect(startupUnlockProfileIndex): keyed ONLY on the index. Other values are
  // read in untrack so dismissing the dialog does not re-run/reopen it.
  $effect(() => {
    const index = startupUnlockProfileIndex;
    const profile = untrack(() =>
      startupUnlockTracker.next(index, profiles, interactionEnabled, editMode),
    );
    if (profile && untrack(() => pinProfile?.profile_index) !== profile.profile_index) {
      pinProfile = profile;
    }
  });
  let hovered = $state<number | null>(null);
  const itemCount = $derived(profiles.length + (editMode && profiles.length < MAX_PROFILES ? 1 : 0));

  $effect(() => {
    const color = profiles.find((profile) => profile.profile_index === hovered)?.avatar_color_hex;
    onHoverColorChange(color ? parseHexColor(color) : null);
  });

  $effect(() => {
    if (hovered !== null && !profiles.some((profile) => profile.profile_index === hovered)) hovered = null;
  });

  onMount(() => void refreshAvatars());
  onDestroy(() => onHoverColorChange(null));

  /** `routeProfileSelection`. */
  function select(profile: NuvioProfile) {
    if (!interactionEnabled) return;
    if (editMode) onEditProfile(profile);
    else if (profile.profile_index === activeProfileIndex) showAlreadyActiveProfileToast(profile.name);
    else if (profile.pin_enabled) pinProfile = profile;
    else onProfileSelected(profile);
  }

  function rows(): number[][] {
    const indices = Array.from({ length: itemCount }, (_, index) => index);
    if (tablet) return [indices];
    const result: number[][] = [];
    for (let index = 0; index < indices.length; index += 2) result.push(indices.slice(index, index + 2));
    return result;
  }
</script>

<svelte:window bind:innerWidth={width} />

<div class="screen" class:tablet>
  <div class="column">
    {#if !tablet}<div style:height="60px"></div>{/if}
    <div class="title-in">
      <MemberBrandWordmark
        height={tablet ? 42 : 34}
        alt={t("app_brand_name")}
      />
    </div>
    <div style:height={tablet ? "22px" : "18px"}></div>
    <h1 class="title-in">{t("profile_who_is_watching")}</h1>
    <div style:height={tablet ? "28px" : "48px"}></div>

    <div class="cards">
      {#each rows() as row, rowIndex (rowIndex)}
        <div class="row" class:scroll={tablet} use:desktopDragScroll>
          {#each row as index (index < profiles.length ? `p${profiles[index].profile_index}` : "add")}
            {#if index < profiles.length}
              {@const profile = profiles[index]}
              {@const avatar = avatarFor(profile, profileStore.avatars)}
              {@const image = profileAvatarImageUrl(profile, avatar)}
              {@const color = parseHexColor(profile.avatar_color_hex)}
              {@const avatarBg = avatar?.bgColor ? parseHexColor(avatar.bgColor) : color}
              <button type="button" class="card" style:--delay={`${index * 80 + 150}ms`}
                disabled={!interactionEnabled}
                onmouseenter={() => (hovered = profile.profile_index)}
                onmouseleave={() => { if (hovered === profile.profile_index) hovered = null; }}
                onclick={() => select(profile)}>
                <span class="avatar-box">
                  {#if image}
                    <span class="halo" style:background={withAlpha(avatarBg, 0.2)}></span>
                  {/if}
                  <span class="avatar"
                    style:background={avatar ? avatarBg : withAlpha(color, 0.15)}
                    style:border={image ? "0" : `2px solid ${withAlpha(color, 0.4)}`}>
                    {#if image}
                      <img src={imageUrl(image, "profileAvatar")} alt={avatar?.displayName ?? profile.name} />
                    {:else if profile.name.trim()}
                      <span class="initial" style:color={color}>{profile.name.slice(0, 1).toUpperCase()}</span>
                    {:else}
                      <span style:color={color}><Icon name="roundedPerson" size={46} /></span>
                    {/if}
                  </span>
                  {#if editMode}
                    <span class="badge edit"><Icon name="roundedEdit" size={16} /></span>
                  {:else if profile.pin_enabled}
                    <span class="badge lock"><Icon name="lock" size={14} /></span>
                  {/if}
                </span>
                <span class="name">{profileLabel(profile)}</span>
              </button>
            {:else}
              <button type="button" class="card" style:--delay={`${index * 80 + 150}ms`}
                disabled={!interactionEnabled} onclick={onAddProfile}>
                <span class="avatar-box">
                  <span class="avatar add"><Icon name="roundedAdd" size={40} /></span>
                </span>
              <span class="name muted">{t("profile_edit_add_title")}</span>
              </button>
            {/if}
          {/each}
          {#if !tablet && row.length === 1 && profiles.length > 0}
            <span class="card-spacer"></span>
          {/if}
        </div>
      {/each}
    </div>

    <div style:height={tablet ? "28px" : "48px"}></div>
    <button type="button" class="manage" class:active={editMode} disabled={!interactionEnabled}
      onclick={() => (editMode = !editMode)}>
      {editMode ? t("action_done") : t("profile_manage_profiles")}
    </button>
    {#if !tablet}<div style:height="32px"></div>{/if}
  </div>

  {#if onBack && interactionEnabled}
      <button type="button" class="back" aria-label={t("action_back")} onclick={onBack}>
      <Icon name="arrowBack" size={24} />
    </button>
  {/if}
</div>

{#if pinProfile}
  {@const profile = pinProfile}
  <PinEntryDialog
    profileName={profile.name}
    onVerify={(pin) => verifyPin(profile.profile_index, pin)}
    onVerified={() => {
      // `profile` derives from `pinProfile`, so read it before closing the dialog.
      const unlocked = profile;
      pinProfile = null;
      if (interactionEnabled && unlocked.profile_index !== activeProfileIndex) onProfileSelected(unlocked);
    }}
    onDismiss={() => (pinProfile = null)}
  />
{/if}

<style>
  .screen {
    position: absolute;
    inset: 0;
    overflow-y: auto;
  }

  .column {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-height: 100%;
    box-sizing: border-box;
    padding: 0 24px;
  }

  .tablet .column {
    justify-content: center;
  }

  .tablet.screen {
    overflow: hidden;
  }

  /* Title, wordmark: fade in and rise 20 dp over 600 ms (FastOutSlowIn). */
  .title-in {
    animation: rise 600ms cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(20px);
    }
  }

  /* headlineLarge at 30 sp, letter spacing 0, Bold, onBackground. */
  h1 {
    margin: 0;
    font-size: calc(30px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    letter-spacing: 0;
    font-weight: 700;
    color: var(--nuvio-text);
    text-align: center;
  }

  .cards {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 20px;
    width: 100%;
  }

  .row {
    display: flex;
    justify-content: center;
    gap: 20px;
    max-width: 100%;
  }

  .row.scroll {
    overflow-x: auto;
    padding: 0 4px;
    scrollbar-width: none;
  }

  /* `ProfileAvatarCard`: 150 dp wide, 8 dp padding, 20 dp corners; appears after
     `index × 80 + 150` ms (alpha 450 ms, scale 0.85 → 1 and 30 dp rise over 500 ms). */
  .card {
    display: flex;
    flex: 0 0 auto;
    flex-direction: column;
    align-items: center;
    width: 150px;
    box-sizing: border-box;
    padding: 8px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
    animation:
      card-fade 450ms cubic-bezier(0.4, 0, 0.2, 1) var(--delay) both,
      card-grow 500ms cubic-bezier(0.4, 0, 0.2, 1) var(--delay) both;
    transition: scale 120ms ease-out;
  }

  .card:disabled {
    cursor: default;
  }

  .card:active:not(:disabled) {
    scale: 0.95;
  }

  .card:focus-visible,
  .manage:focus-visible,
  .back:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 0;
  }

  @keyframes card-fade {
    from {
      opacity: 0;
    }
  }

  @keyframes card-grow {
    from {
      transform: translateY(30px) scale(0.85);
    }
  }

  .card-spacer {
    flex: 0 0 150px;
  }

  .avatar-box {
    position: relative;
    display: grid;
    place-items: center;
    width: 110px;
    height: 110px;
  }

  .halo {
    position: absolute;
    inset: 0;
    border-radius: 50%;
  }

  .avatar {
    position: relative;
    display: grid;
    place-items: center;
    width: 100px;
    height: 100px;
    box-sizing: border-box;
    overflow: hidden;
    border-radius: 50%;
  }

  .avatar img {
    width: 100px;
    height: 100px;
    object-fit: cover;
    border-radius: 50%;
  }

  /* headlineLarge at 38 sp, Bold. */
  .initial {
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .avatar.add {
    background: color-mix(in srgb, var(--nuvio-surface-card) 50%, transparent);
    border: 2px solid color-mix(in srgb, var(--nuvio-text-muted) 20%, transparent);
    color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent);
  }

  .badge {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    box-sizing: border-box;
    border: 2px solid var(--nuvio-bg);
    border-radius: 50%;
  }

  .badge.edit {
    width: 34px;
    height: 34px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .badge.lock {
    width: 30px;
    height: 30px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
  }

  /* 12 dp, then bodyLarge at 16 sp, SemiBold, one line. */
  .name {
    max-width: 100%;
    margin-top: 12px;
    overflow: hidden;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
    color: var(--nuvio-text);
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.muted {
    color: var(--nuvio-text-muted);
  }

  /* "Manage Profiles": 24 dp corners, 1 dp border, 24 × 10 dp padding, bodyLarge SemiBold;
     fades in 500 ms after a 300 ms pause. */
  .manage {
    padding: 10px 24px;
    border: 1px solid color-mix(in srgb, var(--nuvio-text-muted) 30%, transparent);
    border-radius: 24px;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
    animation: card-fade 500ms cubic-bezier(0.4, 0, 0.2, 1) 300ms both;
  }

  .manage.active {
    border-color: color-mix(in srgb, var(--nuvio-accent) 40%, transparent);
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    color: var(--nuvio-accent);
  }

  /* `NuvioBackButton` on desktop: 40 dp, no container, 24 dp icon. */
  .back {
    position: absolute;
    top: 8px;
    left: 16px;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }
</style>
