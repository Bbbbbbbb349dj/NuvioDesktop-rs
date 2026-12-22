<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { APP_FEATURE_POLICY } from "../lib/appFeaturePolicy";

  import { Channel, invoke } from "@tauri-apps/api/core";
  import { onDestroy } from "svelte";
  import ServerOptions from "./ServerOptions.svelte";
  import BrandWordmark from "../lib/BrandWordmark.svelte";
  import { openExternalUrl } from "../lib/api";
  import { session, type SessionStatus } from "../lib/session.svelte";
  import Icon from "../lib/Icon.svelte";
  import NuvioLoadingIndicator from "../lib/NuvioLoadingIndicator.svelte";
  import { fade } from "svelte/transition";

  let { notice, serverError = "" }: { notice: boolean; serverError?: string } = $props();
  let width = $state(window.innerWidth);
  const large = $derived(width >= 900);
  const scale = $derived(Math.min(1.32, Math.max(1, width / 1194)));
  const pane = $derived(Math.min(720 * scale, Math.max(460 * scale, width * 0.3)));
  let email = $state("");
  let password = $state("");
  let visible = $state(false);
  let signup = $state(false);
  let busy = $state(false);
  let error = $state("");
  let cleared = $state(false);
  let menu = $state(false);
  let attempt = $state("");
  let code = $state("");
  let verification = $state("");
  let linkError = $state("");
  let completing = $state(false);
  const locked = $derived(busy || completing);

  function cancelLink() {
    if (attempt) void invoke("auth_cancel_link", { id: attempt }).catch(() => {});
    attempt = code = verification = linkError = "";
    completing = false;
  }

  onDestroy(cancelLink);

  async function startLink() {
    if (attempt || locked) return;
    const id = crypto.randomUUID();
    attempt = id;
    linkError = error = "";
    const updates = new Channel<{ phase: "waiting"; code: string; url: string } | { phase: "completing" }>();
    updates.onmessage = (update) => {
      if (attempt !== id) return;
      if (update.phase === "waiting") {
        code = update.code;
        verification = update.url;
      } else completing = true;
    };
    try {
      const status = await invoke<SessionStatus>("auth_link", { id, updates });
      if (attempt === id) session.status = status;
    } catch (reason) {
      if (attempt !== id) return;
      cancelLink();
      linkError = reason === "Session expired" ? t("compose_auth_link_code_expired") : t("compose_auth_link_failed");
    }
  }

  async function openLink() {
    const id = attempt;
    linkError = "";
    try { await openExternalUrl(verification); }
    catch { if (attempt === id) linkError = t("compose_auth_link_open_failed"); }
  }

  async function submit(guest: boolean) {
    if (locked || menu || (!guest && (!email.trim() || password.length < 6))) return;
    cancelLink();
    busy = true;
    cleared = true;
    error = "";
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    try {
      const result = await invoke<SessionStatus>(guest ? "auth_guest" : "auth_submit",
        guest ? {} : { email, password, signup });
      password = "";
      session.status = result;
      if (signup && !result.user) signup = false;
    } catch (failure) {
      // `safeAuthErrorDescription() ?: auth_sign_in_failed`: `auth_submit` fails with the
      // server's description, or with nothing for the generic message.
      const description = !guest && typeof failure === "string" ? failure.trim() : "";
      error = description || (signup ? t("auth_sign_up_failed") : t("auth_sign_in_failed"));
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window bind:innerWidth={width} onpagehide={cancelLink} />
{#if APP_FEATURE_POLICY.customServerConnectionsEnabled}
  <ServerOptions bind:menu disabled={locked} onOpen={cancelLink} onSwitch={() => {
    email = password = error = "";
    signup = visible = false;
  }} />
{/if}
<main inert={menu} style:--scale={scale} style:--pane={`${pane}px`}>
  {#if large}
    <section>
      <BrandWordmark height="calc(60 * var(--unit))" alt={t("app_brand_name")} />
      <h1>{t("compose_auth_tagline")}</h1>
      <p>{t("compose_auth_sign_up_subtitle")}</p>
    </section>
  {/if}
  <div class="pane">
    <form onsubmit={(event) => { event.preventDefault(); void submit(false); }}>
      {#if !large}
        <div class="brand"><BrandWordmark height={38} alt={t("app_brand_name")} />{t("compose_auth_tagline")}</div>
      {/if}
      <h2 class="swap">
        {#key signup}
          <span class="swap-item" in:fade out:fade>{signup ? t("compose_auth_create_account") : t("compose_auth_welcome_back")}</span>
        {/key}
      </h2>
      {#if session.status?.custom}<div class="backend">{session.status.custom}</div>{/if}
      <p class="swap">
        {#key signup}
          <span class="swap-item" in:fade out:fade>{signup ? t("compose_auth_sign_up_subtitle") : t("compose_auth_sign_in_subtitle")}</span>
        {/key}
      </p>
      <div class="field">
        <Icon name="email" size={large ? 20 * scale : 19} />
        <input aria-label={t("compose_auth_email")} placeholder={t("compose_auth_email")} autocomplete="username" inputmode="email" bind:value={email} />
      </div>
      <div class="field">
        <Icon name="lock" size={large ? 20 * scale : 19} />
        <input aria-label={t("compose_auth_password")} placeholder={t("compose_auth_password")} type={visible ? "text" : "password"}
          autocomplete={signup ? "new-password" : "current-password"} bind:value={password} />
        <button type="button" class="eye" aria-label={visible ? "Hide password" : "Show password"} onclick={() => (visible = !visible)}>
          <Icon name={visible ? "visibilityOff" : "visibility"} size={large ? 21 * scale : 20} />
        </button>
      </div>
      {#if error || serverError || (notice && !cleared)}
        <div role="alert">{error || serverError || t("auth_notice_signed_out")}</div>
      {/if}
      {#if signup}
        <div class="terms">{t("compose_auth_terms_prefix")} <button type="button" onclick={() => openExternalUrl("https://nuvio.tv/terms")}>{t("compose_auth_terms_link")}</button></div>
      {/if}
      <button class="primary" disabled={locked} type="submit">
        {#if busy}<NuvioLoadingIndicator size={20 * scale} colorVar="--auth-ink" />{:else}{signup ? t("compose_auth_create_account") : t("compose_auth_sign_in")}{/if}
      </button>
      <div class="toggle">
        <span class="swap swap-inline">
          {#key signup}
            <span class="swap-item" in:fade out:fade>{signup ? t("compose_auth_already_have_account") : t("compose_auth_dont_have_account")}</span>
          {/key}
        </span>
        <button type="button" disabled={locked} onclick={() => { cancelLink(); signup = !signup; error = ""; cleared = true; }}>
          <span class="swap swap-inline">
            {#key signup}
              <span class="swap-item" in:fade out:fade>{signup ? t("compose_auth_sign_in") : t("compose_auth_sign_up")}</span>
            {/key}
          </span>
        </button>
      </div>
      <div class="divider">{t("compose_auth_or_separator")}</div>
      {#if !signup && session.status?.link}
        {#if code}
          <div class="link" aria-live="polite">
            <strong>{code}</strong>
            <!-- `AuthPrimaryButton(compose_auth_link_open, isLoading = isCompleting)`: the same label on
                 every server, the spinner while the session completes. -->
            <button type="button" class="primary" disabled={locked} onclick={openLink}>
              {#if completing}<NuvioLoadingIndicator size={20 * scale} colorVar="--auth-ink" />{:else}{t("compose_auth_link_open")}{/if}
            </button>
            {completing ? t("compose_auth_link_signing_in") : t("compose_auth_link_waiting")}
            {#if !completing}<button type="button" onclick={cancelLink}>{t("compose_auth_link_cancel")}</button>{/if}
          </div>
        {:else}
          <button type="button" class="guest" disabled={locked || !!attempt} onclick={startLink}>
            {attempt ? t("compose_auth_link_creating_code") : linkError ? t("compose_auth_link_try_again") : t("compose_auth_link_sign_in")}
          </button>
        {/if}
        {#if linkError}<div role="alert">{linkError}</div>{/if}
      {/if}
      <button type="button" class="guest" disabled={locked} onclick={() => submit(true)}>{t("compose_auth_continue_without_account")}</button>
      <div class="local">{t("compose_auth_store_locally")}</div>
    </form>
  </div>
</main>

<style>
  main {
    --unit: calc(1px * var(--scale));
    --auth-ink: #111;
    display: flex;
    height: 100vh;
    overflow: auto;
    background: linear-gradient(122deg, #21113b 14%, #1a0e2f 26%, #130a23 36%, #0a060f 48%, #050408 60%, black 70%);
    color: #f5f7f8;
  }
  section, .pane, form, .brand { display: flex; flex-direction: column; }
  section { flex: 1; align-items: flex-start; justify-content: center; padding-inline: clamp(calc(56 * var(--unit)), 5.5vw, calc(128 * var(--unit))); }
  h1, h2, p { margin: 0; }
  h1, h2 { font-weight: 600; }
  /* `AnimatedContent(targetState = isSignUp, transitionSpec = fadeIn() togetherWith fadeOut())`. */
  .swap { display: grid; }
  .swap-item { grid-area: 1 / 1; min-width: 0; }
  .swap-inline { display: inline-grid; vertical-align: top; }
  h1 { margin-top: calc(32 * var(--unit)); max-width: calc(440 * var(--unit)); font-size: calc(40 * var(--unit) * var(--nuvio-font-scale)); line-height: 1.125; }
  section p { color: #969ca3; margin-top: calc(18 * var(--unit)); max-width: calc(400 * var(--unit)); font-size: calc(17 * var(--unit) * var(--nuvio-font-scale)); line-height: calc(26 * var(--unit) * var(--nuvio-font-scale)); }
  .pane { width: var(--pane); background: #ffffff06; box-shadow: inset 1px 0 rgb(255 255 255 / 7%); padding-inline: clamp(48px, calc(.14 * var(--pane)), 96px); }
  form { margin-block: auto; padding-block: 24px; flex-shrink: 0; }
  .link { display: grid; gap: calc(10 * var(--unit)); text-align: center; margin-top: calc(26 * var(--unit)); font-size: calc(13 * var(--unit) * var(--nuvio-font-scale)); color: #969ca3; }
  .link strong { padding: 18px; border-radius: 16px; border: 1px solid #ffffff14; background: #ffffff0a; color: #f5f7f8; font-size: calc(26 * var(--unit) * var(--nuvio-font-scale)); line-height: calc(30 * var(--unit) * var(--nuvio-font-scale)); letter-spacing: calc(2.5 * var(--unit) * var(--nuvio-font-scale)); }
  .link .primary { margin-top: calc(2 * var(--unit)); overflow-wrap: anywhere; }
  h2 { font-size: calc(30 * var(--unit) * var(--nuvio-font-scale)); line-height: 1.1; }
  .backend { margin-top: 8px; overflow-wrap: anywhere; font-size: calc(14px * var(--nuvio-font-scale)); }
  form p { color: #969ca3; margin: 8px 0 calc(32 * var(--unit)); font-size: calc(15 * var(--unit) * var(--nuvio-font-scale)); line-height: 1.4; }
  .field { display: flex; align-items: center; gap: 12px; height: calc(58 * var(--unit)); padding-inline: calc(18 * var(--unit)); border: 1px solid rgb(255 255 255 / 8%); border-radius: 14px; background: rgb(255 255 255 / 4%); color: #969ca3; }
  .field + .field, .local { margin-top: 14px; }
  input, button { font: inherit; background: none; padding: 0; border: 0; color: #f5f7f8; }
  input { flex: 1; min-width: 0; outline: none; font-size: calc(16 * var(--unit) * var(--nuvio-font-scale)); }
  input::placeholder, .local, .divider { color: #6e7178; }
  button { cursor: pointer; font-weight: 600; }
  .eye, .primary, .guest, .divider { display: flex; align-items: center; justify-content: center; }
  .eye { width: 30px; height: 30px; color: inherit; }
  .primary, .guest { height: calc(56 * var(--unit)); border-radius: 16px; }
  .primary { margin-top: calc(24 * var(--unit)); background: #f5f5f5; color: #111; font-size: calc(16 * var(--unit) * var(--nuvio-font-scale)); }
  .primary:disabled {
    background: rgb(245 245 245 / 45%);
    color: rgb(17 17 17 / 55%);
    opacity: 1;
  }
  .guest { margin-top: calc(26 * var(--unit)); background: rgb(255 255 255 / 5%); border: 1px solid rgb(255 255 255 / 9%); font-size: calc(15 * var(--unit) * var(--nuvio-font-scale)); font-weight: 500; }
  button:disabled { opacity: .45; cursor: default; }
  .toggle, .terms, .local, .divider, [role="alert"] { text-align: center; font-size: calc(13 * var(--unit) * var(--nuvio-font-scale)); line-height: calc(18 * var(--unit) * var(--nuvio-font-scale)); }
  .toggle, .terms { color: #969ca3; }
  .terms { margin-top: calc(14 * var(--unit)); }
  .toggle { margin-top: calc(18 * var(--unit)); font-size: calc(14 * var(--unit) * var(--nuvio-font-scale)); line-height: calc(20 * var(--unit) * var(--nuvio-font-scale)); }
  .divider { gap: 16px; margin-top: calc(30 * var(--unit)); }
  .divider::before, .divider::after { content: ""; flex: 1; height: 1px; background: rgb(255 255 255 / 10%); }
  [role="alert"] { color: var(--nuvio-danger); margin-top: 12px; }
  .brand { align-items: center; color: #969ca3; font-size: calc(14px * var(--nuvio-font-scale)); line-height: calc(20px * var(--nuvio-font-scale)); gap: 14px; margin-bottom: 64px; }
  @media (width < 900px) {
    main { background: linear-gradient(148deg, #21113b 12%, #1a0e2f 24%, #130a23 34%, #0a060f 44%, #050408 58%, black 64%); }
    .pane { width: 100%; padding: 48px 30px 40px; background: none; box-shadow: none; }
    form { width: 100%; max-width: 342px; margin: auto; }
    h2 { font-size: calc(28px * var(--nuvio-font-scale)); line-height: calc(31px * var(--nuvio-font-scale)); }
    form p { margin-bottom: 28px; }
    .field { height: 56px; padding-inline: 16px; background: rgb(255 255 255 / 3.5%); }
    .primary, .guest { height: 54px; }
    .primary { margin-top: 22px; }
    .guest { margin-top: 24px; }
    .divider { margin-top: 28px; }
  }
</style>
