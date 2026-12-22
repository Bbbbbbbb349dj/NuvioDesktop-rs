<script lang="ts">
  import { localizeMessage, t } from "../lib/i18n.svelte";

  import { invoke } from "@tauri-apps/api/core";
  import Icon from "../lib/Icon.svelte";
  import DialogSurface from "../lib/dialog/DialogSurface.svelte";
  import NuvioModalBottomSheet from "../lib/NuvioModalBottomSheet.svelte";
  import { session, type SessionStatus } from "../lib/session.svelte";
  import { requestNetworkRefresh } from "../lib/networkStatus.svelte";

  let { menu = $bindable(), disabled, onOpen, onSwitch }: {
    menu: boolean; disabled: boolean; onOpen: () => void; onSwitch: () => void;
  } = $props();
  let step = $state<"options" | "connect" | "review" | "official">("options");
  let url = $state("");
  let backend = $state("");
  let review = $state("");
  let error = $state("");
  let switching = $state(false);
  let checking = $state(false);
  let generation = 0;

  function close() {
    if (switching) return;
    generation++;
    checking = menu = false;
    step = "options";
    url = backend = review = error = "";
  }

  async function check() {
    if (checking || !url.trim()) return;
    const request = ++generation;
    checking = true;
    error = "";
    try {
      const result = await invoke<[string, string]>("auth_discover", { url });
      if (request !== generation) return;
      [review, backend] = result;
      step = "review";
    } catch (reason) {
      if (request === generation) error = localizeMessage(String(reason));
    } finally {
      if (request === generation) checking = false;
    }
  }

  async function select() {
    if (switching) return;
    switching = true;
    try {
      session.status = await invoke<SessionStatus>("auth_switch", { review: step === "official" ? null : review });
      requestNetworkRefresh(true);
      onSwitch();
      switching = false;
      close();
    } catch (reason) {
      error = localizeMessage(String(reason));
      switching = false;
    }
  }

  // `ServerConfiguration.isSecure` / `isPublicServerHost`.
  const isSecure = $derived(backend.trim().toLowerCase().startsWith("https://"));
  function isPublicHost(value: string): boolean {
    let host: string;
    try {
      host = new URL(value).hostname.toLowerCase();
    } catch {
      return true;
    }
    if (host === "localhost" || host.endsWith(".local") || host === "::1" || host === "[::1]") return false;
    if (host.startsWith("127.") || host.startsWith("10.") || host.startsWith("192.168.")) return false;
    const parts = host.split(".");
    if (parts.length === 4) {
      const first = Number(parts[0]);
      const second = Number(parts[1]);
      if (first === 172 && second >= 16 && second <= 31) return false;
      if (first === 169 && second === 254) return false;
    }
    return true;
  }
  const warningText = $derived(
    !isSecure && isPublicHost(backend)
      ? t("server_warning_public_http")
      : !isSecure
        ? t("server_warning_http")
        : isPublicHost(backend)
          ? t("server_warning_public")
          : t("server_warning_private"),
  );
</script>

<button
  class="options"
  aria-label={t("server_menu_content_description")}
  title={t("server_menu_content_description")}
  disabled={disabled || menu}
  onclick={() => { onOpen(); menu = true; }}
>
  <Icon name="moreVert" size={24} />
</button>
{#if menu && step === "options"}
  <NuvioModalBottomSheet label={t("server_menu_content_description")} onDismissRequest={close}>
    <button disabled={!session.status?.custom} onclick={() => session.status?.custom && (step = "official")}>
      {t("server_menu_official")}
    </button>
    <button onclick={() => step = "connect"}>
      {session.status?.custom ? t("server_menu_change_custom") : t("server_menu_custom")}
    </button>
  </NuvioModalBottomSheet>
{:else if menu}
  <DialogSurface
    title={step === "connect" ? t("server_connect_title") : step === "review" ? t("server_review_title") : t("server_official_title")}
    onDismissRequest={close}
  >
    {#if step === "connect"}
      <p>{t("server_connect_subtitle")}</p>
      <form onsubmit={(event) => { event.preventDefault(); void check(); }}>
        <input bind:value={url} aria-label="Backend URL" placeholder={t("server_connect_url_placeholder")} disabled={checking} />
        <button class="action" disabled={!url.trim() || checking}>{checking ? t("server_connect_checking") : t("server_connect_action")}</button>
      </form>
    {:else if step === "review"}
      <p class="dialog-copy">
        {t("server_review_description")}
      </p>
      <div class="server-detail">
        <span class="detail-label">{t("server_review_verified_label")}</span>
        <strong>{backend}</strong>
      </div>
      <div class="server-detail">
        <span class="detail-label">{t("server_review_key_label")}</span>
        <strong>{t("server_review_key_discovered")}</strong>
      </div>
      <div class="warning-box">
        <p class="warning-title">{t("server_warning_title")}</p>
        <p class="warning-body">{warningText}</p>
        <p class="warning-credentials">
          {t("server_warning_credentials")}
        </p>
      </div>
      <button class="action" disabled={switching} onclick={select}>{switching ? t("server_switching") : t("server_review_trust")}</button>
    {:else}
      <p class="dialog-copy">
        {t("server_official_body")}
      </p>
      <button class="action" disabled={switching} onclick={select}>{switching ? t("server_switching") : t("server_official_action")}</button>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <button disabled={switching} onclick={close}>{t("action_cancel")}</button>
  </DialogSurface>
{/if}

<style>
  button, input { font: inherit; border: 0; background: none; color: var(--nuvio-text); width: 100%; padding: 12px; border-radius: 14px; }
  button { cursor: pointer; font-weight: 600; }
  :root:not([data-nav-active="true"]) button:hover, input { background: #ffffff0f; }
  button:disabled { opacity: .45; cursor: default; }
  .options { position: fixed; top: 4px; left: 8px; width: 48px; height: 48px; z-index: 1; }
  .action { background: #f5f5f5; color: #111; }
  :root:not([data-nav-active="true"]) .action:hover { background: white; }
  form { display: grid; gap: 12px; }
  p, strong { margin: 0; font-size: calc(14px * var(--nuvio-font-scale)); line-height: calc(20px * var(--nuvio-font-scale)); overflow-wrap: anywhere; }
  .dialog-copy { color: var(--nuvio-text-secondary); }
  .server-detail { display: flex; flex-direction: column; gap: 4px; }
  .detail-label { color: var(--nuvio-text-muted); font-size: calc(12px * var(--nuvio-font-scale)); line-height: calc(16px * var(--nuvio-font-scale)); }
  .server-detail strong { font-weight: 600; max-height: 18vh; overflow: auto; }
  .warning-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--nuvio-warning, #f0b429) 15%, transparent);
  }
  .warning-title { color: var(--nuvio-warning, #f0b429); font-size: calc(14px * var(--nuvio-font-scale)); font-weight: 600; }
  .warning-body { color: var(--nuvio-text-secondary); }
  .warning-credentials { color: var(--nuvio-text-secondary); font-size: calc(12px * var(--nuvio-font-scale)); line-height: calc(16px * var(--nuvio-font-scale)); }
  [role="alert"] { color: var(--nuvio-danger); }
</style>
