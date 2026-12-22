// Compose `Animatable` equivalents driven by `requestAnimationFrame`: `animateTo` with a
// `spring` (mass 1, `stiffness`, `dampingRatio`, `visibilityThreshold`) or a `tween`
// (`durationMillis` with an easing curve). A new animation cancels the running one, as
// `Animatable.animateTo` does.

import { cubicBezier, fastOutSlowInEasing } from "./easing";

export { cubicBezier };

/** `NuvioTokens.Motion.standard`. */
export const standardEasing = cubicBezier(0.2, 0, 0, 1);
/** `FastOutSlowInEasing` (also the default `tween` easing). */
export { fastOutSlowInEasing };

export interface SpringSpec {
  kind: "spring";
  stiffness: number;
  dampingRatio: number;
  visibilityThreshold: number;
}

export interface TweenSpec {
  kind: "tween";
  durationMillis: number;
  easing: (t: number) => number;
}

export const spring = (stiffness: number, dampingRatio: number, visibilityThreshold = 0.01): SpringSpec => ({
  kind: "spring",
  stiffness,
  dampingRatio,
  visibilityThreshold,
});

export const tween = (durationMillis: number, easing = fastOutSlowInEasing): TweenSpec => ({
  kind: "tween",
  durationMillis,
  easing,
});

/** A float that animates and reports each frame through `onFrame`. */
export class Animatable {
  value: number;
  private velocity = 0;
  private frame = 0;
  private settle: (() => void) | null = null;

  constructor(
    initial: number,
    private readonly onFrame: () => void,
  ) {
    this.value = initial;
  }

  animateTo(target: number, spec: SpringSpec | TweenSpec): Promise<void> {
    this.stop();
    return new Promise((resolve) => {
      this.settle = resolve;
      const from = this.value;
      let start = 0;
      let last = 0;
      const step = (now: number) => {
        if (start === 0) {
          start = now;
          last = now;
        }
        if (spec.kind === "tween") {
          const fraction = spec.durationMillis <= 0 ? 1 : Math.min(1, (now - start) / spec.durationMillis);
          this.value = from + (target - from) * spec.easing(fraction);
          this.onFrame();
          if (fraction >= 1) return this.finish(target);
        } else {
          // Semi-implicit Euler in 4 ms sub-steps of the damped spring.
          let remaining = Math.min(0.064, (now - last) / 1000);
          last = now;
          const damping = 2 * spec.dampingRatio * Math.sqrt(spec.stiffness);
          while (remaining > 0) {
            const dt = Math.min(0.004, remaining);
            const acceleration = -spec.stiffness * (this.value - target) - damping * this.velocity;
            this.velocity += acceleration * dt;
            this.value += this.velocity * dt;
            remaining -= dt;
          }
          this.onFrame();
          if (
            Math.abs(this.value - target) < spec.visibilityThreshold &&
            Math.abs(this.velocity) < spec.visibilityThreshold * 10
          ) {
            return this.finish(target);
          }
        }
        this.frame = requestAnimationFrame(step);
      };
      this.frame = requestAnimationFrame(step);
    });
  }

  /** Cancels the running animation; its promise resolves where it stopped. */
  stop() {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
    const settle = this.settle;
    this.settle = null;
    settle?.();
  }

  private finish(target: number) {
    this.value = target;
    this.velocity = 0;
    this.frame = 0;
    this.onFrame();
    const settle = this.settle;
    this.settle = null;
    settle?.();
  }
}

export const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
