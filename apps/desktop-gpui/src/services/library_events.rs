//! Best-effort title library events, bound to the explicit tracking consent
//! accepted in this unlocked native profile. Never infer consent from an
//! enabled/imported/inherited row. Ignore all requests from queued old scopes.
use super::{Data, NetConfig};
use nuvio_addons::events::{
    ADDON_LIBRARY_RESOURCE, AddonLibraryAction, matching_event_urls, send_event_urls,
};
use nuvio_core::addons::AddonManifest;
use nuvio_net::{HttpClient, target_guard::LocalTargetGuard};
use std::sync::Arc;
use tokio::sync::watch;
use url::{Host, Url};

const MAX_TARGETS: usize = 8;
const MAX_RECEIPTS: usize = 32;

pub(crate) struct Session {
    owner: Option<(Arc<nuvio_storage::Database>, i32)>,
    receipts: Vec<AddonManifest>,
    live: watch::Sender<()>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            owner: None,
            receipts: vec![],
            live: watch::channel(()).0,
        }
    }
}
impl Session {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn grant(&mut self, data: &Data, manifest: &AddonManifest) {
        if data.own_addons().is_err()
            || !manifest.is_tracking_addon()
            || !event_origin(&manifest.transport_url)
        {
            return;
        }
        if !self.matches(data) {
            self.reset();
            self.owner = Some((Arc::clone(&data.db), data.profile));
        }
        self.revoke(&manifest.transport_url);
        if self.receipts.len() < MAX_RECEIPTS {
            self.receipts.push(manifest.clone());
        }
    }

    pub(crate) fn revoke(&mut self, url: &str) {
        let before = self.receipts.len();
        self.receipts.retain(|m| m.transport_url != url);
        if self.receipts.len() != before {
            self.live = watch::channel(()).0;
        }
    }

    fn matches(&self, data: &Data) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|(db, p)| Arc::ptr_eq(db, &data.db) && *p == data.profile)
    }

    pub(crate) fn prepare_for_explicit_save(
        &self,
        data: &Data,
        kind: &str,
        id: &str,
        saved: bool,
    ) -> Option<Event> {
        if !self.matches(data) || data.own_addons().is_err() || !public_title(kind, id) {
            return None;
        }
        let receipts: Vec<_> = self
            .receipts
            .iter()
            .filter(|m| m.supports_resource(ADDON_LIBRARY_RESOURCE, kind, id))
            .take(MAX_TARGETS)
            .cloned()
            .collect();
        if receipts.is_empty() {
            return None;
        }
        Some(Event {
            data: data.clone(),
            kind: kind.to_owned(),
            id: id.to_owned(),
            action: if saved {
                AddonLibraryAction::LibraryAdd
            } else {
                AddonLibraryAction::LibraryRemove
            },
            receipts,
            live: self.live.subscribe(),
        })
    }
}

fn public_title(kind: &str, id: &str) -> bool {
    matches!(kind, "movie" | "series")
        && id
            .strip_prefix("tt")
            .is_some_and(|rest| (7..=10).contains(&rest.len()) && rest.bytes().all(|c| c.is_ascii_digit()))
}

fn event_origin(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    if url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/manifest.json"
    {
        return false;
    }
    // A literal loopback fixture is the only permitted plaintext exception,
    // and is compiled out of the shipping application.
    url.scheme() == "https"
        || (cfg!(test)
            && url.scheme() == "http"
            && match url.host() {
                Some(Host::Ipv4(ip)) => ip.is_loopback(),
                Some(Host::Ipv6(ip)) => ip.is_loopback(),
                _ => false,
            })
}

pub(crate) struct Event {
    data: Data,
    kind: String,
    id: String,
    action: AddonLibraryAction,
    receipts: Vec<AddonManifest>,
    live: watch::Receiver<()>,
}
impl Event {
    pub(crate) async fn deliver(mut self) {
        let scope = Arc::downgrade(&self.data.db);
        let addon_profile = self.data.profile;
        let guard = LocalTargetGuard::with_source(Arc::new(move || {
            // Allow test-only literal loopback. A shipping HTTPS addon may not
            // use this service as a gateway to addresses on the local network.
            let mut configured = vec![];
            if cfg!(test) {
                configured.extend(
                    scope
                        .upgrade()
                        .and_then(|db| db.load_addons(addon_profile).ok())
                        .into_iter()
                        .flatten()
                        .filter(|a| a.enabled && event_origin(&a.manifest_url))
                        .map(|a| a.manifest_url),
                );
            }
            configured
        }));
        let Ok(http) = HttpClient::guarded_direct_no_redirect(NetConfig::default(), &guard) else {
            return;
        };
        for receipt in self.receipts {
            if self.live.has_changed().is_err() {
                return;
            }
            // Re-read current rows before every recipient, since a removal,
            // disable, manifest change or retired DB must fail closed.
            let Ok(addons) = self.data.addons().active_manifests() else {
                return;
            };
            let inspected = serde_json::to_value(&receipt).ok();
            if inspected.is_none()
                || !addons.iter().any(|m| {
                    m.transport_url == receipt.transport_url && serde_json::to_value(m).ok() == inspected
                })
            {
                continue;
            }
            let url = receipt.transport_url.clone();
            let urls = matching_event_urls(
                &[(url.clone(), receipt)],
                ADDON_LIBRARY_RESOURCE,
                &self.kind,
                &self.id,
                &[("action", self.action.wire_value().to_owned())],
            );
            let (Some(target), Ok(source)) =
                (urls.first().and_then(|s| Url::parse(s).ok()), Url::parse(&url))
            else {
                continue;
            };
            if target.origin() != source.origin() || guard.check_url(&target).is_err() {
                continue;
            }
            tokio::select! {
                biased;
                _ = self.live.changed() => return,
                _ = send_event_urls(&http, &urls) => {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::tracking::library::Change;
    use nuvio_core::library::LibraryItem;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Duration,
    };

    const ID: &str = "tt0133093";
    const MANIFEST: &str = r#"{"id":"fixture.events","name":"Fixture event receiver","version":"1.0.0","resources":["library"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}"#;

    #[test]
    fn only_public_title_identifier_and_uncredentialed_root_origin() {
        for id in [
            "srv1:private",
            "tt123x",
            "tt0133093:1:2",
            "imdb:tt0133093",
            "https://example.test/tt0133093",
            "tt0133093?token=hidden",
        ] {
            assert!(!public_title("movie", id));
        }
        assert!(public_title("movie", ID));
        assert!(!public_title("other", ID));
        for uri in [
            "https://example.test/secret/manifest.json",
            "https://owner:password@example.test/manifest.json",
            "https://example.test/manifest.json?key=synthetic",
            "https://example.test/manifest.json#part",
            "http://example.test/manifest.json",
        ] {
            assert!(!event_origin(uri));
        }
    }

    #[tokio::test]
    async fn explicit_library_mutations_are_scoped_and_revocation_cancels_pending_delivery() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let data = Data::new(Arc::clone(&db), 1, 1).unwrap();
        let other = Data::new(Arc::clone(&db), 2, 2).unwrap();
        let inherited = Data::new(Arc::clone(&db), 3, 1).unwrap();
        let different_account =
            Data::new(Arc::new(nuvio_storage::Database::open_in_memory().unwrap()), 1, 1).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}/manifest.json");
        let manifest = nuvio_addons::manifest::parse_manifest(&url, MANIFEST).unwrap();
        data.addons().install_inspected(manifest.clone(), true).unwrap();
        let m = nuvio_core::meta::MetaDetails {
            id: ID.into(),
            kind: "movie".into(),
            name: "Synthetic title".into(),
            ..Default::default()
        };
        let mut session = Session::default();
        assert!(
            session
                .prepare_for_explicit_save(&data, "movie", ID, true)
                .is_none()
        );
        session.grant(&data, &manifest);
        assert!(
            session
                .prepare_for_explicit_save(&other, "movie", ID, true)
                .is_none()
        );
        assert!(
            session
                .prepare_for_explicit_save(&inherited, "movie", ID, true)
                .is_none()
        );
        assert!(
            session
                .prepare_for_explicit_save(&different_account, "movie", ID, true)
                .is_none()
        );
        let client = listener.try_clone().unwrap();
        let reader = std::thread::spawn(move || {
            let at = std::time::Instant::now();
            let mut requests = Vec::new();
            while at.elapsed() < Duration::from_secs(8) && requests.len() < 2 {
                let Ok((mut stream, _)) = client.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let mut input = Vec::new();
                while !input.ends_with(b"\r\n\r\n") && input.len() < 8192 {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    input.push(byte[0]);
                }
                let request = String::from_utf8(input).unwrap();
                assert!(request.to_ascii_lowercase().contains("cache-control: no-cache"));
                assert!(!request.to_ascii_lowercase().contains("authorization:"));
                requests.push(request.lines().next().unwrap().to_string());
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                    .unwrap();
            }
            requests
        });
        for expected in [true, false] {
            let item = Box::new(LibraryItem::from_details(&m, 0));
            let change = if expected { Change::Save(item) } else { Change::Remove(item) };
            let changed = data.change_library(change, &[]).await.ok().unwrap();
            assert_eq!(changed.saved, Some(expected));
            session
                .prepare_for_explicit_save(&data, "movie", ID, expected)
                .unwrap()
                .deliver()
                .await;
        }
        assert_eq!(
            reader.join().unwrap(),
            [
                format!("GET /library/movie/{ID}/action=libraryAdd.json HTTP/1.1"),
                format!("GET /library/movie/{ID}/action=libraryRemove.json HTTP/1.1"),
            ]
        );
        let revoked = session
            .prepare_for_explicit_save(&data, "movie", ID, true)
            .unwrap();
        session.revoke(&url);
        revoked.deliver().await;
        assert!(
            session
                .prepare_for_explicit_save(&data, "movie", ID, true)
                .is_none()
        );
        session.grant(&data, &manifest);
        let stale = session
            .prepare_for_explicit_save(&data, "movie", ID, true)
            .unwrap();
        session.reset();
        stale.deliver().await;
        assert!(
            session
                .prepare_for_explicit_save(&other, "movie", ID, true)
                .is_none()
        );
        session.grant(&data, &manifest);
        let disabled = session
            .prepare_for_explicit_save(&data, "movie", ID, true)
            .unwrap();
        data.addons().set_enabled(&url, false).unwrap();
        disabled.deliver().await;
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
