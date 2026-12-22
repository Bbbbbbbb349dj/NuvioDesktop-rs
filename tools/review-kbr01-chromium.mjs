// Fix review KBR-01 (2026-12-17): reproduces in a real Chromium (Edge/Chrome headless) that the
// app.css navigation-mode rule `html[data-nav-active="true"] body { pointer-events: none }` makes
// desktopSpatialNav reject every element, so arrows stop after navigation mode starts, and that a
// pointer press lands on <html> instead of the control under the cursor.
//
// Usage (Windows, from the repo root):
//   node tools/review-kbr01-chromium.mjs [path-to-msedge-or-chrome]
// It bundles the real desktopSpatialNav.ts with the app's Vite into a temp dir, loads the real
// app.css and prints the measurements as JSON.
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const ui = join(root, "apps/desktop/ui/src");
const vite = join(root, "apps/desktop/node_modules/.bin", process.platform === "win32" ? "vite.CMD" : "vite");
const browser =
  process.argv[2] ??
  (process.platform === "win32"
    ? "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
    : "google-chrome");
const work = mkdtempSync(join(tmpdir(), "kbr01-"));
try {
  writeFileSync(
    join(work, "entry.ts"),
    `import * as nav from ${JSON.stringify(join(ui, "lib/desktopSpatialNav.ts").replaceAll("\\", "/"))};\n(window as any).nav = nav;\n`,
  );
  writeFileSync(
    join(work, "vite.config.mjs"),
    `export default { logLevel: "warn", build: { outDir: "dist", emptyOutDir: true, minify: false,
      lib: { entry: "entry.ts", formats: ["iife"], name: "H", fileName: () => "h.js" } } };\n`,
  );
  execFileSync(vite, ["build", "--config", "vite.config.mjs"], { cwd: work, stdio: "inherit", shell: true });
  writeFileSync(
    join(work, "page.html"),
    `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${pathToFileURL(join(ui, "app.css"))}">
<style>body{margin:0}.poster-row{display:flex;gap:16px;overflow-x:auto;width:1200px}.poster-row button{width:150px;height:220px;flex:none}</style>
<script src="dist/h.js"></script></head><body><main><section class="shelf"><div class="poster-row" data-focus-row>
<button id="c1">1</button><button id="c2">2</button><button id="c3">3</button><button id="c4">4</button>
</div></section></main><script>
const out = {}; const id = () => document.activeElement.id || document.activeElement.tagName;
out.firstArrow = [nav.spatialNavigate("ArrowRight"), id()];
document.documentElement.dataset.navActive = "true"; // controller.notifyNavigationInput()
out.cardPointerEvents = getComputedStyle(document.getElementById("c1")).pointerEvents;
out.secondArrow = [nav.spatialNavigate("ArrowRight"), id()];
out.thirdArrow = [nav.spatialNavigate("ArrowRight"), id()];
const r = document.getElementById("c3").getBoundingClientRect();
out.pressTargetInNavMode = document.elementFromPoint(r.left + 10, r.top + 10).tagName;
document.documentElement.dataset.navActive = "false";
out.secondArrowOutsideNavMode = [nav.spatialNavigate("ArrowRight"), id()];
document.title = JSON.stringify(out);
</script></body></html>`,
  );
  const dom = execFileSync(
    browser,
    ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${join(work, "profile")}`,
      "--allow-file-access-from-files", "--window-size=1600,1000", "--dump-dom", pathToFileURL(join(work, "page.html")).href],
    { encoding: "utf8" },
  );
  const title = /<title>(.*)<\/title>/.exec(dom)?.[1] ?? "(no result)";
  console.log(title.replaceAll("&quot;", '"'));
} finally {
  rmSync(work, { recursive: true, force: true });
}
