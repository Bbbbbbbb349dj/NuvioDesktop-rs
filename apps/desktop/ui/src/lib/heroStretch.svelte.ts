// Hero stretch overscroll (`HeroStretchOverscroll.kt` at 9419c682c): pulling up past the top
// stretches the Home/Details hero with resistance, and releasing springs it back with Compose's
// damped springs. The pure math is exported for tests; `HeroStretchState` mirrors the Kotlin
// nested-scroll state and `bindHeroStretchWheel` maps DOM wheel events onto Compose's desktop
// wheel animation (`MouseWheelScrollingLogic.kt` at CMP 1.13.0).

/** `HERO_STRETCH_MAX` (`HeroStretchOverscroll.kt:36`): 200 dp at desktop density. */
export const HERO_STRETCH_MAX = 200;
/** `HERO_STRETCH_DRAG_RESISTANCE` (`:37`). */
export const HERO_STRETCH_DRAG_RESISTANCE = 0.55;
/** `HERO_STRETCH_RELEASE_ABSORB` (`:38`). */
export const HERO_STRETCH_RELEASE_ABSORB = 0.35;
/** `HERO_STRETCH_FRAME_TO_VELOCITY` (`:39`). */
export const HERO_STRETCH_FRAME_TO_VELOCITY = 60;
/** `HERO_STRETCH_IDLE_SETTLE_MS` (`:40`). */
export const HERO_STRETCH_IDLE_SETTLE_MS = 140;
/** `HERO_STRETCH_WHEEL_STEP` (`:41`): 48 dp per mouse-wheel notch. */
export const HERO_STRETCH_WHEEL_STEP = 48;

/** A DOM wheel notch is normally 100 px (or three lines); map it to Compose's 48 dp step. */
const WHEEL_PIXELS_PER_NOTCH = 100;
const WHEEL_LINES_PER_NOTCH = 3;

// Compose Multiplatform 1.13.0 desktop wheel scrolling, extracted from the public source and
// the Gradle jar (`foundation-desktop-1.13.0.jar`, `MouseWheelScrollingLogic.kt`):
// - `WindowsWinUIConfig.calculateMouseWheelScroll` (`DesktopScrollable.desktop.kt:77-92`):
//   scroll = totalScrollDelta * (bounds / 20) * -scrollAmount. `totalScrollDelta` comes from
//   AWT `MouseWheelEvent.getPreciseWheelRotation()` (1.0 per notch, `ComposeSceneMediator`).
//   `scrollAmount` is `MouseWheelEvent.getScrollAmount()` (`DesktopScrollable.desktop.kt:122-124`);
//   OpenJDK Windows defaults it to 3 (`awt_Component.cpp`: `scrollUnits = 3`,
//   `SPI_GETWHEELSCROLLLINES`). Bounds are px, so a notch is `bounds.height / 20 * 3` px.
// - `AnimationThreshold = 6.dp` (`:306-307`), `AnimationSpeed = 1.dp/ms` (`:308-309`),
//   `MaxAnimationDuration = 100` ms (`:310`), `ScrollProgressTimeout = 50` ms (`:311`).
//   In CSS px (desktop density 1:1 in the port) those are 6 px, 1 px/ms, 100 ms, 50 ms.
// - `isLowScrollingDelta` is < 0.5 px on both axes (`NonTouchScrollingLogic.kt`).
// - `dispatchMouseWheelScroll` (`MouseWheelScrollingLogic.kt:154-257`) coalesces pending
//   deltas, emits a threshold instant chunk, then a linear tween (`:259-285`) of at most 100 ms
//   dispatching each frame delta through `scrollBy(offset, UserInput)` (`:287-290`).
// - In CMP 1.13.0 `NestedScrollSource.Wheel` is still the `UserInput` value
//   (`NestedScrollModifier.kt:279-290`, `getWheel() = UserInput`), so those chunks hit the
//   `UserInput` branch of `HeroStretchOverscroll.onPostScroll` (`:80-87`), not the bounce branch.
export const COMPOSE_WHEEL_BOUNDS_DIVISOR = 20;
export const COMPOSE_WHEEL_AWT_SCROLL_AMOUNT = 3;
export const COMPOSE_WHEEL_ANIMATION_THRESHOLD_PX = 6;
export const COMPOSE_WHEEL_ANIMATION_SPEED_PX_PER_MS = 1;
export const COMPOSE_WHEEL_MAX_ANIMATION_DURATION_MS = 100;
export const COMPOSE_WHEEL_SCROLL_PROGRESS_TIMEOUT_MS = 50;
export const COMPOSE_WHEEL_LOW_DELTA_PX = 0.5;

export interface HeroStretchSpring {
  dampingRatio: number;
  stiffness: number;
}

/** `HeroStretchReleaseSpring` (`HeroStretchOverscroll.kt:42-45`): NoBouncy (1.0), 320. */
export const HERO_STRETCH_RELEASE_SPRING: HeroStretchSpring = {
  dampingRatio: 1,
  stiffness: 320,
};
/** `HeroStretchBounceSpring` (`HeroStretchOverscroll.kt:46-49`): NoBouncy (1.0), 110. */
export const HERO_STRETCH_BOUNCE_SPRING: HeroStretchSpring = {
  dampingRatio: 1,
  stiffness: 110,
};

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** `HERO_STRETCH_DRAG_RESISTANCE * (1 - stretch / max)` clamped to 0..1. */
export function heroStretchResistance(
  stretchPx: number,
  maxStretchPx: number = HERO_STRETCH_MAX,
): number {
  return (
    HERO_STRETCH_DRAG_RESISTANCE *
    clamp(1 - stretchPx / Math.max(1, maxStretchPx), 0, 1)
  );
}

/** Adds an overscroll delta to the stretch, capped at `maxStretchPx`. */
export function applyHeroStretch(
  stretchPx: number,
  deltaPx: number,
  maxStretchPx: number = HERO_STRETCH_MAX,
): number {
  return clamp(stretchPx + deltaPx * heroStretchResistance(stretchPx, maxStretchPx), 0, maxStretchPx);
}

/** Signed DOM wheel delta (negative = up) to positive stretch pixels for one input event. */
export function heroStretchWheelPx(deltaY: number, deltaMode = 0): number {
  return heroStretchWheelNotches(deltaY, deltaMode) * HERO_STRETCH_WHEEL_STEP;
}

/** DOM wheel delta in wheel notches (AWT `preciseWheelRotation` units); magnitude only. */
export function heroStretchWheelNotches(deltaY: number, deltaMode = 0): number {
  const magnitude = Math.abs(deltaY);
  if (!Number.isFinite(magnitude) || magnitude === 0) return 0;
  if (deltaMode === 1) return magnitude / WHEEL_LINES_PER_NOTCH;
  if (deltaMode === 2) return magnitude;
  return magnitude / WHEEL_PIXELS_PER_NOTCH;
}

/** Pixels per Compose mouse-wheel notch on Windows: `bounds / 20 * 3` (`WindowsWinUIConfig`). */
export function composeWheelPixelsPerNotch(viewportHeightPx: number): number {
  if (!Number.isFinite(viewportHeightPx) || viewportHeightPx <= 0) return 0;
  return (
    (viewportHeightPx / COMPOSE_WHEEL_BOUNDS_DIVISOR) *
    COMPOSE_WHEEL_AWT_SCROLL_AMOUNT
  );
}

/**
 * Raw DOM wheel event to Compose's scroll delta. Positive is upward (`available.y > 0` in
 * `HeroStretchOverscroll.onPostScroll`); negative is downward.
 */
export function composeWheelDeltaPx(
  deltaY: number,
  deltaMode: number,
  viewportHeightPx: number,
): number {
  const notches = heroStretchWheelNotches(deltaY, deltaMode);
  if (notches === 0 || !Number.isFinite(deltaY) || deltaY === 0) return 0;
  const px = notches * composeWheelPixelsPerNotch(viewportHeightPx);
  return deltaY < 0 ? px : -px;
}

/** `heroStretchHeight(baseHeight, stretchPx)`: base height plus the stretched pixels. */
export function heroStretchHeight(baseHeightPx: number, stretchPx: number): number {
  return baseHeightPx + Math.max(0, stretchPx);
}

/** `heroStretchZoom(stretchPx)`: 1 + stretch / layer height, around the top centre. */
export function heroStretchZoom(stretchPx: number, heightPx: number): number {
  return 1 + Math.max(0, stretchPx) / Math.max(1, heightPx);
}

export interface ComposeWheelAnimationOptions {
  thresholdPx?: number;
  speedPxPerMs?: number;
  maxDurationMs?: number;
  progressTimeoutMs?: number;
}

/**
 * Port of `MouseWheelScrollingLogicImpl` (`MouseWheelScrollingLogic.kt:154-311`) for one axis.
 * Wheel deltas are queued in Compose's unlimited channel; each `push`/`advance` emits the exact
 * per-frame chunks that Compose would pass to `scrollBy(offset, UserInput)`.
 */
export class ComposeWheelAnimation {
  private readonly thresholdPx: number;
  private readonly speedPxPerMs: number;
  private readonly maxDurationMs: number;
  private readonly progressTimeoutMs: number;

  private pending: number[] = [];
  private animating = false;
  private waiting = false;
  private waitUntil = 0;
  private targetValue = 0;
  private animationValue = 0;
  private animFrom = 0;
  private animTo = 0;
  private animStart = 0;
  private animDuration = 0;
  private lastValue = 0;

  constructor(options: ComposeWheelAnimationOptions = {}) {
    this.thresholdPx = options.thresholdPx ?? COMPOSE_WHEEL_ANIMATION_THRESHOLD_PX;
    this.speedPxPerMs = options.speedPxPerMs ?? COMPOSE_WHEEL_ANIMATION_SPEED_PX_PER_MS;
    this.maxDurationMs =
      options.maxDurationMs ?? COMPOSE_WHEEL_MAX_ANIMATION_DURATION_MS;
    this.progressTimeoutMs =
      options.progressTimeoutMs ?? COMPOSE_WHEEL_SCROLL_PROGRESS_TIMEOUT_MS;
  }

  /** Mirrors `NonTouchScrollingLogic.isScrolling` + `waitNextScrollDelta` being active. */
  isRunning(timeMs: number = 0): boolean {
    if (this.animating) return true;
    if (this.waiting && timeMs <= this.waitUntil) return true;
    return this.pending.length > 0;
  }

  reset(): void {
    this.pending = [];
    this.animating = false;
    this.waiting = false;
    this.waitUntil = 0;
    this.targetValue = 0;
    this.animationValue = 0;
    this.animFrom = 0;
    this.animTo = 0;
    this.animStart = 0;
    this.animDuration = 0;
    this.lastValue = 0;
  }

  /**
   * Queues a wheel delta and runs `dispatchMouseWheelScroll`'s synchronous prefix: while an
   * animation runs the event stays in the channel until the next frame callback (`:230-238`).
   */
  push(deltaPx: number, timeMs: number, emit: (deltaPx: number) => void): void {
    if (!Number.isFinite(deltaPx) || deltaPx === 0) return;
    if (this.animating) {
      this.pending.push(deltaPx);
      return;
    }
    if (this.waiting) {
      if (timeMs <= this.waitUntil) {
        // `waitNextScrollDelta` (`:179-196`): new batch, animationState reset to zero.
        this.waiting = false;
        this.animationValue = 0;
        this.targetValue = deltaPx;
        if (Math.abs(this.targetValue) < COMPOSE_WHEEL_LOW_DELTA_PX) return;
        this.runLoop(timeMs, emit);
        return;
      }
      this.waiting = false;
    }
    // `channel.sumOrNull()` (`:162-165`): coalesce all pending notches.
    const sum = deltaPx + this.sumPending();
    this.animationValue = 0;
    this.targetValue = sum;
    if (Math.abs(sum) < COMPOSE_WHEEL_LOW_DELTA_PX) return;
    this.runLoop(timeMs, emit);
  }

  /** Advances the active linear animation to `timeMs`, dispatching its frame chunk. */
  advance(timeMs: number, emit: (deltaPx: number) => void): void {
    if (this.waiting && timeMs > this.waitUntil) this.waiting = false;
    if (!this.animating) return;
    const progress =
      this.animDuration <= 0
        ? 1
        : Math.min(1, Math.max(0, (timeMs - this.animStart) / this.animDuration));
    const value = this.animFrom + (this.animTo - this.animFrom) * progress;
    const delta = value - this.lastValue;
    if (Math.abs(delta) >= COMPOSE_WHEEL_LOW_DELTA_PX) {
      emit(delta);
      this.lastValue = value;
    }
    this.animationValue = value;
    const pendingSum = this.sumPendingOrNull();
    if (pendingSum !== null) {
      // `:230-238`: new notches during the animation extend the target and restart it.
      this.targetValue += pendingSum;
      const required =
        Math.abs(this.targetValue - this.lastValue) >= COMPOSE_WHEEL_LOW_DELTA_PX;
      this.animating = false;
      if (required) {
        this.runLoop(timeMs, emit);
      } else {
        this.waitAfterAnimation();
      }
      return;
    }
    if (progress >= 1) {
      this.animating = false;
      this.animationValue = this.targetValue;
      this.waitAfterAnimation();
    }
  }

  private sumPending(): number {
    return this.sumPendingOrNull() ?? 0;
  }

  private sumPendingOrNull(): number | null {
    if (this.pending.length === 0) return null;
    let sum = 0;
    for (const delta of this.pending) sum += delta;
    this.pending = [];
    return sum;
  }

  private waitAfterAnimation(): void {
    // `waitNextScrollDelta(ScrollProgressTimeout - durationMillis)` (`:240-245`); the
    // deadline is animationStart + 50 ms when duration <= 50 ms, otherwise there is no wait.
    if (this.animDuration <= this.progressTimeoutMs) {
      this.waiting = true;
      this.waitUntil = this.animStart + this.progressTimeoutMs;
    } else {
      this.waiting = false;
    }
  }

  private runLoop(timeMs: number, emit: (deltaPx: number) => void): void {
    const leftover = this.targetValue - this.animationValue;
    if (Math.abs(leftover) < this.thresholdPx) {
      // `:205-210`: too small to animate, dispatch immediately then wait up to 50 ms.
      if (leftover !== 0) emit(leftover);
      this.animationValue = this.targetValue;
      this.waiting = true;
      this.waitUntil = timeMs + this.progressTimeoutMs;
      return;
    }
    // `:212-228`: apply one threshold chunk immediately, then tween the rest linearly.
    const instantDelta = Math.sign(leftover) * this.thresholdPx;
    emit(instantDelta);
    const currentAnimationValue = this.animationValue + instantDelta;
    this.animationValue = currentAnimationValue;
    const duration = Math.min(
      Math.round(Math.abs(this.targetValue - currentAnimationValue) / this.speedPxPerMs),
      this.maxDurationMs,
    );
    this.animFrom = currentAnimationValue;
    this.animTo = this.targetValue;
    this.animStart = timeMs;
    this.animDuration = duration;
    this.lastValue = currentAnimationValue;
    this.animating = true;
  }
}

export interface SpringSample {
  value: number;
  velocity: number;
}

/**
 * Compose's mass-1 spring toward 0 (`SpringSimulation`): stiffness k, dampingRatio ζ,
 * damping = 2 ζ sqrt(k), initial position and initial velocity in px and px/s. The closed form
 * keeps `initialVelocity` exact (a semi-implicit integrator would not).
 */
export function springStateAt(
  initialValue: number,
  initialVelocity: number,
  spring: HeroStretchSpring,
  timeSeconds: number,
): SpringSample {
  const t = Math.max(0, timeSeconds);
  const omega0 = Math.sqrt(Math.max(0, spring.stiffness));
  if (omega0 === 0 || t === 0) {
    if (omega0 === 0) {
      // No restoring force: linear motion until the caller stops it.
      return { value: initialValue + initialVelocity * t, velocity: initialVelocity };
    }
    return { value: initialValue, velocity: initialVelocity };
  }
  const zeta = spring.dampingRatio;
  if (Math.abs(zeta - 1) < 1e-9) {
    // Critically damped: x(t) = (x0 + (v0 + ω x0) t) e^(-ω t).
    const b = initialVelocity + omega0 * initialValue;
    const decay = Math.exp(-omega0 * t);
    const value = (initialValue + b * t) * decay;
    const velocity = (initialVelocity - omega0 * b * t) * decay;
    return { value, velocity };
  }
  if (zeta < 1) {
    // Underdamped: e^(-ζωt) (A cos(ωd t) + B sin(ωd t)).
    const omegaD = omega0 * Math.sqrt(1 - zeta * zeta);
    const decay = Math.exp(-zeta * omega0 * t);
    const a = initialValue;
    const b = (initialVelocity + zeta * omega0 * initialValue) / omegaD;
    const cos = Math.cos(omegaD * t);
    const sin = Math.sin(omegaD * t);
    const value = decay * (a * cos + b * sin);
    const velocity =
      decay *
      ((-zeta * omega0 * a + omegaD * b) * cos -
        (zeta * omega0 * b + omegaD * a) * sin);
    return { value, velocity };
  }
  // Overdamped: two real roots.
  const root = Math.sqrt(zeta * zeta - 1);
  const r1 = -zeta * omega0 + omega0 * root;
  const r2 = -zeta * omega0 - omega0 * root;
  const c2 = (initialVelocity - initialValue * r1) / (r2 - r1);
  const c1 = initialValue - c2;
  const e1 = Math.exp(r1 * t);
  const e2 = Math.exp(r2 * t);
  return {
    value: c1 * e1 + c2 * e2,
    velocity: c1 * r1 * e1 + c2 * r2 * e2,
  };
}

type ScrollSource = "user" | "fling";

export interface HeroStretchOptions {
  maxStretchPx?: number;
  /**
   * Whether the hero's list is the one on screen (Home: `screenActive && showHeroSlot`; Details:
   * the metadata is shown). Upstream's `HeroStretchOverscroll` lives on that `LazyColumn`, so an
   * inactive screen never receives the wheel. Defaults to always.
   */
  isEnabled?: () => boolean;
  isAtTop: () => boolean;
  isScrollInProgress?: () => boolean;
  onChange?: (stretchPx: number) => void;
  now?: () => number;
  requestFrame?: (callback: (time: number) => void) => number;
  cancelFrame?: (handle: number) => void;
  setTimer?: (callback: () => void, delayMs: number) => number;
  clearTimer?: (handle: number) => void;
}

function defaultNow(): number {
  return globalThis.performance?.now?.() ?? Date.now();
}

function defaultRequestFrame(callback: (time: number) => void): number {
  if (typeof requestAnimationFrame === "function") {
    return requestAnimationFrame(callback);
  }
  return Number(setTimeout(() => callback(defaultNow()), 16));
}

function defaultCancelFrame(handle: number): void {
  if (typeof cancelAnimationFrame === "function") {
    cancelAnimationFrame(handle);
  } else {
    clearTimeout(handle);
  }
}

function defaultSetTimer(callback: () => void, delayMs: number): number {
  return Number(setTimeout(callback, delayMs));
}

function defaultClearTimer(handle: number): void {
  clearTimeout(handle);
}

/** Mirrors `HeroStretchState` (`HeroStretchOverscroll.kt:51-163`). */
export class HeroStretchState {
  private readonly maxStretchPx: number;
  private readonly isEnabled: () => boolean;
  private readonly isAtTop: () => boolean;
  private readonly isScrollInProgress: () => boolean;
  private readonly onChange?: (stretchPx: number) => void;
  private readonly now: () => number;
  private readonly requestFrame: (callback: (time: number) => void) => number;
  private readonly cancelFrame: (handle: number) => void;
  private readonly setTimer: (callback: () => void, delayMs: number) => number;
  private readonly clearTimer: (handle: number) => void;

  private value = 0;
  private settleFrame: number | null = null;
  private settleActive = false;
  private idleTimer: number | null = null;
  private flingAbsorbed = false;

  constructor(options: HeroStretchOptions) {
    this.maxStretchPx = options.maxStretchPx ?? HERO_STRETCH_MAX;
    this.isEnabled = options.isEnabled ?? (() => true);
    this.isAtTop = () => this.isEnabled() && options.isAtTop();
    this.isScrollInProgress = options.isScrollInProgress ?? (() => false);
    this.onChange = options.onChange;
    this.now = options.now ?? defaultNow;
    this.requestFrame = options.requestFrame ?? defaultRequestFrame;
    this.cancelFrame = options.cancelFrame ?? defaultCancelFrame;
    this.setTimer = options.setTimer ?? defaultSetTimer;
    this.clearTimer = options.clearTimer ?? defaultClearTimer;
  }

  get stretchPx(): number {
    return this.value;
  }

  isAtScrollTop(): boolean {
    return this.isAtTop();
  }

  /** `isEnabled` of the options: the hero's screen is the one shown. */
  isActive(): boolean {
    return this.isEnabled();
  }

  private setValue(next: number): void {
    this.value = next;
    this.onChange?.(next);
  }

  private cancelSettle(): void {
    if (this.settleFrame !== null) {
      this.cancelFrame(this.settleFrame);
      this.settleFrame = null;
    }
    this.settleActive = false;
  }

  private snapTo(value: number): void {
    this.cancelSettle();
    this.setValue(clamp(value, 0, this.maxStretchPx));
  }

  private settle(initialVelocity: number, spring: HeroStretchSpring): void {
    this.cancelSettle();
    const from = this.value;
    if (from === 0 && initialVelocity === 0) {
      this.setValue(0);
      return;
    }
    const start = this.now();
    this.settleActive = true;
    const step = (now: number) => {
      if (!this.settleActive) return;
      const elapsed = Math.max(0, (now - start) / 1000);
      const sample = springStateAt(from, initialVelocity, spring, elapsed);
      if (
        elapsed > 0 &&
        (Math.abs(sample.value) <= 0.01 && Math.abs(sample.velocity) <= 0.1 ||
          elapsed > 10)
      ) {
        this.settleFrame = null;
        this.settleActive = false;
        this.setValue(0);
        return;
      }
      this.setValue(sample.value);
      this.settleFrame = this.requestFrame(step);
    };
    this.settleFrame = this.requestFrame(step);
  }

  /** `scheduleIdleSettle` (`HeroStretchOverscroll.kt:141-148`). */
  scheduleIdleSettle(): void {
    if (this.idleTimer !== null) this.clearTimer(this.idleTimer);
    this.idleTimer = this.setTimer(() => {
      this.idleTimer = null;
      if (
        !this.isScrollInProgress() &&
        this.value > 0.5 &&
        !this.settleActive
      ) {
        this.settle(0, HERO_STRETCH_RELEASE_SPRING);
      }
    }, HERO_STRETCH_IDLE_SETTLE_MS);
  }

  /** `NestedScrollConnection.onPreScroll` (`HeroStretchOverscroll.kt:64-77`). */
  onPreScroll(availableY: number, source: ScrollSource = "user"): number {
    if (source === "user") this.flingAbsorbed = false;
    const stretch = this.value;
    if (availableY < 0 && stretch > 0) {
      const consumedY = Math.max(availableY, -stretch);
      this.snapTo(stretch + consumedY);
      return consumedY;
    }
    return 0;
  }

  /**
   * `onPostScroll`'s `UserInput` branch (`HeroStretchOverscroll.kt:80-87`): snap the stretch by
   * `available.y * resistance` and restart the 140 ms idle settle. In CMP 1.13.0
   * `NestedScrollSource.Wheel` is `UserInput` (`NestedScrollModifier.kt:279-290`), so wheel
   * chunks reaching the top take this branch. The virtual Compose model owns the top check.
   */
  onWheelScrollLeftover(availableY: number): number {
    // Upstream's `onPostScroll` returns `Offset.Zero` unless the list is the one scrolled
    // (`!isAtTop()`); the virtual model owns the top itself, the screen must still be active.
    if (availableY <= 0 || !this.isEnabled()) return 0;
    const stretch = this.value;
    this.snapTo(
      stretch + availableY * heroStretchResistance(stretch, this.maxStretchPx),
    );
    this.scheduleIdleSettle();
    return availableY;
  }

  /** `NestedScrollConnection.onPostScroll` (`HeroStretchOverscroll.kt:79-99`). */
  onPostScroll(availableY: number, source: ScrollSource = "user"): number {
    if (availableY <= 0 || !this.isAtTop()) return 0;
    if (source === "user") {
      return this.onWheelScrollLeftover(availableY);
    } else if (!this.flingAbsorbed) {
      this.flingAbsorbed = true;
      if (!this.settleActive) {
        this.settle(availableY * HERO_STRETCH_FRAME_TO_VELOCITY, HERO_STRETCH_BOUNCE_SPRING);
      }
    }
    return availableY;
  }

  /** `NestedScrollConnection.onPreFling` (`HeroStretchOverscroll.kt:101-107`). */
  onPreFling(availableY: number): number {
    if (this.value <= 0.5) return 0;
    if (!this.settleActive) {
      this.settle(availableY * HERO_STRETCH_RELEASE_ABSORB, HERO_STRETCH_RELEASE_SPRING);
    }
    return availableY;
  }

  /** `NestedScrollConnection.onPostFling` (`HeroStretchOverscroll.kt:109-118`). */
  onPostFling(availableY: number): number {
    this.flingAbsorbed = false;
    if (this.value > 0.5 && !this.settleActive) {
      this.settle(0, HERO_STRETCH_RELEASE_SPRING);
    }
    return availableY > 0 && this.isAtTop() ? availableY : 0;
  }

  /** Desktop mouse-wheel path (`onWheelAtTop`, `HeroStretchOverscroll.kt:130-139`). */
  onWheelAtTop(deltaPx: number): boolean {
    if (deltaPx <= 0 || !this.isAtTop()) return false;
    const stretch = this.value;
    this.snapTo(stretch + deltaPx * heroStretchResistance(stretch, this.maxStretchPx));
    this.scheduleIdleSettle();
    return true;
  }

  /** New wheel gesture or downward scroll resets the per-gesture impact latch (`:62-65,79-93`). */
  resetFlingAbsorbed(): void {
    this.flingAbsorbed = false;
  }

  /**
   * `onPostScroll` non-UserInput branch (`HeroStretchOverscroll.kt:80-94`): the leftover delta
   * at impact becomes an initial velocity (`* 60`) on the bounce spring, once per gesture.
   */
  onScrollImpact(leftoverPx: number): boolean {
    if (leftoverPx <= 0 || !this.isAtTop() || this.flingAbsorbed) return false;
    this.flingAbsorbed = true;
    if (!this.settleActive) {
      this.settle(
        leftoverPx * HERO_STRETCH_FRAME_TO_VELOCITY,
        HERO_STRETCH_BOUNCE_SPRING,
      );
    }
    return true;
  }

  dispose(): void {
    this.cancelSettle();
    if (this.idleTimer !== null) {
      this.clearTimer(this.idleTimer);
      this.idleTimer = null;
    }
  }
}

const MODAL_LAYER_SELECTOR = '[role="dialog"], [aria-modal="true"]';

function canScrollY(element: Element, deltaY: number): boolean {
  if (typeof getComputedStyle !== "function") return false;
  const overflowY = getComputedStyle(element).overflowY;
  if (overflowY !== "auto" && overflowY !== "scroll" && overflowY !== "overlay") return false;
  const node = element as HTMLElement;
  if (node.scrollHeight <= node.clientHeight + 1) return false;
  return deltaY < 0
    ? node.scrollTop > 0
    : node.scrollTop + node.clientHeight < node.scrollHeight - 1;
}

/**
 * Whether a wheel event belongs to the hero's own list (`HeroStretchOverscroll` is a modifier of
 * the Home/Details `LazyColumn`): not from outside the screen's root (another screen, a portaled
 * panel), not from a dialog or sheet layer, and not from a nested scroller that can still scroll
 * in the wheel's direction (that scroller consumes it first in the nested-scroll chain). Events
 * aimed at the window, the document or the body (no element target) belong to the page.
 */
export function wheelTargetReachesHero(
  target: EventTarget | null,
  root: Element | null,
  deltaY: number,
): boolean {
  if (typeof Element === "undefined" || !(target instanceof Element)) return true;
  const doc = target.ownerDocument;
  if (target === doc?.body || target === doc?.documentElement) return true;
  if (root && !root.contains(target)) return false;
  if (target.closest(MODAL_LAYER_SELECTOR)) return false;
  for (
    let element: Element | null = target;
    element && element !== root && element !== doc?.body && element !== doc?.documentElement;
    element = element.parentElement
  ) {
    if (canScrollY(element, deltaY)) return false;
  }
  return true;
}

/** A wheel event's own scroll distance in CSS px (what the browser scrolls for it). */
export function wheelScrollDistancePx(deltaY: number, deltaMode: number, viewportHeightPx: number): number {
  if (!Number.isFinite(deltaY)) return 0;
  const magnitude = Math.abs(deltaY);
  if (deltaMode === 1) return magnitude * 16;
  if (deltaMode === 2) return magnitude * Math.max(0, viewportHeightPx);
  return magnitude;
}

export interface HeroStretchWheelOptions {
  /** The screen's root element; wheel events from elements outside it are ignored. */
  root?: () => Element | null;
}

/**
 * Attaches the desktop wheel path: wheel up at the top stretches and consumes the event; wheel
 * down while stretched consumes the stretch first (the remaining delta scrolls the page), as
 * `onPreScroll` does (`HeroStretchOverscroll.kt:64-77, 169-183`).
 */
export function bindHeroStretchWheel(
  state: HeroStretchState,
  target: EventTarget = window,
  options: HeroStretchWheelOptions = {},
): () => void {
  const view = typeof window !== "undefined" ? window : null;
  const now = () => (typeof performance !== "undefined" ? performance.now() : Date.now());
  let lastWheelAt = -Infinity;
  let lastScrollAt = -Infinity;
  let previousFrameY = view?.scrollY ?? 0;
  let virtualScrollTop = previousFrameY;
  let rafId = 0;
  const animation = new ComposeWheelAnimation();

  const onChunk = (deltaPx: number): number => {
    if (!Number.isFinite(deltaPx) || deltaPx <= 0) return deltaPx;
    const consumed = Math.min(Math.max(0, virtualScrollTop), deltaPx);
    virtualScrollTop = Math.max(0, virtualScrollTop - consumed);
    const leftover = deltaPx - consumed;
    if (leftover > 0) {
      // Upstream wheel chunks reach `onPostScroll(UserInput)`, whose return value reports
      // `available` as consumed so the animation keeps dispatching all remaining chunks.
      state.onWheelScrollLeftover(leftover);
    }
    return deltaPx;
  };

  const frame = (time?: number) => {
    rafId = 0;
    if (!view) return;
    const at = typeof time === "number" ? time : now();
    animation.advance(at, onChunk);
    const y = view.scrollY;
    if (y > previousFrameY + 0.5) {
      // A downward scroll starts a new gesture (`onPreScroll`/`onPostFling` reset).
      animation.reset();
      state.resetFlingAbsorbed();
      lastScrollAt = at;
    }
    previousFrameY = y;
    if (animation.isRunning(at)) scheduleFrame();
  };

  const scheduleFrame = () => {
    if (rafId !== 0 || typeof requestAnimationFrame !== "function") return;
    rafId = requestAnimationFrame(frame);
  };

  const onScroll = () => {
    lastScrollAt = now();
    scheduleFrame();
  };

  const onWheel = (event: Event) => {
    const wheel = event as WheelEvent;
    if (wheel.defaultPrevented || wheel.ctrlKey || wheel.metaKey || wheel.altKey) return;
    const deltaY = wheel.deltaY;
    if (!Number.isFinite(deltaY) || deltaY === 0) return;
    // RHS-01: only the hero's own list reaches `HeroStretchOverscroll` upstream. An inactive screen,
    // a dialog or panel above it, or a nested scroller that still scrolls keeps its wheel.
    if (!state.isActive() || !wheelTargetReachesHero(wheel.target, options.root?.() ?? null, deltaY)) {
      animation.reset();
      return;
    }
    const at = now();
    if (
      at - lastWheelAt >= HERO_STRETCH_IDLE_SETTLE_MS &&
      at - lastScrollAt >= HERO_STRETCH_IDLE_SETTLE_MS
    ) {
      state.resetFlingAbsorbed();
    }
    lastWheelAt = at;
    const deltaPx = heroStretchWheelPx(deltaY, wheel.deltaMode);
    if (deltaPx <= 0) return;
    if (deltaY < 0) {
      const viewportHeight = view?.innerHeight ?? 0;
      const composeDelta = composeWheelDeltaPx(deltaY, wheel.deltaMode, viewportHeight);
      if (animation.isRunning(at)) {
        // While a wheel animation is running, Compose's scrollable consumes the pointer event
        // on the Initial pass and queues it; the HeroStretch pointerInput path does not run.
        if (composeDelta > 0) {
          animation.push(composeDelta, at, onChunk);
          lastScrollAt = at;
          scheduleFrame();
        }
        if (view && view.scrollY <= 0) wheel.preventDefault();
        return;
      }
      // Keep the existing at-top wheel path unchanged.
      if (state.onWheelAtTop(deltaPx)) {
        wheel.preventDefault();
        return;
      }
      if (view && !state.isAtScrollTop()) {
        // New gesture: the virtual Compose scroll begins at the native scroll position.
        virtualScrollTop = view.scrollY;
        if (composeDelta > 0) {
          animation.push(composeDelta, at, onChunk);
          scheduleFrame();
        }
        lastScrollAt = at;
      }
      return;
    }
    animation.reset();
    state.resetFlingAbsorbed();
    if (!state.isAtScrollTop() || state.stretchPx <= 0) return;
    // RHS-02: `onPreScroll` takes the stretch out of the wheel's own scroll delta and the list
    // scrolls by the rest, so use the distance the browser would scroll for this event (the
    // port keeps native wheel scrolling), not the 48 dp hero step.
    const distancePx = wheelScrollDistancePx(deltaY, wheel.deltaMode, view?.innerHeight ?? 0);
    if (distancePx <= 0) return;
    const consumedY = state.onPreScroll(-Math.min(distancePx, state.stretchPx), "user");
    if (consumedY >= 0) return;
    wheel.preventDefault();
    state.scheduleIdleSettle();
    const remaining = distancePx + consumedY;
    if (remaining > 0 && typeof window !== "undefined") {
      window.scrollBy(0, remaining);
    }
  };
  target.addEventListener("wheel", onWheel, { passive: false });
  view?.addEventListener("scroll", onScroll, { passive: true });
  scheduleFrame();
  return () => {
    target.removeEventListener("wheel", onWheel);
    view?.removeEventListener("scroll", onScroll);
    if (rafId !== 0 && typeof cancelAnimationFrame === "function") {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
  };
}
