import { mount } from "svelte";
import SessionRoot from "./SessionRoot.svelte";
import { getPlatformInfo, isTauri } from "./lib/bridge";
import { blockBrowserContextMenu } from "./lib/browserContextMenu";
import { initDesktopPlatform } from "./lib/desktopPlatform";
import { initI18n } from "./lib/i18n.svelte";
import "./app.css";

// Compose's `AsyncImage` paints nothing when a load fails, so the card's surface shows through.
// WebKitGTK draws a broken-image icon, the alt text and a grey frame instead. Mark the failed
// image here; `app.css` hides it on Linux only, and a later successful load (a fallback URL)
// clears the mark (LXV-12). Error and load do not bubble, so listen in the capture phase.
document.addEventListener(
  "error",
  (event) => {
    if (event.target instanceof HTMLImageElement) event.target.dataset.loadFailed = "";
  },
  true,
);
document.addEventListener(
  "load",
  (event) => {
    if (event.target instanceof HTMLImageElement) delete event.target.dataset.loadFailed;
  },
  true,
);

if (import.meta.env.PROD) blockBrowserContextMenu(window);

const target = document.getElementById("app");
if (!target) {
  throw new Error("missing #app root element");
}

const platformReady = initDesktopPlatform(navigator.userAgent, isTauri() ? getPlatformInfo : undefined)
  .then((platform) => {
    document.documentElement.dataset.platform = platform;
    document.body.dataset.platform = platform;
    if (platform === "linux" || platform === "windows") trackComposeBorderWidth();
  });

// Compose's `Modifier.border` strokes `ceil(width.toPx())` device pixels, so a 1 dp border is two
// pixels at a 1.18 or 1.25 density. WebKitGTK and WebView2 floor a CSS border to whole device
// pixels, so `1px` there is one. `--nuvio-border-1dp` is the CSS width that paints Compose's pixel
// count at the current zoom; components that port a 1 dp `BorderStroke` use it (LXV-28). Windows
// too: the official app strokes the Calendar chip 2 px wide at 125 % (WIN-02).
function trackComposeBorderWidth() {
  const apply = () => {
    const ratio = window.devicePixelRatio || 1;
    const width = (Math.ceil(ratio - 1e-3) + 0.01) / ratio;
    document.documentElement.style.setProperty("--nuvio-border-1dp", `${width.toFixed(4)}px`);
  };
  apply();
  window.addEventListener("resize", apply);
}

export default Promise.all([platformReady, initI18n()]).finally(() => mount(SessionRoot, { target }));
