import { invoke } from "@tauri-apps/api/core";

/**
 * Diagnostics timings for the log file (TST-18): each step's time since the timer started, in the
 * webview console and, through `streams_ui_timing`, in the app log testers send. No URL ever goes in a
 * step name. `startedAt` (a `performance.now()` value; 0 is the page's start) defaults to now.
 */
export function createUiTiming(scope: string, startedAt?: number) {
  const started = startedAt ?? performance.now();
  return (step: string, count?: number) => {
    const elapsedMs = performance.now() - started;
    console.info(`[${scope}] ${step}: ${Math.round(elapsedMs)} ms${count === undefined ? "" : ` (${count})`}`);
    void invoke("streams_ui_timing", { scope, step, elapsedMs, count: count ?? null }).catch(() => {});
  };
}
