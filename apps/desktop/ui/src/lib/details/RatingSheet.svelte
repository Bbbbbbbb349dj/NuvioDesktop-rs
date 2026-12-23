<script lang="ts">
  import { t } from "../i18n.svelte";

  import { trackingRate, type RatingMedia, type TrackingRatingState } from "../api";
  import DialogButton from "../dialog/DialogButton.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import { showToast } from "../toast/toast.svelte";
  import RatingStars from "./RatingStars.svelte";

  // `RatingSheet` + `RatingPanel`: "Your rating" (labelLarge, textSecondary), the title (titleLarge
  // SemiBold, two lines), the optional subtitle, then the score ("–" or the value at 56 / 60 over
  // "/10"), the stars, "Syncs to …" (bodySmall, textMuted) and Remove (when rated) / Save (when the
  // value changed). The result is a toast and the sheet closes.
  const MAX = 10;

  let {
    media,
    title,
    subtitle = null,
    ratingState,
    onDismiss,
    onSaved,
  }: {
    media: RatingMedia;
    title: string;
    subtitle?: string | null;
    ratingState: TrackingRatingState;
    onDismiss: () => void;
    onSaved?: (rating: number | null) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(Math.min(MAX, Math.max(0, Math.round(ratingState.rating ?? 0))));
  let saving = $state(false);
  const providerName = $derived(
    ratingState.provider === "SIMKL"
      ? t("tracking_source_simkl")
      : ratingState.provider === "MDBLIST"
        ? t("tracking_source_mdblist")
        : ratingState.provider === "TRAKT"
          ? t("source_trakt")
          : "",
  );

  async function submit(rating: number | null) {
    saving = true;
    let saved = false;
    try {
      saved = await trackingRate(media, rating);
    } catch (failure) {
      console.warn("rating failed", failure);
    } finally {
      saving = false;
    }
    if (saved) {
      showToast(rating === null ? t("rating_removed") : t("rating_saved"));
      onSaved?.(rating);
    } else {
      showToast(t("rating_failed", providerName));
    }
    onDismiss();
  }
</script>

<NuvioModalBottomSheet label={t("rating_your_rating")} onDismissRequest={onDismiss}>
  <div class="sheet">
    <span class="eyebrow">{t("rating_your_rating")}</span>
    <h3 class="title">{title}</h3>
    {#if subtitle}
      <span class="subtitle">{subtitle}</span>
    {/if}
    <div class="panel">
      <div class="score">
        <span class="score-value" class:empty={value === 0}>{value > 0 ? value : "–"}</span>
        <span class="score-max">/{MAX}</span>
      </div>
      <RatingStars {value} onValueChange={(next) => (value = next)} />
      <p class="syncs">{t("rating_syncs_to", providerName)}</p>
      <div class="actions">
        {#if ratingState.rating !== null}
          <DialogButton text={t("action_remove")} enabled={!saving} onclick={() => void submit(null)} />
        {/if}
        <DialogButton
          text={t("action_save")}
          style="primary"
          enabled={value > 0 && value !== ratingState.rating}
          loading={saving}
          onclick={() => void submit(value)}
        />
      </div>
    </div>
  </div>
</NuvioModalBottomSheet>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 12px 0 16px;
  }

  /* labelLarge in textSecondary. */
  .eyebrow {
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  /* titleLarge SemiBold, centred, two lines; 6 dp below the eyebrow. */
  .title {
    display: -webkit-box;
    margin: 6px 24px 0;
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(18px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
    text-align: center;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  /* bodyMedium in textSecondary, one line. */
  .subtitle {
    max-width: calc(100% - 48px);
    overflow: hidden;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 100%;
    margin-top: 20px;
    padding: 0 24px;
  }

  .score {
    display: flex;
    align-items: flex-end;
  }

  /* displayMedium at 56 / 60: Bold when set, Light for "–" in textMuted. */
  .score-value {
    color: var(--nuvio-text);
    font-size: calc(56px * var(--nuvio-font-scale));
    line-height: calc(60px * var(--nuvio-font-scale));
    font-weight: 700;
    transition: color 200ms;
  }

  .score-value.empty {
    color: var(--nuvio-text-muted);
    font-weight: 300;
  }

  /* titleMedium SemiBold in textMuted, 4 dp in, 10 dp up. */
  .score-max {
    padding: 0 0 10px 4px;
    color: var(--nuvio-text-muted);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .panel :global(.stars) {
    margin-top: 16px;
  }

  /* Material `bodySmall` (default font, 12 / 16, 0.4 sp) in textMuted, 16 dp below the stars. */
  .syncs {
    margin: 16px 0 0;
    color: var(--nuvio-text-muted);
    font-family: system-ui, sans-serif;
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
    text-align: center;
  }

  .actions {
    display: flex;
    gap: 10px;
    width: 100%;
    margin-top: 24px;
  }

  .actions > :global(*) {
    flex: 1 1 0;
  }
</style>
