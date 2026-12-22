# Private media-server results in Search

The installed 0.1.44-beta Linux package includes `features/search/SearchRepository.class`, whose constant pool references `features/servers/ServerCatalog.searchTargets`, and `SearchRepository$search$loaders$2$1.class`, which references `ServerCatalog.searchSection`. The fallback implements those loaders in `apps/desktop/src-tauri/src/servers_search.rs` and appends their sections after searchable addon catalogs in `apps/desktop/ui/src/views/SearchView.svelte`.

Native Search asks the enabled connections that own selected movie or series libraries of the profile, through the existing providers and their origin policy. Their rows come after those of the addons, in the order of the connections and then movies before series. The cards show the server's own pictures when these need no sign-in, as on Home, and open the title like any other card. Where the connection says so, a title opens by the id its addons know (`home::preview`). Nothing that signs in, and no address with a token, reaches a card.

The selected movie and series libraries are also in the lists of Discover.

Focused verification:
- `private_server_search_respects_selected_profile_and_libraries`: synthetic HTTP server asserts the configured library constraint; tests media-kind results, that pictures are the server's own and carry no token, another profile making no requests, and deselection making no requests.
- `real_desktop_private_server_search_to_details` (ignored offscreen native test): opens the actual GPUI app, configures the disposable loopback server, supersedes a delayed query, then clicks a rendered positive result and reaches private Details.

## M9 run evidence

Before the rows had pictures; the Linux test was adapted since and not run again.

Both focused tests passed on the relinked M9 Linux executable (`0e1dfe8c483425ae`) in a fresh disposable profile: `private_server_search_respects_selected_profile_and_libraries` (0.06 s) and `real_desktop_private_server_search_to_details` (2.74 s). The native fixture advanced GPUI's headless clock through the real edit debounce, superseded an in-flight localhost request, and dispatched a real pointer click at the rendered card to reach private Details. This is native Linux offscreen coverage, not Windows/macOS or a production media-server login.
