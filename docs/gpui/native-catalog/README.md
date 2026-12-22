# Native Catalog

Catalog has separate profile-local in-memory scroll and paging states for the
catalog, query and genre. Opening Details and going back keeps the existing
viewport and data. The cards have the size, the shape and the labels of the
user's poster style, and static tiles stand in for them while the first page
loads. Discover is part of the Search page, scrolls with it and has its own rows
(`desktop/poster_grid.rs`). The
upstream 3-duplicate cutoff lets a provider overlap pages without fetching an
unchanging feed forever. Render-driven paging checks the current route,
generation and raw cursor before starting a request; failures need an explicit
retry. Use Page Up, Page Down, Home and End inside Catalog. Page Down also
retries a failed page; the same retry is reachable by mouse.

## Verification

The native offscreen `real_desktop_catalog_paging_and_restoration` test runs the
actual window and Rust addon client against a loopback-only fake addon. It
asserts automatic paging, failed-request suppression, keyboard retry, overlap
de-duplication, the duplicate cutoff, click-through into actual Details, exact
scroll restoration after Escape, and independent scroll for a different genre.
The adjacent native Discover/Search/addon management test is also exercised.
No external accounts or addon endpoints are used.

For authentic visual comparison, use
`apps/desktop-gpui/tools/reference-app/capture-catalog.sh OUT OFFICIAL_DEB COMPILER_CACHE`.
It runs the packaged Linux 0.1.44-beta CatalogScreen offscreen with isolated
synthetic repository state, not an imitation. Use
`compare-catalog.py REFERENCE_DIR GPUI_DIR OUT --assert-grid` with Pillow and the native test
captures for 1024×576 and 1440×900. It preserves both real captures and writes a
side-by-side and an anchor report. In the paired proof in `catalog-metrics.json`, the empty-poster
fill, top position 192, x margins 28/32 and 188×309 grid pitch match exactly at
both sizes. Navigation icon glyph bounds are within one pixel; title glyph edges still differ by up to 5 px. This fixture uses
the default no-art poster state; different poster styles, renderer font/raster
differences, native Windows/macOS and broader Catalog target parity are not
certified by this check.
