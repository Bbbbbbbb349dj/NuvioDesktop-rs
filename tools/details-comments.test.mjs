// Static guard for the Details comments row and sheet (audit "Details comments (visual)",
// 2026-12-17, DC-01..DC-09) against upstream 9419c682c:
//   - `DetailCommentsSection.kt` `CommentCard`: 340 × 210 dp (LazyRow items have unbounded width,
//     so `BoxWithConstraints` takes the >= 720 dp branch), 16 dp corners and padding, 8 dp apart,
//     surfaceVariant at 50 %, body bodyMedium 20 sp line with `maxLines = 5` +
//     `weight(1f, fill = false)` (4 lines when the Review chip takes room), rating + likes in
//     one labelMedium row, row `spacedBy(12.dp)` bled to the page edges.
//   - `CommentDetailSheet.kt`: localized rating/likes, onSurfaceVariant labels, surfaceVariant
//     pager and chip, bodyLarge 15 sp / 24 sp text.
//   - Loading / error / pagination (`DetailCommentsSection.kt:62-149, 275-300`,
//     `MetaDetailsScreen.kt:384-416, 1459-1488, 2616`).
// The Chromium measurement lives in tools/review-comments-chromium.mjs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const details = join(root, "apps/desktop/ui/src/lib/details");
const section = readFileSync(join(details, "DetailCommentsSection.svelte"), "utf8");
const sheet = readFileSync(join(details, "CommentDetailSheet.svelte"), "utf8");
const view = readFileSync(join(root, "apps/desktop/ui/src/views/DetailsView.svelte"), "utf8");

function rule(source, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = new RegExp(`(?:^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`).exec(source);
  assert.ok(match, `missing CSS rule ${selector}`);
  return match[1];
}

function has(body, declaration) {
  return body
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .split(";")
    .some((part) => part.replace(/\s+/g, " ").trim() === declaration);
}

test("comment cards keep the fixed 340 x 210 size inside the flex shelf row", () => {
  const card = rule(section, ".comment-card");
  // ShelfRow's `.shelf-scroll` is `display: flex`: without `flex: none` the cards shrink to
  // their content (87-246 px wide in Chromium before the fix).
  for (const declaration of [
    "flex: none",
    "width: 340px",
    "height: 210px",
    "padding: 16px",
    "gap: 8px",
    "border-radius: 16px",
    "background: color-mix(in srgb, var(--nuvio-surface-card) 50%, transparent)",
  ]) {
    assert.ok(has(card, declaration), `.comment-card needs ${declaration}`);
  }
  assert.doesNotMatch(section, /grid-auto-columns|cursor:\s*grab/, "no invented grid rail");
});

test("comment row is a 12 dp ShelfRow bled to the page edges without a scrollbar", () => {
  const row = /<ShelfRow\b([^>]*)>/s.exec(section)?.[1] ?? "";
  assert.match(row, /rowClass="comments-rail"/);
  assert.match(row, /padX=\{pagePadding\}/);
  assert.match(row, /rowStyle=\{`gap:12px;margin:0 -\$\{pagePadding\}px`\}/);
  assert.doesNotMatch(row, /showScrollbar/, "62706e3 removed the scrollbar on purpose");
  assert.match(view, /<DetailCommentsSection\b[\s\S]*?\{pagePadding\}\s*\/>/);
});

test("comment body clamps to the lines that fit, greedy wrap", () => {
  const body = rule(section, ".comment-body");
  for (const declaration of [
    "--comment-body-lines: 5",
    "-webkit-line-clamp: var(--comment-body-lines)",
    "max-height: calc(var(--comment-body-lines) * 20px * var(--nuvio-font-scale))",
    "line-height: calc(20px * var(--nuvio-font-scale))",
    "font-size: calc(14px * var(--nuvio-font-scale))",
    "color: var(--nuvio-text-muted)",
    "align-self: stretch",
    "text-wrap: wrap",
  ]) {
    assert.ok(has(body, declaration), `.comment-body needs ${declaration}`);
  }
  assert.ok(has(rule(section, ".has-chip .comment-body"), "--comment-body-lines: 4"));
  assert.match(section, /class:has-chip=\{item\.review\}/);
  assert.ok(has(rule(section, ".comment-body.spoiler"), "color: var(--nuvio-warning)"));
});

test("rating and likes stay on one labelMedium line", () => {
  const footer = rule(section, ".comment-footer");
  for (const declaration of [
    "white-space: nowrap",
    "font-size: calc(12px * var(--nuvio-font-scale))",
    "line-height: calc(14px * var(--nuvio-font-scale))",
    "font-weight: 600",
    "letter-spacing: calc(0.8px * var(--nuvio-font-scale))",
    "color: color-mix(in srgb, var(--nuvio-text-muted) 70%, transparent)",
  ]) {
    assert.ok(has(footer, declaration), `.comment-footer needs ${declaration}`);
  }
  const chip = rule(section, ".review-chip");
  for (const declaration of ["padding: 4px 10px", "line-height: calc(16px * var(--nuvio-font-scale))", "background: var(--nuvio-surface-card)"]) {
    assert.ok(has(chip, declaration), `.review-chip needs ${declaration}`);
  }
});

test("comment sheet uses the localized strings and upstream colours", () => {
  assert.match(sheet, /t\("detail_comments_badge_rating", comment\.rating\)/);
  assert.match(sheet, /t\("detail_comments_likes", comment\.likes\)/);
  assert.doesNotMatch(sheet, /\} likes</, "no hard-coded English likes");
  assert.doesNotMatch(sheet, /nuvio-text-secondary|rgb\(255 255 255/, "onSurfaceVariant / surfaceVariant only");
  assert.ok(has(rule(sheet, ".comment-full"), "font-size: calc(15px * var(--nuvio-font-scale))"));
  assert.ok(has(rule(sheet, ".pager-btn"), "background: var(--nuvio-surface-card)"));
  assert.match(sheet, /revealedId !== comment\.id/, "spoiler reveal resets per comment");
});

test("loading skeleton, error with Retry and pagination follow upstream", () => {
  // Three loading cards in a plain drag-scroll row, one more while the next page loads.
  assert.match(section, /\{#each \[0, 1, 2\] as index \(index\)\}\s*\{@render loadingCard\(\)\}/);
  assert.match(section, /\{#if isLoadingMore\}\s*\{@render loadingCard\(\)\}/);
  const loading = rule(section, ".loading-card");
  for (const declaration of ["width: 340px", "height: 210px", "padding: 16px", "gap: 10px", "background: #1d1b20"]) {
    assert.ok(has(loading, declaration), `.loading-card needs ${declaration}`);
  }
  assert.match(section, /class="comments-retry" onclick=\{onRetry\}>\{t\("action_retry"\)\}/);
  assert.match(section, /t\("detail_comments_empty"\)/);
  // `lastVisibleIndex >= totalItems - 3`, only on a change to true.
  assert.match(section, /canLoadMore && !isLoadingMore && totalItems > 0 && lastVisibleIndex >= totalItems - 3/);
  assert.match(section, /if \(next && !lastShouldLoadMore\) onLoadMore\(\)/);

  // `shouldShowComments` and the section gate.
  assert.match(view, /!!traktAuth\?\.commentsEnabled &&\s*traktAuth\.mode === "CONNECTED"/);
  assert.match(view, /shouldShowComments &&\s*\(isCommentsLoading \|\| traktComments\.length > 0 \|\| !!commentsError\?\.trim\(\)\)/);
  assert.match(view, /\{#if sectionHasContent\("COMMENTS", meta\)\}/);
  assert.match(view, /if \(id === null \|\| type === null \|\| !show \|\| !allowed\) return;/, "fetched after deferredMetaWorkAllowed");
  assert.match(view, /traktCommentsFetch\(current\.type, current\.id, commentsCurrentPage \+ 1\)/);
  // Dedup and `canLoadMore` live in `commentsPaging.ts` (tools/details-comments-paging.test.mjs).
  assert.match(view, /appendCommentsPage\(/);
  assert.match(view, /canLoadMore=\{canLoadMoreComments\(/);
  assert.match(view, /t\("details_comments_load_failed"\)/);
});
