<script lang="ts">
  import { t } from "../i18n.svelte";

  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import SettingsOutlinedTextField from "../settings/SettingsOutlinedTextField.svelte";
  import { serversSignIn, type ServerConnectionView, type ServerProviderInfo } from "../api";
  import PlexSignInSheet from "./PlexSignInSheet.svelte";
  import SiloSignInSheet from "./SiloSignInSheet.svelte";
  import { isCancelledFailure, signInMessage } from "./serverUi.svelte";

  // `ServerSignInSheet` (`ServerSignInSheet.kt`): Plex and Silo have their own sheets; every
  // other provider signs in with address, username and password.
  let {
    provider,
    initialAddress = "",
    initialUsername = "",
    onConnected,
    onDismiss,
  }: {
    provider: ServerProviderInfo;
    initialAddress?: string;
    initialUsername?: string;
    onConnected: (connection: ServerConnectionView) => void;
    onDismiss: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let address = $state(initialAddress);
  // svelte-ignore state_referenced_locally
  let username = $state(initialUsername);
  let password = $state("");
  let connecting = $state(false);
  let error = $state<string | null>(null);
  const canConnect = $derived(
    !connecting && address.trim().length > 0 && username.trim().length > 0,
  );

  $effect(() => {
    // Editing any field clears the error (`onValueChange`).
    void address;
    void username;
    void password;
    error = null;
  });

  async function connect() {
    if (!canConnect) return;
    connecting = true;
    error = null;
    try {
      const connection = await serversSignIn({
        providerId: provider.id,
        address,
        username: username.trim(),
        password,
      });
      password = "";
      onConnected(connection);
    } catch (failure) {
      if (!isCancelledFailure(failure)) error = signInMessage(failure, provider);
    } finally {
      connecting = false;
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Enter") void connect();
  }
</script>

{#if provider.id === "plex"}
  <PlexSignInSheet {onConnected} {onDismiss} />
{:else if provider.id === "silo"}
  <SiloSignInSheet {initialAddress} {onConnected} {onDismiss} />
{:else}
  <NuvioModalBottomSheet
    label={t("servers_sign_in_title", provider.displayName)}
    onDismissRequest={() => {
      if (!connecting) onDismiss();
    }}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="sheet" onkeydown={onKeyDown}>
      <h3 class="title">{t("servers_sign_in_title", provider.displayName)}</h3>
      <p class="subtitle">{t("servers_sign_in_subtitle", provider.displayName)}</p>
      <div class="fields">
        <SettingsOutlinedTextField bind:value={address} label={t("servers_address")} enabled={!connecting} />
        <SettingsOutlinedTextField bind:value={username} label={t("servers_username")} enabled={!connecting} />
        <SettingsOutlinedTextField
          bind:value={password}
          label={t("servers_password")}
          secret
          enabled={!connecting}
        />
      </div>
      {#if error}
        <p class="error">{error}</p>
      {/if}
      <button type="button" class="primary" disabled={!canConnect} onclick={() => void connect()}>
        {#if connecting}
          <span class="busy">
            <NuvioLoadingIndicator size={16} colorVar="--nuvio-on-accent" />
            {t("servers_connecting")}
          </span>
        {:else}
          {t("servers_connect")}
        {/if}
      </button>
    </div>
  </NuvioModalBottomSheet>
{/if}

<style>
  /* `sheetPadding` (20) on the sides and bottom. */
  .sheet {
    display: flex;
    flex-direction: column;
    padding: 0 20px 20px;
  }

  /* `SheetHeader`: titleLarge SemiBold, 4 dp, bodyMedium textSecondary. */
  .title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .subtitle {
    margin: 4px 0 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 20px;
  }

  .error {
    margin: 10px 0 0;
    color: var(--nuvio-danger);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  /* Button: 56 dp, `shapes.button`, accent / onAccent. */
  .primary {
    margin-top: 20px;
    height: 56px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }

  .primary:disabled {
    background: color-mix(in srgb, var(--nuvio-text) 12%, transparent);
    color: color-mix(in srgb, var(--nuvio-text) 38%, transparent);
    cursor: default;
  }

  .busy {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
</style>
