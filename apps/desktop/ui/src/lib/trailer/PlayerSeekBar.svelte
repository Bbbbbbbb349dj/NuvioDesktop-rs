<script lang="ts">
  import { t } from "../i18n.svelte";

  import { formatPlaybackTime, type PlayerLayoutMetrics } from "./trailerPlayback.svelte";

  // `PlayerSeekBar`: a Material 3 (1.13) `Slider` `sliderTouchHeight` tall and scaled by
  // `sliderScaleY`, over `PlayerProgressTrack` (the default inactive track, then the active part
  // painted with the accent brush, its stop indicator included), with the position and duration
  // `TimePill`s under it (14 dp in, 4 dp above, 8 dp below).
  let {
    durationMs,
    displayedPositionMs,
    metrics,
    onScrubChange,
    onScrubFinished,
  }: {
    durationMs: number;
    displayedPositionMs: number;
    metrics: PlayerLayoutMetrics;
    onScrubChange: (positionMs: number) => void;
    onScrubFinished: (positionMs: number) => void;
  } = $props();

  const HANDLE_WIDTH = 4;
  const GAP = 6;
  const TRACK_HEIGHT = 16;

  let width = $state(0);
  let pressed = $state(false);

  const seekDurationMs = $derived(Math.max(durationMs, 1));
  const enabled = $derived(durationMs > 0);
  const value = $derived(Math.min(Math.max(displayedPositionMs, 0), seekDurationMs));
  const trackWidth = $derived(Math.max(0, width - HANDLE_WIDTH));
  const handleWidth = $derived(pressed ? HANDLE_WIDTH / 2 : HANDLE_WIDTH);
  const handleCenter = $derived((value / seekDurationMs) * trackWidth);
  const gapStart = $derived(handleCenter - handleWidth / 2 - GAP);
  const gapEnd = $derived(handleCenter + handleWidth / 2 + GAP);
</script>

<div class="seek">
  <div
    class="slider"
    class:disabled={!enabled}
    style:height="{metrics.sliderTouchHeight}px"
    bind:clientWidth={width}
  >
    <div class="scaled" style:transform="scaleY({metrics.sliderScaleY})">
      <div class="track" style:left="{HANDLE_WIDTH / 2}px" style:width="{trackWidth}px">
        {#if gapEnd < trackWidth}
          <span class="inactive" style:left="{gapEnd}px" style:width="{trackWidth - gapEnd}px"></span>
        {/if}
        <!-- The active track and the stop indicator share one brush across the track. -->
        <span class="brush" style:--track-width="{trackWidth}px">
          {#if gapStart > 0}
            <span class="active" style:width="{gapStart}px"></span>
          {/if}
          {#if trackWidth - TRACK_HEIGHT / 2 > gapEnd}
            <span class="stop" style:left="{trackWidth - TRACK_HEIGHT / 2}px"></span>
          {/if}
        </span>
      </div>
      <span class="handle" style:left="{HANDLE_WIDTH / 2 + handleCenter}px" style:width="{handleWidth}px"></span>
    </div>
    <input
      type="range"
      min="0"
      max={seekDurationMs}
      step="1"
      {value}
      disabled={!enabled}
      aria-label={t("player_seek_position")}
      onpointerdown={() => (pressed = true)}
      onpointerup={() => (pressed = false)}
      onpointercancel={() => (pressed = false)}
      oninput={(event) => onScrubChange(Number(event.currentTarget.value))}
      onchange={() => {
        pressed = false;
        onScrubFinished(value);
      }}
    />
  </div>
  <div class="times">
    <span class="pill" style:font-size="calc({metrics.timeSize}px * var(--nuvio-font-scale))" style:line-height="calc({metrics.timeSize * 1.25}px * var(--nuvio-font-scale))"
      >{formatPlaybackTime(displayedPositionMs)}</span
    >
    <span class="pill" style:font-size="calc({metrics.timeSize}px * var(--nuvio-font-scale))" style:line-height="calc({metrics.timeSize * 1.25}px * var(--nuvio-font-scale))"
      >{formatPlaybackTime(durationMs)}</span
    >
  </div>
</div>

<style>
  .seek {
    display: flex;
    flex-direction: column;
    width: 100%;
  }

  .slider {
    position: relative;
    width: 100%;
  }

  .scaled {
    position: absolute;
    inset: 0;
    transform-origin: center;
  }

  .track {
    position: absolute;
    top: 50%;
    height: 16px;
    margin-top: -8px;
  }

  /* `secondaryContainer` (the baseline dark `0xFF4A4458`), 2 dp inner and 8 dp outer corners. */
  .inactive {
    position: absolute;
    top: 0;
    height: 16px;
    border-radius: 2px 8px 8px 2px;
    background: #4a4458;
  }

  /* `gradientMask(palette.accentBrush())` over the whole track: the active part shows the brush
     at its own position (the background spans the track width), and the stop indicator the
     brush's end colour. */
  .brush {
    position: absolute;
    inset: 0;
  }

  .active {
    position: absolute;
    left: 0;
    top: 0;
    height: 16px;
    border-radius: 8px 2px 2px 8px;
    background: var(--nuvio-accent-gradient, var(--nuvio-accent));
    background-size: var(--track-width) 100%;
    background-position: left center;
  }

  .stop {
    position: absolute;
    top: 6px;
    width: 4px;
    height: 4px;
    margin-left: -2px;
    border-radius: 50%;
    background: var(--nuvio-accent-strong, var(--nuvio-accent));
  }

  /* `SliderDefaults.Thumb`: a 4 × 44 dp handle in `primary`. */
  .handle {
    position: absolute;
    top: 50%;
    height: 44px;
    margin-top: -22px;
    border-radius: 999px;
    background: var(--nuvio-accent);
    transform: translateX(-50%);
  }

  .disabled .inactive {
    background: rgb(245 247 248 / 12%);
  }

  .disabled .handle {
    background: color-mix(in srgb, rgb(245 247 248) 38%, var(--nuvio-surface));
  }

  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    appearance: none;
    cursor: pointer;
  }

  input::-webkit-slider-thumb {
    width: 4px;
    height: 28px;
    appearance: none;
  }

  input:disabled {
    cursor: default;
  }

  /* 14 dp in, 4 dp above, 8 dp below. */
  .times {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 4px 14px 8px;
  }

  /* `TimePill`: black 50 %, white 20 % border, 12 dp corners, 10 × 4 dp, `labelSm` Medium. */
  .pill {
    padding: 4px 10px;
    border: 1px solid rgb(255 255 255 / 20%);
    border-radius: 12px;
    background: rgb(0 0 0 / 50%);
    color: #fff;
    font-weight: 500;
  }
</style>
