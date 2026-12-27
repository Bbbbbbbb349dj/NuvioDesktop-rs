# Native metadata navigation

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The Details cast section opens a person with a positive TMDB identifier. The
person shows provider biography and movie/series credits. Credits use the ordinary
Details route, resolving a typed TMDB ID through the shared ID service when
possible. Eligible production companies and networks open provider browse rails,
and related collection entries open a native collection shelf. Returning to a
previous title reloads its own saved/watched/progress state from the active profile.

Metadata access is off by default. Settings → Integrations → TMDB Enrichment
uses the active profile’s existing setting keys; personal API keys use the same
secret storage as the shipping client and are never passed back to the UI.
Artwork uses the existing guarded cache. No TMDB library or networking code is
duplicated in the GPUI renderer.

## Local verification

`real_desktop_metadata_credits` passed in the 1024×576, 1× Linux offscreen GPUI
renderer. The fixture used a disposable local profile and loopback HTTP for the
addon and TMDB API routes; CDN artwork was explicitly disabled for this test.

1. Loaded a synthetic movie with a positive actor ID through the actual addon
   metadata client.
2. Entered the person route and observed the disabled-service state.
3. Enabled the service for this profile with a test-only API key and verified
   a loopback biography and typed credit.
4. Clicked the credit card in the rendered window. The shared resolver converted
   its TMDB ID to the expected IMDb ID and the ordinary addon returned the title.
5. Navigated Back to the retained person, then Back to the original movie and
   checked that its own playback target had been restored.
6. Opened company and network routes with known fixture IDs, physically clicked
   Load More, checked that page two replaced the paging affordance after
   appending one new card, and clicked that card into the expected movie and
   series respectively.
7. Loaded a title whose loopback TMDB metadata pointed to a real response for
   collection parts. Opened the collection route with those returned parts and
   clicked its poster into the title provided by the local addon.

Run through `apps/desktop-gpui/tools/verify-desktop.sh`, or, with the same
isolated environment, use:

```bash
cargo test --locked --features offscreen-fixtures real_desktop_metadata_credits -- --ignored --test-threads=1
```

Raw native renders: Person (`person-credits.png`), Company (`company-page-one.png`),
Network (`network-page-one.png`), Collection (`collection-shelf.png`).

Entry points were exercised via the same route commands as the Details buttons;
credit, paging and result controls used physical simulated pointer events. This
does not claim full release visual parity, live TMDB, or OS compositor coverage.
