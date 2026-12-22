// TST-12: upstream has no `SelectionContainer`, so no text outside a text field is selectable and
// nothing starts a native drag.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

const ui = resolve(import.meta.dirname, "../apps/desktop/ui/src");
const css = readFileSync(join(ui, "app.css"), "utf8");

function sources(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.(svelte|css|ts)$/.test(name) ? [path] : [];
  });
}

test("the whole app disables text selection and keeps it in text fields", () => {
  assert.match(css, /html \{\s*-webkit-user-select: none;\s*user-select: none;\s*\}/);
  assert.match(
    css,
    /input,\s*textarea,\s*\[contenteditable\]:not\(\[contenteditable="false"\]\) \{\s*-webkit-user-select: text;\s*user-select: text;\s*\}/,
  );
});

test("images and links start no native drag", () => {
  assert.match(css, /img,\s*a,\s*svg,\s*video \{\s*-webkit-user-drag: none;\s*\}/);
});

test("no component turns selection back on outside text fields", () => {
  const offenders = sources(ui)
    .filter((path) => !path.endsWith("app.css"))
    .filter((path) => /user-select:\s*(text|all|auto)/.test(readFileSync(path, "utf8")));
  assert.deepEqual(offenders, []);
});
