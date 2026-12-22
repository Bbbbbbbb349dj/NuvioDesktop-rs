<script lang="ts">
  import { t } from "../i18n.svelte";

  import type { TraktCommentReview } from "../api";
  import Icon from "../Icon.svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";

  let {
    comment,
    currentIndex,
    totalCount,
    canGoBack,
    canGoForward,
    onPrevious,
    onNext,
    onDismiss,
  }: {
    comment: TraktCommentReview;
    currentIndex: number;
    totalCount: number;
    canGoBack: boolean;
    canGoForward: boolean;
    onPrevious: () => void;
    onNext: () => void;
    onDismiss: () => void;
  } = $props();

  // `CommentDetailSheet.kt`. `rememberSaveable(comment.id)`: the reveal belongs to the comment
  // on screen and starts hidden again whenever the sheet moves to another comment.
  let revealedId = $state<number | null>(null);
  let bodyEl = $state<HTMLDivElement | null>(null);

  const isSpoilerHidden = $derived(
    comment.hasSpoilerContent && revealedId !== comment.id,
  );

  $effect(() => {
    void comment.id;
    if (bodyEl) {
      bodyEl.scrollTop = 0;
    }
  });

  function revealSpoiler() {
    revealedId = comment.id;
  }

</script>

<NuvioModalBottomSheet label={comment.authorDisplayName} onDismissRequest={onDismiss}>
  <div class="comment-sheet">
    <div class="sheet-header">
      <div class="author-info">
        <div class="author-name">{comment.authorDisplayName}</div>
        {#if comment.authorUsername}
          <div class="author-handle">@{comment.authorUsername}</div>
        {/if}
      </div>

      <div class="pager">
        <button
          type="button"
          class="pager-btn"
          aria-label={t("action_previous")}
          disabled={!canGoBack}
          onclick={onPrevious}
        >
          <!-- Icons.AutoMirrored.Rounded.KeyboardArrowLeft: the exact mirror of KeyboardArrowRight. -->
          <Icon name="keyboardArrowRight" size={20} className="arrow-start" />
        </button>

        <span class="pager-count">{currentIndex + 1} / {totalCount}</span>

        <button
          type="button"
          class="pager-btn"
          aria-label={t("action_next")}
          disabled={!canGoForward}
          onclick={onNext}
        >
          <Icon name="keyboardArrowRight" size={20} className="arrow-end" />
        </button>
      </div>
    </div>

    {#if comment.review}
      <div class="review-chip-row">
        <span class="review-chip">{t("detail_comments_badge_review")}</span>
      </div>
    {/if}

    <div class="sheet-body" bind:this={bodyEl}>
      {#if isSpoilerHidden}
        <button type="button" class="spoiler-text-btn" onclick={revealSpoiler}>
          {t("detail_comments_spoiler_hidden_sheet")}
        </button>
      {:else}
        <p class="comment-full">{comment.comment}</p>
      {/if}
    </div>

    <div class="sheet-footer">
      <div class="footer-left">
        {#if comment.rating !== null}
          <span>{t("detail_comments_badge_rating", comment.rating)}</span>
        {/if}
        <span>{t("detail_comments_likes", comment.likes)}</span>
      </div>
      {#if comment.createdAt}
        <span class="footer-date">{comment.createdAt.slice(0, 10)}</span>
      {/if}
    </div>
  </div>
</NuvioModalBottomSheet>

<style>
  /* Column 20 dp from the sides and 32 dp above the bottom. */
  .comment-sheet {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0 20px 32px;
  }

  /* Row(SpaceBetween, CenterVertically): author column `weight(1f)`, then the pager. */
  .sheet-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .author-info {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  /* titleMedium (16 / 20), SemiBold, onSurface, one line with ellipsis. */
  .author-name {
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(20px * var(--nuvio-font-scale));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* bodySmall (12 / 16, 0.4 sp tracking), onSurfaceVariant. */
  .author-handle {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.4px * var(--nuvio-font-scale));
  }

  .pager {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 8px;
  }

  /* 36 dp circles on surfaceVariant (30 % when disabled), 20 dp arrows in onSurface (30 %). */
  .pager-btn {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    cursor: pointer;
  }

  /* `clickable` hover state layer: onSurface at 8 %. */
  :root:not([data-nav-active="true"]) .pager-btn:hover:not(:disabled) {
    background-image: linear-gradient(
      color-mix(in srgb, var(--nuvio-text) 8%, transparent),
      color-mix(in srgb, var(--nuvio-text) 8%, transparent)
    );
  }

  .pager-btn:disabled {
    background: color-mix(in srgb, var(--nuvio-surface-card) 30%, transparent);
    color: color-mix(in srgb, var(--nuvio-text) 30%, transparent);
    cursor: default;
  }

  /* AutoMirrored: Left is Right flipped; both flip again in RTL. */
  .pager-btn :global(.arrow-start) {
    transform: scaleX(-1);
  }

  :global(:root[dir="rtl"]) .pager-btn :global(.arrow-start) {
    transform: none;
  }

  :global(:root[dir="rtl"]) .pager-btn :global(.arrow-end) {
    transform: scaleX(-1);
  }

  /* labelMedium (12 / 14, SemiBold, 0.8 sp tracking), onSurfaceVariant. */
  .pager-count,
  .sheet-footer {
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(14px * var(--nuvio-font-scale));
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
  }

  .pager-count {
    white-space: nowrap;
  }

  .review-chip-row {
    margin-top: 12px;
  }

  /* `CommentDetailChip`: surfaceVariant pill, 12 × 5 dp, labelSmall (11 / 16, Medium, 0.5 sp
     tracking) onSurfaceVariant. */
  .review-chip {
    display: inline-flex;
    align-items: center;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    font-weight: 500;
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .sheet-body {
    flex: 0 1 auto;
    max-height: 55vh;
    margin-top: 16px;
    overflow-y: auto;
  }

  /* bodyLarge (15 sp) with a 24 sp line, onSurface; warning while the spoiler is hidden. Greedy
     line breaks like Compose, not the global `p { text-wrap: pretty }`. */
  .comment-full {
    margin: 0;
    text-wrap: wrap;
    color: var(--nuvio-text);
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    white-space: pre-wrap;
    word-break: break-word;
  }

  .spoiler-text-btn {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--nuvio-warning);
    font: inherit;
    font-size: calc(15px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    text-align: left;
    cursor: pointer;
  }

  /* Row(SpaceBetween): rating and likes 8 dp apart, then the date. */
  .sheet-footer {
    display: flex;
    justify-content: space-between;
    margin-top: 16px;
  }

  .footer-left {
    display: flex;
    gap: 8px;
  }
</style>
