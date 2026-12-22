import type { DragNestedScrollConnection } from "../desktopDragScroll";

const NORMAL_MS = 220;

function cubicBezierEasing(t: number): number {
  // `NuvioTokens.Motion.standard`: CubicBezierEasing(0.2, 0, 0, 1).
  const x1 = 0.2;
  const y1 = 0;
  const x2 = 0;
  const y2 = 1;
  let low = 0;
  let high = 1;
  for (let i = 0; i < 24; i += 1) {
    const mid = (low + high) / 2;
    const value = 3 * x1 * mid * (1 - mid) ** 2 + 3 * x2 * mid * mid * (1 - mid) + mid ** 3;
    if (value < t) low = mid;
    else high = mid;
  }
  const u = (low + high) / 2;
  return 3 * y1 * u * (1 - u) ** 2 + 3 * y2 * u * u * (1 - u) + u ** 3;
}

/** `MonthCollapse` (`CalendarMonthCollapse.kt`): nested-scroll collapse of the phone month grid. */
export class CalendarMonthCollapse {
  fraction = $state(0);
  range = 0;
  private collapsing = false;
  private animation = 0;

  get isCollapsed(): boolean {
    return this.fraction > 0.5;
  }

  /**
   * `connection`: a drag up collapses the month before the list moves, a drag down opens it with
   * what the list leaves, and a release halfway does not fling.
   */
  readonly connection: DragNestedScrollConnection = {
    onPreScroll: (available) => (available < 0 ? this.move(available) : 0),
    onPostScroll: (available) => (available > 0 ? this.move(available) : 0),
    onPreFling: (velocity) => (this.fraction > 0 && this.fraction < 1 ? velocity : 0),
  };

  /** `move(delta)` in px: returns the consumed amount. */
  move(delta: number): number {
    if (this.range <= 0) return 0;
    const next = Math.min(1, Math.max(0, this.fraction - delta / this.range));
    const consumed = (this.fraction - next) * this.range;
    if (next !== this.fraction) {
      this.collapsing = next > this.fraction;
      this.fraction = next;
    }
    return consumed;
  }

  /** `settle()`: animate to fully collapsed/expanded, 220 ms standard easing. */
  settle(): void {
    if (this.fraction <= 0 || this.fraction >= 1) return;
    cancelAnimationFrame(this.animation);
    const from = this.fraction;
    const target = this.collapsing ? 1 : 0;
    const started = performance.now();
    const tick = (now: number) => {
      const progress = Math.min(1, (now - started) / NORMAL_MS);
      this.fraction = from + (target - from) * cubicBezierEasing(progress);
      if (progress < 1) this.animation = requestAnimationFrame(tick);
      else this.fraction = target;
    };
    this.animation = requestAnimationFrame(tick);
  }

  reset(): void {
    cancelAnimationFrame(this.animation);
    this.fraction = 0;
  }

  destroy(): void {
    cancelAnimationFrame(this.animation);
  }
}