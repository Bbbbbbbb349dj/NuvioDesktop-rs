// Port of 01088fe7e HomeScreen initial content gate.
export function showNoSources(
  hasActiveAddons: boolean,
  hasServerLibraries: boolean,
  hasRenderableCollectionRows: boolean,
): boolean {
  return !hasActiveAddons && !hasServerLibraries && !hasRenderableCollectionRows;
}

/**
 * `shouldShowInitialHomeLoading` (`HomeModels.kt:61-65`): the skeleton rows show while nothing can
 * be shown yet and an addon manifest or the catalogs still load. After the first sign-in every
 * pulled addon waits for its manifest: without the manifest term Home said "no sources" until the
 * slowest one answered (TST-16).
 */
export function shouldShowInitialHomeLoading(
  hasRenderableHomeRows: boolean,
  addonManifestsLoading: boolean,
  homeCatalogLoading: boolean,
): boolean {
  return !hasRenderableHomeRows && (addonManifestsLoading || homeCatalogLoading);
}

export function initialContentReady(
  hasRenderableHomeRows: boolean,
  noSources: boolean,
  isLoading: boolean,
): boolean {
  return hasRenderableHomeRows || (noSources && !isLoading);
}

/** `MainAppContent.kt:577-583`: 5 s per appContentGeneration. */
export const INITIAL_HOME_TIMEOUT_MS = 5000;

/** Release after rows/no-sources (early gate) or after the per-generation 5 s timeout. */
export function initialContentReleased(
  hasRenderableHomeRows: boolean,
  noSources: boolean,
  isLoading: boolean,
  timedOut: boolean,
): boolean {
  return initialContentReady(hasRenderableHomeRows, noSources, isLoading) || timedOut;
}

/** The launch overlay is present only while a gate/intro blocks or main content is unreleased. */
export function showLaunchScreen(
  introPending: boolean,
  gate: "loading" | "profiles" | "edit" | "main",
  selecting: boolean,
  mainContentReady: boolean,
  timedOut: boolean,
): boolean {
  return (
    introPending ||
    gate === "loading" ||
    gate === "profiles" ||
    selecting ||
    (gate === "main" && !mainContentReady && !timedOut)
  );
}

/** Resettable per-generation deadline; cancel() invalidates a pending timeout. */
export function createContentGenerationDeadline(
  timeoutMs: number,
  onRelease: () => void,
  schedule: (callback: () => void, ms: number) => number = (callback, ms) =>
    globalThis.setTimeout(callback, ms) as unknown as number,
  cancel: (handle: number) => void = (handle) => globalThis.clearTimeout(handle),
) {
  let generation = 0;
  let handle: number | null = null;
  const clear = () => {
    if (handle !== null) {
      cancel(handle);
      handle = null;
    }
  };
  return {
    schedule(): () => void {
      clear();
      generation += 1;
      const token = generation;
      handle = schedule(() => {
        if (token !== generation) return;
        handle = null;
        onRelease();
      }, timeoutMs);
      return () => {
        if (token === generation) {
          generation += 1;
          clear();
        }
      };
    },
    cancel() {
      generation += 1;
      clear();
    },
  };
}
