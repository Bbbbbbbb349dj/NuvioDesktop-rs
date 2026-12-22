<script lang="ts">
  import { useBackHandler } from "../backHandler.svelte";
  import { t } from "../i18n.svelte";

  import { onDestroy, onMount, untrack } from "svelte";
  import { trailerKeepAwake } from "../api";
  import { onPlayerState } from "../bridge";
  import NuvioLoadingIndicator from "../NuvioLoadingIndicator.svelte";
  import TrailerPlayerControls from "./TrailerPlayerControls.svelte";
  import TrailerVideoSurface from "./TrailerVideoSurface.svelte";
  import {
    initialSnapshot,
    type PlayerPlaybackSnapshot,
    type TrailerController,
    type TrailerPlaybackSource,
    type TrailerPlaybackState,
  } from "./trailerPlayback.svelte";

  // `TrailerPlayer` + `TrailerPlaybackSurface`: a black box with the surface (only once a source
  // is ready and there is no error), the loading indicator, the "Unable to play trailer" column
  // with Retry, and the controls. `EnterImmersivePlayerMode` keeps the display awake while it
  // plays. A new presentation (sheet ↔ fullscreen) recreates the surface and seeks it back to the
  // previous position before playing. The keys the native player's controls send are handled
  // here: Escape (`toggleFullscreen(1)` in a fullscreen window, else Back), F / F11 and a double
  // click (`toggleFullscreen(0)`), Space (play / pause) and the arrows (10 s seeks).
  let {
    source,
    playback,
    isLoading,
    errorMessage,
    onRetry = null,
    title = "",
    onExitFullscreen = null,
    onBack = null,
    onToggleFullscreen = null,
    onEscapeFullscreen = null,
  }: {
    source: TrailerPlaybackSource | null;
    playback: TrailerPlaybackState;
    isLoading: boolean;
    errorMessage: string | null;
    onRetry?: (() => void) | null;
    title?: string;
    onExitFullscreen?: (() => void) | null;
    onBack?: (() => void) | null;
    onToggleFullscreen?: (() => void) | null;
    onEscapeFullscreen?: (() => void) | null;
  } = $props();

  /** `SEEK_STEP_MS` of the native player's fallback seek. */
  const SEEK_STEP_MS = 10_000;

  const error = $derived(errorMessage ?? playback.error);
  const surfaceShown = $derived(source !== null && !isLoading && error === null);

  // `TrailerPlaybackSurface`'s remembered values, per presentation.
  const presentationId = untrack(() => playback.presentationId);
  const resumePositionMs = untrack(() => playback.snapshot.positionMs);
  let restoringPosition = $state(resumePositionMs > 0);
  let controller: TrailerController | null = null;
  let snapshot = $state<PlayerPlaybackSnapshot>(initialSnapshot());
  let windowFullscreen = false;

  const keepAwake = $derived(error === null && playback.playWhenReady && !playback.snapshot.isEnded);
  $effect(() => {
    void trailerKeepAwake(keepAwake).catch(() => {});
  });

  $effect(() => {
    if (
      restoringPosition &&
      controller &&
      !snapshot.isLoading &&
      snapshot.durationMs > 0 &&
      presentationId === playback.presentationId
    ) {
      controller.seekTo(Math.min(resumePositionMs, snapshot.durationMs));
      restoringPosition = false;
    }
  });

  const playWhenReady = $derived(
    playback.playWhenReady && !restoringPosition && !playback.snapshot.isEnded && presentationId === playback.presentationId,
  );

  // Escape from the native controls: `toggleFullscreen(1)` in a fullscreen window, else Back. It
  // sits above the trailer sheet on the back stack, so it runs instead of the sheet's own back.
  useBackHandler(() => true, () => (windowFullscreen ? onEscapeFullscreen : onBack)?.());

  function onKeyDown(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    if (!surfaceShown) return;
    const plainF = event.code === "KeyF" && !event.metaKey && !event.ctrlKey && !event.altKey;
    if (event.code === "F11" || plainF) {
      event.preventDefault();
      event.stopImmediatePropagation();
      onToggleFullscreen?.();
    } else if (event.code === "Space") {
      event.preventDefault();
      event.stopImmediatePropagation();
      playback.togglePlayback();
    } else if (event.code === "ArrowLeft" || event.code === "ArrowRight") {
      event.preventDefault();
      event.stopImmediatePropagation();
      const step = event.code === "ArrowLeft" ? -SEEK_STEP_MS : SEEK_STEP_MS;
      playback.seekTo(playback.snapshot.positionMs + step);
    }
  }

  let unlisten: (() => void) | undefined;
  onMount(() => {
    window.addEventListener("keydown", onKeyDown, true);
    void onPlayerState((payload) => (windowFullscreen = payload.fullscreen)).then((stop) => (unlisten = stop));
  });

  onDestroy(() => {
    window.removeEventListener("keydown", onKeyDown, true);
    unlisten?.();
    if (playback.controller === controller) playback.controller = null;
    void trailerKeepAwake(false).catch(() => {});
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="player"
  ondblclick={(event) => {
    if (event.button !== 0 || !surfaceShown) return;
    if ((event.target as Element).closest("button, input")) return;
    onToggleFullscreen?.();
  }}
>
  {#if source && surfaceShown}
    <div class="surface">
      <TrailerVideoSurface
        {source}
        {playWhenReady}
        onControllerReady={(ready) => {
          controller = ready;
          if (presentationId === playback.presentationId) playback.controller = ready;
        }}
        onSnapshot={(next) => {
          snapshot = next;
          if (!restoringPosition && presentationId === playback.presentationId) playback.snapshot = next;
        }}
        onError={(message) => {
          if (presentationId === playback.presentationId) playback.error = message;
        }}
      />
      {#if restoringPosition}
        <div class="restoring"></div>
      {/if}
    </div>
  {/if}
  {#if error === null && (isLoading || (source !== null && playback.snapshot.isLoading))}
    <div class="center"><NuvioLoadingIndicator /></div>
  {:else if error !== null}
    <div class="center">
      <div class="error">
        <span class="error-title">{t("trailer_unable_to_play")}</span>
        <span class="error-text">{error}</span>
        {#if onRetry}
          <button type="button" class="retry" onclick={onRetry}>{t("action_retry")}</button>
        {/if}
      </div>
    </div>
  {/if}
  <TrailerPlayerControls {playback} canControlPlayback={surfaceShown} {title} {onExitFullscreen} />
</div>

<style>
  .player {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #000;
  }

  .surface,
  .restoring {
    position: absolute;
    inset: 0;
  }

  .restoring {
    background: #000;
  }

  .center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }

  .center > * {
    pointer-events: auto;
  }

  /* 24 dp padding, 8 dp apart, centred. */
  .error {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 24px;
    text-align: center;
  }

  /* `titleMedium` (16 / 20 SemiBold), white. */
  .error-title {
    color: #fff;
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* Material `bodySmall` (12 / 16), white 70 %, three lines. */
  .error-text {
    color: rgb(255 255 255 / 70%);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* Material 3 `TextButton`: 40 dp, 12 dp padding, `labelLarge`, primary. */
  .retry {
    height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 20px;
    background: transparent;
    color: var(--nuvio-accent);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .retry:hover {
    background: color-mix(in srgb, var(--nuvio-accent) 8%, transparent);
  }
</style>
