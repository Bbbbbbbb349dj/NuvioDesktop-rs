<script lang="ts">
  import { t } from "../i18n.svelte";

  import { onMount } from "svelte";
  import { onPlayerState, playerToggleFullscreen } from "../bridge";
  import Icon from "../Icon.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import TrailerPlayer from "../trailer/TrailerPlayer.svelte";
  import { TrailerPlaybackState, type TrailerPlaybackSource } from "../trailer/trailerPlayback.svelte";

  // `TrailerPlayerPopup` (desktop): a `NuvioModalBottomSheet` with the trailer type (`titleLarge`
  // SemiBold), the "title • content" subtitle, Fullscreen and Close icon buttons, and the player
  // at 16:9 with 18 dp corners. Fullscreen (`FullscreenPlayerDialog` composes in place on desktop)
  // fills the screen with the player and its title row; leaving it restores the window's own
  // fullscreen state if it changed meanwhile. Every presentation change pauses the player first.
  let {
    trailerTitle,
    trailerType,
    contentTitle,
    playbackSource,
    isLoading,
    errorMessage,
    onDismiss,
    onRetry = null,
  }: {
    trailerTitle: string;
    trailerType: string;
    contentTitle: string;
    playbackSource: TrailerPlaybackSource | null;
    isLoading: boolean;
    errorMessage: string | null;
    onDismiss: () => void;
    onRetry?: (() => void) | null;
  } = $props();

  const headerType = $derived(trailerType.trim() || t("detail_tab_trailer"));
  const headerSubtitle = $derived(
    [
      trailerTitle.trim() && trailerTitle.toLowerCase() !== headerType.toLowerCase() ? trailerTitle : "",
      contentTitle.trim() ? contentTitle : "",
    ]
      .filter(Boolean)
      .join(" • "),
  );

  // `remember(playbackSource) { TrailerPlaybackState() }`.
  const playbackState = $derived.by(() => {
    void playbackSource;
    return new TrailerPlaybackState();
  });

  let fullscreen = $state(false);
  let releasing = false;
  let appFullscreen = false;
  let appFullscreenOnEnter: boolean | null = null;

  onMount(() => {
    let unlisten: (() => void) | undefined;
    void onPlayerState((payload) => (appFullscreen = payload.fullscreen)).then((stop) => (unlisten = stop));
    return () => unlisten?.();
  });

  /** `releasePlayerThen`: pauses the player before the presentation changes. */
  function releasePlayerThen(afterRelease: () => void, controller = playbackState.controller) {
    if (releasing) return;
    releasing = true;
    controller?.pause();
    releasing = false;
    afterRelease();
  }

  function restoreAppFullscreen() {
    const initial = appFullscreenOnEnter;
    appFullscreenOnEnter = null;
    if (initial !== null && initial !== appFullscreen) void playerToggleFullscreen();
  }

  function toggleFullscreen() {
    if (releasing) return;
    const controller = playbackState.controller;
    const entering = !fullscreen;
    playbackState.changePresentation();
    releasePlayerThen(() => {
      if (entering) appFullscreenOnEnter = appFullscreen;
      else restoreAppFullscreen();
      fullscreen = entering;
    }, controller);
  }

  const dismissSheet = () => releasePlayerThen(onDismiss);
</script>

{#if fullscreen}
  <div class="fullscreen">
    {#key playbackState}
      <TrailerPlayer
        source={playbackSource}
        playback={playbackState}
        {isLoading}
        {errorMessage}
        {onRetry}
        title={headerSubtitle || headerType}
        onExitFullscreen={toggleFullscreen}
        onBack={() =>
          releasePlayerThen(() => {
            restoreAppFullscreen();
            onDismiss();
          })}
        onToggleFullscreen={toggleFullscreen}
      />
    {/key}
  </div>
{:else}
  <NuvioModalBottomSheet label={headerType} onDismissRequest={dismissSheet}>
    <div class="content">
      <div class="header">
        <div class="titles">
          <span class="type">{headerType}</span>
          {#if headerSubtitle}
            <span class="subtitle">{headerSubtitle}</span>
          {/if}
        </div>
        <button type="button" class="icon-button" aria-label={t("trailer_enter_fullscreen")} title={t("trailer_enter_fullscreen")} onclick={toggleFullscreen}>
          <Icon name="fullscreen" size={24} />
        </button>
        <button type="button" class="icon-button" aria-label={t("trailer_close")} title={t("trailer_close")} onclick={dismissSheet}>
          <Icon name="roundedClose" size={24} />
        </button>
      </div>
      <div class="frame">
        {#key playbackState}
          <TrailerPlayer
            source={playbackSource}
            playback={playbackState}
            {isLoading}
            {errorMessage}
            {onRetry}
            onBack={dismissSheet}
            onToggleFullscreen={toggleFullscreen}
            onEscapeFullscreen={dismissSheet}
          />
        {/key}
      </div>
    </div>
  </NuvioModalBottomSheet>
{/if}

<style>
  .fullscreen {
    position: fixed;
    inset: 0;
    z-index: 70;
    background: #000;
  }

  /* 16 dp sides, 14 dp below, 12 dp between the header and the player. */
  .content {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 16px 14px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .titles {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  /* `titleLarge` (18 / 24) SemiBold, onSurface, two lines. */
  .type {
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* The default `bodyLarge` (15 / 22), onSurfaceVariant, one line. */
  .subtitle {
    color: var(--nuvio-text-muted);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Material 3 `IconButton`: 48 dp target, 40 dp state layer, 24 dp onSurface icon. */
  .icon-button {
    position: relative;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  .icon-button::before {
    content: "";
    position: absolute;
    inset: 4px;
    border-radius: 50%;
    background: transparent;
    transition: background 150ms ease;
  }

  :root:not([data-nav-active="true"]) .icon-button:hover::before {
    background: rgb(245 247 248 / 8%);
  }

  .icon-button:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
    outline-offset: -2px;
    border-radius: 50%;
  }

  .frame {
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 18px;
  }
</style>
