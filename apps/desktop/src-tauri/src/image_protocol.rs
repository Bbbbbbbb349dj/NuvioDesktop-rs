//! `nuvio-img://` custom protocol: the UI asks for an image URL and gets bytes from the disk cache
//! (or the network, once).
//!
//! On Windows and Android Tauri reaches custom protocols through `<scheme>.localhost`, which
//! [`decode_image_url`] also accepts.

use tauri::Manager;

use nuvio_net::image_cache::{decode_image_request, guess_content_type};

use crate::auth::Shell;

/// Serves one `nuvio-img://local/<percent-encoded http(s) URL>` request asynchronously.
pub fn handle(
    context: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let raw = request.uri().to_string();
    let allow_origin = request
        .headers()
        .get("Origin")
        .and_then(|value| value.to_str().ok())
        .and_then(allowed_origin)
        .unwrap_or(DEFAULT_APP_ORIGIN)
        .to_string();
    tauri::async_runtime::spawn(async move {
        let Some(request) = decode_image_request(&raw) else {
            log::debug!("nuvio-img: rejected malformed image request");
            responder.respond(empty(400));
            return;
        };
        let url = request.url;
        let Some(api) = app.state::<Shell>().active() else {
            responder.respond(empty(403));
            return;
        };
        let images = api.images();
        match images.get_sized(&url, request.max_long_edge).await {
            Ok(image) if image.bytes.is_empty() => {
                log::debug!(
                    "nuvio-img: {} returned an empty body",
                    nuvio_net::redact_url(&url)
                );
                responder.respond(empty(404));
            }
            Ok(image) => {
                let content_type = image
                    .content_type
                    .filter(|value| value.to_ascii_lowercase().starts_with("image/"))
                    .unwrap_or_else(|| guess_content_type(&url).to_string());
                let response = tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", content_type)
                    .header("Cache-Control", "no-store")
                    .header("Vary", "Origin")
                    // Lets the app's own page read the pixels on a canvas (the poster
                    // disintegration and the backdrop sample them); any other origin gets an
                    // opaque image (SEC-04, was `*`).
                    .header("Access-Control-Allow-Origin", allow_origin.as_str());
                let response = response.body(image.bytes).expect("valid image response");
                responder.respond(response);
            }
            Err(error) => {
                log::debug!(
                    "nuvio-img: {} failed: {}",
                    nuvio_net::redact_url(&url),
                    nuvio_net::redact_text(&error.to_string())
                );
                responder.respond(empty(404));
            }
        }
    });
}

/// The origins the main window is served from: `http(s)://tauri.localhost` on Windows,
/// `tauri://localhost` on macOS and Linux, and the Vite dev server (`devUrl`) in debug builds.
const APP_ORIGINS: &[&str] = &[
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
];
const DEV_ORIGIN: &str = "http://localhost:1420";
/// Sent when the request carries no `Origin` (or another one): it still names only the app page.
const DEFAULT_APP_ORIGIN: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};

/// The request's `Origin` when it is the app's own page, `None` otherwise.
fn allowed_origin(origin: &str) -> Option<&str> {
    let origin = origin.trim();
    let allowed = APP_ORIGINS.contains(&origin) || (cfg!(debug_assertions) && origin == DEV_ORIGIN);
    allowed.then_some(origin)
}

fn empty(status: u16) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "text/plain")
        .body(Vec::new())
        .expect("valid empty response")
}

#[cfg(test)]
mod tests {
    use super::allowed_origin;

    #[test]
    fn only_the_app_origins_may_read_image_pixels() {
        for origin in [
            "http://tauri.localhost",
            "https://tauri.localhost",
            "tauri://localhost",
        ] {
            assert_eq!(allowed_origin(origin), Some(origin));
        }
        for origin in [
            "null",
            "*",
            "http://127.0.0.1:11470",
            "https://example.org",
            "http://tauri.localhost.example.org",
            "http://evil.tauri.localhost",
        ] {
            assert_eq!(allowed_origin(origin), None, "{origin}");
        }
        assert_eq!(
            allowed_origin("http://localhost:1420").is_some(),
            cfg!(debug_assertions)
        );
    }

    #[test]
    fn the_origins_agree_with_the_config() {
        let config = include_str!("../tauri.conf.json");
        assert!(config.contains(&format!("\"devUrl\": \"{}\"", super::DEV_ORIGIN)));
        assert!(super::APP_ORIGINS.contains(&super::DEFAULT_APP_ORIGIN));
    }
}
