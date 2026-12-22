# Native Details trailer sheet

The fallback's Details trailers section renders a horizontal 16:9 rail and a
bottom trailer sheet. The native Details route now exposes an explicit card
action, the bounded native video sheet, mute/play/pause, in-app fullscreen,
and dismissal with Escape or Close. In-app fullscreen does not manipulate the
operating system's window state. Home autoplay settings do not enable Details
autoplay; the Details player starts only after choosing a trailer.

The exact selected direct MP4 must be advertised by the active provider for
that title. The shared Home fetcher enforces same origin, no redirects,
credentials, headers, query, fragments, external manifests or overlarge bodies;
the decoder opens a private temporary file, not a network URL. Library and
watch progress are not affected. YouTube cards explicitly open a fixed watch
site URL using a validated video ID. There is no webpage extraction, background
YouTube thumbnail fetch, private media-server trailer forwarding or protected
playback support.

Run the fixture `desktop::home::tests::real_desktop_details_direct_trailer`
with `tools/verify-desktop.sh`: a generated MP4 and disposable loopback addon
supply real metadata and Streams; the checks wait for the painted native
preview and advancing libmpv position, then verify route and file cleanup and
unchanged profile watch progress. This new fixture awaits an integrated run
before it may be reported as passed. Trailer category menus, authentic measured
sheet parity against the packaged release, hardware audio, and native OS
fullscreen behavior are not established by this change.
