<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { t } from "../i18n.svelte";
  import type { UsenetFallbackFailure, UsenetFallbackReason } from "../usenet/usenetApi";
  import { usenetFailureMessage, usenetNextReleaseMessage } from "../usenet/usenetText";
  import { dismissToast, showToast, toastState } from "./toast.svelte";

  type UsenetToast =
    | { kind: "attempt"; attempt: number; reason: UsenetFallbackReason | null }
    | { kind: "failure"; failure: UsenetFallbackFailure };

  // `NuvioToastHost`: top centre, `listGap` below the status bar, 16 dp corners, surfacePopover
  // (surfaceCard), bodyMedium in textPrimary, 16 × 12 dp padding; slides in from above.
  $effect(() => {
    const toast = toastState.current;
    if (!toast) return;
    const timer = window.setTimeout(() => dismissToast(toast.id), toast.durationMillis);
    return () => clearTimeout(timer);
  });

  // Shell-emitted server failures (`NuvioToastController.show(getString(Res.string.servers_*`)).
  $effect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen<string>("servers-toast", (event) => {
      const key = String(event.payload || "");
      if (key) showToast(t(key));
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stop = unlisten;
    });
    return () => {
      disposed = true;
      stop?.();
    };
  });

  // Usenet releases the player opens (`prepareUsenetForPlayer`): each following attempt of
  // automatic fallback, and why nothing opened.
  $effect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen<UsenetToast>("usenet-toast", ({ payload }) => {
      if (payload.kind === "attempt") showToast(usenetNextReleaseMessage(payload.attempt, payload.reason));
      else showToast(usenetFailureMessage(payload.failure));
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stop = unlisten;
    });
    return () => {
      disposed = true;
      stop?.();
    };
  });
</script>

{#if toastState.current}
  {#key toastState.current.id}
    <div class="toast" role="status">{toastState.current.message}</div>
  {/key}
{/if}

<style>
  .toast {
    position: fixed;
    top: 12px;
    left: 50%;
    z-index: 90;
    max-width: calc(100% - 32px);
    box-sizing: border-box;
    padding: 12px 16px;
    border-radius: 16px;
    background: var(--nuvio-surface-card);
    box-shadow: 0 6px 18px rgb(0 0 0 / 35%);
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    transform: translateX(-50%);
    pointer-events: none;
    animation: toast-in 220ms ease-out;
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translate(-50%, -100%);
    }
  }
</style>
