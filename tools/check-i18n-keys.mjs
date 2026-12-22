// Fails when a static `t("key")` / `tEn("literal")` uses a key missing from the English
// dictionary imported from NuvioDesktop. Run: `node tools/check-i18n-keys.mjs`.

import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const en = JSON.parse(
  fs.readFileSync(path.join(root, "apps/desktop/ui/public/i18n/en.json"), "utf8"),
);
const missing = [];

function walk(directory) {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const filePath = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      walk(filePath);
    } else if (/\.(svelte|ts)$/.test(entry.name)) {
      const source = fs.readFileSync(filePath, "utf8");
      for (const match of source.matchAll(/\bt\(\s*"([a-zA-Z0-9_]+)"/g)) {
        if (!(match[1] in en)) {
          missing.push(`${path.relative(root, filePath)}: ${match[1]}`);
        }
      }
    }
  }
}

walk(path.join(root, "apps/desktop/ui/src"));
if (missing.length > 0) {
  console.error(`Missing i18n keys (${missing.length}):`);
  for (const item of missing) console.error(`  ${item}`);
  process.exit(1);
}
console.log("i18n keys: ok");
