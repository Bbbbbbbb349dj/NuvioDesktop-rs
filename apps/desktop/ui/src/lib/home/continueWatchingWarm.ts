/**
 * TST-31: Continue Watching is on screen when Home first appears, as upstream orders it.
 *
 * `warmProfileBoundRepositories` runs in the profile gate before Main and ends with
 * `ContinueWatchingEnrichmentCache.warm(activeProfileId)` (`AppGate.kt:82-101, 246-261`
 * @9419c682c); Home's first composition then reads the cached cards (`getSnapshots`,
 * `cachedInProgressItems`, `cachedNextUpItems`, `HomeScreen.kt:374-510`) and later refreshes
 * replace them. Here the gate loads the profile's rows once before Main, and Home's first render
 * takes them.
 *
 * Deviation (PARITY_LEDGER, TST-31): upstream's warm-up is a disk read that cannot hang; the
 * port's rows come from a command, so the gate waits at most `CONTINUE_WATCHING_WARM_CAP_MS` and
 * Home loads the rows itself when the warm-up did not finish in time.
 */
export const CONTINUE_WATCHING_WARM_CAP_MS = 1500;

export interface WarmContinueWatching<T> {
  profile: number;
  /** The Home visit the rows were shuffled for (`HomeEpisodeShuffle`). */
  visit: number;
  rows: T;
}

let warmed: WarmContinueWatching<unknown> | null = null;
let warmGeneration = 0;

/**
 * Loads the profile's rows for Home's first render; resolves when they are in or after `capMs`.
 * A load that ends after the cap is dropped: Home loads the rows itself then.
 */
export async function warmContinueWatching<T>(
  profile: number,
  load: (visit: number) => Promise<T>,
  wait: (ms: number) => Promise<void> = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  capMs = CONTINUE_WATCHING_WARM_CAP_MS,
  now: () => number = Date.now,
): Promise<boolean> {
  const generation = ++warmGeneration;
  warmed = null;
  const visit = now();
  const loaded = load(visit).then(
    (rows) => {
      if (generation !== warmGeneration) return false;
      warmed = { profile, visit, rows };
      return true;
    },
    () => false,
  );
  const result = await Promise.race([loaded, wait(capMs).then(() => false)]);
  // Past the cap (or failed): later answers of this warm-up are not used.
  if (!result && generation === warmGeneration) {
    warmGeneration += 1;
    warmed = null;
  }
  return result;
}

/** Home's first render: the warmed rows of this profile, once. */
export function takeWarmContinueWatching<T>(profile: number): WarmContinueWatching<T> | null {
  const taken = warmed;
  warmed = null;
  return taken && taken.profile === profile ? (taken as WarmContinueWatching<T>) : null;
}

/**
 * Whether Home shows the answer of load `generation` when `latest` loads were started and the
 * answer of load `shown` is on screen (0: none yet). Until the first rows are on screen any
 * answer shows (upstream's first composition has rows; Home starts several loads at once and
 * dropping all but the newest left the row empty for seconds); after that only the newest load
 * applies, so an earlier answer never brings back a card a later change removed.
 */
export function shouldShowContinueWatching(generation: number, latest: number, shown: number): boolean {
  if (shown === 0) return generation > shown;
  return generation === latest;
}
