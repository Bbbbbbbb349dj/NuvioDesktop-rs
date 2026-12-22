# Private media-server results in Search

The installed 0.1.44-beta Linux package includes `features/search/SearchRepository.class`, whose constant pool references `features/servers/ServerCatalog.searchTargets`, and `SearchRepository$search$loaders$2$1.class`, which references `ServerCatalog.searchSection`. The fallback implements those loaders in `apps/desktop/src-tauri/src/servers_search.rs` and appends their sections after searchable addon catalogs in `apps/desktop/ui/src/views/SearchView.svelte`.

Native Search queries the enabled connections that own selected movie/series libraries for the current profile, using the existing authenticated media-server providers and origin policy. Sections appear after the ordinary addon results, in connection and media-kind order. Results open the native private Details path directly. The title cards do not pass provider artwork/URLs, rich metadata or private IDs to public metadata, addon or artwork requests. The shared provider still performs its existing per-library searches (and its existing configured AIOStreams compatibility behavior). Search remains user-driven with the existing input debounce; editing or leaving Search cancels the previous UI operation, and switching profiles/accounts discards its private result state. Successful searches appear in existing scoped recent history; no server token or result ID is written there.

This slice does not implement server sources in Discover, public catalog enrichment of private results, or authenticated private artwork. No public release asset was uploaded and no live user service is required for verification.

Focused verification:
- `private_server_search_respects_selected_profile_and_libraries`: synthetic HTTP server asserts the configured library constraint; tests media-kind results, credential redaction, another profile making no requests, and deselection making no requests.
- `real_desktop_private_server_search_to_details` (ignored offscreen native test): opens the actual GPUI app, configures the disposable loopback server, supersedes a delayed query, then clicks a rendered positive result and reaches private Details.

## M9 run evidence

Both focused tests passed on the relinked M9 Linux executable (`0e1dfe8c483425ae`) in a fresh disposable profile: `private_server_search_respects_selected_profile_and_libraries` (0.06 s) and `real_desktop_private_server_search_to_details` (2.74 s). The native fixture advanced GPUI's headless clock through the real edit debounce, superseded an in-flight localhost request, and dispatched a real pointer click at the rendered card to reach private Details. This is native Linux offscreen coverage, not Windows/macOS or a production media-server login.
