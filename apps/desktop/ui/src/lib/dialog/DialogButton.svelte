<script lang="ts">
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";

  // `DialogButton` (`Dialog.kt`): at least 48 dp tall, `shapes.button` (16 dp), 16 dp side padding,
  // labelLarge on one line. Primary is accent with onAccent, Secondary textPrimary at 8 % with
  // textPrimary, Destructive danger with onAccent. Disabled (or loading) fades the container by
  // `opacity.disabled` (0.38) and the content to 0.38. Loading shows a 16 dp indicator 8 dp
  // before the text.
  let {
    text,
    onclick,
    style = "secondary",
    enabled = true,
    loading = false,
    wide = false,
  }: {
    text: string;
    onclick: () => void;
    style?: "primary" | "secondary" | "destructive";
    enabled?: boolean;
    loading?: boolean;
    /** `Modifier.fillMaxWidth().height(52.dp)`, as the party join button. */
    wide?: boolean;
  } = $props();
</script>

<button
  type="button"
  class="dialog-button {style}"
  class:wide
  disabled={!enabled || loading}
  {onclick}
>
  {#if loading}
    <span class="dialog-button-indicator">
      <NuvioLoadingIndicator
        size={16}
        colorVar={style === "secondary" ? "--nuvio-text" : "--nuvio-on-accent"}
      />
    </span>
  {/if}
  <span class="dialog-button-label">{text}</span>
</button>

<style>
  .dialog-button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 48px;
    padding: 0 16px;
    border: 0;
    border-radius: 16px;
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  .dialog-button.wide {
    width: 100%;
    height: 52px;
  }

  .dialog-button-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dialog-button-indicator {
    display: inline-flex;
    flex: 0 0 auto;
  }

  .primary {
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
  }

  .secondary {
    background: rgb(245 247 248 / 8%);
    color: var(--nuvio-text);
  }

  .destructive {
    background: var(--nuvio-danger);
    color: var(--nuvio-on-accent);
  }

  .dialog-button:disabled {
    cursor: default;
  }

  .dialog-button:disabled > * {
    opacity: 0.38;
  }

  .primary:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
  }

  .secondary:disabled {
    background: rgb(245 247 248 / 3.04%);
  }

  .destructive:disabled {
    background: color-mix(in srgb, var(--nuvio-danger) 38%, transparent);
  }

  .dialog-button:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
