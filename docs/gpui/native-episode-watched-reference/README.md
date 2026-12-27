# M14 genuine Episode and Season Watched references

## Provenance and exact state

Untouched Linux compositor-independent 1150×1000 / 1× captures from the
checksum-pinned desktop NuvioDesktop 0.1.44-beta .deb
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`,
public tag source commit `e0625970a7e5770780c90afb5daf435492607394`. The real
packaged `MetaDetailsScreen` is mounted behind the real packaged
`EpisodeWatchedActionSheet` or `SeasonWatchedActionSheet`. This is a captured
unanchored modal component state, not a reconstruction, an anchored desktop
poster zoom, or a claim that the release's click route did real account work.
The view focus is the unforced, non-controller modal state. The captions are
checked against source and the actual en-US raster by human inspection; numeric
ink measurement is not a text or accessibility assertion.

The synthetic series exactly matches the current native M14 fixture:
`tt1234567` “Synthetic episode decisions”, S1E1 First (2005-01-01), S1E2 Second
(2005-01-02), S1E3 Future (2099-01-01), S2E1 Another season (2006-01-01).
The packaged `releasedPlayableEpisodes`, `previousReleasedEpisodesBefore` and
`releasedEpisodesForSeason` use a fixed today of 2026-12-20, not the current
machine clock. Original range asserts exactly S1E1/S1E2 in the released first
season, not the future S1E3. No rating/account/media unless explicitly enabled;
manual playback is disabled on both test fixtures. Watch state is injected
at the modal boundary only; the backdrop deliberately stays a common
synthetic Details render and is not included in the visual score. No action
callback was invoked. Any embedded service availability lookup hit only
the runner's refusing loopback proxy; no external host or account contacted.

Confirmed label cases:

| Reference suffix | Header | Action order |
|---|---|---|
| default | Second / S1 E2 • Season 1 | Mark as watched; Mark previous as watched; Mark Season 1 as watched |
| previous-marked | Second / S1 E2 • Season 1 | Mark as watched; Mark previous as unwatched; Mark Season 1 as watched |
| all-marked | Second / S1 E2 • Season 1 | Mark as unwatched; Mark previous as unwatched; Mark Season 1 as unwatched |
| first | First / S1 E1 • Season 1 | Mark as watched; Mark Season 1 as watched |
| season-two | Season 2 | Mark Season 2 as watched; Mark previous seasons as watched |
| season-previous-seasons-marked | Season 2 | Mark Season 2 as watched |
| season-first-season | Season 1 | Mark Season 1 as watched |

The Season 2 previous-seasons action is **mark only** and disappears when all
released earlier positive seasons are already marked. It is not the Episode
menu’s “previous as unwatched” toggle. There is no fake Cancel row in the
original; the packaged modal owns Escape/dismiss. Geometry, not behavioral
equivalence, is under the strict comparator. The three original Season states are separate: they are preserved for direct comparison with the native Season route, not counted as native Episode passes.

## Reproduce

From `apps/desktop-gpui`, with the pinned release package and compiler jars already present:

```sh
NUVIO_REFERENCE_CASES=episode-watched-all-marked,episode-watched-default,episode-watched-first,episode-watched-previous-marked,episode-watched-season-first-season,episode-watched-season-previous-seasons-marked,episode-watched-season-two \
  bash tools/reference-app/capture-linux.sh OUT RELEASE.deb COMPILER_CACHE
(cd OUT && sha256sum -c /path/to/this/release/SHA256SUMS)
```

The combined original harness was rerun offline for all eleven Collection, Episode and Season states. All eleven raw PNGs reproduced their checked-in SHA-256 digests byte-for-byte. The originals are not modified by the native comparison. The M14 native comparison covers the four Episode cases only. The three independent Season-chip originals are retained as evidence, not counted as native passes in M14. See [the verified native output](../../archive/native-m14-integration/README.md) and `tools/reference-app/check-episode-watched.py`.
