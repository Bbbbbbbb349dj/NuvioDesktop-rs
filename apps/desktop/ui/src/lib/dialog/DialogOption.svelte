<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../Icon.svelte";

  // `DialogOption` (`Dialog.kt`): `shapes.compactCard` (12 dp), 14 × 12 dp padding, textPrimary at
  // `opacity.subtle` (accent at `opacity.selected` when selected), bodyLarge (SemiBold when
  // selected), an optional bodySmall description in textMuted and the rounded check in accent.
  // `role` is the semantics role (`RadioButton` or `Checkbox`). A disabled option draws its text in
  // textDisabled (textMuted at 38 %) on the same background and ignores clicks. `leading` is drawn
  // 12 dp before the text.
  let {
    text,
    selected,
    onclick,
    description = null,
    role = "radio",
    enabled = true,
    leading,
  }: {
    text: string;
    selected: boolean;
    onclick: () => void;
    description?: string | null;
    role?: "radio" | "checkbox";
    enabled?: boolean;
    leading?: Snippet;
  } = $props();
</script>

<button type="button" class="option" class:selected {role} aria-checked={selected} disabled={!enabled} {onclick}>
  {@render leading?.()}
  <span class="option-copy">
    <span class="option-label">{text}</span>
    {#if description}<span class="option-desc">{description}</span>{/if}
  </span>
  {#if selected}<Icon name="roundedCheck" size={20} />{/if}
</button>

<style>
  .option {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 12px 14px;
    border: 0;
    border-radius: 12px;
    background: rgb(245 247 248 / 6%);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  .option-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .option-desc {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    font-weight: 400;
  }

  .option.selected {
    background: color-mix(in srgb, var(--nuvio-accent) 15%, transparent);
    font-weight: 600;
  }

  .option :global(svg) {
    color: var(--nuvio-accent);
  }

  .option:disabled {
    cursor: default;
  }

  .option:disabled .option-label {
    color: rgb(150 156 163 / 38%);
  }

  .option:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
