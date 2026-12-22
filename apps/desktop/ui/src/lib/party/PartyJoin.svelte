<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import DialogButton from "../dialog/DialogButton.svelte";
  import Icon from "../Icon.svelte";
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
  let codeFocused = $state(false);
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
  let focusTimer: ReturnType<typeof setTimeout> | undefined;
  let codeInput: HTMLInputElement | undefined = $state();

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

  // `JoinContent`'s `LaunchedEffect(Unit)`: nothing while blocked; a prefilled code is typed in
  // after 250 ms, one character per 60 ms; otherwise the code field asks for focus at 650 ms and
  // again 550 ms later.
  onMount(() => {
    if (blockedError) return;
    const target = normalizePartyCode(initialCode ?? "");
    if (!isPartyCode(target)) {
      const requestFocus = (next: (() => void) | null) => {
        focusTimer = setTimeout(() => {
          if (destroyed) return;
          codeInput?.focus();
          next?.();
        }, next ? 650 : 550);
      };
      requestFocus(() => requestFocus(null));
      return;
    }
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
    typeTimer = setTimeout(() => {
      typeTimer = setTimeout(typeNext, 60);
    }, 250);
  });

  onDestroy(() => {
    destroyed = true;
    clearTimeout(typeTimer);
    clearTimeout(focusTimer);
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
      <!-- `SeatsHero(size = 72.dp)`: the profile avatar on top at the start, two dashed open seats
           with `Icons.Rounded.Add` (42 %) offset by 0.72 of the size to the end. -->
      <div class="seats-hero" aria-hidden="true">
        <span class="seat open" style="left: 103.68px"><Icon name="roundedAdd" size={30} /></span>
        <span class="seat open" style="left: 51.84px"><Icon name="roundedAdd" size={30} /></span>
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
      bind:this={codeInput}
      type="text"
      value={code}
      onfocus={() => (codeFocused = true)}
      onblur={() => (codeFocused = false)}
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
        <span
          class="slot"
          class:filled={index < code.length}
          class:active={codeFocused && !blockedError && index === Math.min(code.length, 5)}
        >{#if index < code.length}{code.charAt(index)}{:else if codeFocused && !blockedError && index === Math.min(code.length, 5)}<span
              class="caret"
            ></span>{/if}</span>
      {/each}
    </div>
  </div>

  <!-- `AnimatedContent(shownError)` stays in the column when empty, so the 16 dp gap remains. -->
  <div class="error-slot">
    {#if shownError}
      <p class="error" role="alert">{partyErrorMessage(shownError)}</p>
    {/if}
  </div>

  <!-- `DialogButton(Primary)` with `fillMaxWidth().height(52.dp)`. -->
  <DialogButton
    wide
    text={t("party_join_action")}
    style="primary"
    enabled={!buttonDisabled}
    loading={Boolean(view?.busy) || previewing || submitting}
    onclick={() => void submit()}
  />

  <p class="experimental">{t("party_experimental")}</p>
  <!-- `AnimatedVisibility(preview == null)` keeps its place in the column when hidden. -->
  <div class="hint-slot">
    {#if !preview}
      <p class="hint">{t("party_host_hint")}</p>
    {/if}
  </div>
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
    position: relative;
    width: calc(72px + 2 * 51.84px);
    height: 72px;
    margin: 12px 0;
  }

  .seat {
    position: absolute;
    top: 0;
    left: 0;
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    flex: none;
    border-radius: 50%;
    background: var(--nuvio-bg);
  }

  .seat.open {
    background: transparent;
    color: var(--nuvio-text-secondary);
  }

  /* `OpenSeat`: a 1.5 dp dashed `textMuted` circle, 1 dp inside the edge. */
  .seat.open::before {
    content: "";
    position: absolute;
    inset: 1px;
    border: 1.5px dashed var(--nuvio-text-muted);
    border-radius: 50%;
  }

  .seat.profile {
    z-index: 1;
    overflow: hidden;
  }

  /* `.border(3.dp, ringColor, CircleShape)` draws the ring over the avatar, inside its bounds. */
  .seat.profile::after {
    content: "";
    position: absolute;
    inset: 0;
    border: 3px solid var(--nuvio-bg);
    border-radius: 50%;
    pointer-events: none;
  }

  /* `headlineMedium` (Material default 28/36) in SemiBold. */
  .hero h2 {
    margin: 0;
    color: var(--nuvio-text);
    font-family: system-ui, sans-serif;
    font-size: calc(28px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(36px * var(--nuvio-font-scale));
  }

  /* `bodyLarge` 15/22. */
  .hero p {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(15px * var(--nuvio-font-scale));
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

  /* `CodeSlots(slotHeight = 64.dp)`: six slots 12 dp apart, each a character over a line:
     2 dp `borderDefault`, `textSecondary` when filled, 3 dp `accent` on the active slot
     (180 ms); the character in `headlineLarge`. */
  .code-slots {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 12px;
  }

  .slot {
    position: relative;
    display: grid;
    place-items: center;
    box-sizing: border-box;
    height: 64px;
    padding-bottom: 2px;
    color: var(--nuvio-text);
    font-size: calc(28px * var(--nuvio-font-scale));
    line-height: calc(34px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* The line is its own rounded box under the character, inside the 64 dp slot. */
  .slot::after {
    content: "";
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 2px;
    border-radius: 999px;
    background: var(--nuvio-border);
    transition:
      background-color 180ms,
      height 180ms;
  }

  .slot.filled::after {
    background: var(--nuvio-text-secondary);
  }

  .slot.active {
    padding-bottom: 3px;
  }

  .slot.active::after {
    height: 3px;
    background: var(--nuvio-accent);
  }

  /* `Caret`: 2 x 26 dp accent bar fading 1 -> 0 over 520 ms, reversing. */
  .caret {
    width: 2px;
    height: 26px;
    background: var(--nuvio-accent);
    animation: caret-blink 520ms ease-in-out infinite alternate;
  }

  @keyframes caret-blink {
    from {
      opacity: 1;
    }
    to {
      opacity: 0;
    }
  }

  .error {
    margin: 0;
    color: var(--nuvio-danger);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-align: center;
  }

  .error-slot,
  .hint-slot {
    width: 100%;
  }

  /* `ExperimentalNote` and the host hint: `bodySmall` (Material default 12/16, 0.4 sp). */
  .experimental,
  .hint {
    margin: 0;
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    text-align: center;
  }
</style>
