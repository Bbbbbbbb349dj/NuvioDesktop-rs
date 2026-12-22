# Native Home hero trailer

When **Home Layout → Hero trailers** is enabled, the active visible hero can
start a supported preview after the release’s 800 ms delay. It begins muted;
the banner exposes its own sound control without affecting movie playback.
The video sits behind the native backdrop masks and does not become the main
player or write watch/resume progress. Losing visibility, changing a card or
route/profile, or opening foreground playback ends that preview.

This implementation intentionally accepts only bounded MP4 media advertised by
an already enabled addon on its own origin, with no authentication header,
credentials, query, redirects, separate platform audio, HLS or DRM. The decoder
opens a private temporary file, not a remote player URL. A YouTube watch page
remains available as an explicitly selected browser link, not an extracted or
embedded stream. Other unsupported sources do not autoplay.

For Linux offscreen testing, run `apps/desktop-gpui/tools/verify-desktop.sh`.
`real_desktop_home_hero_direct_trailer` uses installed loopback fixture metadata
and generated video. It verifies independently advancing, muted native frames
behind the actual Home UI, cancellation and re-entry, foreground handoff and
unchanged profile watch progress. It does not certify external providers,
cross-platform runtime behavior, renderer-level pixel parity or audio-device
playback.
