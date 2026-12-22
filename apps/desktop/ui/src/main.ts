import { mount } from "svelte";
import SessionRoot from "./SessionRoot.svelte";
import { getPlatformInfo, isTauri } from "./lib/bridge";
import { initDesktopPlatform } from "./lib/desktopPlatform";
import { initI18n } from "./lib/i18n.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) {
  throw new Error("missing #app root element");
}

const platformReady = initDesktopPlatform(navigator.userAgent, isTauri() ? getPlatformInfo : undefined)
  .then((platform) => {
    document.documentElement.dataset.platform = platform;
    document.body.dataset.platform = platform;
  });

export default Promise.all([platformReady, initI18n()]).finally(() => mount(SessionRoot, { target }));
