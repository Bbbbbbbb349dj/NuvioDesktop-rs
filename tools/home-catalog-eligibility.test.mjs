import test from "node:test";
import assert from "node:assert/strict";
import {
  canBeRequestedWith,
  requiredGenreDefault,
  shouldShowOnHome,
} from "../apps/desktop/ui/src/lib/addonCatalogRequirements.ts";
import {
  catalogSupportsPagination,
  homeCatalogDescriptorSignature,
} from "../apps/desktop/ui/src/lib/home/homeCatalogLoad.ts";

// Upstream PR #3069: `HomeCatalogEligibilityTest.kt`, `CatalogPaginationStateTest.kt`.
const catalog = ({ extra = [], extraRequired = [], showInHome = null } = {}) => ({
  extra,
  extraRequired,
  showInHome,
});
const extra = (name, more = {}) => ({ name, isRequired: false, options: [], optionsLimit: null, defaultValue: null, ...more });
const requiredGenre = extra("genre", { isRequired: true, options: ["Action"] });

test("a catalog without required extras is shown; a required genre without a default is not", () => {
  assert.equal(shouldShowOnHome(catalog({ extra: [extra("skip")] })), true);
  assert.equal(shouldShowOnHome(catalog({ extra: [requiredGenre] })), false);
  assert.equal(shouldShowOnHome(catalog({ extraRequired: ["genre"] })), false);
  assert.equal(shouldShowOnHome(catalog({ extraRequired: ["calendarVideosIds"] })), false);
});

test("showInHome is honoured, except for search-only catalogs", () => {
  assert.equal(shouldShowOnHome(catalog({ extra: [requiredGenre], showInHome: true })), true);
  assert.equal(shouldShowOnHome(catalog({ showInHome: false })), false);
  const search = extra("search", { isRequired: true });
  assert.equal(shouldShowOnHome(catalog({ extra: [search], showInHome: true })), false);
  assert.equal(shouldShowOnHome(catalog({ extraRequired: [" Search "], showInHome: true })), false);
});

test("a required genre with a default is requested with it", () => {
  const withDefault = catalog({ extra: [extra("genre", { isRequired: true, defaultValue: " Action " })] });
  assert.equal(shouldShowOnHome(withDefault), true);
  assert.equal(requiredGenreDefault(withDefault), "Action");
  const mixed = catalog({ extra: [extra("Genre", { defaultValue: "Drama" })], extraRequired: [" genre "] });
  assert.equal(requiredGenreDefault(mixed), "Drama");
  const duplicated = catalog({
    extra: [extra("genre", { defaultValue: "Drama" }), extra("genre", { isRequired: true, defaultValue: "Action" })],
  });
  assert.equal(requiredGenreDefault(duplicated), "Action");
});

test("a genre covers only a required genre", () => {
  assert.equal(canBeRequestedWith(catalog({ extra: [requiredGenre] }), "Action"), true);
  assert.equal(canBeRequestedWith(catalog({ extra: [requiredGenre] }), null), false);
  assert.equal(canBeRequestedWith(catalog({ extra: [requiredGenre] }), "   "), false);
  assert.equal(canBeRequestedWith(catalog({ extraRequired: ["genre", "year"] }), "Action"), false);
  assert.equal(canBeRequestedWith(catalog(), null), true);
  const genreAndYear = catalog({ extra: [extra("genre", { defaultValue: "Action" })], extraRequired: ["genre", "year"] });
  assert.equal(shouldShowOnHome(genreAndYear), false);
});

test("pagination honours the short manifest form of skip", () => {
  assert.equal(catalogSupportsPagination({ extra: [], extraRequired: [" skip "] }), true);
  assert.equal(catalogSupportsPagination({ extra: [] }), false);
});

test("the row's cache key follows showInHome, extraRequired and extra defaults", () => {
  const manifest = {
    id: "addon", name: "Addon", version: "1.0.0", description: "", logoUrl: null,
    transportUrl: "https://host.invalid/manifest.json", types: ["movie"], idPrefixes: [],
    resources: [{ name: "catalog", types: ["movie"], idPrefixes: [] }],
    behaviorHints: { configurable: false, configurationRequired: false, adult: false, p2p: false },
  };
  const base = { type: "movie", id: "by-genre", name: "By genre", extra: [extra("genre", { isRequired: true })] };
  const signatures = [
    base,
    { ...base, extra: [extra("genre", { isRequired: true, defaultValue: "Action" })] },
    { ...base, extraRequired: ["genre"] },
    { ...base, showInHome: false },
    { ...base, showInHome: true },
  ].map((value) => homeCatalogDescriptorSignature(manifest.transportUrl, manifest, value));
  assert.equal(new Set(signatures).size, signatures.length);
});
