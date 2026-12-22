// TST-08: a command argument `tauri::State<'_, T>` needs `T` in the state manager (`.manage()`),
// or every call fails with "state not managed". `ActiveApi` is never managed: commands take it
// as `ActiveApi` (its own `CommandArg`, from the managed `Shell`). The external player list,
// custom player choice and launch, and the controller input switch failed this way on every PC.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

const src = resolve(import.meta.dirname, "../apps/desktop/src-tauri/src");
const files = (dir) =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path) : name.endsWith(".rs") ? [path] : [];
  });
// Code only: line comments (`//`, `///`, `//!`) may quote the pattern.
const sources = files(src).map((path) => [path, readFileSync(path, "utf8").replace(/\/\/.*$/gm, "")]);

test("no command asks the state manager for ActiveApi", () => {
  const offenders = sources.filter(([, text]) => /State<'_,\s*(crate::)?(auth::)?ActiveApi>/.test(text)).map(([path]) => path);
  assert.deepEqual(offenders, []);
});

test("every State<'_, T> a command takes is managed", () => {
  const aliases = new Map();
  for (const [, text] of sources) {
    for (const match of text.matchAll(/(\w+) as (\w+)/g)) aliases.set(match[2], match[1]);
  }
  const managed = new Set();
  for (const [, text] of sources) {
    for (const match of text.matchAll(/\.manage\(\s*([\w:]+)/g)) {
      const parts = match[1].split("::").filter((part) => /^[A-Z]/.test(part));
      if (parts.length) managed.add(parts.at(-1));
    }
  }
  const missing = new Set();
  for (const [, text] of sources) {
    for (const match of text.matchAll(/State<'_,\s*([\w:]+)>/g)) {
      const name = match[1].split("::").at(-1);
      const resolved = aliases.get(name) ?? name;
      if (!managed.has(resolved)) missing.add(name);
    }
  }
  assert.deepEqual([...missing], []);
});
