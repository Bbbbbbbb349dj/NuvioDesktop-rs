# Native subtitle preferences

Playback → Subtitles uses the original profile keys for Strip SDH, Use Forced
Subtitles, and Show Only Preferred Languages. The switches follow shipping
defaults (off, on, off), and the last is unavailable until a primary or secondary
list language is valid. Existing subtitle timing, plain/ASS styling and the
private staging path for add-on captions are retained.

- Off disables startup captions. Forced only uses a forced track matching the
  actual selected audio, never a regular secondary-language track. For normal
  preferences, the shared resolver uses forced captions when audio matches the
  primary subtitle language and the switch is on; if no matching forced track
  exists, it leaves captions off. Manual selections still work after startup.
- The preferred-language filter affects discovered add-on choices, not embedded
  tracks, and keeps unknown-language add-on items eligible. It uses primary and
  secondary targets, including Device language, and doesn't itself select a track.
- Strip SDH uses the same libmpv text filter as the existing renderer. It does
  not claim to remove annotations from bitmap subtitles.

## Verification

Run the generated offline MKV/SRT fixtures with
`apps/desktop-gpui/tools/test-playback.sh`. They cover forced vs ordinary
selections on real French/English tracks, Off, manual override and the text
filter preserving dialogue. The isolated `preferred_addon_filter_is_profile_scoped_and_keeps_unknown`
test covers persisted on/off, no-target behavior, secondary languages, unknown
language retention and other-profile isolation. The coordinated native link
and test run is pending.

No external providers or accounts are needed. This change does not add
automatic add-on subtitle selection, automatic subtitle/audio synchronization
or new subtitle-style editing controls.

The frozen M6 run passed all six local decoder fixtures, including forced French, explicit Off, and SDH stripping with dialogue retained. The normal native suite passed the profile-scoped discovered-caption filter. These were actual libmpv decodes of generated media, not a live third-party subtitle source.
