# Skip segments

The parts that can be skipped come from the chapters and from the release's own `skip_segments.rs`, compiled as
it is: IntroDB, AniSkip and Anime-Skip, with the Simkl lookups that connect their ids. They are read with
skipping off too, because where the credits start says how much of a title was watched.

- **By itself** (`desktop/skip_segments.rs`): the kinds chosen in Settings are skipped once. A part that was
  passed before the start, or that the user went into or out of by seeking, stays.
- **The button** (`desktop/playback_navigation.rs`): with the controls hidden it goes away after ten seconds.
  With them it is above the title.
- **Submitting** (`desktop/submit_segment.rs`): with a key that IntroDB knows, a series has a flag in the
  header of the player, which opens the panel for the start and the end of an intro, recap or outro.
- The address is `https://api.introdb.app`, or `INTRODB_API_URL` when the build names one. Anime-Skip is asked
  only with a client id of the user's own, and the Simkl lookups only in a build with a Simkl client id.

An earlier build asked for a separate consent before it used IntroDB. That switch and its saved value are gone:
the release's `Skip Intro` decides.

## Checks

`cargo test skip` and `cargo test submit` cover the rules. `real_desktop_introdb_catalog_skip` presses the
button over real playback on Linux, with a server of its own. On 2026-12-23 the Windows app skipped a recap by
itself, offered the intro with and without the controls, refused a wrong key and sent a segment, all to a
made-up server. AniSkip and Anime-Skip were not tried.
