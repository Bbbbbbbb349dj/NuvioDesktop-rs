// Port of `ScopedDisintegrationTracker.kt`: keeps armed removals at their old index while
// their `DisintegratingContainer` runs, scoped to the current data source.

import type { DisintegrationRequest } from "./disintegrationRequest";

export interface DisintegrationTrackedItem<K, T> {
  key: K;
  item: T;
  exiting: boolean;
}

function sameRequest<K>(
  left: DisintegrationRequest<K> | null,
  right: DisintegrationRequest<K>,
): boolean {
  return (
    left !== null &&
    left.id === right.id &&
    left.key === right.key &&
    left.isActive === right.isActive
  );
}

export class ScopedDisintegrationTracker<S, K, T> {
  private readonly itemKey: (item: T) => K;
  private exiting = new Map<K, { item: T; index: number }>();
  private armedRequests = new Map<K, number>();
  private previous = new Map<K, { item: T; index: number }>();
  private activeScope: S | undefined;
  private hasActiveScope = false;
  private lastRequest: DisintegrationRequest<K> | null = null;
  private invalidations = 0;

  constructor(itemKey: (item: T) => K) {
    this.itemKey = itemKey;
  }

  get version(): number {
    return this.invalidations;
  }

  onDisintegrated(key: K) {
    if (this.exiting.delete(key)) this.invalidations++;
  }

  reset() {
    this.exiting.clear();
    this.armedRequests.clear();
    this.previous = new Map();
    this.activeScope = undefined;
    this.hasActiveScope = false;
  }

  sync(
    scope: S,
    items: readonly T[],
    request: DisintegrationRequest<K> | null = null,
  ): DisintegrationTrackedItem<K, T>[] {
    if (!this.hasActiveScope || this.activeScope !== scope) {
      this.exiting.clear();
      this.armedRequests.clear();
      this.previous = new Map();
      this.activeScope = scope;
      this.hasActiveScope = true;
    }

    if (request !== null && !sameRequest(this.lastRequest, request)) {
      if (request.isActive) {
        if (this.previous.has(request.key)) {
          this.armedRequests.set(request.key, request.id);
        }
      } else if (this.armedRequests.get(request.key) === request.id) {
        this.armedRequests.delete(request.key);
      }
      this.lastRequest = request;
    }

    const current = new Map<K, { item: T; index: number }>();
    items.forEach((item, index) => {
      current.set(this.itemKey(item), { item, index });
    });

    for (const [key, info] of this.previous) {
      if (!current.has(key) && !this.exiting.has(key) && this.armedRequests.has(key)) {
        this.armedRequests.delete(key);
        this.exiting.set(key, info);
      }
    }
    for (const key of current.keys()) this.exiting.delete(key);
    this.previous = current;

    const entries: DisintegrationTrackedItem<K, T>[] = items.map((item) => ({
      key: this.itemKey(item),
      item,
      exiting: false,
    }));
    const exiting = [...this.exiting.entries()].sort(
      (left, right) => left[1].index - right[1].index,
    );
    for (const [key, info] of exiting) {
      const insertAt = Math.min(entries.length, Math.max(0, info.index));
      entries.splice(insertAt, 0, { key, item: info.item, exiting: true });
    }
    return entries;
  }
}
