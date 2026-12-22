# Linux real-window startup gate

**Blocked in the isolated cloud execution environment.** The in-process GPUI
test and portable renderer results do not establish that the normal executable
opens a real X11 or Wayland window.

## What was attempted

- Bundled Xvfb was given a fresh display number, a temporary 0600 Xauthority
  cookie, and expressly prohibited from listening on TCP:
  `Xvfb :174 -screen 0 1280x720x24 -nolisten tcp -auth "$XAUTHORITY" -nopn`.
  It failed both local and Unix listeners with “Cannot establish any listening
  sockets”; `xdpyinfo` could not connect. This reproduced the failure of the
  earlier isolated Xvfb run on a different display number.
- `/tmp/.X11-unix` was absent. To distinguish an unavailable socket capability
  from a missing standard directory, a plain Python `AF_UNIX/SOCK_STREAM`
  socket/listen/connect probe was run with its socket path in a fresh private
  directory under project scratch. It returned
  `errno 1: Operation not permitted`. No X11 directories or permissions were
  changed. The scratch socket directory was removed.
- No Weston, Cage, Labwc, Sway, KWin Wayland or Xwayland executable was found
  in the system or supplied sysroot. No alternative socket transport or
  permission workaround was attempted.

No app started during the compositor probe; there is no real-window
screenshot, observed window manager behavior, or physical GPU evidence from it.

## Verify on a suitable Linux host

On an isolated test account or approved ephemeral VM with Unix-domain socket
support and a real X11 window manager or Wayland compositor:

1. Build the exact release revision using the repository’s documented native
   release build. Set `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` to fresh private
   directories. Preserve the selected desktop session’s own runtime directory
   and socket settings. Do not copy data or credentials from a production account.
2. Launch the **release executable with no arguments** on that session. Confirm
   a visible Nuvio startup window, independently capture the actual client area,
   and record the revision, backend and window/renderer details. Exercise keyboard
   and mouse, resize, and app shutdown. A live process or compiled binary alone
   is not a pass.
3. Separately run the [native X11 window harness](../../../apps/desktop-gpui/tools/test-window.sh)
   for the local-media player. It requires a working private Xvfb display and
   window manager. Run the equivalent interactive check on a native Wayland
   compositor; an app connected to Xwayland is not a native Wayland pass.
4. Record test scope. Virtual display and software Vulkan results do not verify
   physical graphics, hardware decode, HDR, or platform-native window stacking.

## Reset-host recheck

The official Debian trixie snapshot Xvfb package (`2:21.1.16-1.3+deb13u4`,
SHA-256 `893d87bf159b6de077a929fc796a73c39f837d45310b2076e3eeebebb80552b6`,
matched against snapshot package metadata) was extracted to a private
workspace without installing it. A fresh software display with TCP disabled
and a private Xauthority cookie failed before the client handshake: Xvfb
reported unavailable local/Unix listeners and “Cannot establish any listening
sockets”. A minimal standard `socket(AF_UNIX, SOCK_STREAM)` probe returned
`EPERM` at socket creation, before bind. No bypass was attempted; Weston was
not launched. This did not verify an installed executable, an X11 or Wayland
window, or GPU behavior.
