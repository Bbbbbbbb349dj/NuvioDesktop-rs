<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { PlayerPlaybackSnapshot, TrailerController, TrailerPlaybackSource } from "./trailerPlayback.svelte";

  // The trailer's `PlatformPlayerSurface` (`useNativeController = false`, `PlayerResizeMode.Fit`).
  // Upstream plays it in libmpv; the port plays it in the WebView: a `<video>` for the video URL
  // and, for separate adaptive streams, an `<audio>` kept in step with it.
  let {
    source,
    playWhenReady,
    onControllerReady,
    onSnapshot,
    onError,
  }: {
    source: TrailerPlaybackSource;
    playWhenReady: boolean;
    onControllerReady: (controller: TrailerController) => void;
    onSnapshot: (snapshot: PlayerPlaybackSnapshot) => void;
    onError: (message: string) => void;
  } = $props();

  /** Audio drifting further than this from the video is moved back in step. */
  const MAX_AUDIO_DRIFT_SECONDS = 0.3;

  let video = $state<HTMLVideoElement | null>(null);
  let audio = $state<HTMLAudioElement | null>(null);
  let waiting = $state(true);
  let frame = 0;
  let last: PlayerPlaybackSnapshot | null = null;

  const controller: TrailerController = {
    play: () => void startPlayback(),
    pause: () => {
      video?.pause();
      audio?.pause();
    },
    seekTo: (positionMs) => {
      if (!video) return;
      video.currentTime = positionMs / 1000;
      if (audio) audio.currentTime = positionMs / 1000;
    },
  };

  async function startPlayback() {
    if (!video) return;
    try {
      if (audio) audio.currentTime = video.currentTime;
      await Promise.all([video.play(), audio?.play()]);
    } catch (error) {
      if (!(error instanceof DOMException && error.name === "AbortError")) {
        onError(error instanceof Error ? error.message : String(error));
      }
    }
  }

  function publish() {
    if (!video) return;
    const duration = Number.isFinite(video.duration) ? video.duration : 0;
    const loading = waiting || video.readyState < HTMLMediaElement.HAVE_FUTURE_DATA || video.seeking;
    const next: PlayerPlaybackSnapshot = {
      isLoading: loading,
      isPlaying: !video.paused && !video.ended && !loading,
      isEnded: video.ended,
      durationMs: Math.round(duration * 1000),
      positionMs: Math.round(video.currentTime * 1000),
    };
    if (
      !last ||
      last.isLoading !== next.isLoading ||
      last.isPlaying !== next.isPlaying ||
      last.isEnded !== next.isEnded ||
      last.durationMs !== next.durationMs ||
      last.positionMs !== next.positionMs
    ) {
      last = next;
      onSnapshot(next);
    }
    if (audio && !video.paused) {
      if (Math.abs(audio.currentTime - video.currentTime) > MAX_AUDIO_DRIFT_SECONDS) {
        audio.currentTime = video.currentTime;
      }
      if (audio.paused && !loading) void audio.play().catch(() => {});
    }
  }

  function tick() {
    publish();
    frame = requestAnimationFrame(tick);
  }

  function mediaError(element: HTMLMediaElement | null) {
    const error = element?.error;
    onError(error?.message || `media error ${error?.code ?? ""}`.trim());
  }

  $effect(() => {
    if (playWhenReady) controller.play();
    else controller.pause();
  });

  onMount(() => {
    onControllerReady(controller);
    frame = requestAnimationFrame(tick);
  });

  onDestroy(() => {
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
  src={source.videoUrl}
  preload="auto"
  playsinline
  disablepictureinpicture
  onwaiting={() => (waiting = true)}
  onplaying={() => (waiting = false)}
  oncanplay={() => (waiting = false)}
  onseeked={() => {
    if (audio && video) audio.currentTime = video.currentTime;
  }}
  onpause={() => audio?.pause()}
  onerror={() => mediaError(video)}
></video>
{#if source.audioUrl}
  <audio bind:this={audio} src={source.audioUrl} preload="auto" onerror={() => mediaError(audio)}></audio>
{/if}

<style>
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: #000;
  }
</style>
