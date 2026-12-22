// The hard-coded UI text checker stays clean: every remaining match is an internal token or a
// class (b) text that upstream also hard-codes (baseline in check-hardcoded-ui.mjs, audit
// docs/audits/2026-12-18-i18n.md). A new English literal that matches an upstream string fails.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import path from "node:path";
import test from "node:test";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

test("no hard-coded UI text outside the audited baseline", () => {
  const run = spawnSync(process.execPath, ["tools/check-hardcoded-ui.mjs", "--details"], {
    cwd: root,
    encoding: "utf8",
  });
  assert.equal(run.status, 0, run.stdout + run.stderr);
  assert.match(run.stdout, /hardcoded UI matches: 0 in 0 files/);
});
