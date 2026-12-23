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

## Not there yet

Rows whose feature the native app does not have are left out instead of doing nothing:

| Row | Waits for |
| --- | --- |
| Sync subtitles to audio, speech models | GPA-18 |
| RTX video enhancement | GPA-15 |
| Preload the next episode in the player | GPA-49 |
| Content warnings | GPA-57 |
| Torrent statistics, clearing the torrent cache | the P2P panel of the player |
| Trailers on hover, animated artwork, own poster address | GPA-66 |
| App icon, gradient and supporter themes | GPA-66 |
| Close to the tray | GPA-75 |
| Lists of supporters and contributors, Donate, controller sounds, import from the older app | GPA-68 |
| Connected services, MDBList ratings, TMDB modules | GPA-22, GPA-65 |

Usenet, media servers, plugins and TMDB still have the first version of their page.

## Checks

`cargo test settings` covers the choices, the search and the values. The fixtures that press the pages run on
Linux with `tools/verify-desktop.sh`. On 2026-12-23 the Windows app was used in a data folder of its own with
made-up services: every page, the dialogs, sliders, dragging sections, badge packs with an address that is
wrong, a player made for the test, and the IntroDB key with a wrong and a right answer.
