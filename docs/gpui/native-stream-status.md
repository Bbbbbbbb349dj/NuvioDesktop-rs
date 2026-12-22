# Native stream selection states and request ownership

This increment keeps the existing native stream rows, backend lookup, decoder setup,
private-server isolation, automatic matching and result virtualization. It changes
the manual stream-selection lifecycle, not provider protocols or engine behavior.

## Reference inspection

The original 0.1.44-beta source at commit
[e0625970](https://github.com/NuvioMedia/NuvioDesktop/tree/e0625970a7e5770780c90afb5daf435492607394)
establishes the following behavior:

- `features/streams/StreamsScreen.kt`: immediately enter the stream route;
  four skeleton cards while finding sources, distinct empty/unavailable/failed
  messages, refresh control and a scrollable results pane.
- `features/streams/StreamFetchSupport.kt`: a completed search with no rows is
  failed only when all attempted provider groups failed. No compatible source is
  handled separately from a successful empty search.
- `features/streams/StreamsTabletLayout.kt`: desktop table layout from 768 dp,
  40/60 split at normal aspect ratios, right results area limited by the
  16:9 baseline at aspect ratios of two or more. Compact movie header is 140 dp,
  episode header 220 dp.
- `features/streams/ProviderFilterRow.kt`: refresh plus localized All and
  provider filters; remove obsolete selected provider.
- `StreamDestination.kt` and `StreamLoadingScreen.kt`: a separate specialized
  opening screen for automatic and certain resolving/preparing paths. This
  increment exposes a manual preparing status in the existing result pane
  rather than claiming that specialized overlay is replicated.

## Verification

The standalone test `apps/desktop-gpui/tests/stream_status.rs` references the
actual new status/route identity module. Its independently authored fixture
contains no real titles, accounts, provider traffic, or production data.

Four tests passed in an isolated offline native GPUI 0.3.0/headless Linux
harness with software Vulkan, including actual refresh mouse events at
1100×860 and 640×576, classification of all-empty/all-failed/mixed-provider
results, and rejection of obsolete generation, title allocation, episode,
profile and database identity. It checks that stale event stamps hold no
strong database or metadata references. A row witness additionally rejects stale
replacement rows, mismatched menu selection, missing rows, and active jobs; the
current provider must still be present on filter selection. More, primary play,
Download and Watch Party resolve the same current binding; download eligibility
is rechecked against the current row and the existing queue is unchanged.
Strict Clippy and formatting passed.
Eight synthetic frames were captured locally; representative loading and
unavailable frames were manually reviewed. At 1100×860 the block measured
x468/y140/w592, height 344 for loading and 186 for a terminal state. At
640×576 the corresponding block measured x12/y204/w616, same heights.
The fixture is a generic native status pane, not a capture of the full
application or original release. Screenshots are not included.

## Remaining verification and differences

The full integrated application has not been built or run by this component
harness. Exercise actual Details → Streams → Player → Streams → Details
with real authorized same-profile/cancellable backends; validate refresh and
Back during loading, failure, stale results and opening. Validate keyboard
navigation, playback and clearing obsolete filters. The current native
backend still batches provider responses; incremental active-scraper status
and partial-results publication, animated shimmer, exact compact episode
artwork/background treatment and wide backdrop haze remain open. Provider
grouping remains the preexisting native display-name grouping; correct
release addon-ID grouping is a separate task. No original screenshot pair
or 1–2 pixel parity claim, no hardware or cross-platform runtime claim.
