import type { Action } from "svelte/action";

// Upstream `ShelfComponents.kt` desktop drag-scroll constants (dp values are scaled at runtime).
const DRAG_TOUCH_SLOP_DP = 8;
const DRAG_MIN_FLING_VELOCITY_DP_PER_SEC = 50;
const DRAG_MAX_FLING_VELOCITY_DP_PER_SEC = 8000;
const DRAG_STOP_THRESHOLD_MS = 40;
const DRAG_VELOCITY_WINDOW_MS = 100;
const DRAG_DIRECTION_JITTER_PX = 4;
const DRAG_SAMPLE_CAPACITY = 32;

// Compose 1.13.0 `SplineBasedFloatDecayAnimationSpec` (`FlingCalculator` + `AndroidFlingSpline`).
const FLING_FRICTION = 0.015;
const FLING_DECELERATION_RATE = Math.log(0.78) / Math.log(0.9);
const SPLINE_SAMPLE_COUNT = 100;
const SPLINE_POSITIONS = new Float64Array(SPLINE_SAMPLE_COUNT + 1);
const SPLINE_TIMES = new Float64Array(SPLINE_SAMPLE_COUNT + 1);

function cubicBezier1D(x: number, p1: number, p2: number): number {
  const coefficient = 3 * x * (1 - x);
  return coefficient * ((1 - x) * p1 + x * p2) + x * x * x;
}

(function computeSplineInfo() {
  {
    let xMin = 0;
    for (let i = 0; i < SPLINE_SAMPLE_COUNT; i++) {
      const alpha = i / SPLINE_SAMPLE_COUNT;
      let xMax = 1;
      let x = 1;
      let coefficient = 0;
      while (true) {
        x = (xMin + xMax) / 2;
        coefficient = 3 * x * (1 - x);
        const t = cubicBezier1D(x, 0.175, 0.35000002);
        if (Math.abs(t - alpha) < 1e-5) break;
        if (t > alpha) xMax = x;
        else xMin = x;
      }
      SPLINE_POSITIONS[i] = coefficient * ((1 - x) * 0.5 + x) + x * x * x;
    }
  }
  {
    let xMin = 0;
    for (let i = 0; i < SPLINE_SAMPLE_COUNT; i++) {
      const alpha = i / SPLINE_SAMPLE_COUNT;
      let xMax = 1;
      let x = 1;
      while (true) {
        x = (xMin + xMax) / 2;
        const t = cubicBezier1D(x, 0.5, 1);
        if (Math.abs(t - alpha) < 1e-5) break;
        if (t > alpha) xMax = x;
        else xMin = x;
      }
      SPLINE_TIMES[i] = cubicBezier1D(x, 0.175, 0.35000002);
    }
  }
  SPLINE_TIMES[SPLINE_SAMPLE_COUNT] = 1;
  SPLINE_POSITIONS[SPLINE_SAMPLE_COUNT] = SPLINE_TIMES[SPLINE_SAMPLE_COUNT];
})();

export function flingPosition(fraction: number): {
  distanceCoefficient: number;
  velocityCoefficient: number;
} {
  const clamped = Math.min(1, Math.max(0, fraction));
  const index = Math.trunc(SPLINE_SAMPLE_COUNT * clamped);
  let distanceCoefficient = 1;
  let velocityCoefficient = 0;
  if (index < SPLINE_SAMPLE_COUNT) {
    const t0 = index / SPLINE_SAMPLE_COUNT;
    const t1 = (index + 1) / SPLINE_SAMPLE_COUNT;
    const p0 = SPLINE_POSITIONS[index];
    const p1 = SPLINE_POSITIONS[index + 1];
    velocityCoefficient = (p1 - p0) / (t1 - t0);
    distanceCoefficient = p0 + (clamped - t0) * velocityCoefficient;
  }
  return { distanceCoefficient, velocityCoefficient };
}

export type SplineFlingInfo = {
  initialVelocity: number;
  distance: number;
  duration: number;
  position: (timeMs: number) => number;
  velocity: (timeMs: number) => number;
};

/** Compose `SplineBasedFloatDecayAnimationSpec` / `FlingCalculator.flingInfo`. */
export function splineFlingInfo(velocityPxPerSec: number, density: number): SplineFlingInfo {
  const magicPhysicalCoefficient = 386.0878 * density * 160.0 * 0.84;
  const deceleration = Math.log(
    (0.35 * Math.abs(velocityPxPerSec)) / (FLING_FRICTION * magicPhysicalCoefficient),
  );
  const rateMinusOne = FLING_DECELERATION_RATE - 1;
  const duration = Math.trunc(
    (1000 * Math.exp(deceleration / rateMinusOne)),
  );
  const distance =
    FLING_FRICTION *
    magicPhysicalCoefficient *
    Math.exp((deceleration * FLING_DECELERATION_RATE) / rateMinusOne);
  const sign = Math.sign(velocityPxPerSec);
  return {
    initialVelocity: velocityPxPerSec,
    distance,
    duration,
    position(timeMs: number) {
      const fraction = duration > 0 ? timeMs / duration : 1;
      return distance * sign * flingPosition(fraction).distanceCoefficient;
    },
    velocity(timeMs: number) {
      const fraction = duration > 0 ? timeMs / duration : 1;
      return (
        (flingPosition(fraction).velocityCoefficient * sign * distance * 1000) / duration
      );
    },
  };
}

/**
 * Port of Compose 1.13.0 desktop `VelocityTracker1D` Lsq2 strategy
 * (`ComposeUiFlags.isVelocityTrackerMinSampleSizeFixEnabled` is enabled, minSampleSize=2).
 */
export class Lsq2AxisVelocityTracker {
  private readonly samples: Array<{ time: number; data: number } | null> = new Array(20).fill(null);
  private index = 0;

  reset() {
    this.samples.fill(null);
    this.index = 0;
  }

  addPosition(timeMs: number, position: number) {
    this.index = (this.index + 1) % this.samples.length;
    this.samples[this.index] = { time: timeMs, data: position };
  }

  calculateVelocity(maxVelocity = Number.POSITIVE_INFINITY): number {
    const newest = this.samples[this.index];
    if (!newest) return 0;
    let sample = newest;
    let i = this.index;
    const dataPoints: number[] = [];
    const times: number[] = [];
    let collected = 0;
    while (collected < this.samples.length) {
      const dataPoint = this.samples[i];
      if (!dataPoint) break;
      const age = newest.time - dataPoint.time;
      const sampleDt = Math.abs(dataPoint.time - sample.time);
      // Lsq2 references the newest sample and compares against the previous one.
      sample = dataPoint;
      if (age > 100 || sampleDt > 40) break;
      dataPoints.push(dataPoint.data);
      times.push(-age);
      i = (i === 0 ? this.samples.length : i) - 1;
      collected++;
    }
    if (collected < 2) return 0;
    const degree = Math.min(2, collected - 1);
    let coefficients = polyFitLeastSquares(times, dataPoints, collected, degree);
    if (!coefficients && degree > 1) {
      coefficients = polyFitLeastSquares(times, dataPoints, collected, 1);
    }
    if (!coefficients) return 0;
    let velocity = coefficients[1] * 1000;
    if (velocity === 0 || Number.isNaN(velocity)) return 0;
    velocity = velocity > 0 ? Math.min(velocity, maxVelocity) : Math.max(velocity, -maxVelocity);
    return velocity;
  }

  /**
   * Low-cadence fallback for touch/pen input arriving slower than Compose's 40 ms gap limit
   * (e.g. 50 ms / 20 Hz touch or pen updates without coalesced sub-samples). Requires consistent
   * directional motion over the recent window and returns 0 on reversed or stationary input.
   */
  calculateLowCadenceVelocity(
    horizonMs = 160,
    maxGapMs = 80,
    maxVelocity = Number.POSITIVE_INFINITY,
  ): number {
    const newest = this.samples[this.index];
    if (!newest) return 0;
    let previous = newest;
    let oldest = newest;
    let i = this.index;
    let collected = 0;
    let expectedSign = 0;
    while (collected < this.samples.length) {
      const point = this.samples[i];
      if (!point) break;
      const age = newest.time - point.time;
      const dt = Math.abs(point.time - previous.time);
      if (age > horizonMs || dt > maxGapMs) break;
      if (collected > 0) {
        const stepDelta = previous.data - point.data;
        if (stepDelta !== 0) {
          const sign = Math.sign(stepDelta);
          if (expectedSign === 0) expectedSign = sign;
          else if (sign !== expectedSign) return 0;
        }
      }
      oldest = point;
      previous = point;
      i = (i === 0 ? this.samples.length : i) - 1;
      collected++;
    }
    const span = newest.time - oldest.time;
    if (collected < 2 || span <= 0) return 0;
    let velocity = ((newest.data - oldest.data) * 1000) / span;
    if (velocity === 0 || Number.isNaN(velocity)) return 0;
    return velocity > 0 ? Math.min(velocity, maxVelocity) : Math.max(velocity, -maxVelocity);
  }
}

function polyFitLeastSquares(
  x: number[],
  y: number[],
  count: number,
  degree: number,
): number[] | null {
  const size = degree + 1;
  const coefficients = new Array<number>(size).fill(0);
  const matrix = Array.from({ length: size }, () =>
    new Array<number>(size + 1).fill(0),
  );
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      let sum = 0;
      for (let i = 0; i < count; i++) sum += x[i] ** (row + col);
      matrix[row][col] = sum;
    }
    let sum = 0;
    for (let i = 0; i < count; i++) sum += y[i] * x[i] ** row;
    matrix[row][size] = sum;
  }
  for (let col = 0; col < size; col++) {
    let pivot = col;
    for (let row = col + 1; row < size; row++) {
      if (Math.abs(matrix[row][col]) > Math.abs(matrix[pivot][col])) pivot = row;
    }
    if (Math.abs(matrix[pivot][col]) < 1e-12) return null;
    [matrix[col], matrix[pivot]] = [matrix[pivot], matrix[col]];
    const divisor = matrix[col][col];
    for (let c = col; c <= size; c++) matrix[col][c] /= divisor;
    for (let row = 0; row < size; row++) {
      if (row === col) continue;
      const factor = matrix[row][col];
      if (factor === 0) continue;
      for (let c = col; c <= size; c++) matrix[row][c] -= factor * matrix[col][c];
    }
  }
  for (let i = 0; i < size; i++) coefficients[i] = matrix[i][size];
  return coefficients;
}

/**
 * Compose's density converts dp into the pixels its scroll offsets use. Here the offsets and
 * pointer positions are CSS px, which are upstream dp: the main WebView's zoom carries
 * `desktopUiScale` (SC-02) and WebView2 the Windows scale. So one dp is one CSS px.
 * `devicePixelRatio` counts device pixels per CSS px and would multiply the slop, the fling
 * limits and the spline deceleration by the Windows scale and the zoom.
 */
export const CSS_PX_PER_DP = 1;

/**
 * Compose hands a pointer to the first drag handler that passes its slop: a child consumes the
 * change and its parents see `isConsumed` and give up (`nuvioDesktopDragScroll`:
 * `if (change.isConsumed) break`). The DOM has no consumption, so the drag actions record which
 * one owns each pointer; the others stop tracking it. A child's window listeners run first (it
 * saw `pointerdown` first), like Compose's child-first `Main` pass.
 */
const POINTER_OWNERS_KEY = Symbol.for("nuvio.dragScrollPointerOwners");
const pointerOwners: Map<number, object> =
  ((globalThis as Record<symbol, Map<number, object> | undefined>)[POINTER_OWNERS_KEY] ??=
    new Map<number, object>());

/**
 * Whether the browser sends a click after a drag of this pointer. A touch drag never becomes a tap;
 * a pen does click where the system reports it like a mouse (TCH-03). When no click comes, the next
 * press or key clears the wait for it.
 */
function clickFollowsDrag(pointerType: string): boolean {
  return pointerType !== "touch";
}

/** A pointer position at the time the input device reported it. */
export interface PointerSample {
  time: number;
  x: number;
  y: number;
}

/**
 * The time of an input event: `event.timeStamp`, which Chromium takes from the OS input event,
 * as Compose uses `PointerInputChange.uptimeMillis`. The time the handler runs is not the input
 * time: on a busy main thread (a weaker PC) the moves of several frames arrive together, so the
 * velocity trackers saw gaps over 40 ms or bursts 0 ms apart and the fling was lost (TST-14).
 */
export function pointerEventTime(event: Event): number {
  const now = performance.now();
  const time = event.timeStamp;
  return typeof time === "number" && Number.isFinite(time) && time > 0 && Math.abs(now - time) < 60_000 ? time : now;
}

/**
 * The samples of a move: its coalesced events (Compose's `PointerInputChange.historical`, which
 * `VelocityTracker.addPointerInputChange` adds before the change itself) or the event alone.
 */
export function pointerSamples(event: PointerEvent): PointerSample[] {
  const coalesced = typeof event.getCoalescedEvents === "function" ? event.getCoalescedEvents() : [];
  const events = coalesced.length > 0 ? coalesced : [event];
  const samples: PointerSample[] = [];
  let last = -Infinity;
  for (const item of events) {
    const time = Math.max(last, pointerEventTime(item));
    last = time;
    samples.push({ time, x: item.clientX, y: item.clientY });
  }
  const final = samples[samples.length - 1];
  if (final.x !== event.clientX || final.y !== event.clientY) {
    samples.push({ time: Math.max(last, pointerEventTime(event)), x: event.clientX, y: event.clientY });
  }
  return samples;
}

export function claimPointer(pointerId: number, owner: object): boolean {
  const current = pointerOwners.get(pointerId);
  if (current !== undefined && current !== owner) return false;
  pointerOwners.set(pointerId, owner);
  return true;
}

function claimedByOther(pointerId: number, owner: object): boolean {
  const current = pointerOwners.get(pointerId);
  return current !== undefined && current !== owner;
}

export function releasePointer(pointerId: number, owner: object) {
  if (pointerOwners.get(pointerId) === owner) pointerOwners.delete(pointerId);
}

/**
 * Upstream `DesktopDragVelocityEstimator` (`ShelfComponents.kt:197-353`): Compose's Lsq2 velocity
 * over the pointer path, a 40 ms stop threshold, 4 px direction jitter and a 100 ms window average
 * that replaces a zero or reversed Lsq2 result when the window moved one way.
 */
export class DesktopDragVelocityEstimator {
  private samples: Array<{ start: number; end: number; delta: number }> = [];
  private lastEventTime = 0;
  private lastSignificantSign = 0;
  private pendingOppositeDelta = 0;
  private cumulativeAxisPos = 0;
  private readonly tracker = new Lsq2AxisVelocityTracker();

  start(time: number) {
    this.samples = [];
    this.lastEventTime = time;
    this.lastSignificantSign = 0;
    this.pendingOppositeDelta = 0;
    this.cumulativeAxisPos = 0;
    this.tracker.reset();
    this.tracker.addPosition(time, 0);
  }

  private pushSample(start: number, end: number, delta: number) {
    if (end <= start) return;
    const last = this.samples[this.samples.length - 1];
    if (last && last.end === end) {
      last.delta += delta;
      return;
    }
    if (this.samples.length >= DRAG_SAMPLE_CAPACITY) this.samples.shift();
    this.samples.push({ start, end, delta });
  }

  addDelta(time: number, delta: number) {
    if (delta === 0) return;
    const dt = time - this.lastEventTime;
    if (dt < 0) return;
    if (dt >= DRAG_STOP_THRESHOLD_MS) {
      this.start(time);
      this.lastSignificantSign = Math.sign(delta);
      this.cumulativeAxisPos = delta;
      this.tracker.addPosition(time, this.cumulativeAxisPos);
      return;
    }
    const sign = Math.sign(delta);
    let accepted = delta;
    if (this.lastSignificantSign !== 0 && sign !== this.lastSignificantSign) {
      this.pendingOppositeDelta += delta;
      if (Math.abs(this.pendingOppositeDelta) < DRAG_DIRECTION_JITTER_PX) return;
      accepted = this.pendingOppositeDelta;
      this.pendingOppositeDelta = 0;
      const previous = this.lastEventTime;
      this.samples = [];
      this.tracker.reset();
      this.lastSignificantSign = Math.sign(accepted);
      this.tracker.addPosition(previous, 0);
      this.cumulativeAxisPos = accepted;
      this.tracker.addPosition(time, this.cumulativeAxisPos);
      this.pushSample(previous, time, accepted);
      this.lastEventTime = time;
      return;
    }
    this.pendingOppositeDelta = 0;
    if (Math.abs(accepted) >= DRAG_DIRECTION_JITTER_PX || this.lastSignificantSign === 0) {
      this.lastSignificantSign = sign;
    }
    const previous = this.lastEventTime;
    this.cumulativeAxisPos += accepted;
    this.tracker.addPosition(time, this.cumulativeAxisPos);
    this.pushSample(previous, time, accepted);
    this.lastEventTime = time;
  }

  calculateAxisVelocity(releaseTime: number, minVelocityPx: number, maxVelocityPx: number): number {
    if (releaseTime - this.lastEventTime >= DRAG_STOP_THRESHOLD_MS) return 0;
    const cutoff = releaseTime - DRAG_VELOCITY_WINDOW_MS;
    let totalDelta = 0;
    let firstStart = Number.POSITIVE_INFINITY;
    let lastEnd = Number.NEGATIVE_INFINITY;
    let expectedSign = 0;
    let consistent = true;
    let qualifyingSamples = 0;
    for (const sample of this.samples) {
      if (sample.end < cutoff || sample.delta === 0) continue;
      const sign = Math.sign(sample.delta);
      if (expectedSign === 0) expectedSign = sign;
      else if (sign !== expectedSign) consistent = false;
      totalDelta += sample.delta;
      firstStart = Math.min(firstStart, sample.start);
      lastEnd = Math.max(lastEnd, sample.end);
      qualifyingSamples++;
    }
    let rawVelocity = this.tracker.calculateVelocity(maxVelocityPx);
    if (qualifyingSamples > 0 && lastEnd > firstStart) {
      const windowAverage = Math.max(
        -maxVelocityPx,
        Math.min(maxVelocityPx, (totalDelta * 1000) / (lastEnd - firstStart)),
      );
      if (
        consistent &&
        windowAverage !== 0 &&
        (rawVelocity === 0 || Math.sign(rawVelocity) !== Math.sign(windowAverage))
      ) {
        rawVelocity = windowAverage;
      }
    }
    return Math.abs(rawVelocity) >= minVelocityPx ? rawVelocity : 0;
  }
}

/**
 * Port of upstream `nuvioDesktopDragScroll` + Compose `scrollable(Orientation.Horizontal)` for
 * horizontal scroll rails: mouse drag uses the upstream `DesktopDragVelocityEstimator` (8 dp slop,
 * 50 to 8000 dp/s) and touch/pen drags follow Compose's `scrollable` (18 dp slop, Lsq2 velocity
 * with low-cadence fallback and no cap), both with Compose spline fling decay, axis-lock with
 * parent `desktopVerticalDragScroll`, native image-drag suppression, and click suppression for
 * mouse and pen drags and for presses that catch an active fling (`caughtActiveScroll`).
 *
 * Touch: `[data-drag-scroll-x]` sets `touch-action` in `app.css` (`pan-y pinch-zoom` on its own,
 * `pinch-zoom` inside `[data-drag-scroll-y]`), so the browser does not hijack horizontal touch
 * drags with native panning.
 */
export const desktopDragScroll: Action<HTMLElement> = (node) => {
  const owner = {};
  let pointerId: number | null = null;
  let pointerType = "mouse";
  let startX = 0;
  let startY = 0;
  let startScrollLeft = 0;
  let lastX = 0;
  let lastTouchMoveTime = 0;
  let isDragging = false;
  let suppressNextClick = false;
  let consumedAxis = 0;
  let density = 1;
  let slopPx = DRAG_TOUCH_SLOP_DP;
  let minFlingVelocityPx = DRAG_MIN_FLING_VELOCITY_DP_PER_SEC;
  let maxFlingVelocityPx = DRAG_MAX_FLING_VELOCITY_DP_PER_SEC;
  const estimator = new DesktopDragVelocityEstimator();
  const touchTracker = new Lsq2AxisVelocityTracker();
  let momentumFrame: number | null = null;

  node.dataset.dragScrollX = "";

  function cancelMomentum() {
    if (momentumFrame !== null) {
      cancelAnimationFrame(momentumFrame);
      momentumFrame = null;
    }
  }

  function startMomentum(initialScrollVelocityPxPerSec: number) {
    cancelMomentum();
    if (typeof requestAnimationFrame !== "function" || initialScrollVelocityPxPerSec === 0) {
      return;
    }
    const info = splineFlingInfo(initialScrollVelocityPxPerSec, density);
    if (!(info.duration > 0) || !Number.isFinite(info.distance)) return;
    const startScrollLeft = node.scrollLeft;
    let frameStartTime: number | null = null;
    const step = (now: number) => {
      if (frameStartTime === null) frameStartTime = now;
      const elapsed = Math.min(info.duration, Math.max(0, now - frameStartTime));
      const target = startScrollLeft + info.position(elapsed);
      const before = node.scrollLeft;
      node.scrollLeft = target;
      const applied = node.scrollLeft - before;
      if (elapsed > 0 && Math.abs(target - before) > 0.5 && Math.abs(applied) < 0.01) {
        momentumFrame = null;
        return;
      }
      if (elapsed >= info.duration) {
        momentumFrame = null;
        return;
      }
      momentumFrame = requestAnimationFrame(step);
    };
    momentumFrame = requestAnimationFrame(step);
  }

  function resetVelocityEstimator(time: number) {
    estimator.start(time);
  }

  function addPointerDelta(time: number, delta: number) {
    estimator.addDelta(time, delta);
  }

  function calculateAxisVelocity(releaseTime: number): number {
    if (pointerType === "mouse") {
      return estimator.calculateAxisVelocity(releaseTime, minFlingVelocityPx, maxFlingVelocityPx);
    }
    const velocity = calculateTouchAxisVelocity(touchTracker, lastTouchMoveTime, releaseTime);
    return Math.abs(velocity) > FLING_MIN_ABS_VELOCITY ? velocity : 0;
  }

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || event.isPrimary === false) return;
    suppressNextClick = false;
    const nextPointerType = event.pointerType || "mouse";
    if (nextPointerType !== "mouse" && nextPointerType !== "touch" && nextPointerType !== "pen") return;
    if (
      typeof Element !== "undefined" &&
      event.target instanceof Element &&
      event.target.closest(VERTICAL_DRAG_EXCLUDED)
    ) {
      cancelMomentum();
      return;
    }
    if (claimedByOther(event.pointerId, owner)) return;
    pointerType = nextPointerType;
    const mouse = pointerType === "mouse";
    const caughtActiveScroll = momentumFrame !== null;
    cancelMomentum();
    suppressNextClick = caughtActiveScroll;
    density = CSS_PX_PER_DP;
    slopPx = (mouse ? Math.min(COMPOSE_TOUCH_SLOP_DP, DRAG_TOUCH_SLOP_DP) : COMPOSE_TOUCH_SLOP_DP) * density;
    minFlingVelocityPx = DRAG_MIN_FLING_VELOCITY_DP_PER_SEC * density;
    maxFlingVelocityPx = DRAG_MAX_FLING_VELOCITY_DP_PER_SEC * density;
    pointerId = event.pointerId;
    startX = event.clientX;
    startY = event.clientY;
    lastX = event.clientX;
    startScrollLeft = node.scrollLeft;
    consumedAxis = 0;
    const downTime = pointerEventTime(event);
    lastTouchMoveTime = downTime;
    resetVelocityEstimator(downTime);
    touchTracker.reset();
    touchTracker.addPosition(downTime, 0);
    isDragging = caughtActiveScroll;
    if (isDragging) {
      claimPointer(event.pointerId, owner);
      clearSelectionIn(node);
      node.style.userSelect = "none";
      if (mouse) node.style.cursor = "grabbing";
    }
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
  }

  function stopTracking() {
    if (pointerId !== null) releasePointer(pointerId, owner);
    if (isDragging) {
      node.style.userSelect = "";
      node.style.cursor = "";
    }
    pointerId = null;
    isDragging = false;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerCancel);
  }

  function onPointerMove(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    // A parent list took the pointer (a vertical drag over this row).
    if (!isDragging && claimedByOther(pointerId, owner)) {
      stopTracking();
      return;
    }
    const dx = event.clientX - startX;
    const axisDelta = event.clientX - lastX;
    for (const sample of pointerSamples(event)) {
      const sampleDelta = sample.x - lastX;
      addPointerDelta(sample.time, sampleDelta);
      if (sampleDelta !== 0) {
        touchTracker.addPosition(sample.time, sample.x - startX);
        lastTouchMoveTime = sample.time;
      }
      lastX = sample.x;
    }
    if (!isDragging) {
      const totalAlong = dx;
      const along = Math.abs(totalAlong);
      const across = Math.abs(event.clientY - startY);
      // `horizontal && acrossAxis >= slopPx && acrossAxis > alongAxis -> break`: a vertical drag
      // belongs to the list around the row (TST-10, TST-33).
      if (across >= slopPx && across > along) {
        stopTracking();
        return;
      }
      if (along >= slopPx && along >= across) {
        if (!claimPointer(pointerId, owner)) {
          stopTracking();
          return;
        }
        isDragging = true;
        clearSelectionIn(node);
        node.style.userSelect = "none";
        if (pointerType === "mouse") node.style.cursor = "grabbing";
        consumedAxis = totalAlong - Math.sign(totalAlong) * slopPx;
        node.scrollLeft = startScrollLeft - consumedAxis;
        event.preventDefault();
      }
      return;
    }
    event.preventDefault();
    consumedAxis += axisDelta;
    node.scrollLeft = startScrollLeft - consumedAxis;
  }

  function release(event: PointerEvent, fling: boolean) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const wasDragging = isDragging;
    // `releaseTimeMs = change.uptimeMillis` (`ShelfComponents.kt:555`).
    const releaseTime = pointerEventTime(event);
    const axisVelocity = wasDragging && fling ? calculateAxisVelocity(releaseTime) : 0;
    stopTracking();
    if (wasDragging) {
      if (clickFollowsDrag(pointerType)) suppressNextClick = true;
      // LTR horizontal direction = -1: scroll offset moves opposite to pointer velocity.
      if (axisVelocity !== 0) startMomentum(-axisVelocity);
    }
  }

  const onPointerUp = (event: PointerEvent) => release(event, true);
  const onPointerCancel = (event: PointerEvent) => release(event, false);

  function onClickCapture(event: MouseEvent) {
    if (!suppressNextClick) return;
    suppressNextClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function onDragStart(event: DragEvent) {
    event.preventDefault();
  }

  function onKeyDown(event: KeyboardEvent) {
    suppressNextClick = false;
    if (FLING_CANCEL_KEYS.has(event.key.toLowerCase())) cancelMomentum();
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClickCapture, true);
  node.addEventListener("dragstart", onDragStart);
  node.addEventListener("wheel", cancelMomentum, { passive: true });
  window.addEventListener("keydown", onKeyDown, true);
  const unblockSelection = blockTextSelection(node);

  return {
    destroy() {
      unblockSelection();
      cancelMomentum();
      stopTracking();
      delete node.dataset.dragScrollX;
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("dragstart", onDragStart);
      node.removeEventListener("wheel", cancelMomentum);
      window.removeEventListener("keydown", onKeyDown, true);
    },
  };
};

/**
 * Compose text is never selectable (upstream has no `SelectionContainer`), so a pointer drag on a
 * draggable row or banner must not select its text: selection never starts inside `node` (text
 * fields excepted), and a drag clears a selection that reached into it.
 */
function blockTextSelection(node: HTMLElement): () => void {
  const onSelectStart = (event: Event) => {
    const target = event.target as (Node & Partial<Element>) | null;
    // A text node's parent element, or the element itself.
    const element = typeof target?.closest === "function" ? (target as Element) : (target?.parentElement ?? null);
    if (element?.closest("input, textarea, [contenteditable]:not([contenteditable='false'])")) return;
    event.preventDefault();
  };
  node.addEventListener("selectstart", onSelectStart);
  return () => node.removeEventListener("selectstart", onSelectStart);
}

export function clearSelectionIn(node: HTMLElement) {
  const selection = window.getSelection();
  if (!selection || selection.rangeCount === 0 || selection.isCollapsed) return;
  if (
    node.contains(selection.anchorNode) ||
    node.contains(selection.focusNode) ||
    selection.containsNode(node, true)
  ) {
    selection.removeAllRanges();
  }
}

export type DesktopDragSwipeOptions = {
  enabled?: boolean;
  /** `dispatchRawDelta`: how far the pages moved, which leaves out the movement spent on the slop. */
  onDragMove?: (pagerDx: number, width: number) => void;
  /** The whole horizontal movement and the release velocity; both 0 for a cancelled gesture. */
  onDragEnd?: (totalDx: number, velocityPxPerSec: number, width: number) => void;
};

/**
 * Port of `homeHeroPagerGesture` (`HomeHeroSection.kt:1389-1464`): a horizontal drag of the primary
 * mouse button, a finger or a pen moves the pages of a banner (the Home hero). It starts past the
 * 18 dp touch slop when the movement is more horizontal than vertical; a vertical one belongs to
 * the list around the banner. The release reports the whole movement and the Lsq2 velocity. Native
 * image drags are prevented and the click after a drag is swallowed.
 *
 * Touch: `[data-drag-swipe]` keeps the browser from panning the banner natively (`app.css`), which
 * would cancel the pointer after a few moves.
 */
export const desktopDragSwipe: Action<HTMLElement, DesktopDragSwipeOptions> = (node, initial) => {
  const owner = {};
  let options = initial;
  let pointerId: number | null = null;
  let pointerType = "mouse";
  let startX = 0;
  let startY = 0;
  let lastX = 0;
  let lastMoveTime = 0;
  let pagerDx = 0;
  let isDragging = false;
  let suppressNextClick = false;
  const tracker = new Lsq2AxisVelocityTracker();

  node.dataset.dragSwipe = "";

  function onPointerDown(event: PointerEvent) {
    if (options.enabled === false) return;
    if (event.button !== 0 || event.isPrimary === false) return;
    pointerType = event.pointerType || "mouse";
    pointerId = event.pointerId;
    startX = event.clientX;
    startY = event.clientY;
    lastX = event.clientX;
    pagerDx = 0;
    isDragging = false;
    suppressNextClick = false;
    lastMoveTime = pointerEventTime(event);
    tracker.reset();
    tracker.addPosition(lastMoveTime, 0);
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
  }

  function stopTracking() {
    if (pointerId !== null) releasePointer(pointerId, owner);
    if (isDragging) {
      node.style.userSelect = "";
      node.style.cursor = "";
    }
    pointerId = null;
    isDragging = false;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerCancel);
  }

  function onPointerMove(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    // The list around the banner took a vertical drag (TST-10).
    if (!isDragging && claimedByOther(pointerId, owner)) {
      stopTracking();
      return;
    }
    const delta = event.clientX - lastX;
    for (const sample of pointerSamples(event)) {
      tracker.addPosition(sample.time, sample.x - startX);
      if (sample.x !== lastX) lastMoveTime = sample.time;
      lastX = sample.x;
    }
    if (!isDragging) {
      const along = Math.abs(event.clientX - startX);
      const across = Math.abs(event.clientY - startY);
      const slop = COMPOSE_TOUCH_SLOP_DP * CSS_PX_PER_DP;
      if (across > slop && across > along) {
        stopTracking();
        return;
      }
      if (along <= slop || along <= across) return;
      if (!claimPointer(event.pointerId, owner)) {
        stopTracking();
        return;
      }
      isDragging = true;
      clearSelectionIn(node);
      node.style.userSelect = "none";
      if (pointerType === "mouse") node.style.cursor = "grabbing";
    }
    event.preventDefault();
    pagerDx += delta;
    options.onDragMove?.(pagerDx, node.clientWidth);
  }

  /** `velocityTracker.calculateVelocity().x`, whose newest sample is the release itself. */
  function releaseVelocity(event: PointerEvent): number {
    const releaseTime = pointerEventTime(event);
    if (pointerType !== "mouse") return calculateTouchAxisVelocity(tracker, lastMoveTime, releaseTime);
    if (releaseTime > lastMoveTime) tracker.addPosition(releaseTime, event.clientX - startX);
    return tracker.calculateVelocity();
  }

  function release(event: PointerEvent, cancelled: boolean) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const wasDragging = isDragging;
    stopTracking();
    if (!wasDragging) return;
    if (clickFollowsDrag(pointerType)) suppressNextClick = true;
    // A cancelled gesture goes back to the page it started from; upstream leaves the pager between
    // two pages until its next automatic turn (`PARITY_LEDGER.md`).
    options.onDragEnd?.(cancelled ? 0 : event.clientX - startX, cancelled ? 0 : releaseVelocity(event), node.clientWidth);
  }

  const onPointerUp = (event: PointerEvent) => release(event, false);
  const onPointerCancel = (event: PointerEvent) => release(event, true);

  function onClickCapture(event: MouseEvent) {
    if (!suppressNextClick) return;
    suppressNextClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function onDragStart(event: DragEvent) {
    event.preventDefault();
  }

  // A drag released outside the banner sends it no click: the next one can come from a key.
  function onKeyDown() {
    suppressNextClick = false;
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClickCapture, true);
  node.addEventListener("dragstart", onDragStart);
  window.addEventListener("keydown", onKeyDown, true);
  const unblockSelection = blockTextSelection(node);

  return {
    update(next) {
      options = next;
    },
    destroy() {
      unblockSelection();
      stopTracking();
      delete node.dataset.dragSwipe;
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("dragstart", onDragStart);
      window.removeEventListener("keydown", onKeyDown, true);
    },
  };
};

/** `DefaultViewConfiguration.touchSlop` on desktop: 18 dp (Compose UI 1.13.0). */
const COMPOSE_TOUCH_SLOP_DP = 18;
/** `DefaultFlingBehavior.performFling`: no decay below 1 px/s. */
const FLING_MIN_ABS_VELOCITY = 1;
/**
 * Touch/pen release staleness threshold: matches Compose's 100 ms sample horizon so a slow drag
 * stopped before lifting never flings, while tolerating Windows synthetic touch/pen UP delivery
 * latency (measured 43–65 ms on `InjectSyntheticPointerInput`).
 */
const TOUCH_RELEASE_STOP_MS = DRAG_VELOCITY_WINDOW_MS;
/**
 * Only keys that scroll or navigate cancel an active fling, matching Compose's `MutatorMutex`
 * (`ShelfComponents.kt:424-452`). Bare modifier keys (e.g. Right Shift auto-repeat every ~30 ms
 * while using a Windows touch simulator) must never cancel a fling.
 */
const FLING_CANCEL_KEYS = new Set([
  "arrowup",
  "arrowdown",
  "arrowleft",
  "arrowright",
  "pageup",
  "pagedown",
  "home",
  "end",
  " ",
  "spacebar",
  "tab",
]);
function calculateTouchAxisVelocity(
  tracker: Lsq2AxisVelocityTracker,
  lastMoveTime: number,
  releaseTime: number,
): number {
  if (releaseTime - lastMoveTime >= TOUCH_RELEASE_STOP_MS) return 0;
  const lsq2 = tracker.calculateVelocity();
  if (lsq2 !== 0) return lsq2;
  return tracker.calculateLowCadenceVelocity();
}

/** Pointer targets that keep the press for themselves (text selection, sliders, scrollbars). */
const VERTICAL_DRAG_EXCLUDED =
  "input, textarea, select, [contenteditable]:not([contenteditable='false']), [role='slider'], [role='scrollbar'], [data-drag-scroll-ignore]";
const MODAL_LAYER = '[role="dialog"], [aria-modal="true"]';

export type DragScrollSource = "user" | "fling";

/**
 * The parts of a Compose `NestedScrollConnection` a vertical list dispatches to (Home and
 * Details give their `HeroStretchOverscroll`). Values are along the pointer axis, positive when
 * the pointer moves down, as `dispatchPreScroll`/`dispatchPostScroll` receive them.
 */
export interface DragNestedScrollConnection {
  onPreScroll?(availableY: number, source: DragScrollSource): number;
  onPostScroll?(availableY: number, source: DragScrollSource): number;
  onPreFling?(velocityY: number): number;
  onPostFling?(velocityY: number): number;
}

export type DesktopVerticalDragScrollOptions = {
  /** `"window"`: the screen scrolls the document (Home, Details, Library, Search). Default: the node. */
  scroller?: "self" | "window";
  connection?: () => DragNestedScrollConnection | null | undefined;
  /** `ScrollableState.isScrollInProgress` for the drag and its fling. */
  onScrollInProgress?: (active: boolean) => void;
};

function canScrollVertically(element: Element): boolean {
  const style = getComputedStyle(element);
  if (style.overflowY !== "auto" && style.overflowY !== "scroll") return false;
  return (element as HTMLElement).scrollHeight > (element as HTMLElement).clientHeight + 1;
}

/**
 * TST-10/11: `nuvioDesktopDragScroll(state, Orientation.Vertical)` on the main vertical lists
 * (`NuvioScreen` for Home, Library, Search and the settings pages, `MetaDetailsScreen`,
 * `SettingsScreen`): a mouse drag past an 8 dp slop scrolls the list through its nested scroll
 * chain and flings on release with the upstream velocity estimator (50 to 8000 dp/s) and the
 * Compose spline decay. Touch and pen drags follow Compose's own `scrollable` (mouse drags are
 * excluded there, `CanDragCalculation`): an 18 dp slop along the axis, the Lsq2 velocity with no
 * cap, and the same fling. A press during a fling stops it and starts dragging at once, and the
 * click after a drag or after such a press is swallowed. The wheel is not handled here (`PARITY_LEDGER.md`, app-wide
 * mouse-wheel scrolling); a wheel turn or a key press stops a fling.
 *
 * Touch: `[data-drag-scroll-y]` makes `app.css` allow only horizontal panning inside the list, so
 * the browser leaves vertical touch drags to this action (horizontal rows still pan natively).
 */
export const desktopVerticalDragScroll: Action<HTMLElement, DesktopVerticalDragScrollOptions | undefined> = (
  node,
  initial,
) => {
  const owner = {};
  let options: DesktopVerticalDragScrollOptions = initial ?? {};
  let pointerId: number | null = null;
  let pointerType = "mouse";
  let scrollTarget: HTMLElement | null = null;
  let useConnection = false;
  let startX = 0;
  let startY = 0;
  let lastY = 0;
  let lastTouchMoveTime = 0;
  let dragging = false;
  let suppressNextClick = false;
  let virtualTop = 0;
  let momentumFrame: number | null = null;
  let inProgress = false;
  const estimator = new DesktopDragVelocityEstimator();
  const touchTracker = new Lsq2AxisVelocityTracker();

  node.dataset.dragScrollY = "";

  const documentScroller = () => (document.scrollingElement as HTMLElement | null) ?? document.documentElement;
  const mainScroller = () => (options.scroller === "window" ? documentScroller() : node);

  function setInProgress(active: boolean) {
    if (inProgress === active) return;
    inProgress = active;
    options.onScrollInProgress?.(active);
  }

  /** `ScrollScope.scrollBy` on the list: returns the offset change the scroller took. */
  function scrollBy(delta: number): number {
    const element = scrollTarget;
    if (!element || delta === 0) return 0;
    const max = Math.max(0, element.scrollHeight - element.clientHeight);
    if (Math.abs(element.scrollTop - virtualTop) > 1) virtualTop = element.scrollTop;
    const from = virtualTop;
    const to = Math.min(max, Math.max(0, from + delta));
    virtualTop = to;
    element.scrollTop = to;
    return to - from;
  }

  /** `dispatchNestedScroll` (`ShelfComponents.kt:405-422`); `direction` is -1 for a vertical list. */
  function dispatchNestedScroll(availableDelta: number, source: DragScrollSource): number {
    const connection = useConnection ? options.connection?.() : null;
    const preConsumed = connection?.onPreScroll?.(availableDelta, source) ?? 0;
    const leftForSelf = availableDelta - preConsumed;
    const selfConsumed = -scrollBy(-leftForSelf);
    const leftAfterSelf = leftForSelf - selfConsumed;
    const postConsumed = connection?.onPostScroll?.(leftAfterSelf, source) ?? 0;
    return preConsumed + selfConsumed + postConsumed;
  }

  function cancelMomentum() {
    if (momentumFrame !== null) {
      cancelAnimationFrame(momentumFrame);
      momentumFrame = null;
      setInProgress(false);
    }
  }

  /** `performNestedFling` (`ShelfComponents.kt:424-452`) with `DefaultFlingBehavior`. */
  function performNestedFling(velocity: number) {
    const connection = useConnection ? options.connection?.() : null;
    const preConsumed = connection?.onPreFling?.(velocity) ?? 0;
    const velocityLeft = velocity - preConsumed;
    const initialFlingSpeed = -velocityLeft;
    const finish = (remainingFlingSpeed: number) => {
      momentumFrame = null;
      setInProgress(false);
      (useConnection ? options.connection?.() : null)?.onPostFling?.(-remainingFlingSpeed);
    };
    if (Math.abs(initialFlingSpeed) <= FLING_MIN_ABS_VELOCITY || typeof requestAnimationFrame !== "function") {
      finish(initialFlingSpeed);
      return;
    }
    const info = splineFlingInfo(initialFlingSpeed, CSS_PX_PER_DP);
    if (!(info.duration > 0) || !Number.isFinite(info.distance)) {
      finish(0);
      return;
    }
    let startTime: number | null = null;
    let lastValue = 0;
    const step = (now: number) => {
      if (startTime === null) startTime = now;
      const elapsed = Math.min(info.duration, Math.max(0, now - startTime));
      const value = info.position(elapsed);
      const delta = value - lastValue;
      lastValue = value;
      // `nestedScope.scrollBy(delta)` and `if (abs(delta - consumed) > 0.5f) cancelAnimation()`.
      const consumed = delta === 0 ? 0 : -dispatchNestedScroll(-delta, "fling");
      if (Math.abs(delta - consumed) > 0.5) {
        finish(info.velocity(elapsed));
        return;
      }
      if (elapsed >= info.duration) {
        finish(0);
        return;
      }
      momentumFrame = requestAnimationFrame(step);
    };
    setInProgress(true);
    momentumFrame = requestAnimationFrame(step);
  }

  function stopTracking() {
    if (pointerId !== null) releasePointer(pointerId, owner);
    pointerId = null;
    dragging = false;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerCancel);
  }

  /** The scroller a press drags, or null when the press is not this list's. */
  function resolveTarget(target: Element): HTMLElement | null {
    if (target.closest(VERTICAL_DRAG_EXCLUDED)) return null;
    // A dialog or sheet layer above the list owns its presses (it is not this list).
    const modal = target.closest(MODAL_LAYER);
    if (modal && node !== modal && node.contains(modal)) return null;
    const main = mainScroller();
    for (let element = target as Element | null; element && element !== node && element !== main; element = element.parentElement) {
      // A nested vertical list scrolls first: touch drags move it (the browser does not, see the
      // `touch-action` rule), mouse drags stay with it as before.
      if (canScrollVertically(element)) return pointerType === "mouse" ? null : (element as HTMLElement);
    }
    return main;
  }

  function onPointerDown(event: PointerEvent) {
    pointerType = event.pointerType || "mouse";
    if (event.button !== 0 || !event.isPrimary) return;
    suppressNextClick = false;
    const target = event.target instanceof Element ? event.target : null;
    if (!target) return;
    // TST-34: drag handles, sliders, scrollbars and inputs own their press even when the list is
    // actively flinging; stop momentum cleanly without capturing the pointer.
    if (target.closest(VERTICAL_DRAG_EXCLUDED)) {
      cancelMomentum();
      return;
    }
    const caughtActiveScroll = momentumFrame !== null;
    const resolved = caughtActiveScroll ? scrollTarget : resolveTarget(target);
    if (!resolved) return;
    if (claimedByOther(event.pointerId, owner)) return;
    cancelMomentum();
    scrollTarget = resolved;
    useConnection = resolved === mainScroller();
    virtualTop = resolved.scrollTop;
    pointerId = event.pointerId;
    startX = event.clientX;
    startY = event.clientY;
    lastY = event.clientY;
    const downTime = pointerEventTime(event);
    lastTouchMoveTime = downTime;
    estimator.start(downTime);
    touchTracker.reset();
    touchTracker.addPosition(downTime, 0);
    // The press only stops the list, with a finger too: `scrollable` consumes it
    // (`startDragImmediately`), so the card under it gets no click (TCH-02).
    suppressNextClick = caughtActiveScroll;
    dragging = caughtActiveScroll;
    if (dragging) {
      claimPointer(event.pointerId, owner);
      setInProgress(true);
      clearSelectionIn(node);
    }
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
  }

  function onPointerMove(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    if (!dragging && claimedByOther(pointerId, owner)) {
      stopTracking();
      return;
    }
    const axisDelta = event.clientY - lastY;
    for (const sample of pointerSamples(event)) {
      const sampleDelta = sample.y - lastY;
      estimator.addDelta(sample.time, sampleDelta);
      if (sampleDelta !== 0) {
        touchTracker.addPosition(sample.time, sample.y - startY);
        lastTouchMoveTime = sample.time;
      }
      lastY = sample.y;
    }
    if (!dragging) {
      const totalAlong = event.clientY - startY;
      const along = Math.abs(totalAlong);
      const across = Math.abs(event.clientX - startX);
      const mouse = pointerType === "mouse";
      // Mouse: `min(touchSlop, 8 dp)` and `alongAxis >= acrossAxis`; touch: Compose's
      // orientation-locked slop counts the vertical axis only.
      const slop = (mouse ? Math.min(COMPOSE_TOUCH_SLOP_DP, DRAG_TOUCH_SLOP_DP) : COMPOSE_TOUCH_SLOP_DP) * CSS_PX_PER_DP;
      if (along < slop || (mouse && along < across)) return;
      if (!claimPointer(pointerId, owner)) {
        stopTracking();
        return;
      }
      dragging = true;
      setInProgress(true);
      clearSelectionIn(node);
      event.preventDefault();
      const postSlopDelta = totalAlong - Math.sign(totalAlong) * slop;
      if (postSlopDelta !== 0) dispatchNestedScroll(postSlopDelta, "user");
      return;
    }
    event.preventDefault();
    if (axisDelta !== 0) dispatchNestedScroll(axisDelta, "user");
  }

  function calculateTouchVelocity(releaseTime: number): number {
    return calculateTouchAxisVelocity(touchTracker, lastTouchMoveTime, releaseTime);
  }

  function release(event: PointerEvent, fling: boolean) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const wasDragging = dragging;
    let velocity = 0;
    if (wasDragging && fling) {
      const releaseTime = pointerEventTime(event);
      velocity =
        pointerType === "mouse"
          ? estimator.calculateAxisVelocity(
              releaseTime,
              DRAG_MIN_FLING_VELOCITY_DP_PER_SEC * CSS_PX_PER_DP,
              DRAG_MAX_FLING_VELOCITY_DP_PER_SEC * CSS_PX_PER_DP,
            )
          : calculateTouchVelocity(releaseTime);
    }
    stopTracking();
    if (!wasDragging) return;
    if (clickFollowsDrag(pointerType)) suppressNextClick = true;
    performNestedFling(velocity);
  }

  const onPointerUp = (event: PointerEvent) => release(event, true);
  const onPointerCancel = (event: PointerEvent) => release(event, false);

  function onClickCapture(event: MouseEvent) {
    if (!suppressNextClick) return;
    suppressNextClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function onKeyDown(event: KeyboardEvent) {
    suppressNextClick = false;
    if (FLING_CANCEL_KEYS.has(event.key.toLowerCase())) cancelMomentum();
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClickCapture, true);
  node.addEventListener("wheel", cancelMomentum, { passive: true });
  window.addEventListener("keydown", onKeyDown, true);

  return {
    update(next) {
      options = next ?? {};
    },
    destroy() {
      cancelMomentum();
      stopTracking();
      delete node.dataset.dragScrollY;
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("wheel", cancelMomentum);
      window.removeEventListener("keydown", onKeyDown, true);
    },
  };
};
