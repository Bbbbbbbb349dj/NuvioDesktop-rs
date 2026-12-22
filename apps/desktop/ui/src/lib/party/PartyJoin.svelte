<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import DialogButton from "../dialog/DialogButton.svelte";
  import { t } from "../i18n.svelte";
  import PartyAvatar from "./PartyAvatar.svelte";
  import PartyMediaHeader from "./PartyMediaHeader.svelte";
  import {
    isPartyCode,
    joinParty,
    normalizePartyCode,
    partyErrorMessage,
    partyStore,
    previewParty,
    type PartyPartyView,
    type PartyPreviewView,
  } from "../party.svelte";

  let {
    initialCode,
    onJoined,
  }: {
    initialCode: string;
    onJoined: (party: PartyPartyView) => void;
  } = $props();

  const view = $derived(partyStore.state);
  let code = $state("");
  let error = $state<string | null>(null);
  let preview = $state<PartyPreviewView | null>(null);
  let previewing = $state(false);
  let submitting = $state(false);
  const blockedError = $derived(
    view ? (!view.available ? "unavailable" : !view.canUse ? "sign_in_required" : null) : null,
  );
  const shownError = $derived(blockedError ?? error);
  let previewSequence = 0;
  let destroyed = false;
  let typeTimer: ReturnType<typeof setTimeout> | undefined;

  function previewFailure(value: string | null | undefined): string | null {
    if (!value) return null;
    switch (value) {
      case "party_not_found":
        return "party_not_found";
      case "party_full":
        return "party_full";
      case "removed":
      case "not_member":
        return "removed";
      case "party_ended":
        return "party_ended";
      case "rate_limited":
        return "rate_limited";
      case "unavailable":
        return "unavailable";
      default:
        return "network";
    }
  }

  async function lookUp(target: string) {
    const sequence = ++previewSequence;
    previewing = true;
    try {
      const result = await previewParty(target);
      if (destroyed || sequence !== previewSequence) return;
      previewing = false;
      const failure = previewFailure(result.error);
      if (failure == null && result.media) {
        preview = result;
        if (result.members >= result.maxMembers) error = "party_full";
      } else if (failure != null && failure !== "network") {
        error = failure;
      }
    } catch {
      if (!destroyed && sequence === previewSequence) previewing = false;
    }
  }

  function onCodeInput(raw: string) {
    if (view?.busy || submitting) return;
    const next = normalizePartyCode(raw);
    code = next;
    error = null;
    preview = null;
    previewSequence += 1;
    previewing = false;
    if (isPartyCode(next)) void lookUp(next);
  }

  async function submit() {
    if (!isPartyCode(code) || view?.busy || submitting || blockedError) return;
    error = null;
    submitting = true;
    try {
      const result = await joinParty(code);
      const party = partyStore.state?.party ?? null;
      if (result == null && party) {
        onJoined(party);
      } else {
        error = result ?? "network";
      }
    } catch {
      error = "network";
    } finally {
      submitting = false;
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Enter") {
      event.preventDefault();
      void submit();
    }
  }

  onMount(() => {
    const target = normalizePartyCode(initialCode ?? "");
    if (!isPartyCode(target)) return;
    let index = 0;
    const typeNext = () => {
      if (destroyed) return;
      index += 1;
      code = target.slice(0, index);
      if (index < target.length) {
        typeTimer = setTimeout(typeNext, 60);
      } else {
        void lookUp(target);
      }
    };
    typeTimer = setTimeout(typeNext, 60);
  });

  onDestroy(() => {
    destroyed = true;
    clearTimeout(typeTimer);
    previewSequence += 1;
  });

  const buttonDisabled = $derived(
    !isPartyCode(code) ||
      Boolean(blockedError) ||
      error === "party_not_found" ||
      error === "removed" ||
      error === "rate_limited" ||
      error === "party_full",
  );
</script>

<div class="join">
  {#if preview?.media}
    <div class="preview">
      <PartyMediaHeader media={preview.media} centered />
      <div class="preview-meta">
        {#if preview.host}
          <PartyAvatar
            name={preview.host.displayName}
            image={preview.host.avatarUrl}
            color={preview.host.avatarColor}
            size={28}
          />
          <span class="hosted-by">{t("party_hosted_by", preview.host.displayName)}</span>
        {/if}
        <span class="seats">{t("party_seats", preview.members, preview.maxMembers)}</span>
      </div>
    </div>
  {:else}
    <div class="hero">
      <div class="seats-hero" aria-hidden="true">
        <span class="seat open"><span></span></span>
        <span class="seat open"><span></span></span>
        <span class="seat profile">
          <PartyAvatar
            name={view?.profile?.displayName ?? ""}
            image={view?.profile?.avatarUrl ?? null}
            color={view?.profile?.avatarColor ?? null}
            size={72}
          />
        </span>
      </div>
      <h2>{t("party_join_title")}</h2>
      <p>{t("party_join_description")}</p>
    </div>
  {/if}

  <div class="code-field">
    <input
      type="text"
      value={code}
      inputmode="text"
      autocomplete="off"
      autocapitalize="characters"
      spellcheck="false"
      maxlength="6"
      aria-label={t("party_code_label")}
      disabled={Boolean(blockedError) || Boolean(view?.busy)}
      oninput={(event) => onCodeInput(event.currentTarget.value)}
      onkeydown={onKeyDown}
    />
    <div class="code-slots" aria-hidden="true">
      {#each Array(6) as _, index (index)}
        <span class="slot" class:filled={index < code.length}>{code.charAt(index)}</span>
      {/each}
    </div>
  </div>

  {#if shownError}
    <p class="error" role="alert">{partyErrorMessage(shownError)}</p>
  {/if}

  <DialogButton
    text={t("party_join_action")}
    style="primary"
    enabled={!buttonDisabled}
    loading={Boolean(view?.busy) || previewing || submitting}
    onclick={() => void submit()}
  />

  <p class="experimental">{t("party_experimental")}</p>
  {#if !preview}
    <p class="hint">{t("party_host_hint")}</p>
  {/if}
</div>

<style>
  .join {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    width: 100%;
    padding: 8px 0 24px;
  }

  .hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    width: 100%;
    text-align: center;
  }

  .seats-hero {
    display: flex;
    align-items: center;
    height: 72px;
    padding: 12px 0;
  }

  .seat {
    position: relative;
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    flex: none;
    border-radius: 50%;
    background: var(--nuvio-bg);
  }

  .seat + .seat {
    margin-left: -20px;
  }

  .seat.open {
    border: 1.5px dashed var(--nuvio-text-muted);
  }

  .seat.open + .seat.open {
    margin-left: -22px;
  }

  .seat.profile {
    z-index: 1;
    overflow: hidden;
    border: 3px solid var(--nuvio-bg);
    box-sizing: border-box;
  }

  .hero h2 {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(34px * var(--nuvio-font-scale));
  }

  .hero p {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    width: 100%;
    padding: 8px 0;
  }

  .preview-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
  }

  .hosted-by {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
  }

  .seats {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
  }

  .code-field {
    position: relative;
    width: 100%;
    padding-top: 8px;
  }

  .code-field input {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    border: 0;
    opacity: 0;
    cursor: text;
  }

  .code-slots {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
  }

  .slot {
    display: grid;
    place-items: center;
    height: 64px;
    border: 1.5px solid var(--nuvio-border);
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font-size: calc(26px * var(--nuvio-font-scale));
    font-weight: 700;
  }

  .slot.filled {
    border-color: var(--nuvio-accent);
  }

  .code-field:focus-within .slot {
    border-color: var(--nuvio-focus-ring);
  }

  .error {
    margin: 0;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    text-align: center;
  }

  .experimental {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    text-align: center;
  }

  .hint {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    text-align: center;
  }
</style>
