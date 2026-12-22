<script lang="ts">
  // `NuvioInputField` (`Components.kt:385-418`): a single-line `OutlinedTextField` with the text as
  // its placeholder (no label), `shapes.compactCard` (12 dp) corners, `surfaceCard` container,
  // 1 dp `borderDefault` border or 2 dp `borderFocus` when focused, `accent` cursor, bodyLarge
  // `textPrimary` text and a `textMuted` placeholder.

  let {
    value = $bindable(),
    placeholder,
  }: {
    value: string;
    placeholder: string;
  } = $props();
</script>

<input
  class="nuvio-input-field"
  type="text"
  autocomplete="off"
  spellcheck="false"
  {placeholder}
  aria-label={placeholder}
  bind:value
/>

<style>
  .nuvio-input-field {
    box-sizing: border-box;
    width: 100%;
    height: 56px;
    padding: 0 16px;
    border: 0;
    border-radius: 12px;
    background: var(--nuvio-surface-card);
    box-shadow: inset 0 0 0 1px var(--nuvio-border);
    color: var(--nuvio-text);
    caret-color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    outline: none;
  }

  .nuvio-input-field::placeholder {
    color: var(--nuvio-text-muted);
  }

  .nuvio-input-field:focus {
    box-shadow: inset 0 0 0 2px var(--nuvio-focus-ring);
  }
</style>
