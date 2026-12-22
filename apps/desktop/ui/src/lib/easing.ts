// Easing curves shared by the Compose `Animatable` port (`motion.ts`) and keyboard navigation.

/** `CubicBezierEasing(a, b, c, d)`. */
export function cubicBezier(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
  const sample = (a: number, b: number, t: number) => {
    const u = 1 - t;
    return 3 * u * u * t * a + 3 * u * t * t * b + t * t * t;
  };
  return (x: number) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let low = 0;
    let high = 1;
    let t = x;
    for (let i = 0; i < 24; i += 1) {
      const value = sample(x1, x2, t);
      if (Math.abs(value - x) < 1e-5) break;
      if (value < x) low = t;
      else high = t;
      t = (low + high) / 2;
    }
    return sample(y1, y2, t);
  };
}

/** `FastOutSlowInEasing`. */
export const fastOutSlowInEasing = cubicBezier(0.4, 0, 0.2, 1);
