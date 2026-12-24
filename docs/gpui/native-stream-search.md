# Native stream search

`services/stream_search.rs` ports `StreamSearchSessions` and `StreamsRepository`. The reference in this repository is `apps/desktop/src-tauri/src/stream_search.rs` and `StreamsPanel.svelte`.

| Behavior | Native |
| --- | --- |
| Results | Every source is asked at once. Its rows appear when it answers, in the installed order. |
| Same search | A search in progress is joined. A finished one with results is reused for 15 minutes, up to 12 per profile. |
| Refresh | Asks every source again, with `Cache-Control: no-cache`. |
| New source setup | An older search for the same title is dropped when its addons, Usenet sources or debrid account changed. |
| Leaving and playing | Leaving the list, or playing from it, does not stop the search. Switching profile or signing out does. |
| Title with its own streams | They are the only group, and no addon is asked. |
| Built-in Usenet | Searched with the addons, and updated as each indexer answers. The separate search button is gone. |
| Plugin providers | The profile's enabled providers are searched with the addons, grouped as in the release. The Plugins page still cannot install, update or enable them. |
| Debrid | Torrents from addons are checked once per search. Uncached ones are hidden, and the profile's filters, order and texts apply. A chosen result plays from the account's link. |
| Texts and badges | A card shows its whole name and description. The profile's badge packs are matched once a source has answered; Usenet and debrid badges are added to them. |
| Automatic choice | `First stream` and `Regex match` accept any playable stream, with the profile's wait time, preferred binge group and debrid rules. A full-screen overlay shows the artwork while it chooses. When the chosen stream fails, the next match is tried. |
| Reuse last link | The link that last played opens at once, while the sources are searched behind it. When it fails it is forgotten and the list, or the automatic choice, takes over. |
| Resume | The list says where playback starts and opens on the addon used last time. |
| Torrents without P2P | The release's question allows it for the profile and opens the stream. |
| Menu | Right click, Shift+F10 or the menu key: copy the link, download, Watch Party. |
| List | The menu, the keyboard selection and the first visible row stay on the same results while others arrive around them. |

A source that fails is left out of the list, as in the reference. The screen shows an error only when all of them fail.

## Evidence (2026-12-22)

- Four tests in `services/stream_search/tests.rs` use loopback servers: a slow, a failing and a fast addon; reuse and refresh; a title's own streams; a debrid account from cache check to link.
- The real app on Windows 11 at 125 % scale, in its own data folder, with loopback addons that answer after 0.3, 1.5 (HTTP 500), 3 and 14 seconds. Checked: partial lists, scrolling while rows are inserted above, filtering a provider that is still loading, reopening without new requests, refreshing, and playing during a search and going back to the finished list.
- Later the same day, in the same app and data folder: plugin providers, the automatic choice after a 3 s wait, Escape during a search (the list stays and nothing plays), badge images, and the list position while badges and texts arrive.
- Then: the P2P question, cancelled and allowed (with a placeholder engine, so nothing was downloaded), the menu, a kept link that plays, one that fails, and Back from both kinds of start.
- Debrid was only used against a fake server.
- The Linux offscreen fixtures were type-checked from Windows. They have **not** been run on this source.

## Not ported yet

- Media-server matches for public titles.
- Marking Usenet releases that already failed.
- Keeping a built-in Usenet release for reuse, and opening a stream in an external player.
- `Play manually`. Escape during an automatic choice shows the list instead.
- Preparing debrid links ahead of the click.
- Translated debrid error messages.
