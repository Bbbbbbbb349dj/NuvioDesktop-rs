import assert from "node:assert/strict";
import test from "node:test";
import {
  desktopPlatform,
  imageProtocolUrl,
  initDesktopPlatform,
} from "../apps/desktop/ui/src/lib/desktopPlatform.ts";
import { targetImageEdge } from "../apps/desktop/ui/src/lib/imagePolicy.ts";

test("the Linux host wins over a masked UA and uses WebKit's native cache scheme", async () => {
  let probes = 0;
  await initDesktopPlatform("Windows NT 10.0", async () => {
    probes++;
    return { platform: "linux" };
  });
  assert.equal(desktopPlatform, "linux");
  const source = "https://cdn.invalid/à poster.jpg?token=a+b%20c&w=2#local";
  const cover = new URL(imageProtocolUrl(source, targetImageEdge("catalogPoster")));
  assert.equal(cover.protocol, "nuvio-img:");
  assert.equal(cover.host, "local");
  assert.equal(decodeURIComponent(cover.pathname.slice(1)), source);
  assert.equal(cover.search, "?w=640");
  assert.equal(cover.hash, "");
  const hero = imageProtocolUrl(source, targetImageEdge("heroBackdrop"));
  assert.equal(hero, "nuvio-img://local/" + encodeURIComponent(source));
  assert.equal(probes, 1);
});

test("WebView2 and Android still use the localhost alias, including resize hints", async () => {
  const source = "http://cdn.invalid/x.png";
  const expected = "http://nuvio-img.localhost/local/http%3A%2F%2Fcdn.invalid%2Fx.png?w=128";
  await initDesktopPlatform("X11; Linux", async () => ({ platform: "windows" }));
  assert.equal(imageProtocolUrl(source, targetImageEdge("blurredBackdrop")), expected);
  await initDesktopPlatform("Linux; Android");
  assert.equal(imageProtocolUrl(source, 128), expected);
});

test("the browser preview and unavailable IPC do not block boot or rewrite local image data", async () => {
  await initDesktopPlatform("X11; Linux x86_64", async () => { throw new Error("offline"); });
  assert.equal(desktopPlatform, "linux");
  assert.equal(imageProtocolUrl(null, null), "");
  for (const local of ["blob:tauri://localhost/id", "data:image/png;base64,abc"]) {
    assert.equal(imageProtocolUrl(local, 640), local);
  }
  await initDesktopPlatform("Macintosh");
  assert.equal(desktopPlatform, "macos");
  assert.equal(imageProtocolUrl("https://cdn.invalid/", null), "nuvio-img://local/https%3A%2F%2Fcdn.invalid%2F");
});
