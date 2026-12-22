#!/usr/bin/env python3
"""Offline WebKitGTK smoke for the built UI, independent of the native playback smoke.

Run after the Vite build: xvfb-run -a /usr/bin/python3 tools/linux-ui-smoke.py OUTPUT
Needs python3-gi and gir1.2-webkit2-4.1. The IPC, guest and image origin are fixtures;
the production bundle, fonts, translations, URI handling and GTK rendering are real.
"""

import mimetypes
import sys
import time
from pathlib import Path
from urllib.parse import unquote, urlsplit

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("WebKit2", "4.1")
gi.require_version("Soup", "3.0")
from gi.repository import Gdk, Gio, GLib, Gtk, Soup, WebKit2

DIST = (Path(__file__).resolve().parents[1] / "apps/desktop/dist").resolve()
FIXTURES = r"""
(() => {
  const profiles = ["River", "Robin"].map((name, i) => ({
    name, profile_index: i + 1, pin_enabled: false, avatar_color_hex: "#3d8bf4",
    avatar_url: i ? null : "https://fixture.invalid/icon.png?a=one%20two&n=7",
  }));
  const model = { supported: false, sizeMb: 74, downloaded: true, downloading: false,
    error: "Set NUVIO_SHERPA_RUNTIME_DIR to the runtime directory." };
  window.smokeErrors = [];
  window.addEventListener("error", e => window.smokeErrors.push(e.message));
  window.addEventListener("unhandledrejection", e => window.smokeErrors.push(String(e.reason)));
  let callback = 0;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    transformCallback: () => ++callback, unregisterCallback() {},
    async invoke(command) {
      switch (command) {
        case "get_platform_info": return { platform: "linux", arch: "x86_64" };
        case "app_language_state": return { selected: "en", deviceTags: ["en-US"] };
        case "plugin:event|listen": return ++callback;
        case "plugin:event|unlisten": return;
        case "plugin:app|version": return "0.1.0";
        case "network_probe": return "Online";
        case "auth_status": return { configured: true, user: null };
        case "auth_guest": return { configured: true, user: { id: "guest", is_anonymous: true } };
        case "home_catalog_settings_get": return { heroEnabled: false, items: [] };
        case "home_catalog_settings_read": return { profile: 1, revision: "1:empty", settings: { heroEnabled: false, items: [] } };
        case "collections_list":
        case "servers_home_definitions":
        case "addon_list":
        case "profiles_avatars": return [];
        case "profiles_state":
        case "profiles_pull":
        case "profiles_switch": return { profiles, activeProfile: profiles[0], activeProfileIndex: 1 };
        case "appearance_tokens": return { theme: "WHITE", variables: {}, posterStyle: {}, navigationLayout: "Sidebar" };
        case "controller_sound_state": return { enabled: false, supported: true };
        case "autosync_settings_get": return { enabled: true, toleranceMs: 0 };
        case "subtitle_settings_get": return { preferredLanguage: "en", secondaryLanguage: "none" };
        case "player_settings_get": return { externalPlayerEnabled: false };
        case "audiosync_state_get": return { model, settings: { fallbackEnabled: true, samplingMode: "LOW" } };
        case "audiosync_model_delete": return { ...model, downloaded: false };
        case "p2p_settings_get": return {
          settings: { p2pEnabled: false, torrentProfile: "BALANCED", cacheSize: "GB_2" },
          streamingState: { kind: "idle" }, cacheState: {}, engineAvailable: false,
          engineError: "Set NUVIO_ENGINE_PATH to the engine library.",
        };
        default: throw new Error("No offline fixture: " + command);
      }
    },
  };
  window.row = (title) => [...document.querySelectorAll(".settings-pane .row-title")]
    .find(el => el.textContent.startsWith(title))?.closest("button");
  window.key = (key) => document.activeElement.dispatchEvent(new KeyboardEvent(
    "keydown", { key, code: key, bubbles: true, cancelable: true }
  ));
})();
"""


def serve(request, *_):
    uri = urlsplit(request.get_uri())
    if uri.scheme == "tauri" and uri.netloc == "localhost":
        path = (DIST / unquote(uri.path.lstrip("/"))).resolve()
    # Profile selection requests a decode limit; the sidebar uses the original image.
    elif (uri.scheme == "nuvio-img" and uri.netloc == "local" and uri.query in ("", "w=2048")
          and unquote(uri.path) == "/https://fixture.invalid/icon.png?a=one%20two&n=7"):
        path = DIST / "images/app_icons/app_icon_arctic_blue.png"
    else:
        path = DIST
    if not path.is_relative_to(DIST) or not path.is_file():
        request.finish_error(GLib.Error("Unrecognized fixture URI"))
        return
    data = path.read_bytes()
    if path.name == "index.html":
        # No external services, even if a future component introduces a direct fetch.
        data = data.replace(b"<head>", b"""<head><meta http-equiv="Content-Security-Policy"
            content="default-src tauri:; img-src tauri: nuvio-img: data: blob:;
            style-src tauri: 'unsafe-inline'; connect-src tauri:">""")
    stream = Gio.MemoryInputStream.new_from_bytes(GLib.Bytes.new(data))
    response = WebKit2.URISchemeResponse.new(stream, len(data))
    headers = Soup.MessageHeaders.new(Soup.MessageHeadersType.RESPONSE)
    headers.append("Access-Control-Allow-Origin", "*")
    response.set_status(200)
    response.set_http_headers(headers)
    response.set_content_type(mimetypes.guess_type(path)[0] or "application/octet-stream")
    request.finish_with_response(response)


def settle(ms):
    loop = GLib.MainLoop()
    GLib.timeout_add(ms, loop.quit)
    loop.run()


def main(output):
    if not (DIST / "index.html").is_file():
        raise SystemExit("Build apps/desktop first")
    output.mkdir(parents=True, exist_ok=True)
    context = WebKit2.WebContext.new_ephemeral()
    security = context.get_security_manager()
    for scheme in ("tauri", "nuvio-img"):
        security.register_uri_scheme_as_secure(scheme)
        security.register_uri_scheme_as_cors_enabled(scheme)
        context.register_uri_scheme(scheme, serve)
    view = WebKit2.WebView.new_with_context(context)
    view.get_settings().set_hardware_acceleration_policy(WebKit2.HardwareAccelerationPolicy.NEVER)
    view.get_user_content_manager().add_script(WebKit2.UserScript.new(
        FIXTURES, WebKit2.UserContentInjectedFrames.TOP_FRAME,
        WebKit2.UserScriptInjectionTime.START, None, None,
    ))
    window = Gtk.Window()
    window.set_default_size(1200, 750)
    window.add(view)
    window.show_all()

    def js(expression):
        results = []
        loop = GLib.MainLoop()

        def done(_, result, *_args):
            results.append(result)
            loop.quit()

        timer = GLib.timeout_add_seconds(8, loop.quit)
        view.evaluate_javascript(f"String(({expression}))", -1, None, None, None, done)
        loop.run()
        if not results:
            raise TimeoutError("WebKit did not respond")
        GLib.source_remove(timer)
        return view.evaluate_javascript_finish(results[0]).to_string()

    def wait(expression):
        deadline = time.monotonic() + 8
        while js(f"Boolean({expression})") != "true":
            if time.monotonic() > deadline:
                raise TimeoutError(f"{expression}: {js('JSON.stringify(window.smokeErrors)')}")
            settle(80)

    def capture(name):
        settle(800)  # allow the incoming screen's animations to finish
        image = Gdk.pixbuf_get_from_window(window.get_window(), 0, 0, *window.get_size())
        if not image or len(set(image.get_pixels()[::97])) < 16:
            raise RuntimeError(f"Empty {name} frame")
        image.savev(str(output / f"linux-{name}.png"), "png", [], [])
        print(f"Captured linux-{name}.png")

    try:
        view.load_uri("tauri://localhost/index.html")
        deadline = time.monotonic() + 15
        while view.is_loading():
            if time.monotonic() > deadline:
                raise TimeoutError("WebKit failed to finish loading the local UI")
            settle(50)
        wait("document.documentElement.dataset.platform === 'linux' && document.body.dataset.platform === 'linux'")
        wait("document.querySelector('form button.guest')?.textContent.includes('Continue Without Account')")
        capture("login")
        js("document.querySelector('form button.guest').click()")
        wait("document.querySelector('.cards .avatar img[src$=\"?w=2048\"]')?.naturalWidth === 256")
        capture("profiles")
        js("document.querySelector('.cards .card').click()")
        wait("document.querySelector('nav[aria-label=Main] .items button')")
        wait("document.querySelector('nav[aria-label=Main] .profile-trigger img')?.naturalWidth === 256")
        js("document.querySelector('nav[aria-label=Main] .items button').focus()")
        for label in ("Search", "Library", "Settings"):
            js("key('ArrowDown')")
            wait(f"document.activeElement?.getAttribute('aria-label') === '{label}'")
        js("key('Enter')")
        wait("document.querySelector('.settings-root') && document.documentElement.dataset.navActive === 'true'")
        # A ring around the full button would extend past the left edge of the viewport.
        wait("""(() => {
            const button = document.querySelector('nav[aria-label=Main] .items button[aria-current=page]');
            if (!button || button !== document.activeElement) return false;
            const item = button.getBoundingClientRect();
            const ring = document.querySelector('.nuvio-navigation-focus-ring')?.getBoundingClientRect();
            return ring?.width > 0 && ring.height > 0 && ring.left >= item.left &&
                ring.right <= item.right && ring.top >= item.top && ring.bottom <= item.bottom;
        })()""")
        capture("settings-keyboard-focus")
        js("document.querySelectorAll('.category-list .category')[2].click()")
        wait("row('Playback')")
        js("row('Playback').click()")
        wait("row('Subtitles')")
        js("row('Subtitles').click()")
        wait("row('English speech model')?.textContent.includes('NUVIO_SHERPA_RUNTIME_DIR')")
        wait("!row('English speech model').disabled && !row('Sync subtitles to audio').disabled"
             " && !row('Audio sampling').disabled")
        js("row('English speech model').click()")
        wait("row('English speech model')?.disabled && row('English speech model').textContent.includes('Download')")
        js("document.querySelector('.page-header .back').click()")
        wait("row('P2P streaming')")
        js("row('P2P streaming').click()")
        wait("row('P2P Streaming')?.disabled && row('P2P Streaming').textContent.includes('NUVIO_ENGINE_PATH')"
             " && row('Clear torrent cache')?.disabled")
        if js("JSON.stringify(window.smokeErrors)") != "[]":
            raise RuntimeError(js("JSON.stringify(window.smokeErrors)"))
        print("WebKitGTK login, custom-scheme avatar, repeated arrow navigation and offline runtime settings passed.")
    except Exception:
        # A partial page often tells more than a failed selector. Keep the original error.
        try:
            capture("ui-failure")
        except Exception as error:
            print(f"No failure snapshot: {error}", file=sys.stderr)
        raise
    finally:
        window.destroy()


if __name__ == "__main__":
    main(Path(sys.argv[1]))
