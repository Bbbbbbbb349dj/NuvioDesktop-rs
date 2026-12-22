<script lang="ts">
  import { onMount } from "svelte";

  // `NuvioLoadingIndicator`: a 60-frame arc over 2 s, eased by `CubicBezierEasing(0.333, 0, 0.667, 1)`,
  // stroked in the accent with round caps.
  // `colorVar` names the CSS custom property that holds the stroke colour.
  let { size = 40, colorVar = "--nuvio-accent" }: { size?: number; colorVar?: string } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);

  function cubicBezier(x1: number, y1: number, x2: number, y2: number) {
    const sample = (a: number, b: number, t: number) =>
      3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
    return (x: number) => {
      let low = 0;
      let high = 1;
      let t = x;
      for (let index = 0; index < 24; index += 1) {
        const value = sample(x1, x2, t);
        if (Math.abs(value - x) < 1e-5) break;
        if (value < x) low = t;
        else high = t;
        t = (low + high) / 2;
      }
      return sample(y1, y2, t);
    };
  }

  const easing = cubicBezier(0.333, 0, 0.667, 1);
  const lerp = (from: number, to: number, fraction: number) => from + (to - from) * fraction;
  const clamp01 = (value: number) => Math.min(1, Math.max(0, value));

  onMount(() => {
    const element = canvas;
    if (!element) return;
    const context = element.getContext("2d");
    if (!context) return;
    const ratio = window.devicePixelRatio || 1;
    element.width = size * ratio;
    element.height = size * ratio;
    const color = getComputedStyle(element).getPropertyValue(colorVar).trim() || "#ffffff";
    const started = performance.now();
    let frameRequest = 0;

    const draw = (now: number) => {
      const frame = (((now - started) % 2000) / 2000) * 60;
      const scale = (size * ratio * 0.75) / 350;
      const radius = 150 * scale;
      const start = lerp(0, 99, easing(clamp01((frame - 10) / 50)));
      const end = lerp(1, 100, easing(clamp01(frame / 50)));
      const startAngle = ((-90 + (frame / 60) * 363 + start * 3.6) * Math.PI) / 180;
      const sweep = ((end - start) * 3.6 * Math.PI) / 180;
      context.clearRect(0, 0, element.width, element.height);
      context.beginPath();
      context.arc(element.width / 2, element.height / 2, radius, startAngle, startAngle + sweep);
      context.lineWidth = 50 * scale;
      context.lineCap = "round";
      context.strokeStyle = color;
      context.stroke();
      frameRequest = requestAnimationFrame(draw);
    };
    frameRequest = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frameRequest);
  });
</script>

<canvas bind:this={canvas} style:width="{size}px" style:height="{size}px" aria-hidden="true"></canvas>

<style>
  canvas {
    display: block;
  }
</style>
