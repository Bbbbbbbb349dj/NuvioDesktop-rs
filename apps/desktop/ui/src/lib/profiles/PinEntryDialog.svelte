<script lang="ts">
  import { t } from "../i18n.svelte";

  import { onMount } from "svelte";
  import DialogSurface from "../dialog/DialogSurface.svelte";
  import Icon from "../Icon.svelte";
  import type { PinVerifyResult } from "../profiles.svelte";

  // `PinEntryDialog`: four dots, a 3×4 keypad and digit/backspace/escape keys. The fourth digit
  // verifies; a failure shows the message (or the lock countdown) and clears the dots.
  let {
    profileName,
    onVerify,
    onDismiss,
    onVerified,
    onForgotPin,
  }: {
    profileName: string;
    onVerify: (pin: string) => Promise<PinVerifyResult>;
    onDismiss: () => void;
    onVerified?: (pin: string) => void;
    onForgotPin?: () => void;
  } = $props();

  let pin = $state("");
  let error = $state<string | null>(null);
  let verifying = $state(false);
  let root = $state<HTMLDivElement | null>(null);
  let pulse = $state<number[]>([0, 0, 0, 0]);

  const KEYS = [
    ["1", "2", "3"],
    ["4", "5", "6"],
    ["7", "8", "9"],
    ["", "0", "⌫"],
  ];

  async function submitDigit(digit: string) {
    if (pin.length >= 4 || verifying) return;
    error = null;
    pin += digit;
    pulse[pin.length - 1] += 1;
    if (pin.length < 4) return;
    verifying = true;
    try {
      const result = await onVerify(pin);
      if (result.unlocked) {
        onVerified?.(pin);
      } else {
        error =
          result.message ??
          (result.retry_after_seconds > 0
            ? t("pin_locked_try_again", result.retry_after_seconds)
            : t("pin_incorrect"));
        pin = "";
      }
    } catch {
      error = t("pin_incorrect");
      pin = "";
    } finally {
      verifying = false;
    }
  }

  function deleteDigit() {
    if (!pin || verifying) return;
    pin = pin.slice(0, -1);
    error = null;
  }

  function onKeyDown(event: KeyboardEvent) {
    if (/^[0-9]$/.test(event.key)) {
      event.preventDefault();
      void submitDigit(event.key);
    } else if (event.key === "Backspace" || event.key === "Delete") {
      event.preventDefault();
      deleteDigit();
    }
  }

  onMount(() => root?.focus());
</script>

<DialogSurface label={t("pin_enter")} onDismissRequest={onDismiss}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="pin" bind:this={root} tabindex="0" role="group" aria-label={t("pin_enter")} onkeydown={onKeyDown}>
    <h3>{t("pin_enter")}</h3>
    <p class="name">{profileName}</p>
    <div class="dots">
      {#each [0, 1, 2, 3] as index (index)}
        {#key pulse[index]}
          <span class="dot" class:filled={index < pin.length} class:error={error !== null}
            class:pop={index < pin.length}></span>
        {/key}
      {/each}
    </div>
    {#if error}
      <p class="error">{error}</p>
    {/if}
    <div class="keypad">
      {#each KEYS as row, rowIndex (rowIndex)}
        <div class="row">
          {#each row as key, keyIndex (keyIndex)}
            {#if key === ""}
              <span class="spacer"></span>
            {:else if key === "⌫"}
              <button type="button" class="key" aria-label={t("pin_backspace")} tabindex="-1" onclick={deleteDigit}>
                <Icon name="backspace" size={24} />
              </button>
            {:else}
              <button type="button" class="key digit" tabindex="-1" onclick={() => submitDigit(key)}>{key}</button>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
    {#if onForgotPin}
      <button type="button" class="forgot" onclick={onForgotPin}>{t("pin_forgot")}</button>
    {/if}
  </div>
</DialogSurface>

<style>
  .pin {
    display: flex;
    flex-direction: column;
    align-items: center;
    outline: none;
  }

  /* headlineLarge (26 / 30, SemiBold) in Bold, onSurface. */
  h3 {
    margin: 0;
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    font-weight: 700;
    color: var(--nuvio-text);
  }

  /* 4 dp, then bodyLarge (15 / 22) in onSurfaceVariant. */
  .name {
    margin: 4px 0 0;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    color: var(--nuvio-text-muted);
    text-align: center;
  }

  .dots {
    display: flex;
    gap: 16px;
    margin-top: 28px;
  }

  /* `PinDot`: 16 dp, outline ring when empty, primary when filled, error on failure. */
  .dot {
    width: 16px;
    height: 16px;
    box-sizing: border-box;
    border-radius: 50%;
    border: 2px solid var(--nuvio-border);
  }

  .dot.filled {
    border: 0;
    background: var(--nuvio-accent);
  }

  .dot.error {
    border-color: var(--nuvio-danger);
  }

  .dot.filled.error {
    background: var(--nuvio-danger);
  }

  /* Snap to 1.5× and spring back (medium bouncy, high stiffness). */
  .dot.pop {
    animation: pop 260ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  @keyframes pop {
    from {
      transform: scale(1.5);
    }
    to {
      transform: scale(1);
    }
  }

  /* bodyMedium in error, 12 dp above. */
  .error {
    margin: 12px 0 0;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    color: var(--nuvio-danger);
    text-align: center;
    animation: reveal 220ms ease-out;
  }

  @keyframes reveal {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  .keypad {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 28px;
    width: 100%;
  }

  .row {
    display: flex;
    justify-content: center;
    gap: 12px;
  }

  .spacer,
  .key {
    width: 64px;
    height: 64px;
  }

  .key {
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    cursor: pointer;
    font: inherit;
  }

  :root:not([data-nav-active="true"]) .key:hover {
    background: color-mix(in srgb, var(--nuvio-surface-card), white 8%);
  }

  /* headlineLarge in Medium. */
  .digit {
    font-size: calc(26px * var(--nuvio-font-scale));
    line-height: calc(30px * var(--nuvio-font-scale));
    letter-spacing: calc(-0.8px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* 16 dp, bodyMedium Medium in primary, 12 × 6 dp padding, 8 dp corners. */
  .forgot {
    margin-top: 16px;
    padding: 6px 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 500;
    cursor: pointer;
  }
</style>
