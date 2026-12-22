import type { Platform } from "./bridge";

type DesktopPlatform = Platform | "android" | "web";

/** Resolved once before the first Svelte mount, not when the player opens. */
export let desktopPlatform: DesktopPlatform = "web";

export async function initDesktopPlatform(
  userAgent: string,
  nativeInfo?: () => Promise<{ platform: Platform }>,
): Promise<DesktopPlatform> {
  // WebKit can mask the OS in its user agent. Only use it for the browser preview
  // or if the shell is unavailable, never in preference to the Rust host.
  const native = await nativeInfo?.().catch(() => undefined);
  if (native) desktopPlatform = native.platform;
  else if (/Android/i.test(userAgent)) desktopPlatform = "android";
  else if (/Windows/i.test(userAgent)) desktopPlatform = "windows";
  else if (/Linux/i.test(userAgent)) desktopPlatform = "linux";
  else if (/Macintosh/i.test(userAgent)) desktopPlatform = "macos";
  else desktopPlatform = "web";
  return desktopPlatform;
}

/** WebKit uses the registered scheme directly; WebView2 uses its HTTP alias. */
export function imageProtocolUrl(url: string | null | undefined, targetEdge: number | null): string {
  if (!url) return "";
  if (url.startsWith("data:") || url.startsWith("blob:")) return url;
  const prefix = desktopPlatform === "windows" || desktopPlatform === "android"
    ? "http://nuvio-img.localhost/local/"
    : "nuvio-img://local/";
  return `${prefix}${encodeURIComponent(url)}${targetEdge ? `?w=${targetEdge}` : ""}`;
}
