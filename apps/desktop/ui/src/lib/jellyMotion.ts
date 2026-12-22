// Port of the top bar's jelly selection pill (`core/ui/jelly/JellySpring.kt`, `JellyMotion.kt`,
// `JellyDrawing.kt`). Units are dp, which are CSS px in the main WebView (SC-02).

/** `JellySpring`: an analytic damped spring stepped by the frame delta. */
export class JellySpring {
  value: number;
  velocity = 0;
  private readonly stiffness: number;
  private readonly dampingRatio: number;

  constructor(value: number, stiffness: number, dampingRatio: number) {
    this.value = value;
    this.stiffness = stiffness;
    this.dampingRatio = dampingRatio;
  }

  isAtRest(target: number): boolean {
    return Math.abs(this.value - target) < 0.0001 && Math.abs(this.velocity) < 0.0001;
  }

  snapTo(target: number) {
    this.value = target;
    this.velocity = 0;
  }

  advance(target: number, seconds: number) {
    if (this.isAtRest(target)) {
      this.snapTo(target);
      return;
    }
    const displacement = this.value - target;
    const frequency = Math.sqrt(this.stiffness);
    if (this.dampingRatio === 1) {
      const decay = Math.exp(-frequency * seconds);
      const coefficient = this.velocity + frequency * displacement;
      this.value = target + (displacement + coefficient * seconds) * decay;
      this.velocity = (this.velocity - frequency * coefficient * seconds) * decay;
    } else {
      const damping = this.dampingRatio * frequency;
      const damped = frequency * Math.sqrt(1 - this.dampingRatio * this.dampingRatio);
      const decay = Math.exp(-damping * seconds);
      const cosine = Math.cos(damped * seconds);
      const sine = Math.sin(damped * seconds);
      const positionCoefficient = (this.velocity + damping * displacement) / damped;
      const velocityCoefficient = (damping * this.velocity + this.stiffness * displacement) / damped;
      this.value = target + decay * (displacement * cosine + positionCoefficient * sine);
      this.velocity = decay * (this.velocity * cosine - velocityCoefficient * sine);
    }
  }
}

/** `jellyRubberBand`. */
export function jellyRubberBand(distance: number, dimension: number): number {
  if (distance === 0 || dimension <= 0) return 0;
  const damped = (1 - 1 / ((Math.abs(distance) * 0.14) / dimension + 1)) * dimension;
  return distance < 0 ? -damped : damped;
}

/** `jellyPanelOffset`. */
export function jellyPanelOffset(rawOffset: number, width: number): number {
  if (width <= 0 || rawOffset === 0) return 0;
  const fraction = Math.min(1, Math.max(-1, rawOffset / width));
  const x = Math.abs(fraction);
  let low = 0;
  let high = 1;
  let parameter = x;
  for (let i = 0; i < 10; i += 1) {
    const bezierX = parameter * parameter * (3 * (1 - parameter) * 0.58 + parameter);
    if (bezierX < x) low = parameter;
    else high = parameter;
    parameter = (low + high) / 2;
  }
  const eased = parameter * parameter * (3 * (1 - parameter) + parameter);
  return (fraction < 0 ? -4 : 4) * eased;
}

export interface JellyFrame {
  position: number;
  pillScaleX: number;
  pillScaleY: number;
  contentScale: number;
  panelOffset: number;
  trackScale: number;
  trackScaleX: number;
  trackOffsetY: number;
  originX: number;
  glowY: number;
  glowOpacity: number;
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** `JellyMotion`: the pill position, squash and the track press distortion. */
export class JellyMotion {
  private readonly position: JellySpring;
  private readonly velocity = new JellySpring(0, 300, 0.5);
  private readonly press = new JellySpring(0, 1000, 1);
  private readonly scaleX = new JellySpring(1, 250, 0.6);
  private readonly scaleY = new JellySpring(1, 250, 0.7);
  private readonly panel = new JellySpring(0, 300, 1);
  private static readonly distortionDamping = 18 / (2 * Math.sqrt(240 * 0.9));
  private readonly trackY = new JellySpring(0, 240 / 0.9, JellyMotion.distortionDamping);
  private readonly trackX = new JellySpring(1, 240 / 0.9, JellyMotion.distortionDamping);
  private readonly trackPress = new JellySpring(1, 240 / 0.9, JellyMotion.distortionDamping);
  private readonly glow = new JellySpring(0, 240 / 0.9, JellyMotion.distortionDamping);
  private target: number;
  private pressTarget = 0;
  private shapeTarget = 1;
  private releasePending = false;
  private downX = 0;
  private downY = 0;
  private dragStartTarget: number;
  private dragStartPanel = 0;
  private dragStartY = 0;
  private movedDistance = 0;
  private originX = 0;
  private width = 0;
  private height = 64;
  private tabCount: number;

  dragging = false;
  running = false;
  frame: JellyFrame;

  constructor(initialIndex: number, count: number) {
    this.position = new JellySpring(Math.max(0, initialIndex), 1000, 1);
    this.target = this.position.value;
    this.dragStartTarget = this.target;
    this.tabCount = count;
    this.frame = this.makeFrame();
  }

  private get maxIndex() {
    return Math.max(0, this.tabCount - 1);
  }

  private get tabWidth() {
    return Math.max(0, (this.width - 8) / Math.max(1, this.tabCount));
  }

  resize(width: number, height: number, count: number) {
    this.width = width;
    this.height = height;
    this.tabCount = count;
    this.target = clamp(this.target, 0, this.maxIndex);
    if (!this.dragging) this.originX = this.width / 2;
    this.publish();
  }

  select(index: number) {
    this.dragging = false;
    if (index >= 0) this.target = Math.min(index, this.maxIndex);
    this.releasePending = true;
    this.pressTarget = 0;
    this.shapeTarget = 1;
    this.running = true;
  }

  begin(x: number, y: number) {
    this.downX = x;
    this.downY = clamp(y, 0, this.height);
    this.originX = clamp(this.downX, 0, this.width);
    this.dragStartY = this.trackY.value;
    this.movedDistance = 0;
    if (this.tabWidth > 0) this.target = this.indexAt(this.downX);
    this.dragStartTarget = this.target;
    this.dragStartPanel = this.panel.value;
    this.dragging = true;
    this.releasePending = false;
    this.pressTarget = 1;
    this.shapeTarget = 1.3;
    this.panel.velocity = 0;
    this.running = true;
  }

  drag(dx: number, dy: number) {
    if (!this.dragging || this.tabWidth <= 0) return;
    this.target = clamp(this.dragStartTarget + dx / this.tabWidth, 0, this.maxIndex);
    this.panel.snapTo(this.dragStartPanel + dx);
    this.trackY.snapTo(this.dragStartY + jellyRubberBand(dy, this.height) * 0.25);
    this.trackX.snapTo(1 - Math.min(1, Math.abs(dy) / 700) * 0.08);
    this.originX = clamp(this.downX + dx, 0, this.width);
    this.movedDistance = Math.max(this.movedDistance, Math.max(Math.abs(dx), Math.abs(dy)));
    this.publish();
  }

  finish(): number {
    const index =
      this.movedDistance < 4 && this.tabWidth > 0
        ? clamp(Math.trunc(this.dragStartTarget), 0, this.maxIndex)
        : clamp(Math.floor(this.target + 0.5), 0, this.maxIndex);
    this.dragging = false;
    this.panel.velocity = 0;
    this.target = index;
    this.releasePending = true;
    this.running = true;
    return index;
  }

  cancel(selectedIndex: number) {
    this.dragging = false;
    this.panel.velocity = 0;
    this.select(selectedIndex);
  }

  advance(seconds: number) {
    const delta = clamp(seconds, 0, 0.064);
    this.target = clamp(this.target, 0, this.maxIndex);
    this.position.advance(this.target, delta);
    this.velocity.advance(this.dragging && this.maxIndex > 0 ? this.position.velocity / this.maxIndex : 0, delta);
    if (!this.dragging) this.panel.advance(0, delta);
    if (this.releasePending && Math.abs(this.position.value - this.target) < Math.max(1, this.maxIndex) * 0.025) {
      this.releasePending = false;
      this.pressTarget = 0;
      this.shapeTarget = 1;
    }
    this.press.advance(this.pressTarget, delta);
    this.scaleX.advance(this.shapeTarget, delta);
    this.scaleY.advance(this.shapeTarget, delta);
    this.trackPress.advance(this.dragging ? 1.025 : 1, delta);
    this.glow.advance(this.dragging ? 1 : 0, delta);
    if (!this.dragging) {
      this.trackY.advance(0, delta);
      this.trackX.advance(1, delta);
      if (this.trackX.isAtRest(1)) this.originX = this.width / 2;
    }
    this.publish();
    this.running =
      this.dragging ||
      this.releasePending ||
      !this.position.isAtRest(this.target) ||
      !this.velocity.isAtRest(0) ||
      !this.press.isAtRest(0) ||
      !this.scaleX.isAtRest(1) ||
      !this.scaleY.isAtRest(1) ||
      !this.panel.isAtRest(0) ||
      !this.trackY.isAtRest(0) ||
      !this.trackX.isAtRest(1) ||
      !this.trackPress.isAtRest(1) ||
      !this.glow.isAtRest(0);
  }

  private indexAt(x: number): number {
    return clamp(Math.floor((x - 4) / this.tabWidth), 0, this.maxIndex);
  }

  private makeFrame(): JellyFrame {
    const speed = this.velocity.value / 10;
    return {
      position: this.position.value,
      pillScaleX: this.scaleX.value / (1 - clamp(speed * 0.75, -0.2, 0.2)),
      pillScaleY: this.scaleY.value * (1 - clamp(speed * 0.25, -0.2, 0.2)),
      contentScale: 1 + 0.2 * this.press.value,
      panelOffset: jellyPanelOffset(this.panel.value, this.width),
      trackScale: this.trackPress.value,
      trackScaleX: this.trackX.value,
      trackOffsetY: this.trackY.value,
      originX: this.originX,
      glowY: this.downY,
      glowOpacity: clamp(this.glow.value, 0, 1),
    };
  }

  private publish() {
    this.frame = this.makeFrame();
  }
}

export interface JellyPillRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
  radiusX: number;
  radiusY: number;
}

/** `jellyPillPath`: a rounded rect inset 4 dp, one tab wide, scaled around its centre. */
export function jellyPillRect(frame: JellyFrame, count: number, width: number, height: number): JellyPillRect {
  const inset = 4;
  const tabWidth = (width - 2 * inset) / count;
  const itemHeight = height - 2 * inset;
  const centerX = inset + (frame.position + 0.5) * tabWidth;
  const halfWidth = (tabWidth * frame.pillScaleX) / 2;
  const halfHeight = (itemHeight * frame.pillScaleY) / 2;
  const radius = Math.min(tabWidth, itemHeight) / 2;
  const rect = {
    left: centerX - halfWidth,
    top: height / 2 - halfHeight,
    right: centerX + halfWidth,
    bottom: height / 2 + halfHeight,
    radiusX: radius * frame.pillScaleX,
    radiusY: radius * frame.pillScaleY,
  };
  // Compose's `RoundRect` scales oversized corner radii down to fit, like SVG does.
  rect.radiusX = Math.max(0, Math.min(rect.radiusX, (rect.right - rect.left) / 2));
  rect.radiusY = Math.max(0, Math.min(rect.radiusY, (rect.bottom - rect.top) / 2));
  return rect;
}

const n = (value: number) => Number(value.toFixed(3));

/** SVG path data of a pill rect, for a CSS `clip-path: path(...)`. */
export function jellyPillPathData(rect: JellyPillRect): string {
  const { left, top, right, bottom, radiusX: rx, radiusY: ry } = rect;
  return (
    `M${n(left + rx)} ${n(top)}H${n(right - rx)}A${n(rx)} ${n(ry)} 0 0 1 ${n(right)} ${n(top + ry)}` +
    `V${n(bottom - ry)}A${n(rx)} ${n(ry)} 0 0 1 ${n(right - rx)} ${n(bottom)}H${n(left + rx)}` +
    `A${n(rx)} ${n(ry)} 0 0 1 ${n(left)} ${n(bottom - ry)}V${n(top + ry)}A${n(rx)} ${n(ry)} 0 0 1 ${n(left + rx)} ${n(top)}Z`
  );
}
