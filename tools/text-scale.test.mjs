// SC-01 / PIP-08 (docs/audits/2026-12-17-ui-scale.md): on desktop `NuvioTheme` provides
// `Density(fontScale = 1.08)` (`Theme.kt:200,241`), so every sp is 1.08 x its dp-equivalent while
// dp sizes stay put. The port writes sp values as `calc(<sp>px * var(--nuvio-font-scale))`.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const ui = join(root, "apps/desktop/ui/src");
const playerUi = join(root, "apps/desktop/player-ui");
const read = (path) => readFileSync(path, "utf8");

function walk(dir, pattern, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, pattern, out);
    else if (pattern.test(name)) out.push(path);
  }
  return out;
}

const SCALE = "var(--nuvio-font-scale)";

test("app.css sets the desktop font scale 1.08 on :root", () => {
  assert.match(read(join(ui, "app.css")), /:root \{[^}]*--nuvio-font-scale: 1\.08;/);
});

test("every px font size, line height and letter spacing in the app takes the font scale", () => {
  const offenders = [];
  for (const file of walk(ui, /\.(svelte|css)$/)) {
    const source = read(file);
    for (const match of source.matchAll(/\b(?:font-size|line-height|letter-spacing)\s*:\s*(?:\$\{[^}]*\}|[^;"`}\n])*/g)) {
      const value = match[0];
      if (value.includes(SCALE) || value.includes("var(--nuvio-type-") || value.includes("var(--nuvio-line-")) continue;
      if (/\dpx|--unit|\$\{/.test(value)) offenders.push(`${relative(root, file)}: ${value}`);
    }
    for (const match of source.matchAll(/style:(?:font-size|line-height|letter-spacing)=(?:"[^"]*"|\{`[^`]*`\})/g)) {
      if (!match[0].includes(SCALE)) offenders.push(`${relative(root, file)}: ${match[0]}`);
    }
    for (const match of source.matchAll(/--nuvio-(?:type|line|tracking)-[\w-]+\s*:\s*[^;]*/g)) {
      if (!match[0].includes(SCALE)) offenders.push(`${relative(root, file)}: ${match[0]}`);
    }
  }
  assert.deepEqual(offenders, []);
});

test("the player HUD stays byte-identical to upstream and never sees the font scale", () => {
  for (const file of walk(playerUi, /\.(css|js|html)$/)) {
    assert.doesNotMatch(read(file), /nuvio-font-scale/, relative(root, file));
  }
});

test("heights built from sp line heights scale with the text", () => {
  // `maxLines = 5` bodyMedium (20 sp) comment body; `maxLines = 4` party chat input + 11 dp padding.
  assert.match(read(join(ui, "lib/details/DetailCommentsSection.svelte")),
    /max-height: calc\(var\(--comment-body-lines\) \* 20px \* var\(--nuvio-font-scale\)\);/);
  const chat = read(join(ui, "lib/party/PartyChat.svelte"));
  assert.match(chat, /max-height: calc\(4 \* 20px \* var\(--nuvio-font-scale\) \+ 22px\);/);
  assert.doesNotMatch(chat, /Math\.min\(element\.scrollHeight, 102\)/);
});

test("PIP-08: the PiP placeholder uses titleMedium 16/20 sp and a Material 3 labelLarge button", () => {
  const source = read(join(ui, "lib/PipPlaceholder.svelte"));
  const rule = (selector) => source.slice(source.indexOf(`${selector} {`), source.indexOf("}", source.indexOf(`${selector} {`)));
  const title = rule(".pip-placeholder-title");
  assert.match(title, /font-size: var\(--nuvio-type-body-lg\);/);
  assert.match(title, /line-height: calc\(20px \* var\(--nuvio-font-scale\)\);/);
  assert.match(title, /font-weight: 600;/);
  const button = rule(".pip-restore-button");
  assert.match(button, /min-height: 40px;/);
  assert.match(button, /padding: 8px 24px;/);
  assert.match(button, /font-size: calc\(14px \* var\(--nuvio-font-scale\)\);/);
  assert.match(button, /line-height: calc\(18px \* var\(--nuvio-font-scale\)\);/);
  assert.match(source, /:root:not\(\[data-nav-active="true"\]\) \.pip-restore-button:hover/);
  assert.match(read(join(ui, "App.svelte")), /<PipPlaceholder\b/);
});
