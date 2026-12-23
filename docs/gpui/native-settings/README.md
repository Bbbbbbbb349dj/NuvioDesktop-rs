# Settings

The pages follow `SettingsView.svelte` and `views/settings/*.svelte`, with the release's own texts. The code is
in `src/desktop/settings/`, `poster_style.rs`, `home_layout.rs` and `meta_layout.rs`.

- **What they are built of** (`controls.rs`, `pieces.rs`): cards of rows that open something, switch something
  or slide, chips, rows to drag, choice and text dialogs, and sheets from the bottom edge.
- **Saving** (`saved.rs`, `services/setting_values.rs`): a page reads its saved values once, shows a change at
  once and stores it behind the ones before it. The keys and formats are the release's, per profile.
- **Search** (`search.rs`): every setting is found by its name, its text, its page, its section and its
  category, like `settingsSearch.ts`. Escape clears the search first.
- **Players outside of the app** (`outside.rs`, `services/external_player.rs`): finding them, starting them and
  following their progress is the release's `external_player.rs`, compiled as it is.
- **Badge packs** (`badges.rs`, `services/badge_packs.rs`): up to three addresses, one of them active, and
  another for the player if wanted.
- **Services** (`debrid.rs`, `metadata.rs`, `servers.rs`, `sign_in.rs`, `usenet/`, `plugins.rs`): the pages of
  debrid accounts, TMDB and MDBList, media servers, Usenet and plugins. What they do is the release's own
  code, compiled as it is ([how](../native-tracking/README.md)). No indexer, news server or client name
  comes with the app.
- **Addons** (`addons.rs`): the order is dragged, with built-in Usenet as one of the rows. An addon that
  follows what is watched is installed only after the user agreed.
- **Themes** (`look.rs`, `supporters.rs`): one colour for everyone, and gradients for a membership that
  includes them ([membership](../native-membership/README.md)).
- **Own posters** (`own_posters.rs`, `services/own_posters.rs`): an address with names in braces, such as
  `{imdb_id}` and `{shape}`, filled in for each title, and the screens it is used on. A poster that does not
  load gives way to the title's own.
- **Animated artwork** (`desktop/art/moving.rs`): GIF and WebP posters, episode pictures, folder covers and
  profile pictures. A thread decodes the next frames of each, 12 at once at most, and stops when the picture
  is out of sight or the window is not in front.
- **Import from the older app** (`older.rs`, `services/older_app.rs`): addons, look, Home layout, library and
  the external player of Nuvio Compose. Its folder is only read, and nothing is imported while an account is
  signed in. Unlike the release, player settings the older app has nothing for keep their value.

- **Torrents** (`playback.rs`, `desktop/torrents.rs`): hiding their numbers, and clearing what their cache holds.
  Clearing starts the engine for a moment, and waits until no torrent plays.

The rows that waited for their feature are there now: aligning subtitles and the speech model, NVIDIA's
enhancements, content warnings, torrents, close to the notification area and the sounds of the gamepad. The
choice of the app icon is still missing. Tracking has the rows for rewatches on Simkl.

## Checks

`cargo test settings` covers the choices, the search and the values. The fixtures that press the pages run on
Linux with `tools/verify-desktop.sh`. On 2026-12-23 the Windows app was used in a data folder of its own with
made-up services: every page, the dialogs, sliders, dragging sections, badge packs with an address that is
wrong, a player made for the test, and the IntroDB key with a wrong and a right answer. Later that day the
pages of the services, the addons, the plugins, the membership, own posters, animated artwork and the import
were used the same way, and every page was read in Turkish.
