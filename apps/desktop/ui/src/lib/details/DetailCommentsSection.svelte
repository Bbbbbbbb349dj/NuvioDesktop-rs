<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../i18n.svelte";

  import type { TraktCommentReview } from "../api";
  import { desktopDragScroll } from "../desktopDragScroll";
  import ShelfRow from "../ShelfRow.svelte";
  import CommentDetailSheet from "./CommentDetailSheet.svelte";

  // `DetailCommentsSection.kt`. The row is a `ShelfRow` bled to the page edges by
  // `nuvioHorizontalScrollBleed(horizontalScrollPadding)` with the same content padding, so the
  // first card lines up with the title and the cards scroll under the page padding.
  let {
    comments,
    isLoading = false,
    isLoadingMore = false,
    canLoadMore = false,
    error = null,
    onRetry = () => {},
    onLoadMore = () => {},
    showHeader = true,
    pagePadding = 0,
  }: {
    comments: TraktCommentReview[];
    isLoading?: boolean;
    isLoadingMore?: boolean;
    canLoadMore?: boolean;
    error?: string | null;
    onRetry?: () => void;
    onLoadMore?: () => void;
    showHeader?: boolean;
    /** `horizontalScrollPadding` (`contentHorizontalPadding` of the details page). */
    pagePadding?: number;
  } = $props();

  const hasError = $derived(!!error?.trim());
  let rowElement = $state<HTMLDivElement | null>(null);

  // The `snapshotFlow` of `DetailCommentsSection.kt:62-73`: ask for the next page when the last
  // visible item (the loading card included) is within 3 of the end. `distinctUntilChanged`
  // fires only on a change to true, and the flow restarts whenever its keys change.
  let lastShouldLoadMore = false;

  function shouldLoadMore(): boolean {
    const row = rowElement;
    if (!row) return false;
    const items = Array.from(row.children);
    const totalItems = items.length;
    const viewport = row.getBoundingClientRect();
    let lastVisibleIndex = -1;
    items.forEach((item, index) => {
      const rect = item.getBoundingClientRect();
      if (rect.right > viewport.left && rect.left < viewport.right) lastVisibleIndex = index;
    });
    return canLoadMore && !isLoadingMore && totalItems > 0 && lastVisibleIndex >= totalItems - 3;
  }

  function checkLoadMore() {
    if (isLoading || hasError) return;
    const next = shouldLoadMore();
    if (next && !lastShouldLoadMore) onLoadMore();
    lastShouldLoadMore = next;
  }

  $effect(() => {
    void comments.length;
    void canLoadMore;
    void isLoadingMore;
    void rowElement;
    if (isLoading || hasError) return;
    lastShouldLoadMore = false;
    void tick().then(checkLoadMore);
  });

  let selectedIndex = $state<number | null>(null);

  const selectedComment = $derived(
    selectedIndex !== null && selectedIndex >= 0 && selectedIndex < comments.length
      ? comments[selectedIndex]
      : null,
  );

  function openComment(index: number) {
    selectedIndex = index;
  }

  function closeComment() {
    selectedIndex = null;
  }

  function showPrevious() {
    if (selectedIndex !== null && selectedIndex > 0) {
      selectedIndex -= 1;
    }
  }

  function showNext() {
    if (selectedIndex !== null && selectedIndex < comments.length - 1) {
      selectedIndex += 1;
    }
  }
</script>

<!-- `DetailsView` shows the section only while loading, with comments or with an error
     (`MetaDetailsScreen.kt:2616`). -->
<div class="comments-wrap">
  {#if showHeader}
    <h2 class="comments-title">{t("detail_comments_title")}</h2>
  {/if}
  {#if isLoading}
    <!-- A plain `LazyRow` with drag scroll (no shelf arrows) and three loading cards. -->
    <div
      class="comments-loading-rail"
      style={`margin:0 -${pagePadding}px;padding-inline:${pagePadding}px`}
      use:desktopDragScroll
    >
      {#each [0, 1, 2] as index (index)}
        {@render loadingCard()}
      {/each}
    </div>
  {:else if hasError}
    <div class="comments-error">
      <p class="comments-message">{error}</p>
      <button type="button" class="comments-retry" onclick={onRetry}>{t("action_retry")}</button>
    </div>
  {:else if comments.length === 0}
    <p class="comments-message">{t("detail_comments_empty")}</p>
  {:else}
    <ShelfRow
      rowClass="comments-rail"
      padX={pagePadding}
      rowStyle={`gap:12px;margin:0 -${pagePadding}px`}
      bind:rowElement
      onscroll={checkLoadMore}
    >
      {#each comments as item, index (item.id)}
        <button
          type="button"
          class="comment-card"
          class:has-chip={item.review}
          onclick={() => openComment(index)}
        >
          <span class="author-name">{item.authorDisplayName}</span>

          {#if item.review}
            <span class="review-chip">{t("detail_comments_badge_review")}</span>
          {/if}

          <p class="comment-body" class:spoiler={item.hasSpoilerContent}>
            {item.hasSpoilerContent ? t("detail_comments_spoiler_card") : item.comment}
          </p>

          <div class="comment-footer">
            {#if item.rating !== null}
              <span>{t("detail_comments_badge_rating", item.rating)}</span>
            {/if}
            <span>{t("detail_comments_likes", item.likes)}</span>
          </div>
        </button>
      {/each}
      {#if isLoadingMore}
        {@render loadingCard()}
      {/if}
    </ShelfRow>
  {/if}
</div>

<!-- `LoadingCommentCard`: 340 × 210 on surfaceContainerLow, 16 dp corners and padding, skeleton
     blocks 10 dp apart (96 × 14, a 6 dp spacer, full, 94 %, 68 % × 12, then 64 × 10 at the
     bottom). -->
{#snippet loadingCard()}
  <div class="loading-card" aria-hidden="true">
    <span class="skeleton bone" style="width:96px;height:14px"></span>
    <span class="bone-spacer"></span>
    <span class="skeleton bone" style="width:100%;height:12px"></span>
    <span class="skeleton bone" style="width:94%;height:12px"></span>
    <span class="skeleton bone" style="width:68%;height:12px"></span>
    <span class="bone-fill"></span>
    <span class="skeleton bone" style="width:64px;height:10px"></span>
  </div>
{/snippet}

{#if selectedComment && selectedIndex !== null}
  <CommentDetailSheet
    comment={selectedComment}
    currentIndex={selectedIndex}
    totalCount={comments.length}
    canGoBack={selectedIndex > 0}
    canGoForward={selectedIndex < comments.length - 1}
    onPrevious={showPrevious}
    onNext={showNext}
    onDismiss={closeComment}
  />
{/if}

<style>
  /* Header, then a 12 dp spacer. */
  .comments-wrap {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* `CommentsHeader`: titleLarge (24 sp line) at 22 sp (>= 720 dp), SemiBold, onBackground. */
  .comments-title {
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(22px * var(--nuvio-font-scale));
    line-height: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .comments-loading-rail {
    display: flex;
    gap: 12px;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }

  .comments-loading-rail::-webkit-scrollbar {
    display: none;
  }

  .loading-card {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 340px;
    height: 210px;
    padding: 16px;
    border-radius: 16px;
    /* surfaceContainerLow (Material 3 dark default, not set by the Nuvio scheme). */
    background: #1d1b20;
  }

  /* `SkeletonBlock`: 6 dp corners. */
  .bone {
    flex: none;
    display: block;
    border-radius: 6px;
  }

  .bone-spacer {
    flex: none;
    height: 6px;
  }

  .bone-fill {
    flex: 1;
  }

  /* Error: the message (bodyMedium, onSurfaceVariant) and a Retry `Button` on surfaceVariant
     with onSurface text, 10 dp apart. Empty: the same message style. */
  .comments-error {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }

  .comments-message {
    margin: 0;
    text-wrap: wrap;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* Material 3 `Button`: 40 dp high, 24 × 8 dp padding, pill, labelLarge (14 / 18 SemiBold). */
  .comments-retry {
    min-height: 40px;
    padding: 8px 24px;
    border: 0;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text);
    font: inherit;
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(18px * var(--nuvio-font-scale));
    cursor: pointer;
  }

  /* `clickable` hover state layer: onSurface at 8 %. */
  :root:not([data-nav-active="true"]) .comments-retry:hover {
    background-image: linear-gradient(
      color-mix(in srgb, var(--nuvio-text) 8%, transparent),
      color-mix(in srgb, var(--nuvio-text) 8%, transparent)
    );
  }

  /* `CommentCard`: 340 × 210 dp (a LazyRow item has unbounded width, so `BoxWithConstraints`
     always takes the >= 720 dp branch), 16 dp corners, surfaceVariant at 50 %, 16 dp padding,
     items 8 dp apart. `flex: none` keeps the fixed width inside the flex row. */
  .comment-card {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    width: 340px;
    height: 210px;
    padding: 16px;
    border: 0;
    border-radius: 16px;
    background: color-mix(in srgb, var(--nuvio-surface-card) 50%, transparent);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
  }

  /* `clickable` hover state layer: onSurface at 8 %. */
  :root:not([data-nav-active="true"]) .comment-card:hover {
    background-image: linear-gradient(
      color-mix(in srgb, var(--nuvio-text) 8%, transparent),
      color-mix(in srgb, var(--nuvio-text) 8%, transparent)
    );
  }

  .comment-card:focus-visible {
    outline: 2px solid var(--nuvio-text);
    outline-offset: 2px;
  }

  /* titleSmall (14 / 20, 0.1 sp tracking), SemiBold, onSurface, one line with ellipsis. */
  .author-name {
    flex: none;
    max-width: 100%;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(20px * var(--nuvio-font-scale));
    letter-spacing: calc(0.1px * var(--nuvio-font-scale));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* `CommentChip`: surfaceVariant pill, 10 × 4 dp, labelSmall (11 / 16, Medium, 0.5 sp
     tracking) onSurfaceVariant. */
  .review-chip {
    flex: none;
    display: inline-flex;
    align-items: center;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--nuvio-surface-card);
    color: var(--nuvio-text-muted);
    font-size: calc(11px * var(--nuvio-font-scale));
    font-weight: 500;
    line-height: calc(16px * var(--nuvio-font-scale));
    letter-spacing: calc(0.5px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  /* bodyMedium with a 20 sp line, onSurfaceVariant, `maxLines = 5` with ellipsis and
     `weight(1f, fill = false)`: the body gets what is left of the 178 dp inner height and Compose
     ellipsizes the last line that fits. Without the chip that is 128 dp (5 lines); the chip
     takes 32 dp more, leaving 96 dp (4 lines). Stretched to the 308 dp content width: a
     line-clamped box would otherwise shrink-wrap and break lines early. Compose breaks lines
     greedily, so the global `p { text-wrap: pretty }` is turned off here. */
  .comment-body {
    --comment-body-lines: 5;
    flex: 0 1 auto;
    align-self: stretch;
    min-height: 0;
    margin: 0;
    color: var(--nuvio-text-muted);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
    display: -webkit-box;
    -webkit-line-clamp: var(--comment-body-lines);
    line-clamp: var(--comment-body-lines);
    -webkit-box-orient: vertical;
    max-height: calc(var(--comment-body-lines) * 20px * var(--nuvio-font-scale));
    overflow: hidden;
    overflow-wrap: anywhere;
    text-wrap: wrap;
  }

  .has-chip .comment-body {
    --comment-body-lines: 4;
  }

  /* `MaterialTheme.nuvio.colors.warning`. */
  .comment-body.spoiler {
    color: var(--nuvio-warning);
  }

  /* Rating and likes: a Row 8 dp apart, labelMedium (12 / 14, SemiBold, 0.8 sp tracking),
     onSurfaceVariant at 70 %, one line each (likes ellipsized). */
  .comment-footer {
    flex: none;
    display: flex;
    gap: 8px;
    max-width: 100%;
    color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent);
    font-size: calc(12px * var(--nuvio-font-scale));
    font-weight: 600;
    line-height: calc(14px * var(--nuvio-font-scale));
    letter-spacing: calc(0.8px * var(--nuvio-font-scale));
    white-space: nowrap;
  }

  .comment-footer span {
    flex: none;
  }

  .comment-footer span:last-child {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
