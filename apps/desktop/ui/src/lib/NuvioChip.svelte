<script lang="ts">
  // `Chip` (core/ui/Chip.kt): radius `Radius.md` (8 dp), a 1 dp border, labelLarge one line with
  // 12 dp × `chipVerticalPadding` (8 dp) padding. Selected: `overlaySelected` fill, textPrimary,
  // `borderSelected`; unselected: transparent, textMuted, `borderStrong`; disabled: textDisabled
  // and `borderDefault`.
  let {
    label,
    selected,
    enabled = true,
    onclick,
  }: {
    label: string;
    selected: boolean;
    enabled?: boolean;
    onclick: () => void;
  } = $props();
</script>

<!-- Material 3's clickable `Surface` applies `minimumInteractiveComponentSize`: the chip sits
     centred in a box at least 48 dp tall (LXV-28). -->
<span class="chip-target">
  <button
    type="button"
    class="chip"
    class:selected
    disabled={!enabled}
    aria-pressed={selected}
    {onclick}
  >
    {label}
  </button>
</span>

<style>
  .chip-target {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    min-height: 48px;
  }

  /* Compose draws the border inside the surface, so it takes no room: the padding gives way to
     it and the chip keeps its 12 × 8 dp inset. */
  .chip {
    --chip-border: var(--nuvio-border-1dp, 1px);
    max-width: 100%;
    padding: calc(8px - var(--chip-border)) calc(12px - var(--chip-border));
    overflow: hidden;
    border: var(--chip-border) solid #3a4040;
    border-radius: 8px;
    background: transparent;
    color: var(--nuvio-text-muted);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .chip:hover:not(:disabled) {
    background-image: linear-gradient(rgb(245 247 248 / 8%), rgb(245 247 248 / 8%));
  }

  /* `overlaySelected` (white at 0.15), textPrimary, `borderSelected` (accent at 0.75). */
  .chip.selected {
    border-color: color-mix(in srgb, var(--nuvio-accent) 75%, transparent);
    background-color: rgb(255 255 255 / 15%);
    color: var(--nuvio-text);
  }

  /* `textDisabled` (textMuted at 0.38) and `borderDefault`. */
  .chip:disabled {
    border-color: #252a2a;
    color: color-mix(in srgb, var(--nuvio-text-muted) 38%, transparent);
    cursor: default;
  }

  .chip:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: 2px;
  }
</style>
