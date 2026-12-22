# Native directional navigation

Registered GPUI controls use their measured visible bounds to choose the next
focus target in two dimensions. Overlapping rows or columns are preferred to
diagonal neighbors. The same real focus handles are Tab stops; spatial
navigation is not a second selection state. Targets outside the painted
surface are not used, and guarded overlays disable commands on the covered
route. Returning to a registered route
can restore the last focused control for the current desktop session.

The registered scope includes the side and top navigation buttons, catalog
cards, Home Continue Watching cards, Details Play and selectable Streams.
This is not yet a full spatial map of all settings and modal controls.
No automatic cross-shelf/offscreen scrolling or controller glyph hints are
claimed.

The front end has a normalized adapter for direction, Accept and Back.
It uses native window key dispatch after checking current window activation,
route, editor state, open overlays, and whether the player is active. It
does not route gamepad commands through text insertion, change keyboard
Tab handling, or replace any active-player key bindings.

## Verified locally on Linux

`real_desktop_spatial_keyboard_and_controller` used the native GPUI window
and its actual handles with loopback metadata. Dispatching native arrow-key events
moved focus horizontally and vertically. A normalized Right event moved focus
to the next Continue Watching card. Accept opened Details; Back returned to
the correct card. Native Tab advanced independently. After activating a
second real GPUI test window, the inactive original rejected controller Back.
Simulated controller Accept/Right did not reach the password field. The
extended fixture passed in 2.87 seconds on the offscreen Vulkan renderer.

Run the fixture with `tools/verify-desktop.sh` from the native GPUI workspace.
This is isolated device-free input and does not demonstrate physical
controller polling, latency, mapping, or hotplug behavior.

## Optional physical gamepad transport

**Settings → Playback → Gamepad** (also **Advanced → Controller Input**)
is off by default. It records consent locally
for the selected profile, outside the cloud settings ownership list. Disabling
it takes down the worker for the current session immediately and saves the
off state for the next launch. Linux gilrs and Windows XInput are the existing
drivers, now shared through the GTK-free `nuvio-controller` crate. The existing
Tauri/Linux wrapper keeps its GTK foreground probe and previous input behavior.

The native worker does not exclusively grab a device or inject OS keys. Queued
messages are bounded, expire after 300 ms, and carry the foreground epoch sampled by the driver.
The GPUI window must still be the same active main window and profile at
delivery; a focus loss invalidates old queued commands. A held button or
direction is suppressed on startup/hotplug or when regaining foreground.
The native shell uses d-pad/left-stick directions, A and B. During playback,
the existing guarded controls also accept seek, volume, pause, Back, Audio,
Subtitles, Episodes, and Sources mappings where their UI state permits.
Editing/credential screens, inactive windows, and detached picture-in-picture
do not accept shell commands. Analog right-stick scrolling and controller
glyph hints are not implemented here.

Linux packaging declares `libudev1` when the selected ELF links `libudev.so.1`.
macOS has no physical backend in this repository; the desktop directional
keyboard controls remain available. No physical device was available on the
test host. Hardware pairing, device permissions, mapping, hotplug,
latency, on-device Windows runtime, and physical Linux X11/Wayland behavior
remain unverified. No fake production devices were used.

### Controller transport verification

- The locked native GPUI package passed all-targets type checking on Linux
  with the offscreen fixture feature. Three device-free GPUI policy tests
  passed (default-off/profile opt-in, focus epoch invalidation, and distinct
  shell/player mapping). The real simulated-input native fixture was rerun
  after the bridge was linked and passed in 2.54 seconds.
- The extracted controller crate passed 14 Linux tests, including the
  pre-existing directional repeat, foreground, and JSON contract tests plus
  the new held-at-opt-in case. Its Windows XInput Rust target passed an offline
  `x86_64-pc-windows-gnu` type check. That crate check did not build or run
  the full current Windows GPUI binary.
- The locked Linux normal-dependency graph for the controller crate contains
  gilrs/libudev but no GTK/GLib; the native package metadata tests also passed.
- The existing Tauri platform wrapper passed a locked/offline Linux type check
  with its original exported controller API and GTK foreground binding.
