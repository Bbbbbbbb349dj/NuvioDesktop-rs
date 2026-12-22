//! Decoder-facing media gateway. An app-approved provider route and its credentials are private;
//! only the exact binary media response may pass through one short-lived loopback capability.
use super::models::{ServerDownload, ServerPlayMethod, ServerPlaybackSession, is_same_server_origin};
use futures::stream;
use http_body_util::{BodyExt, Empty, StreamBody, combinators::UnsyncBoxBody};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Frame, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{convert::Infallible, io, sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    task::{JoinHandle, JoinSet},
};

pub struct Lease {
    url: String,
    connection_id: String,
    task: JoinHandle<()>,
}
impl Lease {
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }
    pub fn revoke(&self) {
        self.task.abort();
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.task.abort();
    }
}

type Body = UnsyncBoxBody<Bytes, io::Error>;
struct Origin {
    client: reqwest::Client,
    url: reqwest::Url,
    headers: reqwest::header::HeaderMap,
}
pub type CloudAuthorization = Arc<dyn Fn() -> bool + Send + Sync>;

struct CloudFilePolicy {
    target_guard: Arc<nuvio_net::target_guard::LocalTargetGuard>,
    authorize: CloudAuthorization,
    expected_size: Option<u64>,
}

struct CloudIdentity {
    etag: header::HeaderValue,
    length: u64,
}

struct Route {
    cloud: Option<CloudFilePolicy>,
    identity: Option<CloudIdentity>,
    host: String,
    path: String,
    origin: Origin,
}

pub async fn open(base: &str, media: &ServerPlaybackSession) -> io::Result<Lease> {
    if !matches!(
        media.play_method,
        ServerPlayMethod::DirectPlay | ServerPlayMethod::DirectStream
    ) || !is_same_server_origin(base, &media.url)
    {
        return Err(io::Error::other(
            "Only a direct media source on the selected server is supported.",
        ));
    }
    let upstream = reqwest::Url::parse(&media.url).map_err(|_| io::Error::other("Invalid media response"))?;
    if upstream.path().to_ascii_lowercase().ends_with(".m3u8")
        || upstream.path().to_ascii_lowercase().ends_with(".mpd")
    {
        return Err(io::Error::other(
            "Playlist playback is not available for protected media servers.",
        ));
    }
    let headers = server_headers(
        media
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    )?;
    open_route(
        upstream,
        headers,
        media.target.item.connection_id.clone(),
        false,
        None,
    )
    .await
}

/// Downloads reuse the exact same restricted media gateway as playback, but obtain the
/// server provider's original-file endpoint, not a playback or transcoding session.
pub async fn open_original_download(
    base: &str,
    connection_id: String,
    download: &ServerDownload,
) -> io::Result<Lease> {
    if !is_same_server_origin(base, &download.url)
        || !nuvio_core::downloads::is_supported_download_url(&download.url)
    {
        return Err(io::Error::other(
            "The original file is not on the configured server.",
        ));
    }
    let upstream =
        reqwest::Url::parse(&download.url).map_err(|_| io::Error::other("Invalid original file address"))?;
    let headers = server_headers(
        download
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    )?;
    open_route(upstream, headers, connection_id, false, None).await
}

fn server_headers<'a>(
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> io::Result<reqwest::header::HeaderMap> {
    let mut map = reqwest::header::HeaderMap::new();
    for (name, value) in headers {
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "authorization"
                | "x-emby-authorization"
                | "x-emby-token"
                | "x-plex-token"
                | "x-plex-client-identifier"
                | "x-plex-product"
                | "x-plex-version"
                | "x-plex-device"
                | "x-plex-device-name"
        ) {
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| io::Error::other("Invalid media header name"))?;
            let mut value = reqwest::header::HeaderValue::from_str(value)
                .map_err(|_| io::Error::other("Invalid media header value"))?;
            value.set_sensitive(true);
            map.insert(name, value);
        }
    }
    Ok(map)
}

/// Automatically open media only on the exact origin of the installed addon.
/// The same binary-only range relay drops redirects and prohibits decoder playlist hops.
pub async fn open_installed_addon(base: &str, media_url: &str) -> io::Result<Lease> {
    if !is_same_server_origin(base, media_url) {
        return Err(io::Error::other(
            "The media did not use the installed addon's origin.",
        ));
    }
    let upstream = reqwest::Url::parse(media_url).map_err(|_| io::Error::other("Invalid media response"))?;
    if upstream.path().to_ascii_lowercase().ends_with(".m3u8")
        || upstream.path().to_ascii_lowercase().ends_with(".mpd")
    {
        return Err(io::Error::other("Automatic selection does not open playlists."));
    }
    open_route(
        upstream,
        reqwest::header::HeaderMap::new(),
        String::new(),
        true,
        None,
    )
    .await
}

/// Decoder receives only a local capability, never the provider link or service key.
/// Production permits anonymous, public HTTPS media only. Literal 127.0.0.1 and the exact
/// injected port are accepted solely for a synthetic local fixture.
pub async fn open_cloud_file(
    raw: &str,
    fixture_origin: Option<&reqwest::Url>,
    expected_size: Option<u64>,
    authorize: CloudAuthorization,
) -> io::Result<Lease> {
    let bad = || io::Error::other("The cloud source did not provide a supported direct MP4 file.");
    let upstream = reqwest::Url::parse(raw).map_err(|_| bad())?;
    if raw.len() > 8192
        || !upstream.username().is_empty()
        || upstream.password().is_some()
        || upstream.fragment().is_some()
        || upstream.path().to_ascii_lowercase().ends_with(".m3u8")
        || upstream.path().to_ascii_lowercase().ends_with(".mpd")
    {
        return Err(bad());
    }
    let guard = if let Some(fixture) = fixture_origin {
        if fixture.scheme() != "http"
            || fixture.host_str() != Some("127.0.0.1")
            || fixture.port().is_none()
            || upstream.origin() != fixture.origin()
        {
            return Err(bad());
        }
        let localhost = fixture.origin().ascii_serialization();
        nuvio_net::target_guard::LocalTargetGuard::with_source(Arc::new(move || vec![localhost.clone()]))
    } else {
        if upstream.scheme() != "https"
            || upstream.port_or_known_default() != Some(443)
            || !matches!(upstream.host(), Some(url::Host::Domain(host)) if host.contains('.') && !host.ends_with(".local"))
        {
            return Err(bad());
        }
        nuvio_net::target_guard::LocalTargetGuard::new()
    };
    guard.check_url(&upstream).map_err(|_| bad())?;
    if !authorize() {
        return Err(io::Error::other("The cloud profile is no longer authorized."));
    }
    let policy = CloudFilePolicy {
        target_guard: guard,
        authorize,
        expected_size,
    };
    open_route(
        upstream,
        reqwest::header::HeaderMap::new(),
        String::new(),
        true,
        Some(policy),
    )
    .await
}

async fn open_route(
    upstream: reqwest::Url,
    mut headers: reqwest::header::HeaderMap,
    connection_id: String,
    verify_media: bool,
    cloud: Option<CloudFilePolicy>,
) -> io::Result<Lease> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30));
    if let Some(policy) = &cloud {
        builder = builder
            .dns_resolver(policy.target_guard.resolver())
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd();
    }
    let client = builder
        .build()
        .map_err(|_| io::Error::other("Unable to initialize the server media client"))?;
    headers.insert(
        reqwest::header::ACCEPT_ENCODING,
        reqwest::header::HeaderValue::from_static("identity"),
    );
    let identity = if let Some(policy) = &cloud {
        Some(
            tokio::time::timeout(Duration::from_secs(8), probe_cloud(&client, &upstream, &headers))
                .await
                .ok()
                .flatten()
                .filter(|identity| policy.expected_size.is_none_or(|size| size == identity.length))
                .ok_or_else(|| {
                    io::Error::other("The cloud source did not provide stable direct MP4 media.")
                })?,
        )
    } else {
        if verify_media
            && !tokio::time::timeout(
                Duration::from_secs(8),
                has_media_prefix(&client, &upstream, &headers),
            )
            .await
            .unwrap_or(false)
        {
            return Err(io::Error::other(
                "The automatic source did not return supported media.",
            ));
        }
        None
    };
    if cloud.as_ref().is_some_and(|c| !(c.authorize)()) {
        return Err(io::Error::other("The cloud profile is no longer authorized."));
    }
    let socket = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let host = socket.local_addr()?.to_string();
    let path = format!(
        "/media/{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let url = format!("http://{host}{path}");
    let route = Arc::new(Route {
        cloud,
        identity,
        host,
        path,
        origin: Origin {
            client,
            url: upstream,
            headers,
        },
    });
    let task = tokio::spawn(async move {
        let mut clients = JoinSet::new();
        let mut recheck = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                _ = recheck.tick(), if route.cloud.is_some() => {
                    if route.cloud.as_ref().is_some_and(|c| !(c.authorize)()) { break; }
                },
                _=clients.join_next(),if !clients.is_empty()=>{},
                listener=socket.accept()=>{
                    let Ok((socket,address))=listener else{break};
                    if !address.ip().is_loopback() || clients.len()>=4 {continue}
                    let route=route.clone();
                    clients.spawn(async move{
                        let _ = http1::Builder::new().keep_alive(false).max_buf_size(16*1024)
                            .timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(3))
                            .serve_connection(TokioIo::new(socket),service_fn(move|request|{
                                let route=route.clone();
                                async move{Ok::<_,Infallible>(serve(&route,request).await)}
                            })).await;
                    });
                }
            }
        }
        // Dropping JoinSet aborts all admitted connections when the lease ends.
    });
    Ok(Lease {
        url,
        task,
        connection_id,
    })
}

fn empty(status: StatusCode) -> Response<Body> {
    Response::builder()
        .status(status)
        .body(
            Empty::<Bytes>::new()
                .map_err(|never| match never {})
                .boxed_unsync(),
        )
        .expect("static response")
}

fn single_range(header: &hyper::header::HeaderValue) -> Option<(&str, bool)> {
    let value = header.to_str().ok()?;
    if value.len() > 64 {
        return None;
    }
    let (first, last) = value.strip_prefix("bytes=")?.split_once('-')?;
    if (first.is_empty() && last.is_empty())
        || !first.bytes().all(|b| b.is_ascii_digit())
        || !last.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((value, !first.is_empty() && first.parse::<u64>().ok() == Some(0)))
}

fn supported_content(value: &hyper::header::HeaderValue) -> bool {
    let value = value
        .to_str()
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    value.starts_with("video/") || value.starts_with("audio/") || value == "application/octet-stream"
}

fn container_prefix(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x1a\x45\xdf\xa3") // Matroska/WebM (EBML)
        || bytes.get(4..8)==Some(b"ftyp")
        || bytes.get(4..8)==Some(b"moov")
        || bytes.get(4..8)==Some(b"mdat")
        || bytes.starts_with(b"RIFF")
        || bytes.starts_with(b"OggS")
        || bytes.starts_with(b"fLaC")
        || bytes.starts_with(b"ID3")
        || bytes.starts_with(&[0x47])
        || bytes.starts_with(&[0xff,0xfb])
}

const CLOUD_HEADER_LIMIT: usize = 1024 * 1024;

// Native cloud replay accepts ordinary, non-fragmented, fast-start ISO BMFF only. Inspect
// the complete movie metadata before the first media extent. Unknown/truncated structures
// and protection or external-reference indicators are denied, never interpreted as an
// instruction to configure a key, license service or another URL.
fn inspect_cloud_header(bytes: &[u8]) -> Option<bool> {
    let mut offset = 0_usize;
    loop {
        let header = bytes.get(offset..offset + 8)?;
        let size = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        let kind = &header[4..8];
        if size < 8 || size > CLOUD_HEADER_LIMIT.saturating_sub(offset) {
            return Some(false);
        }
        let end = offset + size;
        if offset == 0 && kind != b"ftyp" {
            return Some(false);
        }
        if !matches!(kind, b"ftyp" | b"moov" | b"free" | b"skip" | b"wide") {
            return Some(false);
        }
        let atom = bytes.get(offset + 8..end)?;
        if kind == b"ftyp"
            && atom
                .windows(4)
                .any(|tag| matches!(tag, b"piff" | b"drmi" | b"drms"))
        {
            return Some(false);
        }
        if kind == b"moov" {
            let prohibited = atom.windows(4).any(|tag| {
                matches!(
                    tag,
                    b"pssh"
                        | b"sinf"
                        | b"schm"
                        | b"schi"
                        | b"tenc"
                        | b"enca"
                        | b"encv"
                        | b"drmi"
                        | b"drms"
                        | b"mvex"
                        | b"styp"
                        | b"urn "
                )
            });
            let has_video = atom
                .windows(16)
                .any(|record| &record[..4] == b"hdlr" && &record[12..] == b"vide");
            return Some(!prohibited && has_video);
        }
        offset = end;
    }
}

async fn has_media_prefix(
    client: &reqwest::Client,
    url: &reqwest::Url,
    headers: &reqwest::header::HeaderMap,
) -> bool {
    let range = "bytes=0-31";
    let Ok(mut response) = client
        .get(url.clone())
        .headers(headers.clone())
        .header(reqwest::header::RANGE, range)
        .send()
        .await
    else {
        return false;
    };
    if !matches!(response.status(), StatusCode::OK | StatusCode::PARTIAL_CONTENT)
        || response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_none_or(|value| !supported_content(value))
    {
        return false;
    }
    let mut prefix = Vec::with_capacity(12);
    while prefix.len() < 12 {
        let Ok(Some(chunk)) = response.chunk().await else {
            return false;
        };
        prefix.extend_from_slice(&chunk[..chunk.len().min(12 - prefix.len())]);
    }
    container_prefix(&prefix)
}

const CLOUD_PROBE_RANGE: &str = "bytes=0-1048575";

async fn probe_cloud(
    client: &reqwest::Client,
    url: &reqwest::Url,
    headers: &reqwest::header::HeaderMap,
) -> Option<CloudIdentity> {
    let mut response = client
        .get(url.clone())
        .headers(headers.clone())
        .header(header::RANGE, CLOUD_PROBE_RANGE)
        .send()
        .await
        .ok()?;
    if response.status() != StatusCode::PARTIAL_CONTENT || !cloud_content_headers(response.headers()) {
        return None;
    }
    let identity = CloudIdentity {
        etag: strong_etag(response.headers())?.clone(),
        length: matching_cloud_range(CLOUD_PROBE_RANGE, response.headers())?,
    };
    let mut prefix = Vec::new();
    while prefix.len() < CLOUD_HEADER_LIMIT {
        let chunk = response.chunk().await.ok()??;
        prefix.extend_from_slice(&chunk[..chunk.len().min(CLOUD_HEADER_LIMIT - prefix.len())]);
        if let Some(admitted) = inspect_cloud_header(&prefix) {
            return admitted.then_some(identity);
        }
    }
    None
}

fn one_header(
    headers: &reqwest::header::HeaderMap,
    name: header::HeaderName,
) -> Option<&header::HeaderValue> {
    let values = headers.get_all(name);
    let mut entries = values.iter();
    let value = entries.next()?;
    entries.next().is_none().then_some(value)
}

fn strong_etag(headers: &reqwest::header::HeaderMap) -> Option<&header::HeaderValue> {
    let tag = one_header(headers, header::ETAG)?;
    let bytes = tag.as_bytes();
    (bytes.len() >= 2
        && bytes.len() <= 256
        && bytes[0] == b'"'
        && bytes[bytes.len() - 1] == b'"'
        && bytes[1..bytes.len() - 1]
            .iter()
            .all(|b| *b == 0x21 || (0x23..=0x7e).contains(b) || *b >= 0x80))
    .then_some(tag)
}

fn content_length(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    one_header(headers, header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

fn cloud_content_headers(headers: &reqwest::header::HeaderMap) -> bool {
    one_header(headers, header::CONTENT_TYPE).is_some_and(|v| allows_content(v, true))
        && (!headers.contains_key(header::CONTENT_ENCODING)
            || one_header(headers, header::CONTENT_ENCODING)
                .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"identity")))
}

fn cloud_representation_matches(
    identity: &CloudIdentity,
    request: Option<(&str, bool)>,
    status: StatusCode,
    headers: &reqwest::header::HeaderMap,
) -> bool {
    if !cloud_content_headers(headers) || strong_etag(headers) != Some(&identity.etag) {
        return false;
    }
    match (request, status) {
        (Some((range, _)), StatusCode::PARTIAL_CONTENT) => {
            matching_cloud_range(range, headers) == Some(identity.length)
        }
        (None, StatusCode::OK) => {
            !headers.contains_key(header::CONTENT_RANGE) && content_length(headers) == Some(identity.length)
        }
        _ => false,
    }
}

fn matching_cloud_range(request: &str, headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let (first, last) = request.strip_prefix("bytes=")?.split_once('-')?;
    let (actual, total) = one_header(headers, header::CONTENT_RANGE)?
        .to_str()
        .ok()?
        .strip_prefix("bytes ")?
        .split_once('/')?;
    let (start, end) = actual.split_once('-')?;
    let (start, end, total) = (
        start.parse::<u64>().ok()?,
        end.parse::<u64>().ok()?,
        total.parse::<u64>().ok()?,
    );
    if end < start || end >= total || content_length(headers) != Some(end - start + 1) {
        return None;
    }
    let exact = match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(a), Ok(b)) => start == a && end == b.min(total - 1),
        (Ok(a), Err(_)) if last.is_empty() => start == a && end == total - 1,
        (Err(_), Ok(suffix)) if first.is_empty() && suffix > 0 => {
            start == total.saturating_sub(suffix) && end == total - 1
        }
        _ => false,
    };
    exact.then_some(total)
}

fn allows_content(value: &hyper::header::HeaderValue, cloud: bool) -> bool {
    if !cloud {
        return supported_content(value);
    }
    value
        .to_str()
        .ok()
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| {
            ["video/mp4", "video/quicktime", "application/octet-stream"]
                .iter()
                .any(|allowed| v.trim().eq_ignore_ascii_case(allowed))
        })
}

fn valid_prefix(bytes: &[u8], cloud: bool) -> bool {
    if !cloud {
        return container_prefix(bytes);
    }
    // Restrict this untrusted provider route to standalone MP4/QuickTime; no
    // manifests, transport streams, linked MKV chapters, or audio-only routes.
    bytes.get(4..8) == Some(b"ftyp")
}

async fn serve(route: &Route, request: Request<Incoming>) -> Response<Body> {
    let head = request.method() == Method::HEAD;
    let cloud = route.cloud.is_some();
    if route.cloud.as_ref().is_some_and(|c| !(c.authorize)()) {
        return empty(StatusCode::NOT_FOUND);
    }
    if request.uri().path() != route.path
        || request.uri().query().is_some()
        || request.uri().authority().is_some()
        || request.headers().contains_key(header::ORIGIN)
        || !request
            .headers()
            .get(header::HOST)
            .is_some_and(|value| value.as_bytes() == route.host.as_bytes())
        || !(head || request.method() == Method::GET)
    {
        return empty(StatusCode::NOT_FOUND);
    }
    let range = match request.headers().get(header::RANGE) {
        Some(value) => match single_range(value) {
            Some(range) => Some(range),
            None => return empty(StatusCode::RANGE_NOT_SATISFIABLE),
        },
        None => None,
    };
    let mut request = route
        .origin
        .client
        .request(
            if head {
                reqwest::Method::HEAD
            } else {
                reqwest::Method::GET
            },
            route.origin.url.clone(),
        )
        .headers(route.origin.headers.clone());
    if let Some((value, _)) = range {
        request = request.header(reqwest::header::RANGE, value);
    }
    if let Some(identity) = &route.identity {
        request = request.header(header::IF_MATCH, &identity.etag);
    }
    let Ok(mut response) = request.send().await else {
        return empty(StatusCode::BAD_GATEWAY);
    };
    let status = response.status();
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        return empty(status);
    }
    if !matches!(status, StatusCode::OK | StatusCode::PARTIAL_CONTENT)
        || route.identity.as_ref().is_some_and(|identity| {
            !cloud_representation_matches(identity, range, status, response.headers())
        })
        || response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_none_or(|value| !allows_content(value, cloud))
    {
        return empty(StatusCode::BAD_GATEWAY);
    }
    if route.cloud.as_ref().is_some_and(|c| !(c.authorize)()) {
        return empty(StatusCode::NOT_FOUND);
    }
    let mut out = Response::builder().status(status);
    for name in [
        header::CONTENT_TYPE,
        header::CONTENT_RANGE,
        header::CONTENT_LENGTH,
        header::ACCEPT_RANGES,
    ] {
        if let Some(value) = response.headers().get(&name) {
            out = out.header(name, value.clone());
        }
    }
    if head {
        return out
            .body(
                Empty::<Bytes>::new()
                    .map_err(|never| match never {})
                    .boxed_unsync(),
            )
            .unwrap_or_else(|_| empty(StatusCode::BAD_GATEWAY));
    }
    let mut prefix = Vec::new();
    while prefix.len() < 12 {
        match response.chunk().await {
            Ok(Some(chunk)) => prefix.extend_from_slice(&chunk),
            _ => return empty(StatusCode::BAD_GATEWAY),
        }
    }
    if (status == StatusCode::OK || range.is_none_or(|(_, starts_at_zero)| starts_at_zero))
        && !valid_prefix(&prefix, cloud)
    {
        return empty(StatusCode::BAD_GATEWAY);
    }
    let first = stream::once(async move { Ok::<_, io::Error>(Frame::data(Bytes::from(prefix))) });
    let rest = stream::unfold(Some(response), |response| async move {
        let mut response = response?;
        match response.chunk().await {
            Ok(Some(chunk)) => Some((Ok(Frame::data(chunk)), Some(response))),
            Ok(None) => None,
            Err(_) => Some((Err(io::Error::other("Media response ended unexpectedly")), None)),
        }
    });
    out.body(StreamBody::new(futures::StreamExt::chain(first, rest)).boxed_unsync())
        .unwrap_or_else(|_| empty(StatusCode::BAD_GATEWAY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servers::models::{ServerItemRef, ServerPlaybackTarget};

    #[test]
    fn cloud_representation_binds_exact_byte_ranges_to_admitted_version() {
        let tag = header::HeaderValue::from_static(r#""approved-v1""#);
        let identity = CloudIdentity {
            etag: tag.clone(),
            length: 1_000,
        };
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(header::ETAG, tag);
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("video/mp4"),
        );
        headers.insert(header::CONTENT_LENGTH, header::HeaderValue::from_static("600"));
        headers.insert(
            header::CONTENT_RANGE,
            header::HeaderValue::from_static("bytes 400-999/1000"),
        );
        let range = Some(("bytes=400-", false));
        assert!(cloud_representation_matches(
            &identity,
            range,
            StatusCode::PARTIAL_CONTENT,
            &headers
        ));
        assert!(!cloud_representation_matches(
            &identity,
            range,
            StatusCode::OK,
            &headers
        ));
        headers.insert(header::CONTENT_LENGTH, header::HeaderValue::from_static("599"));
        assert!(!cloud_representation_matches(
            &identity,
            range,
            StatusCode::PARTIAL_CONTENT,
            &headers
        ));
        headers.insert(header::CONTENT_LENGTH, header::HeaderValue::from_static("600"));
        headers.insert(header::ETAG, header::HeaderValue::from_static(r#""approved-v2""#));
        assert!(!cloud_representation_matches(
            &identity,
            range,
            StatusCode::PARTIAL_CONTENT,
            &headers
        ));
        headers.insert(
            header::ETAG,
            header::HeaderValue::from_static(r#"W/"approved-v1""#),
        );
        assert!(strong_etag(&headers).is_none());
    }

    #[test]
    fn cloud_video_header_requires_plain_fast_start_video_metadata() {
        fn atom(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
            [&((8 + bytes.len()) as u32).to_be_bytes()[..], tag, bytes].concat()
        }
        let head = atom(b"ftyp", b"isom\0\0\0\0");
        let vide = atom(b"hdlr", b"\0\0\0\0\0\0\0\0vide");
        let good = [&head[..], &atom(b"moov", &vide)].concat();
        assert_eq!(inspect_cloud_header(&good), Some(true));
        for tag in [b"pssh", b"sinf", b"encv", b"mvex"] {
            let protected = [&vide[..], &atom(tag, b"")].concat();
            assert_eq!(
                inspect_cloud_header(&[&head[..], &atom(b"moov", &protected)].concat()),
                Some(false)
            );
        }
        assert_eq!(
            inspect_cloud_header(&[&head[..], &atom(b"mdat", b"")].concat()),
            Some(false)
        );
        assert_eq!(inspect_cloud_header(&good[..good.len() - 1]), None);
        assert_eq!(
            inspect_cloud_header(&[&head[..], &atom(b"moov", b"soun")].concat()),
            Some(false)
        );
    }

    #[tokio::test]
    async fn only_direct_media_at_the_exact_configured_origin_can_open_a_relay() {
        let base = "https://server.invalid:8920/base";
        assert!(is_same_server_origin(
            base,
            "https://server.invalid:8920/base/film.mkv?api_key=synthetic"
        ));
        for invalid in [
            "https://server.invalid:8096/base/film.mkv",
            "http://server.invalid:8920/base/film.mkv",
            "https://foreign.invalid:8920/base/film.mkv",
            "https://user:password@server.invalid:8920/base/film.mkv",
            "file:///local/film.mkv",
        ] {
            assert!(!is_same_server_origin(base, invalid));
        }
        let mut media = ServerPlaybackSession {
            target: ServerPlaybackTarget {
                item: ServerItemRef {
                    connection_id: "fixture".into(),
                    item_id: "video".into(),
                },
                media_source_id: None,
            },
            media_source_id: "media".into(),
            url: "https://server.invalid:8920/base/playlist.m3u8".into(),
            headers: Default::default(),
            subtitles: vec![],
            play_session_id: None,
            play_method: ServerPlayMethod::DirectPlay,
            audio_tracks: vec![],
            burn_in_subtitles: vec![],
            transcode_reasons: vec![],
        };
        assert!(open(base, &media).await.is_err());
        media.url = "https://foreign.invalid:8920/film.mkv".into();
        assert!(open(base, &media).await.is_err());
    }

    #[tokio::test]
    async fn original_download_rejects_other_origins_credentials_and_playlists() {
        let base = "http://127.0.0.1:8438";
        for url in [
            "http://127.0.0.1:8439/Items/source/Download",
            "http://user:password@127.0.0.1:8438/Items/source/Download",
            "http://127.0.0.1:8438/playlist.m3u8?temporary=1",
            "http://127.0.0.1:8438/manifest.mpd",
        ] {
            let item = ServerDownload {
                url: url.into(),
                headers: [("Authorization".into(), "fixture-header".into())].into(),
                subtitles: vec![],
            };
            assert!(
                open_original_download(base, "private-fixture".into(), &item)
                    .await
                    .is_err()
            );
        }
    }
}
