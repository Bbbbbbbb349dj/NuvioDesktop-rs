<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { invoke } from "@tauri-apps/api/core";
  import { APP_FEATURE_POLICY } from "../../lib/appFeaturePolicy";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import { leaveSession, session } from "../../lib/session.svelte";

  const accountDeletionEnabled = APP_FEATURE_POLICY.accountDeletionEnabled;

  const user = $derived(session.status?.user);
  const canDeleteAccount = $derived(accountDeletionEnabled && !!user);
  // Port-only: a build without the account service runs in local mode, with no session to end
  // (`auth_sign_out` refuses it). Upstream always has the service and never shows Settings
  // without an auth state, so there the button always has an account behind it.
  const canSignOut = $derived(session.status?.configured !== false);
  let confirmSignOut = $state(false);
  let confirmDelete = $state(false);
  // Port-only: a sign-out or account deletion deletes the downloaded videos of this device, like
  // upstream's `DesktopStorage.wipe`, so the confirmation says so when there are any.
  let downloadsWarning = $state(false);

  async function checkDeviceDownloads() {
    try {
      downloadsWarning = await invoke<boolean>("downloads_device_has_downloads");
    } catch {
      downloadsWarning = false;
    }
  }

  async function openSignOutConfirm() {
    await checkDeviceDownloads();
    confirmSignOut = true;
  }

  async function openDeleteConfirm() {
    errorMessage = null;
    await checkDeviceDownloads();
    confirmDelete = true;
  }
  let busy = $state(false);
  let errorMessage = $state<string | null>(null);

  async function signOut() {
    if (busy) return;
    busy = true;
    try {
      await invoke("auth_sign_out");
    } catch {
      console.warn("Sign out did not complete cleanly");
    } finally {
      leaveSession();
    }
  }

  async function deleteAccount() {
    if (busy) return;
    busy = true;
    errorMessage = null;
    try {
      await invoke("auth_delete_account");
      leaveSession();
    } catch (failure) {
      const message = String(failure).trim();
      errorMessage = message || t("auth_account_deletion_failed");
      confirmDelete = false;
      busy = false;
    }
  }
</script>

<div class="account-page">
  <div class="surface-card">
    <h3>{t("compose_settings_page_account")}</h3>
    <div class="account-info">
      {#if user}
        <div class="info-row">
          <span class="info-label">{t("settings_account_status")}</span>
          <strong class="info-value status">
            {user.is_anonymous
              ? t("settings_account_status_anonymous")
              : t("settings_account_status_signed_in")}
          </strong>
        </div>
        {#if !user.is_anonymous && user.email}
          <div class="info-row">
            <span class="info-label">{t("settings_account_email")}</span>
            <strong class="info-value">{user.email}</strong>
          </div>
        {/if}
      {:else}
        <p class="signed-out">{t("settings_account_not_signed_in")}</p>
      {/if}
    </div>
  </div>

  {#if canSignOut}
    <button type="button" class="primary-button" onclick={() => void openSignOutConfirm()}>
      {t("settings_account_sign_out")}
    </button>
  {/if}

  {#if canDeleteAccount}
    <div class="surface-card">
      <h4>{t("settings_account_delete_account")}</h4>
      <p class="delete-copy">{t("settings_account_delete_account_description")}</p>
      {#if errorMessage}
        <p class="delete-error">{errorMessage}</p>
      {/if}
      <button
        type="button"
        class="danger-button"
        onclick={() => void openDeleteConfirm()}
      >
        {t("settings_account_delete_account")}
      </button>
    </div>
  {/if}

  {#if confirmSignOut}
    <NuvioStatusModal
      title={t("settings_account_sign_out_confirm_title")}
      message={t("settings_account_sign_out_confirm_message")}
      detail={downloadsWarning ? t("settings_account_downloads_deleted_warning") : undefined}
      confirmText={t("settings_account_sign_out")}
      dismissText={t("action_cancel")}
      onConfirm={() => {
        confirmSignOut = false;
        void signOut();
      }}
      onDismiss={() => (confirmSignOut = false)}
    />
  {/if}

  {#if confirmDelete}
    <NuvioStatusModal
      title={t("settings_account_delete_confirm_title")}
      message={t("settings_account_delete_confirm_message")}
      detail={downloadsWarning ? t("settings_account_downloads_deleted_warning") : undefined}
      confirmText={t("settings_account_delete_account")}
      dismissText={t("action_cancel")}
      isBusy={busy}
      destructive
      onConfirm={() => void deleteAccount()}
      onDismiss={() => {
        if (!busy) confirmDelete = false;
      }}
    />
  {/if}
</div>

<style>
  .account-page {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* `NuvioSurfaceCard`: surface, 24 dp card shape, 18 dp padding, flat. */
  .surface-card {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 18px;
    border-radius: 24px;
    background: var(--nuvio-surface);
  }

  /* `titleLarge` SemiBold: 18 / 24 (`Tokens.Type.titleSm`, `LineHeight.materialTitleLarge`). */
  h3 {
    margin: 0 0 14px;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* `titleMedium` SemiBold: 16 / 20. */
  h4 {
    margin: 0 0 8px;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .account-info {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  /* `AccountInfoRow`: `bodyLarge` 15 / 22. */
  .info-row {
    display: flex;
    align-items: center;
    gap: 16px;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .info-label {
    color: var(--nuvio-text-muted);
  }

  .info-value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--nuvio-text);
    font-weight: 500;
    text-align: end;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .info-value.status {
    color: var(--nuvio-accent);
  }

  .signed-out {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  /* `NuvioPrimaryButton`: 52 dp, `shapes.button` 16 dp, accent / onAccent, titleMedium
     (16 / 20 SemiBold); disabled at `opacity.disabled` 0.38. */
  .primary-button {
    width: 100%;
    height: 52px;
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

  .primary-button:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }

  .delete-copy {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .delete-error {
    margin: 8px 0 0;
    color: var(--nuvio-danger);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .danger-button {
    width: 100%;
    height: 52px;
    margin-top: 14px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-danger);
    color: #111111;
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .danger-button:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
