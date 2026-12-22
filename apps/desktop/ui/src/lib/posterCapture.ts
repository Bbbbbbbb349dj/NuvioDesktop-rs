// Helpers for painting the lifted poster clone onto the disintegration capture canvas
// (`NuvioPosterZoomActionOverlay.captureBitmap`): computed object-fit/object-position and
// CSS `linear-gradient()` support for the DOM layers the old capture dropped.

export type ObjectPosition = { x: number; y: number };

function keywordPosition(token: string): number | null {
  switch (token.toLowerCase()) {
    case "left":
    case "top":
      return 0;
    case "center":
      return 0.5;
    case "right":
    case "bottom":
      return 1;
    default:
      return null;
  }
}

/** Parses computed `object-position` (keywords, percentages; pixel values are not needed here). */
export function parseObjectPosition(value: string | null | undefined): ObjectPosition {
  const tokens = (value ?? "").trim().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) return { x: 0.5, y: 0.5 };
  const parse = (token: string, axis: "x" | "y"): number => {
    const keyword = keywordPosition(token);
    if (keyword !== null) {
      if (axis === "x" && /top|bottom/.test(token)) return 0.5;
      if (axis === "y" && /left|right/.test(token)) return 0.5;
      return keyword;
    }
    if (token.endsWith("%")) {
      const value = Number.parseFloat(token);
      return Number.isFinite(value) ? value / 100 : 0.5;
    }
    return 0.5;
  };
  if (tokens.length === 1) {
    const single = tokens[0].toLowerCase();
    if (/top|bottom/.test(single)) return { x: 0.5, y: parse(tokens[0], "y") };
    return { x: parse(tokens[0], "x"), y: 0.5 };
  }
  return { x: parse(tokens[0], "x"), y: parse(tokens[1], "y") };
}

/** Destination rectangle for drawing an image with CSS `object-fit` / `object-position`. */
export function objectFitRect(
  naturalWidth: number,
  naturalHeight: number,
  boxX: number,
  boxY: number,
  boxWidth: number,
  boxHeight: number,
  fit: string,
  position: string | null | undefined,
): { x: number; y: number; width: number; height: number } {
  const safeWidth = Math.max(1, naturalWidth);
  const safeHeight = Math.max(1, naturalHeight);
  const normalizedFit = fit.trim().toLowerCase();
  let scaleX = boxWidth / safeWidth;
  let scaleY = boxHeight / safeHeight;
  if (normalizedFit === "cover") {
    const scale = Math.max(scaleX, scaleY);
    scaleX = scale;
    scaleY = scale;
  } else if (normalizedFit === "contain") {
    const scale = Math.min(scaleX, scaleY);
    scaleX = scale;
    scaleY = scale;
  } else if (normalizedFit === "none") {
    scaleX = 1;
    scaleY = 1;
  } else if (normalizedFit === "scale-down") {
    const scale = Math.min(1, scaleX, scaleY);
    scaleX = scale;
    scaleY = scale;
  }
  const width = safeWidth * scaleX;
  const height = safeHeight * scaleY;
  const { x: posX, y: posY } = parseObjectPosition(position);
  return {
    x: boxX + (boxWidth - width) * posX,
    y: boxY + (boxHeight - height) * posY,
    width,
    height,
  };
}

export type LinearGradientStop = { position: number | null; color: string };

export type LinearGradientSpec = {
  angleDeg: number;
  stops: LinearGradientStop[];
};

function splitTopLevel(input: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < input.length; i++) {
    const ch = input[i];
    if (ch === "(") depth++;
    else if (ch === ")") depth = Math.max(0, depth - 1);
    else if (ch === "," && depth === 0) {
      parts.push(input.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(input.slice(start));
  return parts;
}

function directionAngle(token: string): number | null {
  const lower = token.trim().toLowerCase();
  const deg = /^(-?(?:\d+\.?\d*|\.\d+))deg$/.exec(lower);
  if (deg) return Number.parseFloat(deg[1]);
  if (lower === "to top") return 0;
  if (lower === "to right") return 90;
  if (lower === "to bottom") return 180;
  if (lower === "to left") return 270;
  return null;
}

/** Parses the first computed `linear-gradient(...)` (angle/direction + color stops). */
export function parseLinearGradient(backgroundImage: string | null | undefined): LinearGradientSpec | null {
  if (!backgroundImage) return null;
  const start = backgroundImage.toLowerCase().indexOf("linear-gradient(");
  if (start < 0) return null;
  const bodyStart = start + "linear-gradient(".length;
  let depth = 1;
  let end = -1;
  for (let i = bodyStart; i < backgroundImage.length; i++) {
    const ch = backgroundImage[i];
    if (ch === "(") depth++;
    else if (ch === ")") {
      depth--;
      if (depth === 0) {
        end = i;
        break;
      }
    }
  }
  if (end < 0) return null;
  const tokens = splitTopLevel(backgroundImage.slice(bodyStart, end))
    .map((token) => token.trim())
    .filter(Boolean);
  if (tokens.length === 0) return null;
  let angleDeg = 180;
  let firstStop = 0;
  const direction = directionAngle(tokens[0]);
  if (direction !== null) {
    angleDeg = direction;
    firstStop = 1;
  }
  const stops: LinearGradientStop[] = [];
  for (const token of tokens.slice(firstStop)) {
    let color = token;
    let position: number | null = null;
    const percent = /^(.*?)\s+(-?(?:\d+\.?\d*|\.\d+))%$/.exec(token);
    if (percent) {
      color = percent[1].trim();
      position = Number.parseFloat(percent[2]) / 100;
    }
    if (color) stops.push({ position, color });
  }
  if (stops.length === 0) return null;
  return { angleDeg, stops };
}

export function linearGradientPoints(
  x: number,
  y: number,
  width: number,
  height: number,
  angleDeg: number,
): { x0: number; y0: number; x1: number; y1: number } {
  const radians = (angleDeg * Math.PI) / 180;
  const dx = Math.sin(radians);
  const dy = -Math.cos(radians);
  const length = Math.abs(width * dx) + Math.abs(height * dy);
  const cx = x + width / 2;
  const cy = y + height / 2;
  return {
    x0: cx - (dx * length) / 2,
    y0: cy - (dy * length) / 2,
    x1: cx + (dx * length) / 2,
    y1: cy + (dy * length) / 2,
  };
}

/** Paints a computed CSS `linear-gradient(...)` inside `rect` (returns false if not a gradient). */
export function drawCssLinearGradient(
  ctx: CanvasRenderingContext2D,
  backgroundImage: string | null | undefined,
  x: number,
  y: number,
  width: number,
  height: number,
): boolean {
  const spec = parseLinearGradient(backgroundImage);
  if (!spec) return false;
  const points = linearGradientPoints(x, y, width, height, spec.angleDeg);
  const gradient = ctx.createLinearGradient(points.x0, points.y0, points.x1, points.y1);
  const lastIndex = Math.max(1, spec.stops.length - 1);
  spec.stops.forEach((stop, index) => {
    const position = stop.position ?? index / lastIndex;
    gradient.addColorStop(Math.min(1, Math.max(0, position)), stop.color);
  });
  const previousFill = ctx.fillStyle;
  ctx.fillStyle = gradient;
  ctx.fillRect(x, y, width, height);
  ctx.fillStyle = previousFill;
  return true;
}

function parseRadius(style: CSSStyleDeclaration, width: number, height: number, scale: number): number {
  const raw = style.borderRadius.trim().split(/[\s/]+/)[0] ?? "";
  if (!raw) return 0;
  if (raw.endsWith("%")) {
    return (Math.min(width, height) * Number.parseFloat(raw)) / 100;
  }
  const value = Number.parseFloat(raw);
  return Number.isFinite(value) ? value * scale : 0;
}

function relativeRect(
  element: Element,
  rootRect: DOMRect,
  logicalWidth: number,
  logicalHeight: number,
): { x: number; y: number; width: number; height: number } {
  const rect = element.getBoundingClientRect();
  const scaleX = logicalWidth / Math.max(1, rootRect.width);
  const scaleY = logicalHeight / Math.max(1, rootRect.height);
  return {
    x: (rect.left - rootRect.left) * scaleX,
    y: (rect.top - rootRect.top) * scaleY,
    width: rect.width * scaleX,
    height: rect.height * scaleY,
  };
}

async function loadImage(source: string | null | undefined): Promise<HTMLImageElement | null> {
  if (!source) return null;
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = source;
  try {
    await image.decode();
  } catch {
    // Skip an unavailable layer; the rest of the card is still painted.
  }
  return image.naturalWidth > 0 ? image : null;
}

function clipRounded(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
) {
  ctx.beginPath();
  if (radius > 0.01) ctx.roundRect(x, y, width, height, Math.min(radius, width / 2, height / 2));
  else ctx.rect(x, y, width, height);
  ctx.clip();
}

/**
 * DOM-to-canvas capture of a card/postcard (`DisintegratingContainer` and the poster zoom
 * overlay): paints backgrounds, CSS linear gradients, images (object-fit/position), inline
 * SVG and direct text nodes in DOM paint order, clipping overflow/radius per element.
 */
export async function captureElementBitmap(
  root: Element,
  width: number,
  height: number,
): Promise<HTMLCanvasElement | null> {
  const ratio = window.devicePixelRatio || 1;
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(width * ratio));
  canvas.height = Math.max(1, Math.round(height * ratio));
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  const context: CanvasRenderingContext2D = ctx;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  const rootRect = root.getBoundingClientRect();
  const layoutWidth = root instanceof HTMLElement && root.offsetWidth > 0 ? root.offsetWidth : rootRect.width;
  const scale = width / Math.max(1, layoutWidth);

  async function paintTextNode(textNode: Text, parentStyle: CSSStyleDeclaration) {
    const text = (textNode.textContent ?? "").replace(/\s+/g, " ").trim();
    if (!text) return;
    const range = document.createRange();
    range.selectNodeContents(textNode);
    const rects = [...range.getClientRects()];
    if (rects.length === 0) return;
    const fontSize = (Number.parseFloat(parentStyle.fontSize) || 12) * scale;
    context.save();
    context.font = `${parentStyle.fontStyle} ${parentStyle.fontWeight} ${fontSize}px ${parentStyle.fontFamily}`;
    context.fillStyle = parentStyle.color;
    context.textBaseline = "alphabetic";
    if (parentStyle.letterSpacing && "letterSpacing" in context) {
      (context as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing =
        parentStyle.letterSpacing;
    }
    const scaleX = width / Math.max(1, rootRect.width);
    const scaleY = height / Math.max(1, rootRect.height);
    for (const rawRect of rects) {
      const rect = {
        x: (rawRect.left - rootRect.left) * scaleX,
        y: (rawRect.top - rootRect.top) * scaleY,
        width: rawRect.width * scaleX,
        height: rawRect.height * scaleY,
      };
      if (rect.width <= 0 || rect.height <= 0) continue;
      context.fillText(text, rect.x, rect.y + (rect.height + fontSize * 0.72) / 2);
    }
    context.restore();
  }

  async function paintSvg(element: SVGElement, rect: { x: number; y: number; width: number; height: number }, style: CSSStyleDeclaration) {
    const clone = element.cloneNode(true) as SVGElement;
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    clone.style.color = style.color;
    const fill = style.fill && !style.fill.includes("url(") ? style.fill : style.color;
    clone.style.fill = fill;
    clone.setAttribute("fill", fill);
    const serialized = new XMLSerializer().serializeToString(clone);
    const image = await loadImage(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(serialized)}`);
    if (image) context.drawImage(image, rect.x, rect.y, rect.width, rect.height);
  }

  async function paintElement(element: Element) {
    if (!(element instanceof HTMLElement || element instanceof SVGElement)) return;
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility === "hidden" || style.visibility === "collapse") {
      return;
    }
    const opacity = Number.parseFloat(style.opacity);
    if (Number.isFinite(opacity) && opacity <= 0) return;
    const rect = relativeRect(element, rootRect, width, height);
    if (rect.width <= 0.001 || rect.height <= 0.001) return;
    if (element instanceof SVGElement) {
      await paintSvg(element, rect, style);
      return;
    }
    context.save();
    if (Number.isFinite(opacity) && opacity < 1) context.globalAlpha *= opacity;
    const radius = parseRadius(style, rect.width, rect.height, scale);
    const hasBackground =
      (style.backgroundColor && style.backgroundColor !== "rgba(0, 0, 0, 0)" && style.backgroundColor !== "transparent") ||
      (style.backgroundImage && style.backgroundImage !== "none");
    if (hasBackground) {
      context.save();
      clipRounded(context, rect.x, rect.y, rect.width, rect.height, radius);
      if (style.backgroundColor && style.backgroundColor !== "rgba(0, 0, 0, 0)" && style.backgroundColor !== "transparent") {
        context.fillStyle = style.backgroundColor;
        context.fillRect(rect.x, rect.y, rect.width, rect.height);
      }
      if (style.backgroundImage && style.backgroundImage !== "none") {
        drawCssLinearGradient(context, style.backgroundImage, rect.x, rect.y, rect.width, rect.height);
      }
      context.restore();
    }
    const clipsChildren =
      style.overflow !== "visible" || radius > 0.01;
    if (clipsChildren) {
      context.save();
      clipRounded(context, rect.x, rect.y, rect.width, rect.height, radius);
    }
    if (element instanceof HTMLImageElement) {
      const image = await loadImage(element.currentSrc || element.src);
      if (image) {
        const destination = objectFitRect(
          image.naturalWidth,
          image.naturalHeight,
          rect.x,
          rect.y,
          rect.width,
          rect.height,
          style.objectFit,
          style.objectPosition,
        );
        context.drawImage(image, destination.x, destination.y, destination.width, destination.height);
      }
    } else {
      for (const child of [...element.childNodes]) {
        if (child.nodeType === 3) {
          await paintTextNode(child as Text, style);
        } else if (child.nodeType === 1) {
          await paintElement(child as Element);
        }
      }
    }
    if (clipsChildren) context.restore();
    context.restore();
  }

  await paintElement(root);
  return canvas;
}
