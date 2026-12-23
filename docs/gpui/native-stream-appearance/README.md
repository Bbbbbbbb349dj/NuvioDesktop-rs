# Stream appearance and badges

Settings → Look → Layout → Streams keeps the choices of the profile: the size of the file, the place of the
badges, the logo of the addon, and the badge packs with a preview of their badges.

- Results show the labels of the source, the images of the active pack and the size. A file without a known size
  has no size badge.
- The player matches its pack against what the decoder reports and against the name of the source
  (`desktop/player_badges.rs`), and shows the images under the title. It is off until it is switched on.
- An image that does not load leaves no badge behind in the player and in the preview.

`stream_tags_respect_known_positive_sizes_and_keep_addon_labels`, the tests of `badge_packs.rs` and
`real_desktop_stream_appearance_settings` cover it. On 2026-12-23 the Windows app imported, previewed, activated
and deleted packs of a made-up server and showed their badges in the results and in the player.

## The page

The sources page was measured on 2026-12-23 against the release's own component (`views/StreamsPanel.svelte`,
shown by itself in a browser with the same made-up results) and its source (`StreamCard.kt`,
`ProviderFilterRow.kt`, `StreamsTabletLayout.kt`), at 1918 x 1001 and 1920 x 1111: results, waiting for some or
all providers, nothing found, an episode, a filter, the arrows and the menu.

- The panel is glass: `streams/backdrop.rs` draws the backdrop again, blurred by 33 dp, with its shade and 36 %
  black. GPUI cannot blur what is behind an element.
- `streams/text.rs` has the release's text: `sp` sizes made 8 % larger, and lines without the room above the
  first and below the last.
- The dominant color of a backdrop is counted as the release does (`nuvio_core::palette`), on Details too.
- A name of two lines stays on two lines, as in Compose. The Tauri version joins them.
- GPUI has no space between letters, so texts are up to 6 % narrower.
