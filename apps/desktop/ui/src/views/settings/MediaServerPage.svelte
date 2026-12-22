<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import NuvioLoadingIndicator from "../../lib/NuvioLoadingIndicator.svelte";
  import NuvioStatusModal from "../../lib/dialog/NuvioStatusModal.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import SettingsSwitchRow from "../../lib/settings/SettingsSwitchRow.svelte";
  import ServerSignInSheet from "../../lib/servers/ServerSignInSheet.svelte";
  import {
    asFailure,
    failureMessage,
    identity,
    isCancelledFailure,
    loadServers,
    replaceConnection,
    serverUi,
    status,
  } from "../../lib/servers/serverUi.svelte";
  import {
    serversRefreshLibraries,
    serversRemove,
    serversSetLibrarySelected,
    serversUpdate,
    type ServerProviderInfo,
    type ServerUpdatePatch,
  } from "../../lib/api";
  import { showToast } from "../../lib/toast/toast.svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";

  // `mediaServerSettingsContent` / `MediaServerSettingsBody` (`MediaServerSettingsPage.kt`).
  let { onBack }: { onBack: () => void } = $props();

  const connection = $derived(
    serverUi.connections.find((c) => c.id === serverUi.connectionId) ?? null,
  );
  const provider = $derived(
    serverUi.providers.find((p) => p.id === connection?.providerId) ?? null,
  );
  const connectionStatus = $derived(
    connection ? status(connection, serverUi.failures[connection.id]) : null,
  );

  let refreshing = $state(false);
  let signIn = $state<ServerProviderInfo | null>(null);
  let confirmRemove = $state(false);

  $effect(() => {
    // `LaunchedEffect(Unit) { onBack() }` when the connection is gone.
    if (serverUi.loaded && !connection) onBack();
  });

  // `ServerRepository.uiState`: a pull that changed the servers reloads the page (and closes it
  // when the server was removed on another device).
  onCloudChange(["servers"], () => void loadServers());

  async function update(patch: Omit<ServerUpdatePatch, "id">) {
    if (!connection) return;
    try {
      replaceConnection(await serversUpdate({ id: connection.id, ...patch }));
    } catch (failure) {
      console.warn("server update failed", failure);
    }
  }

  // `ServerRepository.setLibrarySelected`: only this library changes in the stored list.
  async function setLibrarySelected(libraryId: string, selected: boolean) {
    if (!connection) return;
    try {
      replaceConnection(await serversSetLibrarySelected(connection.id, libraryId, selected));
    } catch (failure) {
      console.warn("server library update failed", failure);
    }
  }

  async function refreshLibraries() {
    if (!connection) return;
    refreshing = true;
    try {
      replaceConnection(await serversRefreshLibraries(connection.id));
    } catch (failure) {
      if (!isCancelledFailure(failure)) showToast(failureMessage(asFailure(failure)));
    } finally {
      refreshing = false;
      await loadServers();
    }
  }

  async function remove() {
    if (!connection) return;
    confirmRemove = false;
    try {
      await serversRemove(connection.id);
    } catch (failure) {
      console.warn("remove server failed", failure);
    }
    await loadServers();
  }
</script>

{#if connection}
  <div class="body">
    <div class="group">
      <div class="header">
        <span class="name">{connection.name}</span>
        <span class="identity">{identity(connection)}</span>
        <span class="address">{connection.address}</span>
        {#if connectionStatus}
          <span class="status" style:color={`var(${connectionStatus.colorVar})`}>
            {connectionStatus.text}
          </span>
        {/if}
      </div>
    </div>

    <div class="group">
      <SettingsSwitchRow
        title={t("servers_enabled")}
        description={t("servers_enabled_description")}
        checked={connection.enabled}
        onchange={(enabled) => void update({ enabled })}
      />
      {#if provider?.capabilities.includes("EXTERNAL_ID_LOOKUP")}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("servers_catalog_metadata")}
          description={t("servers_catalog_metadata_description", connection.providerName)}
          checked={connection.useCatalogMetadata}
          enabled={connection.enabled}
          onchange={(useCatalogMetadata) => void update({ useCatalogMetadata })}
        />
      {/if}
      {#if provider?.capabilities.includes("USER_STATE_READ")}
        <div class="divider"></div>
        <SettingsSwitchRow
          title={t("servers_import_watch_state")}
          description={t("servers_import_watch_state_description", connection.providerName)}
          checked={connection.importWatchState}
          enabled={connection.enabled}
          onchange={(importWatchState) => void update({ importWatchState })}
        />
      {/if}
    </div>

    <section class="settings-section libraries">
      <h3 class="section-label">{t("servers_libraries")}</h3>
      <p class="libraries-copy">
        {connection.libraries.length === 0
          ? t("servers_no_libraries")
          : t("servers_libraries_description")}
      </p>
      {#if connection.libraries.length > 0}
        <div class="group">
          {#each connection.libraries as library, index (library.id)}
            {#if index > 0}<div class="divider"></div>{/if}
            <SettingsSwitchRow
              title={library.name}
              checked={library.selected}
              enabled={connection.enabled}
              onchange={(selected) => void setLibrarySelected(library.id, selected)}
            />
          {/each}
        </div>
      {/if}
    </section>

    <div class="group">
      <div class="trailing-host">
        <SettingsRow
          title={t("servers_refresh_libraries")}
          icon="sync"
          enabled={connection.enabled && !refreshing}
          onclick={() => void refreshLibraries()}
        />
        {#if refreshing}
          <span class="trailing"><NuvioLoadingIndicator size={16} /></span>
        {/if}
      </div>
      <div class="divider"></div>
      <SettingsRow
        title={t("servers_sign_in_again")}
        icon="lock"
        onclick={() => (signIn = provider)}
      />
    </div>

    <button type="button" class="remove" onclick={() => (confirmRemove = true)}>
      {t("servers_remove")}
    </button>
  </div>

  {#if confirmRemove}
    <NuvioStatusModal
      title={t("servers_remove_confirm_title")}
      message={t("servers_remove_confirm_message", connection.name)}
      confirmText={t("servers_remove")}
      dismissText={t("action_cancel")}
      onConfirm={() => void remove()}
      onDismiss={() => (confirmRemove = false)}
    />
  {/if}

  {#if signIn}
    <ServerSignInSheet
      provider={signIn}
      initialAddress={connection.address}
      initialUsername={connection.userName}
      onConnected={(connected) => {
        signIn = null;
        replaceConnection(connected, true);
        serverUi.connectionId = connected.id;
      }}
      onDismiss={() => (signIn = null)}
    />
  {/if}
{/if}

<style>
  /* `spacedBy(tokens.spacing.listGap)` = 12 dp. */
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .body > .settings-section {
    margin: 0;
  }

  /* Header: 20 × 16 dp (tablet), `spacedBy(4)`. */
  .header {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px 20px;
    min-width: 0;
  }

  .name {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .identity {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  .address {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodySmall textMuted, 10 dp below. */
  .libraries-copy {
    margin: 0 0 10px;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
  }

  .trailing-host {
    position: relative;
  }

  .trailing {
    position: absolute;
    right: 20px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
  }

  /* Danger `Button`: 52 dp, `shapes.button`, titleMedium in textInverse. */
  .remove {
    height: 52px;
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
</style>
