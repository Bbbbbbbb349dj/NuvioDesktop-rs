<script lang="ts">
  import { modalFocus } from "../modalFocus";
  import { t } from "../i18n.svelte";

  import type { Snippet } from "svelte";
  import { useBackHandler } from "../backHandler.svelte";

  // `DialogSurface` (`Dialog.kt`): a `BasicAlertDialog` holding a surface with `shapes.dialog`
  // (28 dp), `surfaceDialog`, a thin `SurfaceEdge` border, `dialogPadding` 20 dp and items
  // `listGap` 12 dp apart, at most `dialogMaxWidth` 460 dp wide. The title is titleLarge in
  // textPrimary; the message is bodyMedium in textSecondary. Escape and the scrim call
  // `onDismissRequest`, as the dialog's back press and outside click do.
  let {
    title,
    message,
    label,
    onDismissRequest,
    children,
  }: {
    title?: string;
    message?: string;
    label?: string;
    onDismissRequest: () => void;
    children?: Snippet;
  } = $props();

  // Escape / controller B dismiss the dialog before any screen-level back handler.
  useBackHandler(() => true, () => onDismissRequest());
</script>

<button type="button" class="dialog-scrim" aria-label={t("action_close")} onclick={onDismissRequest}></button>
<div class="dialog-surface" role="dialog" aria-modal="true" aria-label={label ?? title} use:modalFocus>
  {#if title !== undefined}
    <h3 class="dialog-title">{title}</h3>
  {/if}
  {#if message !== undefined}
    <p class="dialog-message">{message}</p>
  {/if}
  {@render children?.()}
</div>

<style>
  .dialog-scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    border: 0;
    background: rgb(0 0 0 / 32%);
  }

  .dialog-surface {
    position: fixed;
    top: 50%;
    left: 50%;
    z-index: 71;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(460px, calc(100vw - 48px));
    padding: 20px;
    transform: translate(-50%, -50%);
    border: 1px solid transparent;
    border-radius: 28px;
    background:
      linear-gradient(var(--nuvio-surface), var(--nuvio-surface)) padding-box,
      linear-gradient(180deg, rgb(255 255 255 / 16%), rgb(255 255 255 / 4%)) border-box;
    color: var(--nuvio-text);
  }

  /* titleLarge (JetBrains Sans 18 / 24, SemiBold). */
  .dialog-title {
    margin: 0;
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* bodyMedium (14 / 20), textSecondary. */
  .dialog-message {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow-wrap: anywhere;
  }
</style>
