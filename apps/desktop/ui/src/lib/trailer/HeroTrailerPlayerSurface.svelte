<script lang="ts">
  import { onDestroy } from "svelte";
  import { createAudioFollower } from "./audioFollower";

  // `HeroTrailerPlayerSurface` (Windows: `NativeMpvSurfacePlayer` drawn on a `Canvas`): a
  // control-less trailer for the details hero, the poster hover preview and the Home banner.
  // It starts at `startPositionMs`, fills the frame (`panscan = 1`) or fits it, reports ready on
  // its first frame, ended at the end of the file and an error on a media error or when no frame
  // arrives within 15 s. Its alpha follows `playWhenReady` over 300 ms. The port plays it in a
  // `<video>`, with the separate audio in an `<audio>` kept in step. Like the desktop mpv surface
  // there is no letterbox detection (`LetterboxDetector` is mobile only upstream): `fillFrame`
  // only crops like `panscan = 1`. The audio plays only while the video does (`audioFollower`,
  // TST-15): upstream's single mpv instance never plays the sound of a picture still buffering.
  let {
    videoUrl,
    audioUrl = null,
    playWhenReady,
    muted,
    startPositionMs = 0,
    fillFrame,
    onReady = () => {},
    onEnded = () => {},
    onError = () => {},
  }: {
    videoUrl: string;
    audioUrl?: string | null;
    playWhenReady: boolean;
    muted: boolean;
    startPositionMs?: number;
    fillFrame: boolean;
    onReady?: () => void;
    onEnded?: () => void;
    onError?: () => void;
  } = $props();

  /** `FirstFrameTimeoutNanos`. */
  const FIRST_FRAME_TIMEOUT_MS = 15_000;

  let video = $state<HTMLVideoElement | null>(null);
  let audio = $state<HTMLAudioElement | null>(null);
  const audioFollower = createAudioFollower(
    () => video,
    () => audio,
  );
  let ready = false;
  let ended = false;
  let failed = false;
  let frame = 0;
  const firstFrameTimer = setTimeout(() => {
    if (!ready) fail();
  }, FIRST_FRAME_TIMEOUT_MS);

  function fail() {
    if (failed || ended) return;
    failed = true;
    onError();
  }

  function onLoadedMetadata() {
    if (!video) return;
    if (startPositionMs > 0) video.currentTime = startPositionMs / 1000;
    if (audio) audio.currentTime = video.currentTime;
    apply();
  }

  function onFirstFrame() {
    if (ready) return;
    ready = true;
    clearTimeout(firstFrameTimer);
    onReady();
  }

  /** Pause and mute follow the props, like `setPaused` / `setMuted`. The audio follows the video. */
  function apply() {
    if (!video) return;
    if (audio) {
      audio.muted = muted;
      video.muted = true;
    } else {
      video.muted = muted;
    }
    if (playWhenReady && !ended) {
      void video.play().catch(() => {});
    } else {
      video.pause();
      audio?.pause();
    }
  }

  $effect(() => {
    void playWhenReady;
    void muted;
    apply();
  });

  function keepAudioInStep() {
    audioFollower.tick();
    frame = requestAnimationFrame(keepAudioInStep);
  }
  frame = requestAnimationFrame(keepAudioInStep);

  onDestroy(() => {
    clearTimeout(firstFrameTimer);
    cancelAnimationFrame(frame);
    for (const element of [video, audio]) {
      if (!element) continue;
      element.pause();
      element.removeAttribute("src");
      element.load();
    }
  });
</script>

<!-- svelte-ignore a11y_media_has_caption -->
<video
  bind:this={video}
  class="surface"
  class:visible={playWhenReady}
  class:fill={fillFrame}
  src={videoUrl}
  preload="auto"
  playsinline
  muted
  disablepictureinpicture
  onloadedmetadata={onLoadedMetadata}
  onplaying={() => {
    audioFollower.videoPlaying();
    onFirstFrame();
  }}
  onwaiting={() => audioFollower.videoWaiting()}
  onseeking={() => audioFollower.videoSeeking()}
  onseeked={() => audioFollower.videoSeeked()}
  onpause={() => audioFollower.videoStopped()}
  onended={() => {
    ended = true;
    audioFollower.videoStopped();
    onEnded();
  }}
  onerror={fail}
></video>
{#if audioUrl}
  <audio bind:this={audio} src={audioUrl} preload="auto" onerror={fail}></audio>
{/if}

<style>
  .surface {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 0;
    transition: opacity 300ms cubic-bezier(0.4, 0, 0.2, 1);
    pointer-events: none;
  }

  .surface.fill {
    object-fit: cover;
  }

  .surface.visible {
    opacity: 1;
  }
</style>
