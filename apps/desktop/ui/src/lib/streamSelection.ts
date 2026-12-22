/**
 * Per-selection token for the streams panel. Every play/download start and every
 * panel close/back invalidates previous selections; async steps compare their
 * token after each await so a superseded choice never opens the player, enqueues
 * a download or shows a toast.
 */
export interface SelectionGuard {
  begin(): number;
  invalidate(): void;
  isCurrent(token: number): boolean;
  current(): number;
}

export function createSelectionGuard(): SelectionGuard {
  let current = 0;
  return {
    begin() {
      current += 1;
      return current;
    },
    invalidate() {
      current += 1;
    },
    isCurrent(token: number) {
      return token === current;
    },
    current() {
      return current;
    },
  };
}
