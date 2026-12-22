//! Read-only GPUI update discovery. Keep the executable out of the installation trust chain.
use super::*;

const BUILT_RELEASE_PAGE: Option<&str> = option_env!("NUVIO_GPUI_RELEASE_PAGE");

fn release_page(config: Option<&str>) -> Option<&str> {
    let source = config?.strip_prefix("https://github.com/")?;
    let (owner, rest) = source.split_once('/')?;
    if owner.len() > 39
        || owner.is_empty()
        || owner.starts_with('-')
        || owner.ends_with('-')
        || !owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || rest != "nuvio-gpui-releases/releases"
    {
        return None;
    }
    config
}

const MAX_RESPONSE: usize = 512 * 1024;
const REQUEST_TIME: std::time::Duration = std::time::Duration::from_secs(8);
const REQUEST_FAILED: &str = "Could not read the dedicated GPUI release channel.";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct StableVersion(u32, u32, u32);
impl StableVersion {
    fn parse(value: &str) -> Option<Self> {
        let stable = value.strip_prefix('v').unwrap_or(value);
        let mut parts = stable.split('.');
        let mut number = || {
            let part = parts.next()?;
            if part.is_empty()
                || part.len() > 10
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|c| c.is_ascii_digit())
            {
                return None;
            }
            part.parse::<u32>().ok()
        };
        let version = Self(number()?, number()?, number()?);
        parts.next().is_none().then_some(version)
    }
}
impl std::fmt::Display for StableVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

fn api_endpoint(page: &str) -> Option<String> {
    let verified = release_page(Some(page))?;
    let owner = verified.strip_prefix("https://github.com/")?.split('/').next()?;
    Some(format!(
        "https://api.github.com/repos/{owner}/nuvio-gpui-releases/releases?per_page=10"
    ))
}

fn platform_installers(os: &str, arch: &str, version: StableVersion) -> Vec<String> {
    match (os, arch) {
        ("linux", "x86_64") => vec![format!("nuvio-gpui_{version}_amd64.deb")],
        ("linux", "aarch64") => vec![format!("nuvio-gpui_{version}_arm64.deb")],
        ("windows", "x86_64") => vec![format!("NuvioGPUI-{version}-x64-Setup.exe")],
        ("windows", "aarch64") => vec![format!("NuvioGPUI-{version}-arm64-Setup.exe")],
        ("macos", "x86_64" | "aarch64") => {
            let arch = if arch == "aarch64" { "arm64" } else { arch };
            vec![
                format!("NuvioGPUI-{version}-{arch}.dmg"),
                format!("NuvioGPUI-{version}-universal.dmg"),
            ]
        }
        _ => Vec::new(),
    }
}

#[derive(serde::Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}
#[derive(serde::Deserialize)]
struct GitHubAsset {
    name: String,
    state: String,
    size: u64,
}
impl GitHubAsset {
    fn uploaded(&self) -> bool {
        self.state == "uploaded" && self.size > 0
    }
}

#[derive(Debug, Eq, PartialEq)]
enum Status {
    Available(StableVersion),
    Current(StableVersion),
    NoCandidate,
}

fn compare_releases(raw: &str, current: StableVersion, os: &str, arch: &str) -> Result<Status> {
    let rows: Vec<GitHubRelease> = serde_json::from_str(raw).map_err(|_| REQUEST_FAILED.to_owned())?;
    let found = rows
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|row| {
            let version = StableVersion::parse(&row.tag_name)?;
            let names = platform_installers(os, arch, version);
            let ready = row.assets.iter().filter(|a| a.uploaded());
            // Require the dedicated stage's inventory marker and exact platform-specific GPUI
            // filename. Do not fetch the inventory or assets, trust their contents, or expose URLs.
            (ready.clone().any(|a| a.name == "gpui-release.json")
                && ready.clone().any(|a| names.contains(&a.name)))
            .then_some(version)
        })
        .max();
    Ok(match found {
        Some(found) if found > current => Status::Available(found),
        Some(found) => Status::Current(found),
        None => Status::NoCandidate,
    })
}

async fn read_release_status(
    http: &nuvio_net::HttpClient,
    endpoint: &str,
    current: StableVersion,
    os: &str,
    arch: &str,
) -> Result<Status> {
    let resp = http
        .request_limited(
            "GET",
            endpoint,
            &[
                ("Accept".into(), "application/vnd.github+json".into()),
                (
                    "User-Agent".into(),
                    concat!("Nuvio-GPUI/", env!("CARGO_PKG_VERSION")).into(),
                ),
                ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
            ],
            None,
            REQUEST_TIME,
            MAX_RESPONSE,
        )
        .await
        .map_err(|_| REQUEST_FAILED.to_owned())?;
    if resp.status != 200 || resp.url != endpoint || resp.location.is_some() {
        return Err(REQUEST_FAILED.into());
    }
    compare_releases(&resp.body, current, os, arch)
}

async fn check(page: &str) -> Result<Status> {
    let endpoint = api_endpoint(page).ok_or(REQUEST_FAILED)?;
    let guard = nuvio_net::target_guard::LocalTargetGuard::new();
    let url = url::Url::parse(&endpoint).map_err(|_| REQUEST_FAILED)?;
    guard.check_url(&url).map_err(|_| REQUEST_FAILED)?;
    let current = StableVersion::parse(env!("CARGO_PKG_VERSION"))
        .ok_or("This build does not use a stable GPUI version number.")?;
    let http = nuvio_net::HttpClient::guarded_no_redirect(
        nuvio_net::NetConfig {
            timeout: REQUEST_TIME,
            ..Default::default()
        },
        &guard,
    )
    .map_err(|_| REQUEST_FAILED)?;
    read_release_status(
        &http,
        &endpoint,
        current,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
    .await
}

pub(super) fn about(p: Div, cx: &Context<Player>) -> Div {
    let p = p.child(muted(format!(
        "Nuvio GPUI • {} • {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    )));
    if let Some(page) = release_page(BUILT_RELEASE_PAGE) {
        p.child(button("gpui-release-check","Check for updates",cx,move|v,cx| {
            if v.app().loading {return}
            v.job(check(page),cx,|v,status,_|{
                let notice=match status {
                    Status::Available(version)=>format!("GPUI {version} is listed for this platform. Check the publisher and platform signature before installing."),
                    Status::Current(version)=>format!("No newer stable GPUI version was found. Latest listed for this platform: {version}."),
                    Status::NoCandidate=>"No stable GPUI package for this platform was found among the recent releases.".into(),
                };
                v.app().notice=Some(notice);
            });
        }))
        .child(button("gpui-release-notes","Open GPUI releases",cx,move|_,cx|cx.open_url(page)))
        .child(muted("Checks the dedicated GPUI releases channel. This app does not download, verify or install packages."))
    } else {
        p.child(muted("This build has no GPUI release channel configured."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_dedicated_compile_time_release_page_can_be_opened() {
        let good = "https://github.com/native-distributor/nuvio-gpui-releases/releases";
        assert_eq!(release_page(Some(good)), Some(good));
        for wrong in [
            "https://github.com/NuvioMedia/NuvioDesktop/releases",
            "https://github.com/kernexshadow/NuvioDesktop-rs/releases",
            "https://github.com/owner/nuvio-gpui-releases/releases/download/file.exe",
            "https://github.com/owner/nuvio-gpui-releases/releases?private-token=x",
            "https://github.com@wrong/owner/nuvio-gpui-releases/releases",
            "https://github.com/owner/%6euvio-gpui-releases/releases",
            "http://github.com/owner/nuvio-gpui-releases/releases",
            "file:///tmp/nuvio-gpui-releases/releases",
            "https://github.com/../nuvio-gpui-releases/releases",
        ] {
            assert_eq!(release_page(Some(wrong)), None, "{wrong}");
        }
        assert_eq!(release_page(None), None);
    }
    #[test]
    fn native_update_only_reports_stable_staged_gpui_packages_for_this_platform() {
        let version = StableVersion(2, 0, 1);
        let fixture = serde_json::json!([
            {"tag_name":"v9.0.0", "draft":false,"prerelease":false,
             "assets":[{"name":"NuvioDesktop-rs_9.0.0_amd64.deb","size":5,"state":"uploaded"},
                       {"name":"gpui-release.json","size":5,"state":"uploaded"}]},
            {"tag_name":"v8.0.0", "draft":false,"prerelease":false,
             "assets":[{"name":"nuvio-gpui_8.0.0_arm64.deb","size":5,"state":"uploaded"},
                       {"name":"gpui-release.json","size":5,"state":"uploaded"}]},
            {"tag_name":"v7.0.0", "draft":false,"prerelease":true,
             "assets":[{"name":"nuvio-gpui_7.0.0_amd64.deb","size":5,"state":"uploaded"},
                       {"name":"gpui-release.json","size":5,"state":"uploaded"}]},
            {"tag_name":"v6.0.0", "draft":true,"prerelease":false,
             "assets":[{"name":"nuvio-gpui_6.0.0_amd64.deb","size":5,"state":"uploaded"},
                       {"name":"gpui-release.json","size":5,"state":"uploaded"}]},
            {"tag_name":"v5.0.0", "draft":false,"prerelease":false,
             "assets":[{"name":"nuvio-gpui_5.0.0_amd64.deb","size":5,"state":"uploaded"}]},
            {"tag_name":"v2.1.0", "draft":false,"prerelease":false,
             "assets":[{"name":"nuvio-gpui_2.1.0_amd64.deb","size":5,"state":"uploaded",
                       "browser_download_url":"http://127.0.0.1:1/must-not-request"},
                       {"name":"gpui-release.json","size":5,"state":"uploaded"}]}
        ]);
        assert_eq!(
            compare_releases(&fixture.to_string(), version, "linux", "x86_64").unwrap(),
            Status::Available(StableVersion(2, 1, 0))
        );
        assert_eq!(
            compare_releases(&fixture.to_string(), StableVersion(2, 1, 0), "linux", "x86_64").unwrap(),
            Status::Current(StableVersion(2, 1, 0))
        );
        assert_eq!(
            compare_releases(&fixture.to_string(), version, "macos", "aarch64").unwrap(),
            Status::NoCandidate
        );
        for invalid in ["", "01.0.0", "1.0.0-beta", "1.0.0.0", " 1.0.0", "1.0.+0"] {
            assert!(StableVersion::parse(invalid).is_none());
        }
        assert_eq!(
            api_endpoint("https://github.com/native-distributor/nuvio-gpui-releases/releases").as_deref(),
            Some("https://api.github.com/repos/native-distributor/nuvio-gpui-releases/releases?per_page=10")
        );
    }

    #[test]
    fn native_update_loopback_uses_read_only_bounded_http_and_never_redirects() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            time::{Duration, Instant},
        };
        let backend = TcpListener::bind("127.0.0.1:0").unwrap();
        backend.set_nonblocking(true).unwrap();
        let base = format!("http://{}", backend.local_addr().unwrap());
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        target.set_nonblocking(true).unwrap();
        let trap_origin = format!("http://{}", target.local_addr().unwrap());
        let trap = format!("{trap_origin}/not-an-approved-repository");
        let worker = std::thread::spawn(move || {
            for i in 0..3 {
                let started = Instant::now();
                let mut socket = loop {
                    match backend.accept() {
                        Ok((socket, _)) => break socket,
                        Err(err)
                            if err.kind() == std::io::ErrorKind::WouldBlock
                                && started.elapsed() < Duration::from_secs(8) =>
                        {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(err) => panic!("missing fixture release request: {err}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&socket);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with("GET /repos/test/nuvio-gpui-releases/releases?per_page=10 "));
                let mut intended = false;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    assert!(!lower.starts_with("authorization:") && !lower.starts_with("cookie:"));
                    intended |= lower.starts_with("user-agent: nuvio-gpui/");
                }
                assert!(intended);
                match i {
                    0 => {
                        let body = r#"[{"tag_name":"v1.4.0","draft":false,"prerelease":false,"assets":[{"name":"NuvioGPUI-1.4.0-universal.dmg","size":10,"state":"uploaded"},{"name":"gpui-release.json","size":20,"state":"uploaded"}]}]"#;
                        write!(
                            socket,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .unwrap();
                    }
                    1 => write!(
                        socket,
                        "HTTP/1.1 302 Found\r\nLocation: {trap}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap(),
                    2 => {
                        let body = vec![b' '; MAX_RESPONSE + 1];
                        write!(
                            socket,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .unwrap();
                        let _ = socket.write_all(&body);
                    }
                    _ => unreachable!(),
                }
            }
        });
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let origins = vec![base.clone(), trap_origin];
                let guard =
                    nuvio_net::target_guard::LocalTargetGuard::with_source(std::sync::Arc::new(move || {
                        origins.clone()
                    }));
                let http = nuvio_net::HttpClient::guarded_no_redirect(Default::default(), &guard).unwrap();
                let endpoint = format!("{base}/repos/test/nuvio-gpui-releases/releases?per_page=10");
                let current = StableVersion(1, 0, 0);
                assert_eq!(
                    read_release_status(&http, &endpoint, current, "macos", "aarch64")
                        .await
                        .unwrap(),
                    Status::Available(StableVersion(1, 4, 0))
                );
                assert!(
                    read_release_status(&http, &endpoint, current, "macos", "aarch64")
                        .await
                        .is_err()
                );
                assert!(
                    read_release_status(&http, &endpoint, current, "macos", "aarch64")
                        .await
                        .is_err()
                );
            });
        worker.join().unwrap();
        assert_eq!(
            target.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
