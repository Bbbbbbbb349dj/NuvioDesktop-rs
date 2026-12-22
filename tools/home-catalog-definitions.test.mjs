import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";

const i18n = `data:text/javascript,${encodeURIComponent(
  "export const t = (key, ...params) => params.length ? key + '(' + params.join(',') + ')' : key;" +
    "export const localizedMediaTypeLabel = (type) => type;",
)}`;

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "./i18n.svelte" || specifier === "../i18n.svelte") {
      return { url: i18n, shortCircuit: true };
    }
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (specifier.startsWith(".") && !/\.[a-z0-9]+$/i.test(specifier)) {
        return nextResolve(`${specifier}.ts`, context);
      }
      throw error;
    }
  },
});

const { buildHomeCatalogDefinitions } = await import(
  "../apps/desktop/ui/src/lib/homeCatalog.ts"
);

const manifest = (id, name) => ({
  id,
  name,
  version: "1.0.0",
  description: "",
  logoUrl: null,
  transportUrl: `https://host.invalid/${id}/manifest.json`,
  types: ["movie"],
  idPrefixes: ["tt"],
  resources: [{ name: "catalog", types: ["movie"], idPrefixes: [] }],
  catalogs: [{ type: "movie", id: "top", name: "Top", extra: [] }],
  behaviorHints: { configurable: false, configurationRequired: false, adult: false, p2p: false },
});

test("Home catalog definitions use the addon display title (user custom name), not manifest.name", () => {
  const addons = [
    {
      manifestUrl: "https://host.invalid/renamed/manifest.json",
      userSetName: "My Custom Name",
      enabled: true,
      manifest: manifest("renamed", "Manifest Name"),
    },
    {
      manifestUrl: "https://host.invalid/plain/manifest.json",
      userSetName: null,
      enabled: true,
      manifest: manifest("plain", "Plain Addon"),
    },
  ];
  const definitions = buildHomeCatalogDefinitions(addons);
  assert.deepEqual(
    definitions.map((definition) => [definition.key, definition.addonName]),
    [
      ["renamed:movie:top", "My Custom Name"],
      ["plain:movie:top", "Plain Addon"],
    ],
  );
  const homeView = readFileSync(
    new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url),
    "utf8",
  );
  assert.match(
    homeView,
    /addonName: addonDisplayTitle\(addon, t\("generic_addon"\)\)/,
    "the Home load path uses the same display title",
  );
});
