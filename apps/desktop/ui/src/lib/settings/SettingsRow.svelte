<script lang="ts">
  import Icon from "../Icon.svelte";
  import type { IconName } from "../icons";

  let {
    title,
    description = null,
    icon = null,
    iconSrc = null,
    value = null,
    trailingSrc = null,
    enabled = true,
    onclick,
  }: {
    title: string;
    /** `SettingsNavigationRow(description = null)` leaves the line out. */
    description?: string | null;
    icon?: IconName | null;
    /** `iconPainter`: an image (an integration logo) drawn at 28 dp inside the icon box. */
    iconSrc?: string | null;
    /** Optional trailing value label (e.g. "Connected", "Not set", "Original order"). */
    value?: string | null;
    /** `trailingContent = { AppIconThumbnail(...) }`: an image at 44 dp, 11 dp corners. */
    trailingSrc?: string | null;
    /** Disabled rows are drawn at `opacity.medium` and ignore clicks. */
    enabled?: boolean;
    onclick: () => void;
  } = $props();
</script>

<button type="button" class="row" class:disabled={!enabled} disabled={!enabled} {onclick}>
  {#if iconSrc}
    <span class="row-icon"><img class="row-logo" src={iconSrc} alt="" /></span>
  {:else if icon}
    <span class="row-icon"><Icon name={icon} size={24} /></span>
  {/if}
  <span class="row-text">
    <span class="row-title">{title}</span>
    {#if description}
      <span class="row-desc">{description}</span>
    {/if}
  </span>
  {#if value}
    <span class="row-value">{value}</span>
  {/if}
  {#if trailingSrc}
    <img class="row-trailing-thumb" src={trailingSrc} alt="" />
  {/if}
</button>

<style>
  /* `SettingsNavigationRow` (isTablet = true). */
  .row {
    display: flex;
    align-items: center;
    width: 100%;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    padding: 16px 20px;
    cursor: pointer;
    font: inherit;
  }

  :root:not([data-nav-active="true"]) .row:hover:not(:disabled) {
    background: var(--nuvio-overlay-hover);
  }

  /* `alpha(tokens.opacity.medium)` with `clickable(enabled = false)`. */
  .row.disabled {
    opacity: 0.52;
    cursor: default;
  }

  .row:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
    border-radius: 24px;
  }

  .row-icon {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    flex: 0 0 auto;
    margin-right: 16px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--nuvio-accent) 12%, transparent);
    color: var(--nuvio-accent);
  }

  .row-logo {
    width: 28px;
    height: 28px;
    object-fit: contain;
  }

  /* Upstream's `widthIn(max = 560.dp)` sits after `weight(1f)`, which fixes the width, so it
     caps nothing (LXV-23). */
  .row-text {
    display: flex;
    flex-direction: column;
  }

  .row-title {
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    font-weight: 500;
  }

  .row-desc {
    margin-top: 2px;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    opacity: 0.92;
  }

  .row-trailing-thumb {
    width: 44px;
    height: 44px;
    margin-left: auto;
    flex: 0 0 auto;
    border-radius: 11px;
    object-fit: cover;
  }

  .row-value {
    margin-left: auto;
    padding-left: 16px;
    flex: 0 0 auto;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 500;
  }
</style>
