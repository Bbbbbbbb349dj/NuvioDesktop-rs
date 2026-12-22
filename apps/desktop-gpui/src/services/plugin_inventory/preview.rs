//! Metadata-only repository review. Never resolve a scraper filename or remote asset.
use super::{Data, RepositoryKey, Result, display_kind, err, version, visible_title};
use nuvio_net::{HttpClient, NetConfig, target_guard::LocalTargetGuard};
use std::{
    sync::{Arc, Weak},
    time::Duration,
};

const MAX_MANIFEST: usize = 256 * 1024;
const MAX_SHOWN: usize = 48;
const DEADLINE: Duration = Duration::from_secs(8);

#[derive(Clone, Default)]
pub(crate) struct Policy {
    #[cfg(test)]
    pub(crate) literal_fixture_port: Option<u16>,
}

#[derive(Clone)]
pub(crate) struct Prepared {
    url: url::Url,
    policy: Policy,
    owner: i32,
    account: Weak<nuvio_storage::Database>,
}

impl Prepared {
    pub(crate) fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }
    fn check(&self, data: &Data) -> Result<()> {
        if self.owner != data.profile || !self.account.ptr_eq(&Arc::downgrade(&data.db)) {
            return Err("The repository preview belongs to another profile.".into());
        }
        check_owner(data)
    }
}

pub(crate) struct Provider {
    pub(crate) title: String,
    pub(crate) version: Option<String>,
    pub(crate) media: Vec<&'static str>,
}

pub(crate) struct Preview {
    pub(crate) host: String,
    pub(crate) title: String,
    pub(crate) version: Option<String>,
    pub(crate) providers: Vec<Provider>,
    pub(crate) total: usize,
}

fn check_owner(data: &Data) -> Result<()> {
    if data.plugin_profile != data.profile {
        return Err("Use the profile that owns the plugin inventory.".into());
    }
    data.db.library_sync_state(data.profile).map_err(err)?;
    Ok(())
}

fn guard(policy: &Policy, candidate: &url::Url) -> Arc<LocalTargetGuard> {
    #[cfg(test)]
    if literal_fixture(policy, candidate) {
        let origin = candidate.origin().ascii_serialization();
        return LocalTargetGuard::with_source(Arc::new(move || vec![origin.clone()]));
    }
    let _ = (policy, candidate);
    LocalTargetGuard::new()
}

#[cfg(test)]
fn literal_fixture(policy: &Policy, candidate: &url::Url) -> bool {
    candidate.scheme() == "http"
        && candidate.host_str() == Some("127.0.0.1")
        && policy.literal_fixture_port.is_some()
        && candidate.port() == policy.literal_fixture_port
}

fn target(raw: &str, policy: &Policy) -> Result<url::Url> {
    let invalid =
        || "Enter a public HTTPS repository URL without credentials, query, or fragment.".to_owned();
    let raw = raw.trim();
    if raw.len() > 2_048
        || !raw.starts_with("https://") && !raw.starts_with("http://")
        || raw.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err(invalid());
    }
    let input = url::Url::parse(raw).map_err(|_| invalid())?;
    #[cfg(test)]
    let fixture = literal_fixture(policy, &input);
    #[cfg(not(test))]
    let fixture = false;
    if (!fixture && (input.scheme() != "https" || input.port_or_known_default() != Some(443)))
        || input.host_str().is_none()
        || !input.username().is_empty()
        || input.password().is_some()
        || input.query().is_some()
        || input.fragment().is_some()
    {
        return Err(invalid());
    }
    let canonical =
        nuvio_core::plugins::normalize_plugin_manifest_url(input.as_str()).map_err(|_| invalid())?;
    let manifest = url::Url::parse(&canonical).map_err(|_| invalid())?;
    if manifest.origin() != input.origin() || !manifest.path().ends_with("/manifest.json") {
        return Err(invalid());
    }
    guard(policy, &manifest)
        .check_url(&manifest)
        .map_err(|_| "Local repository targets are not allowed.")?;
    Ok(manifest)
}

fn clean_label(raw: &str, fallback: &str) -> String {
    let safe: String = raw
        .chars()
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    visible_title(&safe, fallback)
}

impl Data {
    pub(crate) fn prepare_plugin_preview(&self, raw: &str, policy: Policy) -> Result<Prepared> {
        check_owner(self)?;
        Ok(Prepared {
            url: target(raw, &policy)?,
            policy,
            owner: self.profile,
            account: Arc::downgrade(&self.db),
        })
    }

    pub(crate) fn prepare_installed_plugin_preview(
        &self,
        repo: &RepositoryKey,
        policy: Policy,
    ) -> Result<Prepared> {
        check_owner(self)?;
        if repo.owner != self.profile || !repo.account.ptr_eq(&Arc::downgrade(&self.db)) {
            return Err("The repository belongs to another profile.".into());
        }
        // Verify the exact inspected inventory before revealing or requesting its URL.
        let current = self.installed_plugins()?;
        if !current.repositories.iter().any(|entry| {
            entry
                .removal
                .as_ref()
                .is_some_and(|key| key.expected == repo.expected)
        }) {
            return Err("The saved repository changed. Reopen Plugins and try again.".into());
        }
        self.prepare_plugin_preview(&repo.expected.repository.manifest_url, policy)
    }

    pub(crate) async fn fetch_plugin_preview(&self, prepared: Prepared) -> Result<Preview> {
        prepared.check(self)?;
        let guard = guard(&prepared.policy, &prepared.url);
        guard
            .check_url(&prepared.url)
            .map_err(|_| "The preview address is not allowed.")?;
        let client = HttpClient::guarded_direct_no_redirect(NetConfig::default(), &guard)
            .map_err(|_| "Could not initialize the repository preview.")?;
        let response = client
            .request_limited(
                "GET",
                prepared.url.as_str(),
                &[
                    ("Accept".into(), "application/json".into()),
                    ("Cache-Control".into(), "no-cache".into()),
                ],
                None,
                DEADLINE,
                MAX_MANIFEST,
            )
            .await
            .map_err(|_| "Could not read the bounded repository manifest.")?;
        prepared.check(self)?;
        if response.status != 200 || response.url != prepared.url.as_str() {
            return Err(
                "The repository did not return this manifest directly. Redirects are not followed.".into(),
            );
        }
        let manifest = nuvio_core::plugins::parse_plugin_manifest(&response.body)
            .map_err(|_| "This address did not return a valid plugin repository manifest.")?;
        let total = manifest.scrapers.len();
        let providers = manifest
            .scrapers
            .into_iter()
            .take(MAX_SHOWN)
            .map(|p| {
                let mut media = p
                    .supported_types
                    .iter()
                    .filter_map(|kind| display_kind(kind))
                    .collect::<Vec<_>>();
                media.sort_unstable();
                media.dedup();
                Provider {
                    title: clean_label(&p.name, "Unnamed provider"),
                    version: version(&p.version),
                    media,
                }
            })
            .collect();
        Ok(Preview {
            host: prepared.host().to_owned(),
            title: clean_label(&manifest.name, "Unnamed repository"),
            version: version(&manifest.version),
            providers,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::Instant,
    };

    pub(crate) const SAFE_METADATA: &str = r#"{"name":"Fixture catalog","version":"1.0","scrapers":[{"id":"demo","name":"Demo provider","version":"2.0","filename":"do-not-fetch.js","logo":"http://never-fetch.invalid/tracker.png","supportedTypes":["movie"],"code":"not executed"}]}"#;

    #[test]
    fn plugin_catalog_target_requires_public_https_and_exact_fixture_origin() {
        let policy = Policy::default();
        for url in [
            "http://127.0.0.1:99/manifest.json",
            "https://127.0.0.1/manifest.json",
            "https://[::1]/manifest.json",
            "https://user@catalog.invalid/manifest.json",
            "https://catalog.invalid:8800/manifest.json",
            "https://catalog.invalid/plugins?token=fixture",
            "https://catalog.invalid/plugins#fragment",
            "file:///tmp/manifest.json",
        ] {
            assert!(target(url, &policy).is_err(), "{url}");
        }
        let allowed = target("https://catalog.invalid/plugins", &policy).unwrap();
        assert_eq!(allowed.as_str(), "https://catalog.invalid/plugins/manifest.json");
        let fixture = Policy {
            literal_fixture_port: Some(4401),
        };
        assert!(target("http://127.0.0.1:4401/", &fixture).is_ok());
        assert!(target("http://127.0.0.1:4402/", &fixture).is_err());
    }

    #[tokio::test]
    async fn plugin_catalog_scope_refusals_do_not_fetch_and_success_is_one_get() {
        let db = nuvio_storage::Database::open_in_memory().unwrap();
        let data = Data::new(Arc::new(db.session_handle()), 1, 1).unwrap();
        let mut inherited = Data::new(data.db.clone(), 2, 1).unwrap();
        inherited.plugin_profile = 1;
        let other = Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 1, 1).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let policy = Policy {
            literal_fixture_port: Some(port),
        };
        let raw = format!("http://127.0.0.1:{port}/fixture");
        assert!(inherited.prepare_plugin_preview(&raw, policy.clone()).is_err());
        let ticket = data.prepare_plugin_preview(&raw, policy.clone()).unwrap();
        assert!(other.fetch_plugin_preview(ticket.clone()).await.is_err());
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        let before = data.installed_plugins().unwrap().repositories.len();
        let worker = std::thread::spawn(move || {
            let at = Instant::now();
            let (mut socket, _) = loop {
                match listener.accept() {
                    Ok(x) => break x,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && at.elapsed() < DEADLINE => {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("Plugin fixture accept: {e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(&socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "GET /fixture/manifest.json HTTP/1.1");
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                assert!(!line.to_ascii_lowercase().starts_with("authorization:"));
                if line.trim().is_empty() {
                    break;
                }
            }
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{SAFE_METADATA}", SAFE_METADATA.len()).unwrap();
            listener
        });
        let result = data.fetch_plugin_preview(ticket.clone()).await.unwrap();
        assert_eq!(result.title, "Fixture catalog");
        assert_eq!(result.providers[0].title, "Demo provider");
        assert_eq!(result.providers[0].media, ["Movies"]);
        assert_eq!(before, data.installed_plugins().unwrap().repositories.len());
        let listener = worker.join().unwrap();
        db.replace_session("{}", true).unwrap();
        assert!(data.fetch_plugin_preview(ticket).await.is_err());
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
