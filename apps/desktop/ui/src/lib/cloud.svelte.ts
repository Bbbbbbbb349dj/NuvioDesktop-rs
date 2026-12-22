import { listen } from "@tauri-apps/api/event";

/** `cloud-sync` payload: what a pull changed for `profile`. */
interface Pulled {
  profile: number;
  addons: boolean;
  library: boolean;
  home: boolean;
  settings: boolean;
  servers?: boolean;
}

/**
 * Bumped per kind when a cloud pull changes local data, so the screens reading it reload, as
 * the Compose screens follow their repositories' state.
 */
export const cloudRevision = $state({
  addons: 0,
  library: 0,
  home: 0,
  settings: 0,
  servers: 0,
  /** `AddonRepository.uiState` without a manifest change: refreshing and error states, installs. */
  addonState: 0,
});

let started = false;

export function startCloudEvents() {
  if (started) return;
  started = true;
  void listen<Pulled>("cloud-sync", (event) => {
    if (event.payload.addons) cloudRevision.addons += 1;
    if (event.payload.library) cloudRevision.library += 1;
    if (event.payload.home) cloudRevision.home += 1;
    if (event.payload.settings) cloudRevision.settings += 1;
    if (event.payload.servers) cloudRevision.servers += 1;
  });
  // `addons-state`: an addon started or finished a manifest refresh; `manifests` when a stored
  // manifest changed, so the screens reading the addons reload once.
  void listen<{ manifests: boolean }>("addons-state", (event) => {
    cloudRevision.addonState += 1;
    if (event.payload.manifests) cloudRevision.addons += 1;
  });
}

/**
 * Runs `reload` each time one of the given kinds changes after mount (not on the first run).
 * Call it from a component's script.
 */
export function onCloudChange(kinds: (keyof typeof cloudRevision)[], reload: () => void) {
  let first = true;
  $effect(() => {
    for (const kind of kinds) void cloudRevision[kind];
    if (first) {
      first = false;
      return;
    }
    reload();
  });
}

/** An addon installed outside the Addons page (deep link): screens reading addons reload. */
export function notifyLocalAddonsChange() {
  cloudRevision.addonState += 1;
  cloudRevision.addons += 1;
}

/** A local library change (add or remove here): the screens reading the library reload. */
export function notifyLocalLibraryChange() {
  cloudRevision.library += 1;
}
