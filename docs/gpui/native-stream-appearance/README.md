# Native stream appearance

Settings → Look → Layout → Streams writes the existing selected-profile
`show_file_size_badges`, `show_addon_logo`, and `stream_badge_placement` keys.
Files without a positive known size omit the size chip. Addon logos use the
existing artwork loader and are omitted when none is provided. Top/Bottom
moves the size and named provider badges together. Reset removes just these
three overrides and leaves rule imports and playback settings untouched.

Details, Continue Watching, and Watch Party load the selected profile's
preferences when they load streams. Provider tabs stay in first-result order.
Refresh remains usable when no stream providers return results; a selected
provider that disappears after refresh falls back to All.

Reference: 0.1.44-beta tablet Streams settings and stream list, traced through
`StreamsSettingsPage.kt` and the existing desktop port
`apps/desktop/ui/src/views/settings/StreamsSettingsPage.svelte`. The tablet
view omits mobile-only background selection. Native controls are functional,
not a measured pixel-level match. Fusion rule import/activation/preview,
image-only badges, player title badges, and Playback → Stream selection
(first/regex, source scopes and allowlists, timeout/fallback/reuse behavior)
are not implemented by this slice. No automatic stream starts were added.

Verification entry points: `stream_tags_respect_known_positive_sizes_and_keep_addon_labels`
and `real_desktop_stream_appearance_settings`. The latter clicks the actual
native Settings controls and checks stored values, snapshots of native
stream results, and restored defaults. Its stream data is synthetic.

Both tests passed against the integrated Linux offscreen binary. The actual
native click-through and render comparison completed in 3.21 seconds at
1100 × 860. Screenshots include the settings page and the customized/default
result states. Windows/macOS runtime and external artwork were not tested.
