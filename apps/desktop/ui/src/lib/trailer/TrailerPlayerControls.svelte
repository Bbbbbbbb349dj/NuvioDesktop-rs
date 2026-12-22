<script lang="ts">
  import { t } from "../i18n.svelte";

  import { fade } from "svelte/transition";
  import Icon from "../Icon.svelte";
  import PlayerSeekBar from "./PlayerSeekBar.svelte";
  import { playerLayoutMetrics, type TrailerPlaybackState } from "./trailerPlayback.svelte";

  // `TrailerPlayerControls`: a tap toggles the controls, which hide 3 s after the last change
  // while playing (not while scrubbing). Fullscreen adds the top title row with the exit button;
  // playback controls are the centred play / pause button (lifted by `centerLift`) and the seek
  // bar over a transparent → black 80 % gradient.
  let {
    playback,
    canControlPlayback,
    title,
    onExitFullscreen = null,
  }: {
    playback: TrailerPlaybackState;
    canControlPlayback: boolean;
    title: string;
    onExitFullscreen?: (() => void) | null;
  } = $props();

  const PLAY_PATH =
    "M21.4086 9.35258C23.5305 10.5065 23.5305 13.4935 21.4086 14.6474L8.59662 21.6145C6.53435 22.736 4 21.2763 4 18.9671L4 5.0329C4 2.72368 6.53435 1.26402 8.59661 2.38548L21.4086 9.35258Z";
  const PAUSE_PATHS = [
    "M2 6C2 4.11438 2 3.17157 2.58579 2.58579C3.17157 2 4.11438 2 6 2C7.88562 2 8.82843 2 9.41421 2.58579C10 3.17157 10 4.11438 10 6V18C10 19.8856 10 20.8284 9.41421 21.4142C8.82843 22 7.88562 22 6 22C4.11438 22 3.17157 22 2.58579 21.4142C2 20.8284 2 19.8856 2 18V6Z",
    "M14 6C14 4.11438 14 3.17157 14.5858 2.58579C15.1716 2 16.1144 2 18 2C19.8856 2 20.8284 2 21.4142 2.58579C22 3.17157 22 4.11438 22 6V18C22 19.8856 22 20.8284 21.4142 21.4142C20.8284 22 19.8856 22 18 22C16.1144 22 15.1716 22 14.5858 21.4142C14 20.8284 14 19.8856 14 18V6Z",
  ];

  let controlsVisible = $state(true);
  let width = $state(0);

  const isScrubbing = $derived(playback.scrubPositionMs !== null);
  // Booleans, so the hide timer restarts only when they change (the snapshot changes per frame).
  const isPlaying = $derived(playback.snapshot.isPlaying);
  const fullscreen = $derived(onExitFullscreen !== null);
  const metrics = $derived(playerLayoutMetrics(width));
  const horizontalPadding = $derived(fullscreen ? metrics.horizontalPadding : 8);
  const shown = $derived(controlsVisible || !isPlaying || isScrubbing || !canControlPlayback);

  $effect(() => {
    if (!(controlsVisible && isPlaying && !isScrubbing)) return;
    const timer = setTimeout(() => (controlsVisible = false), 3_000);
    return () => clearTimeout(timer);
  });

  function onTap(event: MouseEvent) {
    if (!canControlPlayback || event.target !== event.currentTarget) return;
    controlsVisible = !controlsVisible;
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="controls" bind:clientWidth={width} onclick={onTap}>
  {#if shown}
    <div class="layer" transition:fade>
      {#if fullscreen}
        <div class="top" style:padding="{metrics.verticalPadding / 4}px {horizontalPadding}px 0">
          <span
            class="title"
            style:font-size="calc({metrics.titleSize}px * var(--nuvio-font-scale))"
            style:line-height="calc({metrics.titleSize * 1.16}px * var(--nuvio-font-scale))">{title}</span
          >
          <button
            type="button"
            class="header-button"
            style:width="{metrics.headerIconSize + 16}px"
            style:height="{metrics.headerIconSize + 16}px"
            aria-label={t("trailer_exit_fullscreen")}
            title={t("trailer_exit_fullscreen")}
            onclick={() => onExitFullscreen?.()}
          >
            <Icon name="fullscreenExit" size={metrics.headerIconSize} />
          </button>
        </div>
      {/if}
      {#if canControlPlayback}
        {#if !playback.snapshot.isLoading}
          <button
            type="button"
            class="play-pause"
            style:padding="{metrics.playButtonPadding}px"
            style:transform="translate(-50%, calc(-50% - {metrics.centerLift / 2}px))"
            aria-label={playback.snapshot.isPlaying ? t("compose_action_pause") : t("detail_btn_play")}
            onclick={() => {
              controlsVisible = true;
              playback.togglePlayback();
            }}
          >
            <svg viewBox="0 0 24 24" width={metrics.playIconSize} height={metrics.playIconSize} aria-hidden="true">
              {#if playback.snapshot.isPlaying}
                {#each PAUSE_PATHS as path (path)}<path d={path} />{/each}
              {:else}
                <path d={PLAY_PATH} />
              {/if}
            </svg>
          </button>
        {/if}
        <div
          class="bottom"
          style:padding="0 {horizontalPadding}px {fullscreen ? metrics.sliderBottomOffset : 4}px"
        >
          <PlayerSeekBar
            durationMs={playback.snapshot.durationMs}
            displayedPositionMs={playback.scrubPositionMs ?? playback.snapshot.positionMs}
            {metrics}
            onScrubChange={(position) => (playback.scrubPositionMs = position)}
            onScrubFinished={(position) => playback.seekTo(playback.scrubPositionMs ?? position)}
          />
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .controls {
    position: absolute;
    inset: 0;
  }

  .layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .layer > * {
    pointer-events: auto;
  }

  /* Black 70 % → transparent; `titleLg` Bold, white, two lines; 10 dp before the button. */
  .top {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    display: flex;
    align-items: flex-start;
    background: linear-gradient(180deg, rgb(0 0 0 / 70%), transparent);
  }

  .title {
    flex: 1;
    min-width: 0;
    padding-right: 10px;
    color: #fff;
    font-weight: 700;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* `PlayerHeaderIconButton`: a black 35 % circle with a white icon. */
  .header-button {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(0 0 0 / 35%);
    color: #fff;
    cursor: pointer;
  }

  /* `PlayPauseControlButton`: a clickable circle around the white icon, centred in a box padded
     `centerLift` at the bottom (so lifted by half of it). */
  .play-pause {
    position: absolute;
    top: 50%;
    left: 50%;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: #fff;
    cursor: pointer;
  }

  .play-pause svg {
    fill: currentColor;
  }

  .bottom {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    background: linear-gradient(180deg, transparent, rgb(0 0 0 / 80%));
  }
</style>
