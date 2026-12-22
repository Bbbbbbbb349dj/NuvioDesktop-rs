<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../i18n.svelte";
  import Icon from "../Icon.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import {
    playbackAvailability,
    shuffleSheetBegin,
    shuffleSheetPick,
    type EpisodeShuffleSettings,
    type MetaDetails,
    type MetaVideo,
    type ShuffleSheetData,
    type ShuffleSheetPick,
  } from "../api";

  // `EpisodeShuffleSheet`: choose Unwatched or All, preview a random episode, shuffle again or
  // play it. Saving the settings before playing is done by the parent (`rememberShuffleSave`).
  let {
    meta,
    settings,
    blurUnwatchedEpisodes = false,
    onSave,
    onPlay,
    onPlayManually,
    onStartFromBeginning,
    onDismiss,
  }: {
    meta: MetaDetails;
    settings: EpisodeShuffleSettings;
    blurUnwatchedEpisodes?: boolean;
    onSave: (settings: EpisodeShuffleSettings, profileId: number) => Promise<boolean>;
    onPlay: (video: MetaVideo) => void;
    onPlayManually?: (video: MetaVideo) => void;
    onStartFromBeginning: (video: MetaVideo) => void;
    onDismiss: () => void;
  } = $props();

  let data = $state<ShuffleSheetData | null>(null);
  let profileId = $state<number | null>(null);
  // svelte-ignore state_referenced_locally
  let includeWatched = $state(settings.includeWatched);
  let preview = $state<ShuffleSheetPick | null>(null);
  let starting = $state(false);
  let availability = $state({ canStream: true, canPlay: true });
  let availabilityGeneration = 0;

  onMount(() => {
    void shuffleSheetBegin(meta)
      .then((loaded) => {
        data = loaded;
        profileId = loaded.profileId;
      })
      .catch((failure) => console.warn("shuffle sheet failed", failure));
  });

  const allCount = $derived(data?.allCount ?? 0);
  const unwatchedCount = $derived(data?.unwatchedCount ?? 0);
  const countFor = (include: boolean) => (include ? allCount : unwatchedCount);

  $effect(() => {
    const current = preview;
    if (!current) return;
    const video = current.video;
    const generation = ++availabilityGeneration;
    void playbackAvailability(
      meta.type,
      video.id,
      meta.id,
      meta.type,
      video.season,
      video.episode,
    )
      .then((result) => {
        if (generation === availabilityGeneration) availability = result;
      })
      .catch(() => {
        if (generation === availabilityGeneration) {
          availability = { canStream: true, canPlay: true };
        }
      });
  });

  async function choose(include: boolean) {
    includeWatched = include;
    preview = await shuffleSheetPick(meta, include).catch(() => null);
  }

  async function again() {
    preview = await shuffleSheetPick(meta, includeWatched).catch(() => null);
  }

  async function play(action: (video: MetaVideo) => void) {
    if (!preview || starting || profileId === null) return;
    starting = true;
    const saved = await onSave(
      { enabled: true, includeWatched },
      profileId,
    );
    if (saved) {
      const video = preview.video;
      onDismiss();
      action(video);
    } else {
      starting = false;
    }
  }
</script>

<NuvioModalBottomSheet label={t("random_episode_title")} onDismissRequest={() => !starting && onDismiss()}>
  <div class="sheet">
    <div class="header">
      {#if preview}
        <button type="button" class="back" aria-label={t("action_back")} disabled={starting} onclick={() => (preview = null)}>
          <Icon name="arrowBack" size={22} />
        </button>
      {/if}
      <div class="titles">
        <div class="title">{t("random_episode_title")}</div>
        <div class="show">{meta.name}</div>
      </div>
    </div>

    {#if !preview}
      <p class="lead">{t("shuffle_choose_episodes")}</p>
      {#if !data}
        <p class="muted">{t("random_episode_loading")}</p>
      {:else if allCount === 0}
        <p class="muted">{t("random_episode_empty_subtitle")}</p>
      {:else}
        <button type="button" class="outlined" disabled={unwatchedCount === 0} onclick={() => void choose(false)}>
          {t("random_episode_unwatched")}
        </button>
        <button type="button" class="outlined" onclick={() => void choose(true)}>
          {t("random_episode_include_watched")}
        </button>
        {#if unwatchedCount === 0}
          <p class="muted">{t("random_episode_caught_up")}</p>
        {/if}
      {/if}
    {:else}
      {@const watched = preview.watched}
      {@const hidden = blurUnwatchedEpisodes && !watched}
      <div class="artwork">
        {#if !hidden && preview.video.thumbnail?.trim()}
          <img src={preview.video.thumbnail} alt="" />
        {:else}
          <div class="artwork-placeholder">
            <Icon name={hidden ? "visibilityOff" : "shuffle"} size={32} />
            {#if hidden}<span>{t("shuffle_artwork_hidden")}</span>{/if}
          </div>
        {/if}
        <span class="artwork-badge">{watched ? t("episodes_cd_watched") : t("shuffle_unwatched")}</span>
      </div>
      <div class="muted small">
        {includeWatched ? t("random_episode_include_watched") : t("random_episode_unwatched")}
      </div>
      <div class="preview-label">{t("shuffle_preview_title")}</div>
      {#if preview.video.season !== null && preview.video.episode !== null}
        <div class="muted">{t("streams_episode_badge", preview.video.season, preview.video.episode)}</div>
      {/if}
      <div class="episode-title">{preview.video.title}</div>
      {#if preview.video.overview?.trim()}
        <p class="overview">{preview.video.overview}</p>
      {/if}
      <button
        type="button"
        class="primary"
        disabled={starting || !availability.canPlay}
        onclick={() => void play(onPlay)}
      >
        {starting
          ? t("shuffle_starting")
          : !availability.canPlay
            ? t("playback_unavailable")
            : preview.resume
              ? t("action_resume")
              : t("shuffle_play_episode")}
      </button>
      {#if countFor(includeWatched) > 1}
        <button type="button" class="outlined" disabled={starting} onclick={() => void again()}>
          <Icon name="shuffle" size={18} />
          <span>{t("shuffle_again")}</span>
        </button>
      {:else}
        <p class="muted small">{t("shuffle_only_episode")}</p>
      {/if}
      {#if onPlayManually && availability.canStream}
        <button type="button" class="text" disabled={starting} onclick={() => void play(onPlayManually)}>
          {t("play_manually")}
        </button>
      {/if}
      {#if preview.resume}
        <button
          type="button"
          class="text"
          disabled={starting || !availability.canPlay}
          onclick={() => void play(onStartFromBeginning)}
        >
          {t("cw_action_start_from_beginning")}
        </button>
      {/if}
    {/if}
  </div>
</NuvioModalBottomSheet>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 0 20px 20px;
    overflow-y: auto;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .back {
    display: grid;
    place-items: center;
    padding: 8px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }
  .titles {
    min-width: 0;
  }
  .title {
    font-size: calc(22px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .show,
  .muted {
    color: var(--nuvio-text-secondary);
  }
  .show {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .lead {
    margin: 0;
    font-size: calc(16px * var(--nuvio-font-scale));
  }
  .small {
    font-size: calc(12px * var(--nuvio-font-scale));
  }
  button {
    font: inherit;
    cursor: pointer;
  }
  .outlined,
  .primary,
  .text {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    min-height: 48px;
    border-radius: 999px;
  }
  .outlined {
    border: 1px solid var(--nuvio-border-strong, var(--nuvio-border));
    background: transparent;
    color: var(--nuvio-text);
  }
  .primary {
    border: 0;
    background: var(--nuvio-accent);
    color: var(--nuvio-on-accent);
    font-weight: 600;
  }
  .text {
    border: 0;
    background: transparent;
    color: var(--nuvio-accent);
  }
  button:disabled {
    opacity: 0.38;
    cursor: default;
  }
  .primary:disabled {
    background: color-mix(in srgb, var(--nuvio-accent) 38%, transparent);
    color: color-mix(in srgb, var(--nuvio-on-accent) 38%, transparent);
    opacity: 1;
  }
  .artwork {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 16px;
    background: var(--nuvio-surface-variant, var(--nuvio-surface));
  }
  .artwork img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .artwork-placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 100%;
    color: var(--nuvio-text-secondary);
  }
  .artwork-badge {
    position: absolute;
    bottom: 12px;
    left: 12px;
    padding: 5px 10px;
    border-radius: 6px;
    background: rgb(0 0 0 / 80%);
    color: #fff;
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .preview-label {
    color: var(--nuvio-accent);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
  }
  .episode-title {
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(28px * var(--nuvio-font-scale));
  }
  .overview {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    -webkit-box-orient: vertical;
    line-clamp: 4;
    -webkit-line-clamp: 4;
  }
</style>
