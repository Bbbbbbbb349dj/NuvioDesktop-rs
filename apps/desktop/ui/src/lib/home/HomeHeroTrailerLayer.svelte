<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import type { MetaPreview } from "../api";
  import type { TrailerPlaybackSource } from "../trailer/trailerPlayback.svelte";
  import HomePosterHoverTrailer from "./HomePosterHoverTrailer.svelte";
  import { HERO_TRAILER_START_DELAY_MS, homeHeroTrailerSources } from "./homeHeroTrailer.svelte";

  // `HomeHeroTrailerLayer`: the settled banner title's trailer over its backdrop, under the
  // fades. The host mounts it only while banner trailers are on and keys it on the title
  // (`remember(item.type, item.id)`), so each title starts from its cached source. The trailer is
  // dropped as soon as `canPlay` goes false (banner paged, scrolled mostly out of view, or its
  // screen covered). While one title plays, the next title's trailer is looked up so it can start
  // without the lookup wait.
  let {
    item,
    nextItem,
    canPlay,
    muted,
    onActiveChange,
    onPlayingChange,
  }: {
    item: MetaPreview;
    nextItem: MetaPreview;
    canPlay: boolean;
    muted: boolean;
    onActiveChange: (active: boolean) => void;
    onPlayingChange: (playing: boolean) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let source = $state<TrailerPlaybackSource | null>(homeHeroTrailerSources.cached(item));
  let resolving = $state(false);
  let finished = $state(false);

  // `LaunchedEffect(item.type, item.id, canPlay)`: keyed on `canPlay` alone (the host keys the
  // layer on the title); cancelled when it changes or the layer goes, and a lookup that finishes
  // after that is dropped.
  $effect(() => {
    if (!canPlay) return;
    return untrack(() => {
      if (finished) return;
      let cancelled = false;
      let timer: ReturnType<typeof setTimeout> | undefined;
      const isCancelled = () => cancelled;
      const lookUpNext = () => {
        if (nextItem.id !== item.id || nextItem.type !== item.type) {
          void homeHeroTrailerSources.resolve(nextItem, isCancelled);
        }
      };
      if (source === null) {
        timer = setTimeout(() => {
          resolving = true;
          void homeHeroTrailerSources.resolve(item, isCancelled).then((resolved) => {
            if (cancelled) return;
            resolving = false;
            source = resolved;
            if (resolved === null) finished = true;
            lookUpNext();
          });
        }, HERO_TRAILER_START_DELAY_MS);
      } else {
        lookUpNext();
      }
      return () => {
        cancelled = true;
        clearTimeout(timer);
        // `finally { resolving = false }`.
        resolving = false;
      };
    });
  });

  const active = $derived(canPlay && !finished && (resolving || source !== null));
  const playing = $derived(canPlay && !finished && source !== null);
  $effect(() => onActiveChange(active));
  $effect(() => onPlayingChange(playing));

  // `DisposableEffect(Unit) { onDispose { … } }`.
  onDestroy(() => {
    onActiveChange(false);
    onPlayingChange(false);
  });
</script>

{#if canPlay && !finished}
  <HomePosterHoverTrailer
    playbackSource={source}
    soundEnabled={!muted}
    startPositionSeconds={0}
    onFinished={() => (finished = true)}
  />
{/if}
