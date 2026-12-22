import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const root = new URL("../", import.meta.url);
const rust = readFileSync(new URL("crates/nuvio-core/src/app_feature_policy.rs", root), "utf8");
const ts = readFileSync(new URL("apps/desktop/ui/src/lib/appFeaturePolicy.ts", root), "utf8");

const flags = {
  pluginsEnabled: true,
  downloadsEnabled: true,
  notificationsEnabled: false,
  supportersContributorsPageEnabled: true,
  donationActionsEnabled: true,
  donationProgressEnabled: false,
  accountDeletionEnabled: false,
  personalMediaAddonCopyEnabled: false,
  p2pEnabled: true,
  usenetEnabled: true,
  externalPlayerSupported: true,
  trailerPlaybackMode: "IN_APP",
  youTubeTrailerPlaybackEnabled: true,
  heroTrailerPlaybackSupported: true,
  inAppUpdaterEnabled: true,
  imdbRatingLogoEnabled: true,
  mediaPlaybackForegroundServiceEnabled: false,
  downloadForegroundServiceEnabled: false,
  customServerConnectionsEnabled: true,
};

function snake(key) {
  return key
    .replace(/([A-Z])/g, "_$1")
    .toLowerCase()
    .replace("you_tube", "you_tube");
}

test("Rust and TS desktop feature policy mirror AppFeaturePolicy.desktop.kt", () => {
  for (const [key, expected] of Object.entries(flags)) {
    const tsMatch = ts.match(new RegExp(`${key}:\\s*("[^"]+"|true|false)`));
    assert.ok(tsMatch, `missing TS flag ${key}`);
    const tsValue = tsMatch[1] === "true" ? true : tsMatch[1] === "false" ? false : tsMatch[1].slice(1, -1);
    assert.deepEqual(tsValue, expected, `TS ${key}`);

    const rustField = snake(key);
    if (key === "trailerPlaybackMode") {
      assert.match(rust, /trailer_playback_mode:\s*TrailerPlaybackMode::InApp/);
      continue;
    }
    const rustMatch = rust.match(new RegExp(`${rustField}:\\s*(true|false)`));
    assert.ok(rustMatch, `missing Rust flag ${rustField}`);
    assert.equal(rustMatch[1] === "true", expected, `Rust ${rustField}`);
  }
});
