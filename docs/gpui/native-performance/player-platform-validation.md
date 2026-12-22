# Player platform verification

The Linux offscreen GPUI suite uses an actual libmpv session and generated local media, but it does not place or stack windows on a real desktop, exercise physical decoding hardware, or verify HDR. Do not count those as passing on a new platform because the app compiled or the offscreen suite passed.

## Run on a real desktop

Repeat separately on Windows, macOS, Linux X11, and Linux Wayland, with the supported libmpv library installed. Use a disposable profile and a locally generated multi-track clip (see `apps/desktop-gpui/tools/test-playback.sh`). Record the OS, compositor, scaling, and actual decoder as reported by libmpv. Use the same target player build for every comparison.

1. Launch Nuvio with no arguments. From Home choose Settings → Subtitles. Select a primary language absent from the sample (for example Japanese) and a secondary language present (French). Open the sample through Settings → Player → Open local video. Play and confirm the selected French subtitle, then change the primary to English and reopen to verify primary takes precedence. Selecting None must not quietly enable a regular secondary track.
2. With the video playing, enter fullscreen, then open Picture-in-Picture. Seek or pause inside PiP, close it with its own control, and verify the original window still shows the same session and time, with its previous fullscreen/fit state. Test closing PiP via the OS window control as well. Then exit fullscreen and return to Home, checking focus and keyboard input.
3. Switch to an unrelated application, move PiP between physical displays, and resize it. Verify stacking, bounds and scale rather than inferring them from the floating-window kind. Check what happens when the PiP window is first opened while a fullscreen window is on another display.
4. Open an unsupported or broken local clip. Confirm the application reports the playback error and returns to a usable app window. Do not replace the required placement/always-on-top tests with an offscreen screenshot.

## Known boundary

GPUI's current floating window kind is not a portable always-on-top guarantee. Its Linux X11 integration uses a transient-to-parent hint and Wayland uses parent assignment; neither sets global always-on-top. GPUI's Windows backend assigns its topmost flag to popup windows, not the floating kind used by this player. The native compositor's behavior, OS fullscreen restore across monitors, and physical GPU decoding therefore need the real desktop verification above.

## Native frontend behavior

The floating child and embedded window share the same playback session. Closing the child returns focus to the parent instead of stopping the video. The native frontend keeps the parent's fullscreen state unchanged while floating is active; use the main player to change fullscreen. If playback changed fullscreen, dismissing playback restores the prior app state. The last child bounds are remembered for the running app and constrained to an available display; a compositor may still override placement.

The floating child identifies itself as **not always on top** in its title and controls. This is a conservative fallback, not an implementation of always-on-top, exclusive PiP ownership, or a request to change system settings. An unavailable floating window leaves the embedded player running.

`real_desktop_floating_video_lifecycle` exercises the embedded movie route, real libmpv, a headless GPUI child, and keyboard/window closures. It can verify shared player state, commands, cancellation, focus, and simulated bounds/fullscreen transitions, not real compositor stacking, desktop placement, or monitor transitions.
