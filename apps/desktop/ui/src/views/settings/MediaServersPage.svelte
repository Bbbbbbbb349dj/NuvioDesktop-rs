<script lang="ts">
  import { t } from "../../lib/i18n.svelte";

  import { onMount } from "svelte";
  import { onCloudChange } from "../../lib/cloud.svelte";
  import SettingsRow from "../../lib/settings/SettingsRow.svelte";
  import ServerSignInSheet from "../../lib/servers/ServerSignInSheet.svelte";
  import {
    addDescription,
    identity,
    loadServers,
    providerLogo,
    replaceConnection,
    serverUi,
    status,
  } from "../../lib/servers/serverUi.svelte";
  import type { ServerConnectionView, ServerProviderInfo } from "../../lib/api";

  // `mediaServersSettingsContent` (`MediaServersSettingsPage.kt`).
  let { onServerClick }: { onServerClick: () => void } = $props();

  let signIn = $state<ServerProviderInfo | null>(null);

  onMount(() => void loadServers());
  // The list follows `ServerRepository.uiState`: a pull that changed the servers reloads it.
  onCloudChange(["servers"], () => void loadServers());

  function open(connection: ServerConnectionView) {
    serverUi.connectionId = connection.id;
    onServerClick();
  }

  /** `statusText`: identity and status joined with " · ". */
  function statusText(connection: ServerConnectionView): string {
    return [
      identity(connection),
      status(connection, serverUi.failures[connection.id])?.text,
    ]
      .filter(Boolean)
      .join(" \u00b7 ");
  }
</script>

<section class="settings-section">
  <h3 class="section-label">{t("servers_section_connected")}</h3>
  <div class="group">
    {#if serverUi.connections.length === 0}
      <p class="empty">{t("servers_empty")}</p>
    {/if}
    {#each serverUi.connections as connection, index (connection.id)}
      {#if index > 0}<div class="divider"></div>{/if}
      <SettingsRow
        title={connection.name}
        description={statusText(connection)}
        icon="dns"
        onclick={() => open(connection)}
      />
    {/each}
  </div>
</section>

<section class="settings-section">
  <h3 class="section-label">{t("servers_section_add")}</h3>
  <div class="group">
    {#each serverUi.providers as provider, index (provider.id)}
      {#if index > 0}<div class="divider"></div>{/if}
      <SettingsRow
        title={provider.displayName}
        description={addDescription(provider)}
        icon="add"
        iconSrc={providerLogo(provider.id)}
        onclick={() => (signIn = provider)}
      />
    {/each}
  </div>
</section>

{#if signIn}
  <ServerSignInSheet
    provider={signIn}
    onConnected={(connection) => {
      signIn = null;
      replaceConnection(connection, true);
      open(connection);
    }}
    onDismiss={() => (signIn = null)}
  />
{/if}

<style>
  /* bodyMedium textMuted, 16 × 14 dp padding. */
  .empty {
    margin: 0;
    padding: 14px 16px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }
</style>
