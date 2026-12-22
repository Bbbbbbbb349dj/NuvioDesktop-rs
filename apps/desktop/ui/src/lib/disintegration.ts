// `DisintegrationEffect.kt` (`DisintegratingContainer`'s ash field) on a 2D canvas: the captured
// poster is cut by a wavy front sweeping from the bottom left, and each cell behind it leaves
// as a grain that rises, drifts right and swirls while it fades. The desktop renderer's grain
// budget (`ashSwarmMaxGrainBudget` = 26 000) is kept; grains are drawn as filled rectangles
// instead of Skia vertex triangles.

const ASH_COLS = 130;
const TILE_LIFESPAN = 0.5;
const TAU = 6.2831855;
const MAX_GRAINS = 26000;

export interface AshField {
  bitmap: HTMLCanvasElement;
  cols: number;
  rows: number;
  wavePhase: number;
  colors: string[];
  alphas: Float32Array;
  startDelay: Float32Array;
  dirX: Float32Array;
  speed: Float32Array;
  swirlPhase: Float32Array;
  swirlFreq: Float32Array;
  swirlAmp: Float32Array;
}

/** A seeded uniform generator (`Random(seed)`; the sequence differs from Kotlin's). */
function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function frontWave(ny: number, phase: number): number {
  return Math.sin(ny * TAU * 1.15 + phase) * 0.045 + Math.sin(ny * TAU * 2.4 + phase * 1.7) * 0.02;
}

function frontValue(nx: number, ny: number, phase: number): number {
  return 0.52 * (1 - ny) + 0.48 * nx + frontWave(ny, phase);
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** `buildAshField`; `null` when the bitmap's pixels cannot be read. */
export function buildAshField(bitmap: HTMLCanvasElement, seed: number): AshField | null {
  let pixels: Uint8ClampedArray;
  try {
    pixels = bitmap.getContext("2d")!.getImageData(0, 0, bitmap.width, bitmap.height).data;
  } catch {
    return null;
  }
  const aspect = bitmap.height / bitmap.width;
  let cols = ASH_COLS;
  let rows = Math.max(8, Math.trunc(cols * aspect));
  if (cols * rows > MAX_GRAINS) {
    cols = Math.max(12, Math.trunc(Math.sqrt(MAX_GRAINS / aspect)));
    rows = Math.max(8, Math.trunc(cols * aspect));
  }
  const rnd = random(seed);
  const wavePhase = rnd() * TAU;
  const count = cols * rows;
  const field: AshField = {
    bitmap,
    cols,
    rows,
    wavePhase,
    colors: new Array<string>(count),
    alphas: new Float32Array(count),
    startDelay: new Float32Array(count),
    dirX: new Float32Array(count),
    speed: new Float32Array(count),
    swirlPhase: new Float32Array(count),
    swirlFreq: new Float32Array(count),
    swirlAmp: new Float32Array(count),
  };
  for (let index = 0; index < count; index += 1) {
    const nx = ((index % cols) + 0.5) / cols;
    const ny = (Math.trunc(index / cols) + 0.5) / rows;
    const px = clamp(Math.trunc(nx * (bitmap.width - 1)), 0, bitmap.width - 1);
    const py = clamp(Math.trunc(ny * (bitmap.height - 1)), 0, bitmap.height - 1);
    const offset = (py * bitmap.width + px) * 4;
    const shade = 0.8 + rnd() * 0.34;
    const channel = (value: number) => Math.round(clamp((value / 255) * shade, 0, 1) * 255);
    field.colors[index] = `${channel(pixels[offset])},${channel(pixels[offset + 1])},${channel(pixels[offset + 2])}`;
    field.alphas[index] = pixels[offset + 3] / 255;
    const front = frontValue(nx, ny, wavePhase);
    field.startDelay[index] = clamp((1 - front) * (1 - TILE_LIFESPAN) - rnd() * 0.05, 0, 1 - TILE_LIFESPAN);
    field.dirX[index] = 0.55 + (rnd() - 0.4) * 1.3;
    field.speed[index] = 0.7 + rnd() * 0.7;
    field.swirlPhase[index] = rnd() * TAU;
    field.swirlFreq[index] = 1.1 + rnd() * 1.8;
    field.swirlAmp[index] = 0.6 + rnd() * 0.9;
  }
  return field;
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1);
  return t * t * (3 - 2 * t);
}

/** `drawAsh` at progress `p` into a `w` × `h` area of `ctx`. */
export function drawAsh(ctx: CanvasRenderingContext2D, field: AshField, p: number, w: number, h: number) {
  if (w <= 0 || h <= 0) return;
  const threshold = 1 - p / (1 - TILE_LIFESPAN);
  if (threshold > -0.1) {
    ctx.save();
    ctx.beginPath();
    const steps = 28;
    for (let i = 0; i <= steps; i += 1) {
      const ny = i / steps;
      const boundary = (threshold - 0.52 * (1 - ny) - frontWave(ny, field.wavePhase)) / 0.48;
      const x = clamp(boundary * w, 0, w);
      const y = ny * h;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.lineTo(0, h);
    ctx.lineTo(0, 0);
    ctx.closePath();
    ctx.clip();
    ctx.drawImage(field.bitmap, 0, 0, w, h);
    ctx.restore();
  }

  const cols = field.cols;
  const cellW = w / cols;
  const cellH = h / field.rows;
  const tileW = cellW + 0.6;
  const tileH = cellH + 0.6;
  const riseMax = h * 1.2;
  const driftMax = w * 0.6;
  const swirlMaxX = w * 0.14;
  const swirlMaxY = h * 0.05;
  const globalPhase = p * TAU;
  const count = field.colors.length;
  for (let index = 0; index < count; index += 1) {
    const local = (p - field.startDelay[index]) / TILE_LIFESPAN;
    if (local <= 0 || local >= 1) continue;
    const alpha = 1 - smoothstep(0.45, 1, local);
    if (alpha < 0.02) continue;
    const nx = ((index % cols) + 0.5) / cols;
    const ny = (Math.trunc(index / cols) + 0.5) / field.rows;
    const ease = local * local;
    const easeSoft = local * local * (3 - 2 * local);
    const rise = riseMax * field.speed[index] * (0.15 * easeSoft + 0.85 * ease * (1 + 0.4 * local));
    const t1 = field.swirlPhase[index] + local * TAU * field.swirlFreq[index];
    const flowPhase = (nx * 2.3 + ny * 3.7) * TAU;
    const t2 = flowPhase + globalPhase;
    const swirlAmp = field.swirlAmp[index];
    const meanderX =
      (Math.sin(t2) * 0.65 + Math.sin(t1) * swirlAmp + Math.cos(t2 * 0.5 + local * TAU * 1.3) * 0.4) *
      swirlMaxX *
      easeSoft;
    const meanderY =
      (Math.cos(t2 * 0.8) * 0.5 + Math.sin(t1 * 0.7 + 1.3) * swirlAmp * 0.6) * swirlMaxY * easeSoft;
    const scale = 1 - 0.4 * easeSoft;
    const centerX = nx * w + field.dirX[index] * ease * driftMax + meanderX;
    const centerY = ny * h - rise + meanderY;
    const halfW = tileW * scale * 0.5;
    const halfH = tileH * scale * 0.5;
    ctx.fillStyle = `rgba(${field.colors[index]},${field.alphas[index] * alpha})`;
    ctx.fillRect(centerX - halfW, centerY - halfH, halfW * 2, halfH * 2);
  }
}
