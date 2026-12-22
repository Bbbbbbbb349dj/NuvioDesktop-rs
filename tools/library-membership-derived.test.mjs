import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire, stripTypeScriptTypes } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

// `isInLibrary` is read inside `$derived` and template expressions by the poster cards
// (`HomePosterCard.kt:73` / `PosterGrid.kt:189` @9419c682c read `LocalLibraryMembershipLookup`
// during composition). Svelte throws `state_unsafe_mutation` when such a read writes `$state`,
// which left every Home catalog row empty, so the lookup must stay a pure reactive read.

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const desktopRequire = createRequire(path.join(root, "apps/desktop/package.json"));
// The browser entry points of the installed Svelte (`require.resolve` would pick the server ones).
const svelteDir = path.dirname(desktopRequire.resolve("svelte/package.json"));
const svelteFile = (file) => pathToFileURL(path.join(svelteDir, file)).href;
const { compileModule } = await import(svelteFile("src/compiler/index.js"));
const svelteClient = svelteFile("src/internal/client/index.js");
const { flushSync } = await import(svelteFile("src/index-client.js"));

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nuvio-library-membership-"));
const lookups = [];
globalThis.__libraryMembershipLookups = lookups;
globalThis.requestAnimationFrame ??= (callback) => setTimeout(() => callback(performance.now()), 0);
globalThis.cancelAnimationFrame ??= (handle) => clearTimeout(handle);

function compile(source, filename) {
  const js = compileModule(source, { generate: "client", filename }).js.code;
  return js.replace(/(["'])svelte\/internal\/client\1/g, JSON.stringify(svelteClient));
}

fs.writeFileSync(
  path.join(dir, "api.mjs"),
  `export const EVENT_LIBRARY = "library";
export function libraryMembershipContainsMany(queries) {
  return new Promise((resolve) => globalThis.__libraryMembershipLookups.push({ queries, resolve }));
}
`,
);
const membershipSource = stripTypeScriptTypes(
  fs.readFileSync(path.join(root, "apps/desktop/ui/src/lib/libraryMembership.svelte.ts"), "utf8"),
).replace('from "./api"', 'from "./api.mjs"');
fs.writeFileSync(path.join(dir, "membership.mjs"), compile(membershipSource, "libraryMembership.svelte.js"));
fs.writeFileSync(
  path.join(dir, "reader.mjs"),
  compile(
    `import { isInLibrary } from "./membership.mjs";
export function readInDerived(id, type) {
  const inLibrary = $derived(isInLibrary(id, type));
  return inLibrary;
}
`,
    "reader.svelte.js",
  ),
);

const { readInDerived } = await import(pathToFileURL(path.join(dir, "reader.mjs")).href);
const { syncLibraryBadgeSetting } = await import(pathToFileURL(path.join(dir, "membership.mjs")).href);
const nextFrame = () => new Promise((resolve) => setTimeout(resolve, 5));

test("library membership reads inside $derived without writing state, then batch the lookup", async () => {
  syncLibraryBadgeSetting(true);
  assert.equal(readInDerived("tt1", "movie"), false);
  assert.equal(readInDerived("tt2", "series"), false);
  assert.equal(readInDerived("tt1", "movie"), false);
  await nextFrame();
  assert.equal(lookups.length, 1);
  assert.deepEqual(lookups[0].queries, [
    { id: "tt1", kind: "movie" },
    { id: "tt2", kind: "series" },
  ]);
  lookups[0].resolve({ "movie|tt1": true, "series|tt2": false });
  await nextFrame();
  flushSync();
  assert.equal(readInDerived("tt1", "movie"), true);
  assert.equal(readInDerived("tt2", "series"), false);
  assert.equal(lookups.length, 1);
});

test("library badge off reads false without queueing lookups", async () => {
  syncLibraryBadgeSetting(false);
  assert.equal(readInDerived("tt1", "movie"), false);
  assert.equal(readInDerived("tt3", "movie"), false);
  await nextFrame();
  assert.equal(lookups.length, 1);
  syncLibraryBadgeSetting(true);
});
