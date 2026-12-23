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
