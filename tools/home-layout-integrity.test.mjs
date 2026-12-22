// Home layout integrity (audit LAY-01..LAY-04, docs/audits.md). On 2026-12-19 a fresh install
// signed in to a real account and replaced the account's Home layout in the cloud: every catalog
// enabled, no custom title, collections first. The Home normalized a copy it read before the
// start-up pull and wrote it back over the pulled layout, and every write was pushed.
//
// These tests drive the real `normalizeHomeCatalogSettings` and `lib/homeLayoutStore.ts` against a
// local fake of the Rust side (`home_layout.rs` + `cloud.rs`): revisioned writes, normalizations
// that stay local, pushes only for user changes and only after the profile's first pull. The
// pre-fix Home (`9745987b`) and the `d8090d7c` Home are replayed against the pre-fix command
// contract to show the same scenarios catch them.
import test from "node:test";
import assert from "node:assert/strict";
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

const { normalizeHomeCatalogSettings, buildCollectionDefinitions, buildHomeCatalogDefinitions } =
  await import("../apps/desktop/ui/src/lib/homeCatalog.ts");
const { normalizeStoredLayout, updateStoredLayout, HOME_LAYOUT_WRITE_ATTEMPTS } = await import(
  "../apps/desktop/ui/src/lib/homeLayoutStore.ts"
);

const DEFAULTS = {
  heroEnabled: true,
  showCatalogType: true,
  hideUnreleasedContent: false,
  followAddonsOrder: false,
  items: [],
};
const clone = (value) => JSON.parse(JSON.stringify(value));

/** `HomeCatalogSettings::normalized` (Rust) as the store applies it before writing. */
function rustNormalized(settings) {
  const unique = [];
  for (const item of settings.items) {
    if (!item.key.trim()) continue;
    const index = unique.findIndex((existing) => existing.key === item.key);
    if (index === -1) unique.push({ ...item });
    else unique[index] = { ...item };
  }
  unique.sort((left, right) => left.order - right.order);
  let heroes = 0;
  for (const item of unique) {
    if (item.key.startsWith("collection_")) item.heroSourceEnabled = false;
    if (item.heroSourceEnabled) {
      heroes += 1;
      if (heroes > 2) item.heroSourceEnabled = false;
    }
  }
  return { ...settings, items: unique };
}

/**
 * One device: its stored layout per profile and its cloud gate. `pushes` holds what `push_home`
 * sent: the stored layout of the profile, only after a user change that asked for a push and only
 * once that profile's first pull completed.
 */
class Device {
  constructor() {
    this.profile = 1;
    this.stored = new Map();
    this.ready = new Set();
    this.pushes = [];
    this.afterRead = [];
  }
  layout(profile = this.profile) {
    return clone(this.stored.get(profile) ?? DEFAULTS);
  }
  revision(profile) {
    return `${profile}:${JSON.stringify(this.stored.get(profile) ?? null)}`;
  }
  snapshot() {
    return { profile: this.profile, revision: this.revision(this.profile), settings: this.layout() };
  }
  /** Runs `step` right after the next read returns (a pull landing between read and write). */
  onNextRead(step) {
    this.afterRead.push(step);
  }
  store(settings) {
    const next = rustNormalized(clone(settings));
    const unchanged = JSON.stringify(next) === JSON.stringify(this.stored.get(this.profile) ?? null);
    this.stored.set(this.profile, next);
    return unchanged;
  }
  requestPush() {
    if (this.ready.has(this.profile)) this.pushes.push({ profile: this.profile, layout: this.layout() });
  }
  /** `store_pulled_home`: the account's layout replaces the matching rows (simplified). */
  pull(account) {
    const local = this.layout();
    const remoteKeys = new Set(account.items.map((item) => item.key));
    const preserved = local.items.filter((item) => !remoteKeys.has(item.key));
    this.stored.set(this.profile, rustNormalized({ ...local, items: [...preserved, ...clone(account.items)] }));
    this.ready.add(this.profile);
  }
  /** The fixed Rust commands. */
  backend() {
    const write = (revision, settings, push) => {
      if (revision !== this.revision(this.profile)) return { status: "conflict", snapshot: this.snapshot() };
      const unchanged = this.store(settings);
      if (unchanged) return { status: "unchanged", snapshot: this.snapshot() };
      if (push) this.requestPush();
      return { status: "written", snapshot: this.snapshot() };
    };
    return {
      read: async () => {
        const snapshot = this.snapshot();
        for (const step of this.afterRead.splice(0)) step();
        return snapshot;
      },
      normalize: async (revision, settings) => write(revision, settings, false),
      update: async (revision, settings, push) => write(revision, settings, push),
    };
  }
  /** The pre-fix commands: `home_catalog_settings_get` and `home_catalog_settings_set`, which
   * stored any copy and announced a push after every write. */
  legacyBackend() {
    return {
      get: async () => {
        const settings = this.layout();
        for (const step of this.afterRead.splice(0)) step();
        return settings;
      },
      set: async (settings) => {
        this.store(settings);
        this.requestPush();
        return this.layout();
      },
    };
  }
}

// ------------------------------------------------------------------------- synthetic account

const addon = (id, catalogs) => ({
  manifestUrl: `https://host.invalid/${id}/manifest.json`,
  userSetName: null,
  enabled: true,
  manifest: {
    id,
    name: id,
    transportUrl: `https://host.invalid/${id}/manifest.json`,
    catalogs: catalogs.map((catalog) => ({ type: "movie", id: catalog, name: catalog, extra: [] })),
  },
});
const ADDONS = [addon("org.a", ["one", "two"]), addon("org.b", ["three"])];
const COLLECTIONS = ["c1", "c2"].map((id) => ({
  id,
  title: id,
  pinToTop: false,
  folders: [{ id: "f" }],
}));
const CATALOG_DEFINITIONS = buildHomeCatalogDefinitions(ADDONS);
const COLLECTION_DEFINITIONS = buildCollectionDefinitions(COLLECTIONS);

const pref = (key, order, enabled, customTitle = "") => ({
  key,
  customTitle,
  enabled,
  heroSourceEnabled: false,
  order,
});
/** The account's layout: its own order, two hidden rows, custom titles, a catalog this device
 * does not offer. */
const ACCOUNT = {
  ...DEFAULTS,
  items: [
    pref("org.b:movie:three", 0, true, "Picked"),
    pref("collection_c2", 1, true),
    pref("org.a:movie:one", 2, false),
    pref("collection_c1", 3, false),
    pref("org.a:movie:two", 4, true, "Second"),
    pref("org.gone:movie:old", 5, false),
  ],
};

function assertAccountLayout(settings, message) {
  const byKey = new Map(settings.items.map((item) => [item.key, item]));
  assert.equal(byKey.get("org.b:movie:three")?.customTitle, "Picked", message);
  assert.equal(byKey.get("org.a:movie:two")?.customTitle, "Second", message);
  assert.equal(byKey.get("org.a:movie:one")?.enabled, false, message);
  assert.equal(byKey.get("collection_c1")?.enabled, false, message);
  const order = [...settings.items].sort((l, r) => l.order - r.order).map((item) => item.key);
  const known = ["org.b:movie:three", "collection_c2", "org.a:movie:one", "collection_c1", "org.a:movie:two"];
  assert.deepEqual(order.filter((key) => known.includes(key)), known, message);
}

/** The damaged shape of 2026-12-19: collections first, then every catalog in addon order, all
 * enabled, no custom title. */
function isDamagedShape(settings) {
  const keys = [...settings.items].sort((l, r) => l.order - r.order).map((item) => item.key);
  return (
    JSON.stringify(keys) ===
      JSON.stringify(["collection_c1", "collection_c2", "org.a:movie:one", "org.a:movie:two", "org.b:movie:three"]) &&
    settings.items.every((item) => item.enabled && !item.customTitle)
  );
}

// ------------------------------------------------------------------------------ the screens

/** The fixed Home (`HomeView.svelte`): `load()` and `applyCollections` both end in
 * `saveNormalizedSettings`, which normalizes the newest stored copy. */
class Home {
  constructor(device) {
    this.device = device;
    this.backend = device.backend();
    this.catalogs = [];
    this.collections = [];
    this.profile = null;
  }
  normalize = (settings) =>
    normalizeHomeCatalogSettings(settings, this.catalogs, buildCollectionDefinitions(this.collections));
  async load(addons, collections) {
    const layout = await this.backend.read();
    this.profile = layout.profile;
    this.catalogs = buildHomeCatalogDefinitions(addons);
    this.collections = collections;
    await normalizeStoredLayout(this.backend, this.normalize, this.profile);
  }
  async applyCollections(collections) {
    this.collections = collections;
    await normalizeStoredLayout(this.backend, this.normalize, this.profile);
  }
}

/** The Home of `9745987b` (up to `d8090d7c`): normalizes the copy it holds and writes it. */
class PreFixHome {
  constructor(device) {
    this.backend = device.legacyBackend();
    this.catalogs = [];
    this.settings = null;
  }
  async load(addons, collections) {
    const settings = await this.backend.get();
    this.catalogs = buildHomeCatalogDefinitions(addons);
    const normalized = normalizeHomeCatalogSettings(settings, this.catalogs, buildCollectionDefinitions(collections));
    this.settings = normalized;
    if (JSON.stringify(normalized) !== JSON.stringify(settings)) this.settings = await this.backend.set(normalized);
  }
  async applyCollections(collections) {
    if (!this.settings) return;
    const normalized = normalizeHomeCatalogSettings(this.settings, this.catalogs, buildCollectionDefinitions(collections));
    if (JSON.stringify(normalized) !== JSON.stringify(this.settings)) this.settings = await this.backend.set(normalized);
  }
}

/** The Home of `d8090d7c`: reads the stored copy just before normalizing, then writes it with
 * the pre-fix command (two IPC calls, no revision, a push after the write). */
class D8090d7cHome extends PreFixHome {
  async applyCollections(collections) {
    if (!this.settings) return;
    const stored = await this.backend.get();
    const normalized = normalizeHomeCatalogSettings(stored, this.catalogs, buildCollectionDefinitions(collections));
    this.settings = JSON.stringify(normalized) === JSON.stringify(stored) ? normalized : await this.backend.set(normalized);
  }
}

/**
 * The 2026-12-19 sign-in on a fresh install: the Home opens before the addons arrive, the Home
 * layout pull stores the account's layout, the collections pull announces the collections (the
 * Home still knows no catalog), and the end of the pull reloads the Home with the addons.
 * `pullBetweenReadAndWrite` lands the layout pull between the collections handler's read and
 * write instead.
 */
async function freshSignIn(device, home, { pullBetweenReadAndWrite = false } = {}) {
  await home.load([], []);
  if (pullBetweenReadAndWrite) device.onNextRead(() => device.pull(ACCOUNT));
  else device.pull(ACCOUNT);
  await home.applyCollections(COLLECTIONS);
  await home.load(ADDONS, COLLECTIONS);
}

// ---------------------------------------------------------------------------------- tests

test("the pre-fix Home reproduces the damaged account layout (scenario check)", async () => {
  const device = new Device();
  await freshSignIn(device, new PreFixHome(device));
  assert.ok(device.pushes.length >= 1);
  assert.ok(isDamagedShape(device.pushes.at(-1).layout), JSON.stringify(device.pushes.at(-1)));
});

test("the d8090d7c Home still loses the account layout when the pull lands between its read and write", async () => {
  const device = new Device();
  await freshSignIn(device, new D8090d7cHome(device), { pullBetweenReadAndWrite: true });
  assert.ok(device.pushes.length >= 1);
  assert.ok(isDamagedShape(device.pushes.at(-1).layout), JSON.stringify(device.pushes.at(-1)));
});

test("collections pull racing the Home layout pull: the account layout stays and nothing is pushed", async () => {
  for (const pullBetweenReadAndWrite of [false, true]) {
    const device = new Device();
    await freshSignIn(device, new Home(device), { pullBetweenReadAndWrite });
    assert.deepEqual(device.pushes, [], `pushed (${pullBetweenReadAndWrite})`);
    assertAccountLayout(device.layout(), `stored (${pullBetweenReadAndWrite})`);
    assert.ok(device.layout().items.some((item) => item.key === "org.gone:movie:old"));
  }
});

test("fresh install, slow pull: the default the Home writes first stays local and the pull wins", async () => {
  const device = new Device();
  const home = new Home(device);
  await home.load(ADDONS, COLLECTIONS);
  assert.equal(device.layout().items.length, 5);
  assert.ok(device.layout().items.every((item) => item.enabled));
  assert.deepEqual(device.pushes, []);
  device.pull(ACCOUNT);
  await home.load(ADDONS, COLLECTIONS);
  assert.deepEqual(device.pushes, []);
  assertAccountLayout(device.layout());
});

test("offline start, then online: no push before the pull, then only the user's change on the account layout", async () => {
  const device = new Device();
  const home = new Home(device);
  const backend = device.backend();
  await home.load(ADDONS, []);
  const hide = (settings) => ({
    ...settings,
    items: settings.items.map((item) => (item.key === "org.a:movie:two" ? { ...item, enabled: false } : item)),
  });
  await updateStoredLayout(backend, hide, true, 1);
  assert.deepEqual(device.pushes, [], "no push before the profile's first pull");

  device.pull(ACCOUNT);
  await home.load(ADDONS, COLLECTIONS);
  assert.deepEqual(device.pushes, []);
  const rename = (settings) => ({
    ...settings,
    items: settings.items.map((item) => (item.key === "collection_c2" ? { ...item, customTitle: "Renamed" } : item)),
  });
  await updateStoredLayout(backend, rename, true, 1);
  assert.equal(device.pushes.length, 1);
  const pushed = device.pushes[0].layout;
  assertAccountLayout(pushed);
  assert.equal(pushed.items.find((item) => item.key === "collection_c2").customTitle, "Renamed");
});

test("sign-in on a new device: a user change made on a copy from before the pull is redone on the pulled layout", async () => {
  const device = new Device();
  const backend = device.backend();
  const home = new Home(device);
  await home.load(ADDONS, COLLECTIONS);
  // The Home layout page shows the default; the pull lands before the user's toggle is written.
  device.onNextRead(() => device.pull(ACCOUNT));
  const hideThree = (settings) => ({
    ...settings,
    items: settings.items.map((item) => (item.key === "org.b:movie:three" ? { ...item, enabled: false } : item)),
  });
  const stored = await updateStoredLayout(backend, hideThree, true, 1);
  assert.equal(device.pushes.length, 1);
  const pushed = device.pushes[0].layout;
  assert.equal(pushed.items.find((item) => item.key === "org.b:movie:three").enabled, false);
  assert.equal(pushed.items.find((item) => item.key === "org.b:movie:three").customTitle, "Picked");
  assert.equal(pushed.items.find((item) => item.key === "org.a:movie:one").enabled, false);
  assert.equal(pushed.items.find((item) => item.key === "org.a:movie:two").customTitle, "Second");
  assert.deepEqual(stored.settings, device.layout());
});

test("profile switch: a screen of the previous profile writes nothing into the new one", async () => {
  const device = new Device();
  const backend = device.backend();
  const home = new Home(device);
  device.pull(ACCOUNT);
  await home.load(ADDONS, COLLECTIONS);
  device.profile = 2;
  await home.applyCollections([...COLLECTIONS, { id: "c3", title: "c3", pinToTop: false, folders: [{ id: "f" }] }]);
  const edited = await updateStoredLayout(backend, (settings) => ({ ...settings, heroEnabled: false }), false, 1);
  assert.equal(edited, null);
  assert.equal(device.stored.has(2), false);
  assert.deepEqual(device.pushes, []);
  device.profile = 1;
  assertAccountLayout(device.layout());
});

test("the push flag follows the user's setter and an unchanged edit writes nothing", async () => {
  const device = new Device();
  const backend = device.backend();
  device.pull(ACCOUNT);
  await updateStoredLayout(backend, (settings) => ({ ...settings, heroEnabled: false }), false, 1);
  assert.deepEqual(device.pushes, []);
  assert.equal(device.layout().heroEnabled, false);
  await updateStoredLayout(backend, () => null, true, 1);
  await updateStoredLayout(backend, (settings) => settings, true, 1);
  assert.deepEqual(device.pushes, []);
  await updateStoredLayout(backend, (settings) => ({ ...settings, hideUnreleasedContent: true }), true, 1);
  assert.equal(device.pushes.length, 1);
});

test("a stored copy that keeps changing makes the write give up instead of forcing it", async () => {
  const device = new Device();
  const backend = device.backend();
  let reads = 0;
  const churning = {
    ...backend,
    normalize: async (revision, settings) => {
      reads += 1;
      device.stored.set(1, { ...DEFAULTS, items: [pref(`k${reads}:movie:x`, 0, true)] });
      return backend.normalize(revision, settings);
    },
  };
  const result = await normalizeStoredLayout(
    churning,
    (settings) => normalizeHomeCatalogSettings(settings, CATALOG_DEFINITIONS, COLLECTION_DEFINITIONS),
    1,
  );
  assert.equal(result, null);
  assert.equal(reads, HOME_LAYOUT_WRITE_ATTEMPTS);
  assert.deepEqual(device.pushes, []);
});
