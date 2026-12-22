// Port of `DisintegrationRequest.kt`: the single armed disintegration request shared by the
// poster-actions host and the library/Continue Watching trackers.

export interface DisintegrationRequest<K> {
  id: number;
  key: K;
  isActive: boolean;
}

export class DisintegrationRequestController<K> {
  private _current: DisintegrationRequest<K> | null = null;
  private nextId = 0;
  private listeners = new Set<(request: DisintegrationRequest<K> | null) => void>();

  get current(): DisintegrationRequest<K> | null {
    return this._current;
  }

  subscribe(listener: (request: DisintegrationRequest<K> | null) => void): () => void {
    this.listeners.add(listener);
    listener(this._current);
    return () => this.listeners.delete(listener);
  }

  private publish(next: DisintegrationRequest<K> | null) {
    this._current = next;
    for (const listener of [...this.listeners]) listener(next);
  }

  arm(key: K): DisintegrationRequest<K> {
    const request: DisintegrationRequest<K> = { id: ++this.nextId, key, isActive: true };
    this.publish(request);
    return request;
  }

  cancel(request: DisintegrationRequest<K>) {
    if (this._current?.id === request.id) {
      this.publish({ ...request, isActive: false });
    }
  }
}
