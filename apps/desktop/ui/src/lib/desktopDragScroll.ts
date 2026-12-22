import type { Action } from "svelte/action";

// Upstream `ShelfComponents.kt` desktop drag-scroll constants (dp values are scaled at runtime).
const DRAG_TOUCH_SLOP_DP = 8;
const DRAG_MIN_FLING_VELOCITY_DP_PER_SEC = 50;
const DRAG_MAX_FLING_VELOCITY_DP_PER_SEC = 8000;
const DRAG_STOP_THRESHOLD_MS = 40;
const DRAG_VELOCITY_WINDOW_MS = 100;
const DRAG_DIRECTION_JITTER_PX = 4;
const DRAG_SAMPLE_CAPACITY = 32;
const SWIPE_THRESHOLD_PX = 48;
const SWIPE_DRAG_THRESHOLD_PX = 8;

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
    const coefficients = polyFitLeastSquares(times, dataPoints, collected, 2);
    let velocity = coefficients[1] * 1000;
    if (velocity === 0 || Number.isNaN(velocity)) return 0;
    velocity = velocity > 0 ? Math.min(velocity, maxVelocity) : Math.max(velocity, -maxVelocity);
    return velocity;
  }
}

function polyFitLeastSquares(
  x: number[],
  y: number[],
  count: number,
  degree: number,
): number[] {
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
    if (Math.abs(matrix[pivot][col]) < 1e-12) return coefficients;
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
 * Port of upstream `nuvioDesktopDragScroll` for horizontal scroll rails: mouse
 * drag with the upstream `DesktopDragVelocityEstimator` (Compose Lsq2 velocity +
 * 100 ms window fallback), dp-scaled thresholds, Compose spline fling decay,
 * native image-drag suppression, and click suppression for drags and for presses
 * that catch an active fling (`caughtActiveScroll`).
 */
export const desktopDragScroll: Action<HTMLElement> = (node) => {
  let pointerId: number | null = null;
  let startX = 0;
  let startScrollLeft = 0;
  let lastX = 0;
  let isDragging = false;
  let suppressNextClick = false;
  let consumedAxis = 0;
  let density = 1;
  let slopPx = DRAG_TOUCH_SLOP_DP;
  let minFlingVelocityPx = DRAG_MIN_FLING_VELOCITY_DP_PER_SEC;
  let maxFlingVelocityPx = DRAG_MAX_FLING_VELOCITY_DP_PER_SEC;
  let samples: Array<{ start: number; end: number; delta: number }> = [];
  let lastEventTime = 0;
  let lastSignificantSign = 0;
  let pendingOppositeDelta = 0;
  let cumulativeAxisPos = 0;
  const tracker = new Lsq2AxisVelocityTracker();
  let momentumFrame: number | null = null;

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
    samples = [];
    lastEventTime = time;
    lastSignificantSign = 0;
    pendingOppositeDelta = 0;
    cumulativeAxisPos = 0;
    tracker.reset();
    tracker.addPosition(time, 0);
  }

  function pushSample(start: number, end: number, delta: number) {
    if (end <= start) return;
    const last = samples[samples.length - 1];
    if (last && last.end === end) {
      last.delta += delta;
      return;
    }
    if (samples.length >= DRAG_SAMPLE_CAPACITY) samples.shift();
    samples.push({ start, end, delta });
  }

  function addPointerDelta(time: number, delta: number) {
    if (delta === 0) return;
    const dt = time - lastEventTime;
    if (dt < 0) return;
    if (dt >= DRAG_STOP_THRESHOLD_MS) {
      resetVelocityEstimator(time);
      lastSignificantSign = Math.sign(delta);
      cumulativeAxisPos = delta;
      tracker.addPosition(time, cumulativeAxisPos);
      return;
    }
    const sign = Math.sign(delta);
    let accepted = delta;
    if (lastSignificantSign !== 0 && sign !== lastSignificantSign) {
      pendingOppositeDelta += delta;
      if (Math.abs(pendingOppositeDelta) < DRAG_DIRECTION_JITTER_PX) return;
      accepted = pendingOppositeDelta;
      pendingOppositeDelta = 0;
      const previous = lastEventTime;
      samples = [];
      tracker.reset();
      lastSignificantSign = Math.sign(accepted);
      tracker.addPosition(previous, 0);
      cumulativeAxisPos = accepted;
      tracker.addPosition(time, cumulativeAxisPos);
      pushSample(previous, time, accepted);
      lastEventTime = time;
      return;
    }
    pendingOppositeDelta = 0;
    if (
      Math.abs(accepted) >= DRAG_DIRECTION_JITTER_PX ||
      lastSignificantSign === 0
    ) {
      lastSignificantSign = sign;
    }
    const previous = lastEventTime;
    cumulativeAxisPos += accepted;
    tracker.addPosition(time, cumulativeAxisPos);
    pushSample(previous, time, accepted);
    lastEventTime = time;
  }

  function calculateAxisVelocity(releaseTime: number): number {
    if (releaseTime - lastEventTime >= DRAG_STOP_THRESHOLD_MS) return 0;
    const cutoff = releaseTime - DRAG_VELOCITY_WINDOW_MS;
    let totalDelta = 0;
    let firstStart = Number.POSITIVE_INFINITY;
    let lastEnd = Number.NEGATIVE_INFINITY;
    let expectedSign = 0;
    let consistent = true;
    let qualifyingSamples = 0;
    for (const sample of samples) {
      if (sample.end < cutoff || sample.delta === 0) continue;
      const sign = Math.sign(sample.delta);
      if (expectedSign === 0) expectedSign = sign;
      else if (sign !== expectedSign) consistent = false;
      totalDelta += sample.delta;
      firstStart = Math.min(firstStart, sample.start);
      lastEnd = Math.max(lastEnd, sample.end);
      qualifyingSamples++;
    }
    const lsqVelocity = tracker.calculateVelocity(maxFlingVelocityPx);
    let rawVelocity = lsqVelocity;
    if (qualifyingSamples > 0 && lastEnd > firstStart) {
      const windowAverage = Math.max(
        -maxFlingVelocityPx,
        Math.min(
          maxFlingVelocityPx,
          (totalDelta * 1000) / (lastEnd - firstStart),
        ),
      );
      if (
        consistent &&
        windowAverage !== 0 &&
        (rawVelocity === 0 || Math.sign(rawVelocity) !== Math.sign(windowAverage))
      ) {
        rawVelocity = windowAverage;
      }
    }
    return Math.abs(rawVelocity) >= minFlingVelocityPx ? rawVelocity : 0;
  }

  function onPointerDown(event: PointerEvent) {
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    const caughtActiveScroll = momentumFrame !== null;
    cancelMomentum();
    suppressNextClick = caughtActiveScroll;
    density = CSS_PX_PER_DP;
    slopPx = DRAG_TOUCH_SLOP_DP * density;
    minFlingVelocityPx = DRAG_MIN_FLING_VELOCITY_DP_PER_SEC * density;
    maxFlingVelocityPx = DRAG_MAX_FLING_VELOCITY_DP_PER_SEC * density;
    pointerId = event.pointerId;
    startX = event.clientX;
    lastX = event.clientX;
    startScrollLeft = node.scrollLeft;
    consumedAxis = 0;
    resetVelocityEstimator(performance.now());
    isDragging = caughtActiveScroll;
    if (isDragging) {
      clearSelectionIn(node);
      node.style.userSelect = "none";
      node.style.cursor = "grabbing";
    }
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerUp);
  }

  function onPointerMove(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const now = performance.now();
    const dx = event.clientX - startX;
    const axisDelta = event.clientX - lastX;
    lastX = event.clientX;
    addPointerDelta(now, axisDelta);
    if (!isDragging) {
      const totalAlong = dx;
      if (Math.abs(totalAlong) >= slopPx) {
        isDragging = true;
        clearSelectionIn(node);
        node.style.userSelect = "none";
        node.style.cursor = "grabbing";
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

  function onPointerUp(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const releaseTime = performance.now();
    const axisVelocity = isDragging ? calculateAxisVelocity(releaseTime) : 0;
    if (isDragging) {
      suppressNextClick = true;
      node.style.userSelect = "";
      node.style.cursor = "";
      // LTR horizontal direction = -1: scroll offset moves opposite to pointer velocity.
      if (axisVelocity !== 0) startMomentum(-axisVelocity);
    }
    pointerId = null;
    isDragging = false;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerUp);
  }

  function onClickCapture(event: MouseEvent) {
    if (!suppressNextClick) return;
    suppressNextClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function onDragStart(event: DragEvent) {
    event.preventDefault();
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClickCapture, true);
  node.addEventListener("dragstart", onDragStart);
  node.addEventListener("wheel", cancelMomentum, { passive: true });
  const unblockSelection = blockTextSelection(node);

  return {
    destroy() {
      unblockSelection();
      cancelMomentum();
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("dragstart", onDragStart);
      node.removeEventListener("wheel", cancelMomentum);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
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
  onDragMove?: (dx: number, width: number) => void;
  onDragEnd?: (dx: number, velocityPxPerSec: number, width: number) => void;
  onPrevious?: () => void;
  onNext?: () => void;
};

/**
 * Mouse horizontal swipe-drag for paged banners (such as the Home hero carousel):
 * reports live horizontal drag offset + release velocity, prevents native image
 * drag ghosting, and suppresses the trailing click when a drag occurred.
 */
export const desktopDragSwipe: Action<HTMLElement, DesktopDragSwipeOptions> = (node, initial) => {
  let options = initial;
  let pointerId: number | null = null;
  let startX = 0;
  let startY = 0;
  let lastX = 0;
  let lastTime = 0;
  let velocity = 0;
  let lastDx = 0;
  let isDragging = false;
  let suppressNextClick = false;

  function onPointerDown(event: PointerEvent) {
    if (options.enabled === false) return;
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    pointerId = event.pointerId;
    startX = event.clientX;
    startY = event.clientY;
    lastX = event.clientX;
    lastTime = performance.now();
    velocity = 0;
    lastDx = 0;
    isDragging = false;
    suppressNextClick = false;
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerUp);
  }

  function onPointerMove(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    const now = performance.now();
    const dt = Math.max(1, now - lastTime);
    const dx = event.clientX - startX;
    const dy = event.clientY - startY;
    velocity = ((event.clientX - lastX) / dt) * 1000;
    lastX = event.clientX;
    lastTime = now;
    lastDx = dx;
    if (!isDragging && Math.abs(dx) >= SWIPE_DRAG_THRESHOLD_PX && Math.abs(dx) > Math.abs(dy)) {
      isDragging = true;
      clearSelectionIn(node);
      node.style.userSelect = "none";
      node.style.cursor = "grabbing";
    }
    if (isDragging) {
      event.preventDefault();
      options.onDragMove?.(dx, node.clientWidth);
    }
  }

  function onPointerUp(event: PointerEvent) {
    if (pointerId === null || event.pointerId !== pointerId) return;
    if (isDragging) {
      suppressNextClick = true;
      node.style.userSelect = "";
      node.style.cursor = "";
      const width = node.clientWidth;
      if (options.onDragEnd) {
        options.onDragEnd(lastDx, velocity, width);
      } else if (lastDx <= -SWIPE_THRESHOLD_PX) {
        options.onNext?.();
      } else if (lastDx >= SWIPE_THRESHOLD_PX) {
        options.onPrevious?.();
      }
    }
    pointerId = null;
    isDragging = false;
    lastDx = 0;
    velocity = 0;
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerUp);
  }

  function onClickCapture(event: MouseEvent) {
    if (!suppressNextClick) return;
    suppressNextClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function onDragStart(event: DragEvent) {
    event.preventDefault();
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClickCapture, true);
  node.addEventListener("dragstart", onDragStart);
  const unblockSelection = blockTextSelection(node);

  return {
    update(next) {
      options = next;
    },
    destroy() {
      unblockSelection();
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClickCapture, true);
      node.removeEventListener("dragstart", onDragStart);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
    },
  };
};
