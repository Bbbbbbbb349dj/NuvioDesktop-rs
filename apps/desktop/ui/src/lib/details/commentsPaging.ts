// Details comments paging state (`MetaDetailsScreen.kt:310-315, 397-416, 1459-1488`), fed by the
// `TraktCommentsPage` that `trakt_comments_fetch` returns.

export type CommentsPage<T extends { id: number }> = {
  items: T[];
  currentPage: number;
  pageCount: number;
};

export type CommentsPaging<T extends { id: number }> = {
  comments: T[];
  currentPage: number;
  pageCount: number;
};

/** Page 1 (first load and Retry). */
export function firstCommentsPage<T extends { id: number }>(result: CommentsPage<T>): CommentsPaging<T> {
  return { comments: result.items, currentPage: result.currentPage, pageCount: result.pageCount };
}

/** `onLoadMoreComments`: the next page appended without the comments already shown. */
export function appendCommentsPage<T extends { id: number }>(
  state: CommentsPaging<T>,
  result: CommentsPage<T>,
): CommentsPaging<T> {
  const existingIds = new Set(state.comments.map((comment) => comment.id));
  return {
    comments: [...state.comments, ...result.items.filter((comment) => !existingIds.has(comment.id))],
    currentPage: result.currentPage,
    pageCount: result.pageCount,
  };
}

/** `canLoadMore = commentsCurrentPage < commentsPageCount`. */
export function canLoadMoreComments(state: { currentPage: number; pageCount: number }): boolean {
  return state.currentPage < state.pageCount;
}
