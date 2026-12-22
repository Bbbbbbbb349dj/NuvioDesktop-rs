<script lang="ts">
  import HeroTrailerPlayerSurface from "../trailer/HeroTrailerPlayerSurface.svelte";
  import type { TrailerPlaybackSource } from "../trailer/trailerPlayback.svelte";

  // `HomePosterHoverTrailer`: the hover preview's (and the Home banner's) trailer over its
  // artwork, filling the frame, muted unless sound is on, from the chosen start second. It fades
  // in over 480 ms once its first frame is ready and out when it ends or fails, then unmounts.
  let {
    playbackSource,
    soundEnabled,
    startPositionSeconds,
    onFinished = () => {},
  }: {
    playbackSource: TrailerPlaybackSource | null;
    soundEnabled: boolean;
    startPositionSeconds: number;
    /** Called once the ended or failed trailer has faded out and unmounted. */
    onFinished?: () => void;
  } = $props();

  /** `HoverTrailerFadeDurationMillis`. */
  const FADE_MS = 480;

  let trailerReady = $state(false);
  let trailerFinished = $state(false);
  let playerMounted = $state(false);

  // `remember(videoUrl, audioUrl)`: a new source starts over.
  $effect.pre(() => {
    void playbackSource?.videoUrl;
    void playbackSource?.audioUrl;
    trailerReady = false;
    trailerFinished = false;
    playerMounted = playbackSource !== null;
  });

  $effect(() => {
    if (!(trailerFinished && playbackSource)) return;
    const timer = setTimeout(() => {
      playerMounted = false;
      onFinished();
    }, FADE_MS);
    return () => clearTimeout(timer);
  });
</script>

{#if playbackSource && playerMounted}
  <div class="trailer" style:opacity={trailerReady && !trailerFinished ? 1 : 0}>
    <!-- `HeroTrailerPlayerSurface`'s `key(sourceUrl, sourceAudioUrl, startPositionMillis)`: the
         URLs, not the object (a state proxy is a new object for the same source). -->
    {#key `${playbackSource.videoUrl}\n${playbackSource.audioUrl ?? ""}\n${startPositionSeconds}`}
      <HeroTrailerPlayerSurface
        videoUrl={playbackSource.videoUrl}
        audioUrl={playbackSource.audioUrl}
        playWhenReady={!trailerFinished}
        muted={!soundEnabled}
        startPositionMs={startPositionSeconds * 1_000}
        fillFrame
        onReady={() => {
          if (!trailerFinished) trailerReady = true;
        }}
        onEnded={() => {
          trailerReady = false;
          trailerFinished = true;
        }}
        onError={() => {
          trailerReady = false;
          trailerFinished = true;
        }}
      />
    {/key}
  </div>
{/if}

<style>
  /* `graphicsLayer { alpha = trailerAlpha }` with a 480 ms tween. */
  .trailer {
    position: absolute;
    inset: 0;
    overflow: hidden;
    transition: opacity 480ms cubic-bezier(0.4, 0, 0.2, 1);
    pointer-events: none;
  }
</style>
