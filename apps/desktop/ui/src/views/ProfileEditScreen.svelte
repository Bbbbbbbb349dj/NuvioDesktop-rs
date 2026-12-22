<script lang="ts">
  import { useBackHandler } from "../lib/backHandler.svelte";
  import { onMount } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { imageUrl } from "../lib/api";
  import NuvioStatusModal from "../lib/dialog/NuvioStatusModal.svelte";
  import PinEntryDialog from "../lib/profiles/PinEntryDialog.svelte";
  import SettingsSwitchRow from "../lib/settings/SettingsSwitchRow.svelte";
  import {
    PROFILE_COLORS,
    clearPin,
    createProfile,
    deleteProfile,
    normalizedAvatarUrl,
    parseHexColor,
    profileStore,
    refreshAvatars,
    saveProfile,
    setPin,
    verifyPin,
    withAlpha,
    type NuvioProfile,
  } from "../lib/profiles.svelte";
  import { hasEntitlement } from "../lib/membership.svelte";
  import {
    backgroundStore,
    ensureBackgroundsLoaded,
    imageForBackground,
    preloadLandscapeImages,
  } from "../lib/membershipBackgrounds.svelte";
  import { t } from "../lib/i18n.svelte";

  // `ProfileEditScreen`: identity card (preview, name, "Use Primary Addons"), custom avatar URL,
  // member profile background picker, avatar catalog, Security (PIN) for existing profiles, save,
  // and Delete for profiles past the first.
  let {
    profile = null,
    onBack,
    onSaved,
  }: { profile?: NuvioProfile | null; onBack: () => void; onSaved: () => void } = $props();

  // svelte-ignore state_referenced_locally
  const isNew = profile === null;
  const current = $derived(
    profile
      ? (profileStore.state?.profiles.find((item) => item.profile_index === profile.profile_index) ?? profile)
      : null,
  );
  const fallbackColorHex = $derived(current?.avatar_color_hex ?? PROFILE_COLORS[0]);
  const avatars = $derived(profileStore.avatars);

  // svelte-ignore state_referenced_locally
  let name = $state(profile?.name ?? "");
  // svelte-ignore state_referenced_locally
  let selectedAvatarId = $state<string | null>(profile?.avatar_id ?? null);
  // svelte-ignore state_referenced_locally
  let avatarUrl = $state(profile?.avatar_url ?? "");
  // svelte-ignore state_referenced_locally
  let selectedBackgroundId = $state<string | null>(profile?.profile_background_id ?? null);
  // svelte-ignore state_referenced_locally
  let selectedBackgroundUrl = $state<string | null>(profile?.profile_background_url ?? null);
  // svelte-ignore state_referenced_locally
  let usesPrimaryAddons = $state(profile?.uses_primary_addons ?? false);
  let saving = $state(false);
  let createError = $state<string | null>(null);
  let confirmDelete = $state(false);
  let pinSetup = $state<"current" | "new" | null>(null);
  let currentPin = $state("");
  let pinClear = $state(false);

  const canChooseBackground = $derived(!isNew && hasEntitlement("PROFILE_BACKGROUNDS"));

  onMount(() => void refreshAvatars());

  $effect(() => {
    if (canChooseBackground) {
      void ensureBackgroundsLoaded().then(() => preloadLandscapeImages());
    }
  });

  const customBackgroundUrl = $derived(current?.profile_background_url?.trim() ?? "");

  $effect(() => {
    if (isNew && !avatarUrl.trim() && selectedAvatarId === null && avatars.length > 0) {
      selectedAvatarId = avatars[0].id;
    }
  });

  const customAvatarUrl = $derived(normalizedAvatarUrl(avatarUrl));
  const avatarUrlInvalid = $derived(avatarUrl.trim() !== "" && customAvatarUrl === null);
  const selectedAvatar = $derived(
    selectedAvatarId ? (avatars.find((avatar) => avatar.id === selectedAvatarId) ?? null) : null,
  );
  const visibleAvatar = $derived(customAvatarUrl === null ? selectedAvatar : null);
  const accent = $derived(parseHexColor(visibleAvatar?.bgColor ?? fallbackColorHex));
  const hasImage = $derived(visibleAvatar !== null || customAvatarUrl !== null);

  const identityLine = $derived(
    [
      isNew
        ? t("profile_new")
        : current
          ? t("profile_label_number", current.profile_index)
          : t("profile_unnamed"),
      usesPrimaryAddons ? t("profile_primary_addons_on") : t("profile_primary_addons_off"),
    ].join("  |  "),
  );
  const avatarLine = $derived(
    customAvatarUrl !== null
      ? t("profile_custom_avatar_selected")
      : selectedAvatar
        ? t("profile_avatar_selected", selectedAvatar.displayName)
        : avatars.length > 0
          ? t("profile_choose_avatar_below")
          : t("profile_avatar_options_pending"),
  );

  async function save() {
    if (!name.trim() || avatarUrlInvalid || saving) return;
    saving = true;
    createError = null;
    const draft = {
      profileIndex: current?.profile_index ?? null,
      name,
      avatarColorHex: visibleAvatar?.bgColor ?? fallbackColorHex,
      avatarId: customAvatarUrl === null ? selectedAvatarId : null,
      avatarUrl: customAvatarUrl,
      profileBackgroundId: isNew ? null : selectedBackgroundId,
      profileBackgroundUrl: isNew ? null : selectedBackgroundUrl,
      usesPrimaryAddons,
    };
    let saved = true;
    try {
      if (isNew) {
        const result = await createProfile(draft);
        if (result !== "Created") {
          saved = false;
          createError =
            result === "LimitReached"
              ? "profile_create_limit_reached"
              : result === "SignInRequired"
                ? "profile_create_sign_in_required"
                : "profile_create_failed";
        }
      } else {
        await saveProfile(draft);
      }
    } catch (error) {
      if (isNew) {
        saved = false;
        createError = "profile_create_failed";
      }
      console.warn("Profile save failed", error);
    } finally {
      saving = false;
    }
    if (saved) onSaved();
  }

  async function remove() {
    confirmDelete = false;
    if (current) {
      try {
        await deleteProfile(current.profile_index);
      } catch (error) {
        console.warn("Profile delete failed", error);
      }
    }
    onBack();
  }

  // `AppGate.kt:562-564`: `PlatformBackHandler(gateScreen == ProfileEdit)` returns to the picker;
  // its dialogs push their own handlers on top.
  useBackHandler(() => !confirmDelete && !pinSetup && !pinClear, () => onBack());
</script>

<div class="screen">
  <div class="list">
    <header>
      <button type="button" class="icon-button" aria-label={t("action_back")} onclick={onBack}>
        <Icon name="arrowBack" size={24} />
      </button>
      <h1>{isNew ? t("profile_edit_add_title") : t("profile_edit_edit_title")}</h1>
    </header>

    <section class="card identity">
      <div class="identity-row">
        <span class="preview" style:background={hasImage ? accent : withAlpha(accent, 0.18)}
          style:border={hasImage ? "2px solid transparent" : `2px solid ${withAlpha(accent, 0.35)}`}>
          {#if customAvatarUrl}
            <img src={imageUrl(customAvatarUrl, "profileAvatar")} alt={name} />
          {:else if visibleAvatar?.imageUrl}
            <img src={imageUrl(visibleAvatar.imageUrl, "profileAvatar")} alt={visibleAvatar.displayName} />
          {:else if name.trim()}
            <span class="initial" style:color={accent}>{name.slice(0, 1).toUpperCase()}</span>
          {:else}
            <span style:color={accent}><Icon name="roundedPerson" size={40} /></span>
          {/if}
        </span>
        <div class="identity-text">
          <span class="identity-name">{name.trim() ? name : isNew ? t("profile_new") : t("profile_unnamed")}</span>
          <span class="muted">{identityLine}</span>
          <span class="muted">{avatarLine}</span>
        </div>
      </div>
      <input class="input-field" placeholder={t("profile_name_placeholder")} aria-label={t("profile_name_placeholder")} bind:value={name} />
      <SettingsSwitchRow
        title={t("profile_use_primary_addons")}
        description={t("profile_use_primary_addons_description")}
        checked={usesPrimaryAddons}
        padded={false}
        uncheckedTrack="#49454f"
        onchange={(checked) => (usesPrimaryAddons = checked)}
      />
    </section>

    <section class="card stack-10">
      <h2>{t("profile_custom_avatar_url")}</h2>
      <p class="muted">{t("profile_custom_avatar_url_description")}</p>
      <input class="input-field" placeholder={t("profile_custom_avatar_url_placeholder")} aria-label={t("profile_custom_avatar_url")}
        value={avatarUrl}
        oninput={(event) => {
          avatarUrl = event.currentTarget.value;
          if (avatarUrl.trim()) selectedAvatarId = null;
        }} />
      {#if avatarUrlInvalid}
        <p class="error">{t("profile_avatar_url_invalid")}</p>
      {/if}
    </section>

    {#if canChooseBackground}
      <section class="card stack-14">
        <h2>{t("profile_choose_background")}</h2>
        <p class="muted">{t("profile_background_member_note")}</p>
        <div class="background-grid">
          <button
            type="button"
            class="background-item"
            class:selected={selectedBackgroundId === null && selectedBackgroundUrl === null}
            aria-pressed={selectedBackgroundId === null && selectedBackgroundUrl === null}
            onclick={() => {
              selectedBackgroundId = null;
              selectedBackgroundUrl = null;
            }}
          >
            <span
              class="background-thumb"
              style:background={`linear-gradient(180deg, color-mix(in srgb, var(--nuvio-surface) 70%, ${accent}), color-mix(in srgb, var(--nuvio-bg) 86%, ${accent}), var(--nuvio-bg))`}
            >
              {#if selectedBackgroundId === null && selectedBackgroundUrl === null}
                <span class="background-check"><Icon name="check" size={24} /></span>
              {/if}
            </span>
            <span class="background-label">{t("profile_background_normal")}</span>
          </button>
          {#if customBackgroundUrl}
            <button
              type="button"
              class="background-item"
              class:selected={selectedBackgroundId === null && selectedBackgroundUrl === customBackgroundUrl}
              aria-pressed={selectedBackgroundId === null && selectedBackgroundUrl === customBackgroundUrl}
              onclick={() => {
                selectedBackgroundId = null;
                selectedBackgroundUrl = customBackgroundUrl;
              }}
            >
              <span class="background-thumb">
                <img src={customBackgroundUrl} alt="" />
                {#if selectedBackgroundId === null && selectedBackgroundUrl === customBackgroundUrl}
                  <span class="background-check"><Icon name="check" size={24} /></span>
                {/if}
              </span>
              <span class="background-label">{t("profile_background_custom")}</span>
            </button>
          {/if}
          {#each backgroundStore.catalog as background (background.id)}
            {@const image = imageForBackground(background.id, false)}
            <button
              type="button"
              class="background-item"
              class:selected={selectedBackgroundUrl === null && selectedBackgroundId === background.id}
              aria-pressed={selectedBackgroundUrl === null && selectedBackgroundId === background.id}
              onclick={() => {
                selectedBackgroundId = background.id;
                selectedBackgroundUrl = null;
              }}
            >
              <span class="background-thumb">
                {#if image}
                  <img src={image} alt={background.displayName} />
                {/if}
                {#if selectedBackgroundUrl === null && selectedBackgroundId === background.id}
                  <span class="background-check"><Icon name="check" size={24} /></span>
                {/if}
              </span>
              <span class="background-label">{background.displayName}</span>
            </button>
          {/each}
        </div>
      </section>
    {/if}

    <section class="card stack-14">
      <h2>{t("profile_choose_avatar")}</h2>
      <p class="muted">
        {selectedAvatar?.displayName ?? (avatars.length === 0 ? t("profile_loading_avatars") : t("profile_select_avatar"))}
      </p>
      {#if avatars.length > 0}
        <!-- `AvatarPicker`: as many 58 dp columns as fit, 10 dp apart, square cells. -->
        <div class="avatar-grid">
          {#each avatars as avatar (avatar.id)}
            {@const selected = customAvatarUrl === null && avatar.id === selectedAvatarId}
            <button type="button" class="avatar-choice" class:selected aria-label={avatar.displayName}
              aria-pressed={selected}
              style:background={avatar.bgColor ? parseHexColor(avatar.bgColor) : "var(--nuvio-surface-card)"}
              onclick={() => {
                avatarUrl = "";
                selectedAvatarId = avatar.id;
              }}>
              {#if avatar.imageUrl}
                <img src={imageUrl(avatar.imageUrl, "profileAvatar")} alt={avatar.displayName} />
              {/if}
            </button>
          {/each}
        </div>
      {/if}
    </section>

    {#if !isNew}
      <section class="card stack-14">
        <h2>{t("profile_security")}</h2>
        <p class="muted">
          {current?.pin_enabled
            ? t("profile_security_pin_enabled")
            : t("profile_security_pin_disabled")}
        </p>
        {#if current?.pin_enabled}
          <button type="button" class="primary-button" onclick={() => (pinClear = true)}>{t("profile_remove_pin_lock")}</button>
        {:else}
          <button type="button" class="primary-button" onclick={() => {
            currentPin = "";
            pinSetup = current?.pin_enabled ? "current" : "new";
          }}>{t("profile_set_pin_lock")}</button>
        {/if}
      </section>
    {/if}

    {#if createError}<p class="error">{t(createError)}</p>{/if}
    <button type="button" class="primary-button save" disabled={!name.trim() || avatarUrlInvalid || saving}
      onclick={save}>
      {saving ? t("profile_saving") : isNew ? t("profile_create_profile") : t("collections_editor_save_changes")}
    </button>

    {#if !isNew && (current?.profile_index ?? 0) > 1}
      <button type="button" class="delete" onclick={() => (confirmDelete = true)}>{t("profile_delete_title")}</button>
    {/if}
  </div>
</div>

{#if confirmDelete}
  <NuvioStatusModal
    title={t("profile_delete_title")}
    message={t("profile_delete_confirm_message", current?.name ?? "")}
    destructive
    confirmText={t("action_delete")}
    dismissText={t("action_cancel")}
    onConfirm={remove}
    onDismiss={() => (confirmDelete = false)}
  />
{/if}

{#if pinSetup === "current" && current}
  {@const index = current.profile_index}
  <PinEntryDialog
    profileName={t("profile_enter_current_pin")}
    onVerify={(pin) => verifyPin(index, pin)}
    onVerified={(pin) => {
      currentPin = pin;
      pinSetup = "new";
    }}
    onDismiss={() => (pinSetup = null)}
  />
{:else if pinSetup === "new" && current}
  {@const index = current.profile_index}
  {#key pinSetup}
    <PinEntryDialog
      profileName={t("profile_enter_new_pin")}
      onVerify={(pin) => setPin(index, pin, currentPin || null)}
      onVerified={() => (pinSetup = null)}
      onDismiss={() => (pinSetup = null)}
    />
  {/key}
{/if}

{#if pinClear && current}
  {@const index = current.profile_index}
  <PinEntryDialog
    profileName={t("profile_remove_pin_for", current.name)}
    onVerify={(pin) => clearPin(index, pin)}
    onVerified={() => (pinClear = false)}
    onDismiss={() => (pinClear = false)}
  />
{/if}

<style>
  /* `NuvioScreen`: background, 16 dp sides, 10 dp top, 18 dp bottom, items 12 dp apart. */
  .screen {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    background: var(--nuvio-bg);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 10px 16px 18px;
  }

  /* `NuvioScreenHeader`: sticky, back `IconButton`, displayLarge title (38 / 42, Bold). */
  header {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 10px;
    margin: -10px -16px 0;
    padding: 10px 16px 4px;
    background: var(--nuvio-bg);
  }

  h1 {
    flex: 1;
    margin: 0;
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
    font-weight: 700;
    color: var(--nuvio-text);
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover {
    background: var(--nuvio-overlay-hover);
  }

  /* `NuvioSurfaceCard`: surface, 24 dp corners, 18 dp padding. */
  .card {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    padding: 18px;
    border-radius: 24px;
    background: var(--nuvio-surface);
  }

  .identity,
  .identity-row {
    gap: 16px;
  }

  .stack-10 {
    gap: 10px;
  }

  .stack-14 {
    gap: 14px;
  }

  .identity-row {
    display: flex;
    align-items: center;
  }

  .preview {
    display: grid;
    flex: 0 0 auto;
    place-items: center;
    width: 88px;
    height: 88px;
    box-sizing: border-box;
    overflow: hidden;
    border-radius: 50%;
  }

  .preview img {
    width: 88px;
    height: 88px;
    object-fit: cover;
  }

  /* displayLarge. */
  .initial {
    font-size: calc(38px * var(--nuvio-font-scale));
    line-height: calc(42px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .identity-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  /* titleLarge SemiBold. */
  .identity-name,
  h2 {
    margin: 0;
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    color: var(--nuvio-text);
  }

  /* bodyMedium, onSurfaceVariant; keeps the double spaces around " | ". */
  .muted {
    white-space: pre-wrap;
    margin: 0;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    color: var(--nuvio-text-muted);
  }

  /* bodySmall, error. */
  .error {
    margin: 0;
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    color: var(--nuvio-danger);
  }

  /* `NuvioInputField`: surfaceCard, 12 dp corners, borderDefault, focusRing when focused. */
  .input-field {
    width: 100%;
    height: 56px;
    box-sizing: border-box;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    box-shadow: inset 0 0 0 1px var(--nuvio-border);
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .input-field::placeholder {
    color: var(--nuvio-text-muted);
  }

  .input-field:focus {
    box-shadow: inset 0 0 0 2px var(--nuvio-focus-ring);
  }

  .avatar-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(58px, 1fr));
    gap: 10px;
  }

  /* `AvatarChoiceItem`: circle, bgColor or surfaceVariant, 3 dp primary border when selected. */
  .avatar-choice {
    aspect-ratio: 1;
    box-sizing: border-box;
    overflow: hidden;
    padding: 0;
    border: 1px solid #49454f;
    border-radius: 50%;
    cursor: pointer;
  }

  .avatar-choice.selected {
    border: 3px solid var(--nuvio-accent);
  }

  .avatar-choice img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .avatar-choice:focus-visible,
  .primary-button:focus-visible,
  .delete:focus-visible,
  .icon-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }

  /* `NuvioPrimaryButton`. */
  .primary-button {
    width: 100%;
    height: 52px;
    padding: 0 24px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .primary-button:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    cursor: default;
  }

  .save {
    margin-top: 8px;
  }

  /* Delete: 52 dp, 16 dp corners, error at 12 % with error content, titleMedium. */
  .delete {
    width: 100%;
    height: 52px;
    margin-top: 8px;
    border: 0;
    border-radius: 16px;
    background: color-mix(in srgb, var(--nuvio-danger) 12%, transparent);
    color: var(--nuvio-danger);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .background-grid {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
  }

  /* `ProfileBackgroundItem`: 144 dp, 6 dp, a label in the default text style (bodyLarge) in
     onSurfaceVariant Medium, or onSurface SemiBold when selected. */
  .background-item {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 144px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .background-item.selected {
    color: var(--nuvio-text);
    font-weight: 600;
  }

  .background-thumb {
    position: relative;
    display: block;
    width: 144px;
    height: 81px;
    overflow: hidden;
    border: 1px solid var(--nuvio-border);
    border-radius: 12px;
    background: var(--nuvio-surface-card);
  }

  .background-item.selected .background-thumb {
    border: 3px solid var(--nuvio-accent);
  }

  .background-thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* 24 dp accent circle at the bottom end of the thumbnail, with a 24 dp check. */
  .background-check {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .background-label {
    display: block;
    max-width: 144px;
    overflow: hidden;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

</style>
