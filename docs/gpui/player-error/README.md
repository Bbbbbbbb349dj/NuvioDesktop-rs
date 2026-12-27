# Playback error: before the first frame

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The message now says why (`desktop/failed_source.rs`, `mpv_errors.rs`): what the host answered, or what libmpv
made of the file, in the interface's language and without any address. Before that the source is asked for
again, see GPA-104 in the [parity audit](../../archive/audits/2026-12-22-parity.md). The images below are of the generic
message, which is still the one of a player that could not start.

These are matched release 0.1.44-beta Chromium and native offscreen GPUI images, with no decoded frame behind the error. The native view and release used the same generic message, viewport, 1× scale and fonts. The title, message and button’s painted bounds were measured independently; neither image was resized.

| Size | Reference | Native | Worst edge error | Pixels differing by >16 in a channel |
|---|---|---|---:|---:|
| 1024×576 | Release (`reference-error-1024.png`) | `gpui-error-1024.png` | 1 px | 0.81% |
| 640×360 | Release (`reference-error-640.png`) | `gpui-error-640.png` | 2 px | 1.95% |

[Exact masks, bounds and numerical results](measurements.json). The GPUI fixture exercises Escape at the larger size and a mouse click at the center of the actual Go back control at the compact size. A separate real libmpv regression opens a missing file and then successfully plays a valid local clip. The standalone player returns to its chooser, not an as-yet-unmigrated Details screen. Opacity timing and physical platform input are not certified by these tests.


The compact button’s **hover** was also captured separately: release (`reference-error-hover-640.png`) / `gpui-error-hover-640.png`. The release received the same strong-accent value as the native theme. Both sampled interiors were exactly white and all three painted anchors met the 2 px budget.
