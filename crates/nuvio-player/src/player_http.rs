//! Minimal loopback HTTP server for the player overlay (`player-ui/`).
//!
//! Binds `127.0.0.1:0`, serves `GET`/`HEAD` for files below the player-ui directory with
//! correct MIME types and `Cache-Control: no-store`, and — like `exportControlsPageAssets`
//! in `NativePlayerBridge.kt` — injects the JetBrains Sans `@font-face` rules into
//! `controls.css` at the `/* __NUVIO_PLAYER_FONT_FACES__ */` placeholder (files on disk are
//! never modified) and serves the fonts under `fonts/`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nuvio_core::PlayerError;

/// Entry page of the overlay.
pub const CONTROLS_PAGE: &str = "controls.html";
/// Placeholder in `controls.css` replaced with `@font-face` rules at serve time.
pub const FONT_FACES_PLACEHOLDER: &str = "/* __NUVIO_PLAYER_FONT_FACES__ */";
/// Port-owned overlay assets injected into the served controls page (never mutate mirror files).
const PORT_OVERLAYS_JS: &str = "port-overlays.js";
const PORT_OVERLAYS_CSS: &str = "port-overlays.css";

const MAX_REQUEST_HEAD: usize = 16 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// P2PS-03: connections served at once. The overlay page loads about ten files, and WebView2
/// opens at most six connections per host; extra connections are closed as soon as accepted.
pub const MAX_CONNECTIONS: usize = 16;
/// P2PS-03: the whole request head must arrive within this time of `accept`, however slowly the
/// client sends it (the read timeout alone restarts with every byte).
pub const HEADER_DEADLINE: Duration = Duration::from_secs(5);

/// `@font-face` rules injected into `controls.css` (same as `nativePlayerFontFaces()`).
pub const PLAYER_FONT_FACES: &str = r#"@font-face {
  font-family: "Nuvio JetBrains Sans";
  src: url("fonts/jetbrains_sans_regular.ttf") format("truetype");
  font-weight: 400;
  font-style: normal;
  font-display: block;
}
@font-face {
  font-family: "Nuvio JetBrains Sans";
  src: url("fonts/jetbrains_sans_semibold.ttf") format("truetype");
  font-weight: 600;
  font-style: normal;
  font-display: block;
}
@font-face {
  font-family: "Nuvio JetBrains Sans";
  src: url("fonts/jetbrains_sans_bold.ttf") format("truetype");
  font-weight: 700 900;
  font-style: normal;
  font-display: block;
}"#;

/// MIME type for a served file name.
pub fn mime_type(path: &str) -> &'static str {
    let extension = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json" | "map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Maps a request target to a safe relative path (no traversal, no absolute paths).
pub fn sanitize_request_path(target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(path)?;
    let trimmed = decoded.trim_start_matches('/');
    let trimmed = if trimmed.is_empty() {
        CONTROLS_PAGE
    } else {
        trimmed
    };
    if trimmed.contains('\\') || trimmed.contains('\0') || trimmed.contains(':') {
        return None;
    }
    let relative = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}

fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

struct ServerConfig {
    root: PathBuf,
    fonts_dir: Option<PathBuf>,
}

impl ServerConfig {
    fn resolve(&self, relative: &Path) -> Option<PathBuf> {
        let mut components = relative.components();
        if let (Some(Component::Normal(first)), Some(fonts_dir)) = (components.next(), &self.fonts_dir)
            && first == "fonts"
        {
            let rest: PathBuf = components.collect();
            let candidate = fonts_dir.join(rest);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let candidate = self.root.join(relative);
        candidate.is_file().then_some(candidate)
    }

    fn body_for(&self, relative: &Path, file: &Path) -> std::io::Result<Vec<u8>> {
        let bytes = std::fs::read(file)?;
        if relative == Path::new("controls.css") && self.fonts_dir.is_some() {
            let text = String::from_utf8_lossy(&bytes);
            return Ok(text
                .replacen(FONT_FACES_PLACEHOLDER, PLAYER_FONT_FACES, 1)
                .into_bytes());
        }
        if relative == Path::new(CONTROLS_PAGE) && self.root.join(PORT_OVERLAYS_JS).is_file() {
            let tags = format!(
                "<link rel=\"stylesheet\" href=\"/{PORT_OVERLAYS_CSS}\"><script src=\"/{PORT_OVERLAYS_JS}\"></script>"
            );
            let mut text = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(index) = text.to_ascii_lowercase().rfind("</body>") {
                text.insert_str(index, &tags);
            } else {
                text.push_str(&tags);
            }
            return Ok(text.into_bytes());
        }
        Ok(bytes)
    }
}

/// A running loopback server. Stops when dropped.
pub struct PlayerUiServer {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    root: PathBuf,
}

impl std::fmt::Debug for PlayerUiServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerUiServer")
            .field("address", &self.address)
            .field("root", &self.root)
            .finish()
    }
}

impl PlayerUiServer {
    /// Starts serving `root` (the `player-ui/` directory). `fonts_dir`, when given, provides
    /// the JetBrains Sans fonts served under `fonts/`.
    pub fn start(root: impl Into<PathBuf>, fonts_dir: Option<PathBuf>) -> Result<Self, PlayerError> {
        let root = root.into();
        if !root.join(CONTROLS_PAGE).is_file() {
            return Err(PlayerError::Server(format!(
                "{} not found in {}",
                CONTROLS_PAGE,
                root.display()
            )));
        }
        let fonts_dir = fonts_dir.filter(|dir| dir.is_dir());
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| PlayerError::Server(format!("bind 127.0.0.1:0 failed: {error}")))?;
        let address = listener
            .local_addr()
            .map_err(|error| PlayerError::Server(error.to_string()))?;
        let stop = Arc::new(AtomicBool::new(false));
        let config = Arc::new(ServerConfig {
            root: root.clone(),
            fonts_dir,
        });
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("nuvio-player-ui-http".into())
            .spawn(move || accept_loop(listener, config, thread_stop))
            .map_err(|error| PlayerError::Server(error.to_string()))?;
        log::info!("player-ui server listening on http://{address}/");
        Ok(Self {
            address,
            stop,
            thread: Some(thread),
            root,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `http://127.0.0.1:<port>/controls.html`.
    pub fn controls_url(&self) -> String {
        format!("http://{}/{}", self.address, CONTROLS_PAGE)
    }

    /// Stops accepting connections and joins the server thread.
    pub fn stop(&mut self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // Unblock accept().
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(250));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Origin (`scheme://host[:port]`) of the overlay page URL, e.g. `http://127.0.0.1:52011`.
/// SEC-11: the WebView2 host accepts messages and navigations only from this origin.
pub fn overlay_origin(controls_url: &str) -> Option<&str> {
    let scheme_end = controls_url.find("://")? + 3;
    let authority_len = controls_url[scheme_end..]
        .find(['/', '?', '#'])
        .unwrap_or(controls_url.len() - scheme_end);
    (authority_len > 0).then(|| &controls_url[..scheme_end + authority_len])
}

/// True when `uri` belongs to `origin` (same scheme, host and port; ASCII case-insensitive).
/// A longer port or host (`:52011` vs `:5201`, `127.0.0.1.evil`) or userinfo never matches.
pub fn is_same_overlay_origin(uri: &str, origin: &str) -> bool {
    if origin.is_empty() || uri.len() < origin.len() || !uri.is_char_boundary(origin.len()) {
        return false;
    }
    let (head, rest) = uri.split_at(origin.len());
    head.eq_ignore_ascii_case(origin) && (rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// True when a WebKit security origin (`WKSecurityOrigin`: scheme, host, and a port that is 0 for
/// the scheme's default) is the controls page's `origin`. SEC-11 / R11-06: the macOS overlay takes
/// script messages only from this origin.
pub fn is_overlay_security_origin(protocol: &str, host: &str, port: i64, origin: &str) -> bool {
    if protocol.is_empty() || host.is_empty() || host.contains(['/', '?', '#', '@']) {
        return false;
    }
    let candidate = if port > 0 {
        format!("{protocol}://{host}:{port}")
    } else {
        format!("{protocol}://{host}")
    };
    candidate.eq_ignore_ascii_case(origin)
}

impl Drop for PlayerUiServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One of the [`MAX_CONNECTIONS`] connection slots, released when the connection ends.
struct ConnectionSlot(Arc<AtomicUsize>);

impl ConnectionSlot {
    fn acquire(active: &Arc<AtomicUsize>) -> Option<Self> {
        // Only the accept thread adds; a slot taken over the limit is given straight back.
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(Arc::clone(active)))
    }
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: TcpListener, config: Arc<ServerConfig>, stop: Arc<AtomicBool>) {
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let deadline = Instant::now() + HEADER_DEADLINE;
        if !stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
            continue;
        }
        // P2PS-03: bounded threads; a connection over the limit is closed right away.
        let Some(slot) = ConnectionSlot::acquire(&active) else {
            log::debug!("player-ui server busy; closing an extra connection");
            continue;
        };
        let config = Arc::clone(&config);
        // If the spawn fails, the closure (and the slot in it) is dropped, freeing the slot.
        let _ = std::thread::Builder::new()
            .name("nuvio-player-ui-conn".into())
            .spawn(move || {
                let _slot = slot;
                if let Err(error) = handle_connection(stream, &config, deadline) {
                    log::debug!("player-ui connection error: {error}");
                }
            });
    }
}

/// Reads from the socket until a fixed deadline, whatever the per-read timeout would allow.
struct DeadlineReader {
    stream: TcpStream,
    deadline: Instant,
}

impl Read for DeadlineReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "request head deadline passed",
            ));
        }
        self.stream.set_read_timeout(Some(remaining.min(IO_TIMEOUT)))?;
        self.stream.read(buf)
    }
}

fn handle_connection(stream: TcpStream, config: &ServerConfig, deadline: Instant) -> std::io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let head = DeadlineReader {
        stream: stream.try_clone()?,
        deadline,
    };
    let mut reader = BufReader::new(head.take(MAX_REQUEST_HEAD as u64));
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    // Drain headers.
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let mut stream = stream;
    let head_only = method == "HEAD";
    if method != "GET" && !head_only {
        return respond(
            &mut stream,
            405,
            "Method Not Allowed",
            "text/plain; charset=utf-8",
            b"",
            head_only,
        );
    }
    let Some(relative) = sanitize_request_path(target) else {
        return respond(
            &mut stream,
            400,
            "Bad Request",
            "text/plain; charset=utf-8",
            b"bad path",
            head_only,
        );
    };
    let Some(file) = config.resolve(&relative) else {
        return respond(
            &mut stream,
            404,
            "Not Found",
            "text/plain; charset=utf-8",
            b"not found",
            head_only,
        );
    };
    match config.body_for(&relative, &file) {
        Ok(body) => {
            let mime = mime_type(&relative.to_string_lossy());
            respond(&mut stream, 200, "OK", mime, &body, head_only)
        }
        Err(_) => respond(
            &mut stream,
            500,
            "Internal Server Error",
            "text/plain; charset=utf-8",
            b"",
            head_only,
        ),
    }
}

fn respond(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()?;
    let _ = stream.shutdown(Shutdown::Write);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_security_origin_matches_only_the_controls_page_origin() {
        let origin = overlay_origin("http://127.0.0.1:52011/controls.html").unwrap();
        assert!(is_overlay_security_origin("http", "127.0.0.1", 52011, origin));
        assert!(is_overlay_security_origin("HTTP", "127.0.0.1", 52011, origin));
        for (protocol, host, port) in [
            ("http", "127.0.0.1", 5201),
            ("http", "127.0.0.1", 520110),
            ("http", "127.0.0.1", 0),
            ("https", "127.0.0.1", 52011),
            ("http", "localhost", 52011),
            ("http", "127.0.0.1.evil.example", 52011),
            ("http", "evil.example@127.0.0.1", 52011),
            ("http", "127.0.0.1:52011/", 0),
            ("file", "", 0),
            ("", "", 0),
        ] {
            assert!(
                !is_overlay_security_origin(protocol, host, port, origin),
                "{protocol}://{host}:{port}"
            );
        }
        // A page on the scheme's default port has no port in its origin.
        let default_port = overlay_origin("https://controls.example/controls.html").unwrap();
        assert!(is_overlay_security_origin(
            "https",
            "controls.example",
            0,
            default_port
        ));
        assert!(!is_overlay_security_origin(
            "https",
            "controls.example",
            8443,
            default_port
        ));
    }

    /// R11-06: the macOS overlay host is only compiled on macOS, so this checks from any OS that
    /// its SEC-11 guards stay wired. Their behaviour was not run on macOS.
    #[test]
    fn macos_overlay_guards_are_wired() {
        let source = include_str!("macos_host.rs");
        for wired in [
            "if !is_overlay_frame(&frame, self.ivars().origin.as_deref()) {",
            "unsafe { frame.isMainFrame() }",
            "crate::player_http::is_overlay_security_origin(",
            "#[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]",
            "if unsafe { action.targetFrame() }.is_none() {",
            "crate::player_http::is_same_overlay_origin(&url.to_string(), origin)",
            "WKNavigationActionPolicy::Cancel",
            "webview.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation_delegate)));",
            "state_for_main.navigation_delegate.set(navigation_delegate, mtm);",
            "unsafe { webview.setNavigationDelegate(None) };",
        ] {
            assert!(source.contains(wired), "missing SEC-11 guard on macOS: {wired}");
        }
    }

    #[test]
    fn overlay_origin_accepts_only_the_controls_page_origin() {
        let url = "http://127.0.0.1:52011/controls.html";
        let origin = overlay_origin(url).unwrap();
        assert_eq!(origin, "http://127.0.0.1:52011");
        assert_eq!(
            overlay_origin("http://127.0.0.1:52011"),
            Some("http://127.0.0.1:52011")
        );
        assert_eq!(overlay_origin("controls.html"), None);
        assert_eq!(overlay_origin("http:///x"), None);

        for same in [
            url,
            "http://127.0.0.1:52011/",
            "http://127.0.0.1:52011",
            "http://127.0.0.1:52011/controls.html?x=1#top",
            "HTTP://127.0.0.1:52011/fonts/a.woff2",
        ] {
            assert!(is_same_overlay_origin(same, origin), "{same}");
        }
        for other in [
            "http://127.0.0.1:5201/controls.html",
            "http://127.0.0.1:520110/controls.html",
            "http://127.0.0.1:52011.evil.example/",
            "http://127.0.0.1:52011@evil.example/",
            "https://127.0.0.1:52011/controls.html",
            "http://localhost:52011/controls.html",
            "http://127.0.0.2:52011/controls.html",
            "https://evil.example/",
            "file:///C:/controls.html",
            "about:blank",
            "",
        ] {
            assert!(!is_same_overlay_origin(other, origin), "{other}");
        }
        assert!(!is_same_overlay_origin(url, ""));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nuvio-rs-http-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn get(address: SocketAddr, target: &str, method: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(stream, "{method} {target} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(response[..split].to_vec()).unwrap();
        (head, response[split + 4..].to_vec())
    }

    #[test]
    fn mime_types_cover_player_ui_assets() {
        assert_eq!(mime_type("controls.html"), "text/html; charset=utf-8");
        assert_eq!(mime_type("controls.CSS"), "text/css; charset=utf-8");
        assert_eq!(mime_type("party.js"), "text/javascript; charset=utf-8");
        assert_eq!(mime_type("fonts/a.ttf"), "font/ttf");
        assert_eq!(mime_type("x.unknown"), "application/octet-stream");
        assert_eq!(mime_type("noext"), "application/octet-stream");
    }

    #[test]
    fn request_paths_are_sanitized() {
        assert_eq!(sanitize_request_path("/"), Some(PathBuf::from("controls.html")));
        assert_eq!(
            sanitize_request_path("/party.js?v=1"),
            Some(PathBuf::from("party.js"))
        );
        assert_eq!(
            sanitize_request_path("/fonts/jetbrains%5Fsans.ttf"),
            Some(PathBuf::from("fonts").join("jetbrains_sans.ttf"))
        );
        assert_eq!(sanitize_request_path("/../secret.txt"), None);
        assert_eq!(sanitize_request_path("/fonts/%2e%2e/x"), None);
        assert_eq!(sanitize_request_path("/C:/Windows/win.ini"), None);
        assert_eq!(sanitize_request_path("/a\\b"), None);
        assert_eq!(sanitize_request_path("/%zz"), None);
    }

    #[test]
    fn serves_files_with_no_store_and_font_faces() {
        let root = temp_dir("root");
        let fonts = temp_dir("fonts");
        std::fs::write(root.join("controls.html"), "<!doctype html><p>hi</p>").unwrap();
        std::fs::write(
            root.join("controls.css"),
            "/* __NUVIO_PLAYER_FONT_FACES__ */\nbody{}",
        )
        .unwrap();
        std::fs::write(fonts.join("jetbrains_sans_regular.ttf"), [0u8, 1, 0, 0]).unwrap();
        let server = PlayerUiServer::start(&root, Some(fonts.clone())).unwrap();
        assert!(server.controls_url().starts_with("http://127.0.0.1:"));
        assert!(server.controls_url().ends_with("/controls.html"));

        let (head, body) = get(server.address(), "/controls.html", "GET");
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains("Content-Type: text/html; charset=utf-8"));
        assert!(head.contains("Cache-Control: no-store"));
        assert_eq!(body, b"<!doctype html><p>hi</p>");

        let (_, css) = get(server.address(), "/controls.css", "GET");
        let css = String::from_utf8(css).unwrap();
        assert!(css.contains("font-family: \"Nuvio JetBrains Sans\""));
        assert!(!css.contains(FONT_FACES_PLACEHOLDER));
        let on_disk = std::fs::read_to_string(root.join("controls.css")).unwrap();
        assert!(
            on_disk.contains(FONT_FACES_PLACEHOLDER),
            "file on disk must stay untouched"
        );

        let (head, body) = get(server.address(), "/fonts/jetbrains_sans_regular.ttf", "GET");
        assert!(head.contains("Content-Type: font/ttf"));
        assert_eq!(body, [0u8, 1, 0, 0]);

        let (head, body) = get(server.address(), "/controls.html", "HEAD");
        assert!(head.contains("Content-Length: 24"));
        assert!(body.is_empty());

        let (head, _) = get(server.address(), "/missing.js", "GET");
        assert!(head.starts_with("HTTP/1.1 404"));
        let (head, _) = get(server.address(), "/../Cargo.toml", "GET");
        assert!(head.starts_with("HTTP/1.1 400"));
        let (head, _) = get(server.address(), "/controls.html", "POST");
        assert!(head.starts_with("HTTP/1.1 405"));

        drop(server);
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(fonts);
    }

    #[test]
    fn start_requires_controls_page() {
        let root = temp_dir("empty");
        assert!(matches!(
            PlayerUiServer::start(&root, None),
            Err(PlayerError::Server(_))
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn serves_port_owned_overlays_without_modifying_mirror() {
        let root = temp_dir("port-overlays");
        let page = b"<!doctype html><html><body><div id=\"root\"></div><script src=\"controls.js\"></script></body></html>";
        std::fs::write(root.join("controls.html"), page).unwrap();
        std::fs::write(root.join("port-overlays.js"), "window.__portOverlay = true;").unwrap();
        std::fs::write(root.join("port-overlays.css"), ".p2p-rebuffer{}").unwrap();
        let server = PlayerUiServer::start(&root, None).unwrap();
        let (_, body) = get(server.address(), "/controls.html", "GET");
        let html = String::from_utf8(body).unwrap();
        assert!(html.contains("<link rel=\"stylesheet\" href=\"/port-overlays.css\"><script src=\"/port-overlays.js\"></script></body>"));
        assert_eq!(
            std::fs::read(root.join("controls.html")).unwrap(),
            page,
            "mirror file on disk must stay untouched"
        );
        let (head, js) = get(server.address(), "/port-overlays.js", "GET");
        assert!(head.contains("text/javascript"));
        assert_eq!(js, b"window.__portOverlay = true;");
        let (head, css) = get(server.address(), "/port-overlays.css", "GET");
        assert!(head.contains("text/css"));
        assert_eq!(css, b".p2p-rebuffer{}");
        drop(server);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn mirrored_player_ui_has_font_placeholder() {
        let player_ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/player-ui");
        let css = std::fs::read_to_string(player_ui.join("controls.css")).unwrap();
        assert!(css.contains(FONT_FACES_PLACEHOLDER));
        assert!(player_ui.join(CONTROLS_PAGE).is_file());
    }
}
