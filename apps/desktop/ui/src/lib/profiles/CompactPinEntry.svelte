<script lang="ts">
  import { t } from "../i18n.svelte";

  import { onMount } from "svelte";
  import Icon from "../Icon.svelte";
  import type { PinVerifyResult } from "../profiles.svelte";

  // `variant = "sidebar"`: `SidebarCompactPinEntry` (back button + "Enter PIN for …", 8 dp dots,
  // 30 dp keys, digit/backspace/escape keys). `variant = "inline"`: `InlinePinEntry` from the
  // floating switcher (14 dp dots, 48 dp keys, Cancel below). Both report only the lock countdown
  // or "Incorrect PIN", not the server message.
  let {
    variant,
    profileName,
    verifyPin,
    onVerified,
    onCancel,
  }: {
    variant: "sidebar" | "inline";
    profileName: string;
    verifyPin: (pin: string) => Promise<PinVerifyResult>;
    onVerified: () => void;
    onCancel: () => void;
  } = $props();

  let pin = $state("");
  let error = $state<string | null>(null);
  let verifying = $state(false);
  let root = $state<HTMLDivElement | null>(null);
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
    if (pin.length < 4) return;
    verifying = true;
    try {
      const result = await verifyPin(pin);
      if (result.unlocked) {
        onVerified();
      } else {
        error =
          result.retry_after_seconds > 0
            ? t("pin_locked_try_again", result.retry_after_seconds)
            : t("pin_incorrect");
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
    if (variant !== "sidebar") return;
    if (/^[0-9]$/.test(event.key)) {
      event.preventDefault();
      void submitDigit(event.key);
    } else if (event.key === "Backspace" || event.key === "Delete") {
      event.preventDefault();
      deleteDigit();
    }
  }

  onMount(() => {
    if (variant === "sidebar") root?.focus();
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="entry {variant}" bind:this={root} tabindex={variant === "sidebar" ? 0 : -1} role="group"
  aria-label={t("pin_enter_for", profileName)} onkeydown={onKeyDown}>
  {#if variant === "sidebar"}
    <div class="header">
      <button type="button" class="back" aria-label={t("action_back")} onclick={onCancel}>
        <Icon name="arrowBack" size={16} />
      </button>
      <span class="prompt">{t("pin_enter_for", profileName)}</span>
    </div>
  {:else}
    <span class="prompt">{t("pin_enter_for", profileName)}</span>
  {/if}
  <div class="dots">
    {#each [0, 1, 2, 3] as index (index)}
      <span class="dot" class:filled={index < pin.length} class:error={variant === "inline" && error !== null}></span>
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
            <span class="key spacer"></span>
          {:else if key === "⌫"}
            <button type="button" class="key" aria-label={t("pin_backspace")} onclick={deleteDigit}>
              <Icon name="backspace" size={variant === "sidebar" ? 14 : 20} />
            </button>
          {:else}
            <button type="button" class="key digit" onclick={() => submitDigit(key)}>{key}</button>
          {/if}
        {/each}
      </div>
    {/each}
  </div>
  {#if variant === "inline"}
    <button type="button" class="cancel" onclick={onCancel}>{t("pin_cancel")}</button>
  {/if}
</div>

<style>
  .entry {
    display: flex;
    flex-direction: column;
    align-items: center;
    outline: none;
  }

  .sidebar {
    padding: 4px 0;
  }

  .inline {
    padding-top: 18px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
  }

  .back {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    cursor: pointer;
  }

  /* Sidebar: labelSmall (11 / 16, Medium) muted, one line. Inline: labelMedium (12 / 14). */
  .prompt {
    min-width: 0;
    overflow: hidden;
    color: var(--nuvio-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sidebar .prompt {
    flex: 1;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .inline .prompt {
    max-width: 100%;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .dots {
    display: flex;
  }

  .sidebar .dots {
    gap: 6px;
    margin-top: 10px;
  }

  .inline .dots {
    gap: 12px;
    margin-top: 14px;
  }

  .dot {
    box-sizing: border-box;
    border-radius: 50%;
  }

  .sidebar .dot {
    width: 8px;
    height: 8px;
    border: 1px solid var(--nuvio-border);
  }

  .inline .dot {
    width: 14px;
    height: 14px;
    border: 2px solid var(--nuvio-border);
  }

  .dot.filled {
    border: 0;
    background: var(--nuvio-accent);
  }

  .inline .dot.error {
    border-color: var(--nuvio-danger);
  }

  .inline .dot.filled.error {
    background: var(--nuvio-danger);
  }

  .error {
    margin: 0;
    color: var(--nuvio-danger);
    text-align: center;
  }

  .sidebar .error {
    margin-top: 6px;
    font-size: calc(11px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  /* Inline: bodySmall. */
  .inline .error {
    margin-top: 8px;
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .keypad {
    display: flex;
    flex-direction: column;
    width: 100%;
  }

  .sidebar .keypad {
    gap: 6px;
    margin-top: 8px;
  }

  .inline .keypad {
    gap: 8px;
    margin-top: 14px;
  }

  .row {
    display: flex;
    justify-content: center;
  }

  .sidebar .row {
    gap: 6px;
  }

  .inline .row {
    gap: 8px;
  }

  .key {
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: var(--nuvio-text);
    font: inherit;
    cursor: pointer;
  }

  .sidebar .key {
    width: 30px;
    height: 30px;
    background: var(--nuvio-surface);
  }

  .inline .key {
    width: 48px;
    height: 48px;
    background: var(--nuvio-surface-card);
  }

  .key.spacer {
    background: transparent;
    cursor: default;
  }

  /* Sidebar: labelLarge (14 / 18) Medium. Inline: titleLarge (18 / 24) Medium. */
  .sidebar .digit {
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .inline .digit {
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  :root:not([data-nav-active="true"]) .key:hover:not(.spacer),
  :root:not([data-nav-active="true"]) .back:hover {
    filter: brightness(1.25);
  }

  .key:focus-visible,
  .back:focus-visible,
  .cancel:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 1px;
  }

  /* "Cancel": labelMedium SemiBold in accent, `cardPadding` × 6 dp, `compactCard` corners. */
  .cancel {
    margin-top: 8px;
    padding: 6px 18px;
    border: 0;
    border-radius: 12px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }
</style>
