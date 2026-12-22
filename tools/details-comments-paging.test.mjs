// Details comments paging (review RDC-01, 2026-12-18): `canLoadMore` comes from the page that
// `trakt_comments_fetch` returns, not from a fixture of the section. The cases are the shared
// vector whose Trakt responses (with and without `X-Pagination-*` headers) the Rust test
// `trakt::tests::comments_pages_follow_the_shared_vector` turns into these exact pages.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  appendCommentsPage,
  canLoadMoreComments,
  firstCommentsPage,
} from "../apps/desktop/ui/src/lib/details/commentsPaging.ts";

const vector = JSON.parse(readFileSync(new URL("./trakt-comments-page-vector.json", import.meta.url), "utf8"));
const view = readFileSync(new URL("../apps/desktop/ui/src/views/DetailsView.svelte", import.meta.url), "utf8");

const pageOf = (expected) => ({
  items: expected.itemIds.map((id) => ({ id })),
  currentPage: expected.currentPage,
  pageCount: expected.pageCount,
});

test("canLoadMoreFollowsThePageCountTheShellReturns", () => {
  for (const testCase of vector.cases) {
    const paging = firstCommentsPage(pageOf(testCase.expected));
    assert.equal(canLoadMoreComments(paging), testCase.canLoadMore, testCase.name);
  }
});

test("loadingTheNextPagesAppendsWithoutDuplicatesUntilTheLastPage", () => {
  const first = vector.cases.find((it) => it.expected.currentPage === 1 && it.expected.pageCount === 3);
  let paging = firstCommentsPage(pageOf(first.expected));
  paging = appendCommentsPage(paging, { items: [{ id: 11 }, { id: 21 }], currentPage: 2, pageCount: 3 });
  assert.deepEqual(paging.comments.map((it) => it.id), [11, 21]);
  assert.equal(canLoadMoreComments(paging), true);
  const last = vector.cases.find((it) => it.expected.currentPage === 3);
  paging = appendCommentsPage(paging, pageOf(last.expected));
  assert.deepEqual(paging.comments.map((it) => it.id), [11, 21, 31]);
  assert.equal(canLoadMoreComments(paging), false);
});

test("detailsViewUsesThePagingHelpersAndRetryForcesARefresh", () => {
  assert.match(view, /canLoadMore=\{canLoadMoreComments\(\{ currentPage: commentsCurrentPage, pageCount: commentsPageCount \}\)\}/);
  assert.match(view, /firstCommentsPage\(result\)/);
  assert.match(view, /appendCommentsPage\(/);
  assert.match(view, /loadFirstCommentsPage\(current\.type, current\.id, true\)/);
  assert.match(view, /traktCommentsFetch\(type, id, 1, forceRefresh\)/);
});
