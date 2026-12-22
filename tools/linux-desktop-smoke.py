#!/usr/bin/env python3
"""Exercise the actual Nuvio binary on an isolated Xvfb or nested Weston session.

No account, server credentials, network media, or edits to the real home directory.
Use only under xvfb-run: xdotool and the screenshots target the test display.
"""
import argparse
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time

from PIL import Image, ImageChops, ImageGrab

# Test viewport sizes at 1x, matching create_main_window and nested Weston.
WINDOWED = (1280, 800)
WESTON = (1500, 940)
CLIP_SECONDS = 75


def output(*cmd):
    result = sp.run(cmd, text=True, stdout=sp.PIPE, stderr=sp.DEVNULL, timeout=5)
    return result.stdout.strip() if result.returncode == 0 else ""


def weston_x11_window(log_text, size):
    """Get the outer X11 ID without assuming how Weston sets WM_NAME."""
    w, h = size
    windows = re.findall(rf"\bx11 output {w}x{h}, window id (0x[0-9a-f]+|[0-9]+)\b", log_text)
    if not windows:
        return None
    xid = windows[-1]
    return str(int(xid, 16 if xid.startswith("0x") else 10))


def has_video(image, fraction=0.025):
    """Check decoded RGB pixels, not just a socket, a mapped window or an mpv log."""
    small = image.convert("RGB").resize((160, 100))
    pixels = list(small.getdata())
    red = sum(r > 95 and r > 2 * g and r > 2 * b for r, g, b in pixels)
    blue = sum(b > 95 and b > 2 * g and b > 2 * r for r, g, b in pixels)
    return min(red, blue) > fraction * len(pixels)


def rendered_hud(frame, size, playing, minimum):
    """Match the real video, HUD geometry and media state in one compositor frame."""
    w, h = size
    # Find the saturated testsrc2 bands independently of GTK decorations, window
    # placement, and Weston. Ignore small colored icons and the black letterbox.
    r, g, b = frame.convert("RGB").split()
    low = ImageChops.darker(r, ImageChops.darker(g, b))
    high = ImageChops.lighter(r, ImageChops.lighter(g, b))
    bands = ImageChops.subtract(high, low).point(lambda x: 255 if x > 95 else 0)

    def extent(shape):
        coverage = bands.resize(shape, Image.Resampling.BOX)
        return coverage.point(lambda x: 255 if x > 100 else 0).getbbox()

    cols, rows = extent((frame.width, 1)), extent((1, frame.height))
    if not cols or not rows or abs(cols[2] - cols[0] - w) > 2 or abs(rows[3] - rows[1] - w * 9 / 16) > 2:
        raise ValueError(f"waiting for {w}px-wide 16:9 video, got columns={cols}, rows={rows}")
    x, y = cols[0], (rows[1] + rows[3] - h + 1) // 2
    box = (x, y, x + w, y + h)
    if x < 0 or y < 0 or x + w > frame.width or y + h > frame.height:
        raise ValueError(f"viewport outside display: {box}")
    # Controls.css uses 24/28px edge insets and places the timeline above
    # the 48px action row. Require the title, clock, close and transport glyphs.
    inset = 28 if w >= 1440 else 24
    track = h - inset - 69
    white = low.crop(box)

    def ink(region):
        return sum(white.crop(region).histogram()[210:])

    if (ink((w - 68, 28, w - 24, 68)) < 22
            or ink((inset, track - 46, inset + 270, track - 10)) < 250
            or ink((w - 135, h - 67, w - 24, h - 31)) < 70):
        raise ValueError("missing title, clock or upper-right close icon")
    cx, cy = inset + 24, h - inset - 24
    # Play has a solid triangle; Pause has a gap between its two strokes.
    pause_glyph = ink((cx - 1, cy - 2, cx + 1, cy + 2)) < 4
    if ink((cx - 11, cy - 11, cx + 11, cy + 11)) < 75 or pause_glyph != playing:
        raise ValueError(f"transport icon has not caught up to playing={playing}")
    line = white.crop((inset, track, w - inset, track + 1))
    if sum(line.histogram()[45:]) < 0.97 * line.width:
        raise ValueError("seek track does not span viewport")
    # Read elapsed time from the bright fill, not MPRIS (Position is not
    # implemented). Even a correctly resized but pre-seek HUD must fail.
    fill = next((i for i in range(4, line.width) if line.getpixel((i, 0)) < 210), line.width)
    seconds = CLIP_SECONDS * fill / line.width
    if seconds < minimum:
        raise ValueError(f"seek fill at {seconds:.2f}s, expected >= {minimum:.2f}s")
    return frame.crop(box), seconds


def run(args, work):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    for name in ("HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
        folder = work / name
        folder.mkdir(mode=0o700)
        env[name] = str(folder)
    env.update(GDK_BACKEND="x11", NO_AT_BRIDGE="1", LIBGL_ALWAYS_SOFTWARE="1",
               SUPABASE_URL="", SUPABASE_ANON_KEY="", SUPABASE_FALLBACK_URL="",
               RUST_LOG="info,wry=warn,tao=warn,nuvio_player::linux_host=debug",
               # Never send requests for arbitrary catalog data from this smoke test.
               HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1",
               NO_PROXY="localhost,127.0.0.1")
    env.pop("NUVIO_RS_AUTOPLAY", None)
    # A clean profile opens maximized (SC-03, upstream `Main.kt:93-114`). The HUD checks
    # measure a WINDOWED viewport, so start from a saved floating placement of that size.
    state = Path(env["XDG_CONFIG_HOME"]) / "nuvio-rs"
    state.mkdir(mode=0o700)
    (state / "window_state.json").write_text(
        '{"wasMaximized":false,"geometry":{"x":40,"y":40,'
        f'"width":{WINDOWED[0]},"height":{WINDOWED[1]}}}}}')
    if not args.shell:
        clip = work / "synthetic playback.mkv"
        sp.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=12",
                "-t", str(CLIP_SECONDS), "-an", "-c:v", "mpeg4", "-q:v", "5", str(clip)],
               check=True, timeout=40)
        env["NUVIO_RS_AUTOPLAY"] = str(clip)
    if args.software:
        env["NUVIO_RS_SOFTWARE_RENDER"] = "1"
    else:
        env.pop("NUVIO_RS_SOFTWARE_RENDER", None)
    log = out / "desktop.log"
    procs = []

    def start(command):
        with log.open("ab") as stream:
            proc = sp.Popen(command, env=env, stdout=stream, stderr=sp.STDOUT)
        procs.append(proc)
        return proc

    def wait(check, why, seconds=15):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if procs and procs[-1].poll() is not None:
                raise RuntimeError(f"{procs[-1].args[0]} exited ({procs[-1].returncode})")
            value = check()
            if value:
                return value
            time.sleep(0.18)
        raise TimeoutError(why)

    def grab(name=""):
        frame = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
        if name:
            frame.save(out / (name + ".png"))
        return frame

    def capture_hud(name, size=WINDOWED, playing=True, minimum=0):
        # Record when the rendered pixels converge, not when the OS flag flips.
        # Don't nudge the pointer or resize the window to force a repaint.
        started = time.monotonic()
        attempts, last = 0, "no frame"

        def valid_frame():
            nonlocal attempts, last
            attempts += 1
            frame = grab()
            try:
                view, elapsed = rendered_hud(frame, size, playing, minimum)
            except ValueError as error:
                last = str(error)
                return None
            return frame, view, elapsed

        try:
            frame, view, elapsed = wait(valid_frame, name, seconds=6)
        except TimeoutError as error:
            raise TimeoutError(f"{name}: HUD did not settle in {attempts} captures: {last}") from error
        latency = time.monotonic() - started
        report = f"{name}: {size}, position={elapsed:.2f}s, {attempts} captures in {latency:.2f}s"
        print(report, flush=True)
        with (out / "hud.log").open("a") as details:
            print(report, file=details)
        frame.save(out / (name + ".png"))
        if frame.size != view.size:
            view.save(out / (name + "-player.png"))
        return elapsed

    def key(name):
        sp.run(["xdotool", "key", "--clearmodifiers", name], check=True, timeout=5)

    def window(pattern):
        return output("xdotool", "search", "--onlyvisible", "--name", pattern).splitlines()

    def client_pixels(window_id):
        # xdotool reports absolute coordinates of the GTK client, not the
        # compositor decorations. Inspect the content even if the WM moves it.
        geometry = output("xdotool", "getwindowgeometry", "--shell", window_id)
        bounds = dict(line.split("=", 1) for line in geometry.splitlines() if "=" in line)
        x, y, w, h = (int(bounds[name]) for name in ("X", "Y", "WIDTH", "HEIGHT"))
        return grab().crop((x + 5, y + 5, x + w - 5, y + h - 5))

    def shell_visible(window_id):
        # With a clean guest database the center is deliberately empty. Require
        # both the top-left "no sources" message and the sidebar icons, not
        # just the high-contrast frame supplied by the window manager.
        content = client_pixels(window_id).convert("L")
        width, height = content.size
        status = content.crop((90, 12, width - 25, height // 4))
        sidebar = content.crop((6, height // 4, 70, height * 3 // 4))
        return all(sum(area.histogram()[125:]) >= 80 for area in (status, sidebar))

    try:
        start(["openbox", "--sm-disable"])
        wait(lambda: "_NET_SUPPORTING_WM_CHECK(WINDOW)" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"),
             "test window manager failed to start")
        if args.wayland:
            weston_help = sp.run(["weston", "--help"], stdout=sp.PIPE, stderr=sp.STDOUT,
                                 text=True, timeout=5).stdout
            pixman = "--renderer=pixman" if "--renderer=" in weston_help else "--use-pixman"
            start(["weston", "--backend=x11-backend.so", "--socket=nuvio-test",
                   f"--width={WESTON[0]}", f"--height={WESTON[1]}", "--idle-time=0", pixman])
            wait(lambda: (Path(env["XDG_RUNTIME_DIR"]) / "nuvio-test").is_socket(),
                 "Weston did not create its Wayland socket")
            env.update(GDK_BACKEND="wayland", WAYLAND_DISPLAY="nuvio-test", XDG_SESSION_TYPE="wayland")
        player = start([str(args.binary.resolve())])
        backend = "GdkWaylandDisplay" if args.wayland else "GdkX11Display"
        wait(lambda: f"GTK output: {backend}" in log.read_text(), "incorrect GDK backend", 35)
        # On Wayland, focus only the outer test compositor. Its own seat sends
        # keyboard events to the real GTK client (which has no X11 window ID).
        if args.wayland:
            def weston_window():
                xid = weston_x11_window(log.read_text(), WESTON)
                if xid is None:
                    return None
                info = output("xwininfo", "-id", xid)
                if ("Map State: IsViewable" in info
                        and re.search(rf"(?m)^\s*Width: {WESTON[0]}$", info)
                        and re.search(rf"(?m)^\s*Height: {WESTON[1]}$", info)):
                    return xid
                return None

            main = wait(weston_window, "Weston's logged X11 window not mapped")
        else:
            main = wait(lambda: window("Nuvio-rs"), "main window not mapped")[-1]
        sp.run(["xdotool", "windowactivate", main], check=True, timeout=5)
        if args.shell:
            wait(lambda: shell_visible(main), "shell did not render visible content", 35)
            if "player-ui: Some(" not in log.read_text():
                raise RuntimeError("packaged HUD resources not found")
            grab("shell")
            print("Installed package: mapped window, WebKit shell and bundled HUD found")
            return

        endpoint = ["gdbus", "call", "--session", "--dest",
                    f"org.mpris.MediaPlayer2.nuvio_rs.instance{player.pid}",
                    "--object-path", "/org/mpris/MediaPlayer2", "--method"]
        iface = "org.mpris.MediaPlayer2.Player"

        def prop(name):
            return output(*endpoint, "org.freedesktop.DBus.Properties.Get", iface, name)

        wait(lambda: "WebKit player controls ready" in log.read_text(), "HUD handshake", 40)
        wait(lambda: "Playing" in prop("PlaybackStatus"), "MPRIS initial playing state")
        wait(lambda: has_video(grab()), "no decoded video pixels behind the HUD")
        if args.software and "libmpv software (Cairo)" not in log.read_text():
            raise RuntimeError("software renderer not exercised")
        if not args.software and "libmpv OpenGL (GtkGLArea)" not in log.read_text():
            raise RuntimeError("GL renderer not exercised")
        meta = prop("Metadata")
        if "Autoplay smoke test" not in meta or str(clip) in meta:
            raise RuntimeError("wrong or unsafe MPRIS media metadata")
        capture_hud("video")
        sp.run([*endpoint, iface + ".Pause"], check=True, timeout=5)
        wait(lambda: "Paused" in prop("PlaybackStatus"), "pause via MPRIS")
        paused_at = capture_hud("paused", playing=False)
        sp.run([*endpoint, iface + ".Play"], check=True, timeout=5)
        wait(lambda: "Playing" in prop("PlaybackStatus"), "resume via MPRIS")
        if not args.wayland:
            # Exercise both directions of the unmodified controls.js bridge.
            capture_hud("resumed")
            key("space")
            wait(lambda: "Paused" in prop("PlaybackStatus"), "pause via WebKit DOM")
            key("space")
            wait(lambda: "Playing" in prop("PlaybackStatus"), "resume via WebKit DOM")

        # Exercise the race: seek +10s and resize immediately. Allow rounding
        # and a nearby keyframe, but reject the old pre-seek progress bar.
        screen = WESTON if args.wayland else grab().size
        key("Right")
        key("F11")
        progress = capture_hud("fullscreen", screen, minimum=paused_at + 8)
        if not args.wayland and "_NET_WM_STATE_FULLSCREEN" not in output("xprop", "-id", main, "_NET_WM_STATE"):
            raise RuntimeError("fullscreen state missing")
        key("Escape")
        capture_hud("windowed", minimum=progress - 1)
        if args.wayland:
            sp.run([*endpoint, iface + ".Stop"], check=True, timeout=5)
        else:
            if "_NET_WM_STATE_FULLSCREEN" in output("xprop", "-id", main, "_NET_WM_STATE"):
                raise RuntimeError("fullscreen state persisted")
            key("p")
            pip = wait(lambda: window("Picture-in-Picture"), "PiP window not opened")[-1]
            sp.run(["xdotool", "windowactivate", pip], check=True, timeout=5)
            time.sleep(1)
            wait(lambda: has_video(client_pixels(pip)), "PiP lost video")
            grab("pip")
            # A stale screenshot is not playback: look at the pattern between
            # the HUD buttons and transport bar, not its updating time label.
            def center_frame():
                image = client_pixels(pip)
                w, h = image.size
                return image.crop((w // 5, h // 3, 4 * w // 5, h // 2)).resize((100, 30))

            first = center_frame()
            wait(lambda: ImageChops.difference(first, center_frame()).getbbox(), "PiP video froze")
            key("Escape")
            wait(lambda: not window("Picture-in-Picture"), "PiP not closed")
            wait(lambda: has_video(client_pixels(main)), "video not restored to main window")
            time.sleep(0.7)
            grab("restored")
            key("Escape")
        wait(lambda: "closed (back)" in log.read_text(), "shutdown was not acknowledged")
        time.sleep(0.9)
        grab("after-close")
        if has_video(grab()):
            raise RuntimeError("stale playback layer after close")
        if "WebKit player process terminated" in log.read_text() or "panicked at" in log.read_text():
            raise RuntimeError("renderer died or a Rust worker panicked")
        print(f"{backend} real libmpv pixels, HUD, MPRIS and teardown verified")
    except Exception:
        grab("failure")
        print(log.read_text(errors="replace")[-5000:])
        raise
    finally:
        for proc in reversed(procs):
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=4)
                except sp.TimeoutExpired:
                    proc.kill()
                    proc.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--shell", action="store_true", help="Launch the release package without debug hooks")
    parser.add_argument("--wayland", action="store_true")
    parser.add_argument("--software", action="store_true")
    with tempfile.TemporaryDirectory(prefix="nuvio-gtk-smoke-") as tmp:
        run(parser.parse_args(), Path(tmp))
