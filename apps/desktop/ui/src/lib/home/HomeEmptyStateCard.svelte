<script lang="ts">
  // `HomeEmptyStateCard` in `NuvioSurfaceCard` (surface, `Radius.card` 24 dp, 18 dp padding), with
  // the optional `NuvioPrimaryButton` (52 dp, `Radius.button` 16 dp, accent, titleMedium).
  let {
    title,
    message,
    actionLabel = null,
    onAction = null,
  }: {
    title: string;
    message: string;
    actionLabel?: string | null;
    onAction?: (() => void) | null;
  } = $props();
</script>

<div class="card">
  <h2>{title}</h2>
  <p>{message}</p>
  {#if actionLabel && onAction}
    <button type="button" class="action" onclick={onAction}>{actionLabel}</button>
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    padding: 18px;
    border-radius: 24px;
    background: var(--nuvio-surface);
  }

  /* titleLarge (JetBrains Sans 18 / 24, SemiBold), onSurface. */
  h2 {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodyLarge (15 / 22), onSurfaceVariant, 8 dp below the title. */
  p {
    margin: 8px 0 0;
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .action {
    width: 100%;
    height: 52px;
    margin-top: 16px;
    border: 0;
    border-radius: 16px;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font: inherit;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .action:hover {
    background-image: linear-gradient(
      color-mix(in srgb, var(--nuvio-on-accent) 8%, transparent),
      color-mix(in srgb, var(--nuvio-on-accent) 8%, transparent)
    );
  }

  .action:focus-visible {
    outline: 3px solid var(--nuvio-focus-ring);
    outline-offset: -3px;
  }
</style>
