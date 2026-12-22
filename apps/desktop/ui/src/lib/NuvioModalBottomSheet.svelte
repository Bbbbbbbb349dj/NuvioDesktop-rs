<script lang="ts">
  import { modalFocus } from "./modalFocus";
  import { t } from "./i18n.svelte";

  import type { Snippet } from "svelte";
  import { useBackHandler } from "./backHandler.svelte";

  // `NuvioModalBottomSheet` (`BottomSheet.kt`, the Compose path desktop takes): a Material 3
  // `ModalBottomSheet` (at most 640 dp wide, `overlayScrim` scrim, no Material drag handle) whose
  // content column sits 10 dp inside it, clipped to 28 dp corners on `surfaceSheet` with a thin
  // `SurfaceEdge` border, under the 36 × 4 dp `borderStrong` handle (10 dp above, 4 dp below).
  // Escape closes it (`PlatformBackHandler`), as does the scrim.
  let {
    label,
    onDismissRequest,
    showDragHandle = true,
    children,
  }: {
    label: string;
    onDismissRequest: () => void;
    showDragHandle?: boolean;
    children: Snippet;
  } = $props();

  // `BottomSheet.kt` `PlatformBackHandler`: Escape / controller B dismiss the sheet first.
  useBackHandler(() => true, () => onDismissRequest());
</script>

<button type="button" class="sheet-scrim" aria-label={t("action_close")} onclick={onDismissRequest}></button>
<div class="sheet-frame" role="dialog" aria-modal="true" aria-label={label} use:modalFocus>
  <div class="sheet-surface">
    {#if showDragHandle}
      <div class="sheet-handle"></div>
    {/if}
    {@render children()}
  </div>
</div>

<style>
  .sheet-scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    padding: 0;
    border: 0;
    background: rgb(0 0 0 / 56%);
    cursor: default;
  }

  .sheet-frame {
    position: fixed;
    bottom: 0;
    left: 50%;
    z-index: 61;
    display: flex;
    width: min(640px, 100%);
    max-height: 100vh;
    padding: 10px;
    transform: translateX(-50%);
  }

  .sheet-surface {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    border: 1px solid transparent;
    border-radius: 28px;
    background:
      linear-gradient(var(--nuvio-surface), var(--nuvio-surface)) padding-box,
      linear-gradient(180deg, rgb(255 255 255 / 16%), rgb(255 255 255 / 4%)) border-box;
    color: var(--nuvio-text);
  }

  .sheet-handle {
    flex: 0 0 auto;
    align-self: center;
    width: 36px;
    height: 4px;
    margin: 10px 0 4px;
    border-radius: 999px;
    background: #3a4040;
  }
</style>
