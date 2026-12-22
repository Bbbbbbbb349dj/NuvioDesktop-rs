# Original-file downloads from Media Servers

The pinned 0.1.44-beta JVM archive (SHA-256
`dea2e41324e5c7cbc625e49b229a0b9e64d1ff08458ee62c0358a1154fed2064`)
contains `ServerStreams.prepareDownload` and the desktop
`DesktopStreamActionsMenu` download-file action. The desktop
reference's Downloads route manages saved files. The existing Tauri adapter
`servers_playback::prepare_download` uses each provider's original-file
endpoint. Desktop does not automatically prepare separate offline subtitles
on completion; the Android/iOS workflows differ.

On a source returned by the connected Media Servers browser, open its actions
and choose **Download original file**. Only a current opaque source bound to
the selected server, title, video and profile can launch. GPUI uses the same
Rust provider original-file operation as the reference adapter and the
existing authenticated exact-origin, binary-only media gateway. No
redirects, playback/transcoding sessions, protected sources or auth
credentials reach the native downloader or the persisted queue. Normal
download status, temporary-file promotion, resume/pause during the same
process and local playback use the existing managed paths. A connection edit
or disconnect invalidates in-flight capabilities and revokes transfers.
Completed files remain playable offline.

Scope: the verification fixture uses generated Jellyfin-compatible
loopback responses and generated clip bytes only. No public transports,
real server accounts, real Emby/Plex deployment, or Windows/macOS runtime
are claimed. Separate authenticated subtitle files are not downloaded.
Paused sources do not retain credentials or resume after restarting the
application; select the source again. No full pixel-parity claim.

Checks: `real_desktop_media_server_download_click` renders the Streams action,
dispatches an actual pointer click, and captures the resulting completed
Downloads card. `real_desktop_media_server_original_download_offline`
checks authenticated original-file requests, byte equality, refused
cross-profile/protected selections, no signed route or credential in stored
state, revocation on disconnect, and local decoding after the fixture server
has shut down.

The coordinated M7 Linux executable passed the native pointer-click/Downloads
fixture in 2.62 seconds and the original-byte/revocation/offline-decoder
fixture in 0.49 seconds.

**Frozen Linux native fixture:** [server-download-action.png](server-download-action.png), [server-download-completed.png](server-download-completed.png). The screenshots are from isolated providers, not a live account.

**M7 integrated check:** local Jellyfin authorization, Original File pointer action, exact durable managed bytes and subsequent libmpv decode after the provider was stopped all passed. Other server/runtime combinations remain subject to separate verification.
