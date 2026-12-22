//! Profile-scoped Cloud Library inventory and explicit, direct-file playback.
use super::{Data, Result, err};
use nuvio_engines::{
    cloud_library::{
        CloudLibraryFile, CloudLibraryItem, CloudLibraryItemType, CloudLibraryPlaybackResult,
        CloudListingOrigins, refresh_cloud_library_from, resolve_cloud_library_playback_from,
    },
    debrid::{
        PREMIUMIZE_ID, TORBOX_ID,
        settings::{DebridSettings, keys},
    },
    servers::relay,
};
use nuvio_net::{HttpClient, NetConfig, target_guard::LocalTargetGuard};
use std::{
    sync::{Arc, Weak},
    time::Duration,
};

/// What an account may list at most, and an entry of it.
const MAX_ITEMS: usize = 20_000;
const MAX_FILES: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Disabled,
    Disconnected,
    Locked,
    Connected,
}

#[derive(Clone)]
pub struct Inventory {
    pub providers: Vec<Provider>,
}

#[derive(Clone)]
pub struct Provider {
    pub name: &'static str,
    pub unavailable: bool,
    pub items: Vec<Item>,
}

#[derive(Clone)]
pub struct Item {
    pub kind: CloudLibraryItemType,
    pub name: String,
    pub status: Option<String>,
    pub progress_percent: Option<u8>,
    pub size: Option<u64>,
    pub files: Vec<String>,
    /// How large each of them is, in the same order.
    pub sizes: Vec<Option<u64>>,
    tickets: Vec<Option<Arc<CloudFileTicket>>>,
}

impl Item {
    pub fn playback_ticket(&self, index: usize) -> Option<Arc<CloudFileTicket>> {
        self.tickets.get(index)?.clone()
    }
}

// These types intentionally implement neither Debug nor Serialize. Only display-safe strings and
// Arc identity leave this module; remote IDs, credentials and links never cross the renderer.
struct CloudOwner {
    db: Weak<nuvio_storage::Database>,
    profile: i32,
    key: String,
    origins: CloudListingOrigins,
    opened: std::time::Instant,
}
pub(crate) struct CloudFileTicket {
    owner: Arc<CloudOwner>,
    item: Arc<CloudLibraryItem>,
    file: CloudLibraryFile,
    display: String,
}

pub(crate) struct CloudPlayback {
    pub(crate) relay: relay::Lease,
    pub(crate) title: String,
    owner: Arc<CloudFileTicket>,
}

impl CloudPlayback {
    pub(crate) fn check_scope(&self, data: &Data) -> Result<()> {
        self.owner.credentials(data).map(|_| ())
    }
}

fn playable_mp4(file: &CloudLibraryFile) -> bool {
    file.playable
        && file
            .name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ["mp4", "mov", "m4v"].iter().any(|e| ext.eq_ignore_ascii_case(e)))
        && file.mime_type.as_deref().is_none_or(|mime| {
            mime.split(';').next().is_some_and(|value| {
                ["video/mp4", "video/quicktime", "application/octet-stream"]
                    .iter()
                    .any(|allowed| value.trim().eq_ignore_ascii_case(allowed))
            })
        })
}

fn eligible(item: &CloudLibraryItem, file: &CloudLibraryFile) -> bool {
    let Some(id) = file.id.as_deref() else {
        return false;
    };
    if !playable_mp4(file) || id.is_empty() || id.len() > 128 {
        return false;
    }
    match item.provider_id.as_str() {
        TORBOX_ID => {
            matches!(
                item.kind,
                CloudLibraryItemType::Torrent
                    | CloudLibraryItemType::Usenet
                    | CloudLibraryItemType::WebDownload
            ) && item.status.as_deref().is_some_and(|status| {
                [
                    "ready",
                    "completed",
                    "cached",
                    "downloaded",
                    "finished",
                    "download finished",
                    "seeding",
                ]
                .iter()
                .any(|allowed| status.eq_ignore_ascii_case(allowed))
            }) && id.bytes().all(|b| b.is_ascii_digit())
                && !item.id.is_empty()
                && item.id.len() <= 32
                && item.id.bytes().all(|b| b.is_ascii_digit())
        }
        PREMIUMIZE_ID => {
            item.kind == CloudLibraryItemType::File
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        }
        _ => false,
    }
}

impl CloudFileTicket {
    fn credentials(&self, data: &Data) -> Result<DebridSettings> {
        if self.owner.opened.elapsed() > Duration::from_secs(30 * 60) {
            return Err("This cloud selection has expired. Reload your files.".into());
        }
        self.active_credentials(data)
    }

    fn active_credentials(&self, data: &Data) -> Result<DebridSettings> {
        let stale = || "This cloud selection is no longer authorized. Reload your files.".to_owned();
        if self.owner.profile != data.profile || !self.owner.db.ptr_eq(&Arc::downgrade(&data.db)) {
            return Err(stale());
        }
        let (availability, settings) = data.cloud_credentials().map_err(|_| stale())?;
        if availability != Availability::Connected
            || settings.provider_api_keys.get(&self.item.provider_id) != Some(&self.owner.key)
        {
            return Err(stale());
        }
        Ok(settings)
    }

    pub(crate) async fn open(self: Arc<Self>, data: Data) -> Result<CloudPlayback> {
        let rejected = || "This cloud file could not be opened safely as a direct video.".to_owned();
        let settings = self.credentials(&data)?;
        let fixture = self.owner.origins.fixture_origin();
        let guard = if let Some(origin) = &fixture {
            let fixed = origin.origin().ascii_serialization();
            LocalTargetGuard::with_source(Arc::new(move || vec![fixed.clone()]))
        } else {
            LocalTargetGuard::new()
        };
        let http =
            HttpClient::guarded_direct_no_redirect(NetConfig::default(), &guard).map_err(|_| rejected())?;
        let resolved = tokio::time::timeout(
            Duration::from_secs(12),
            resolve_cloud_library_playback_from(
                &http,
                &settings,
                &self.item,
                &self.file,
                &self.owner.origins,
            ),
        )
        .await
        .map_err(|_| rejected())?;
        let CloudLibraryPlaybackResult::Success {
            url,
            filename,
            video_size_bytes,
        } = resolved
        else {
            return Err(rejected());
        };
        if filename
            .as_deref()
            .is_some_and(|name| name.trim() != self.file.name.trim())
            || video_size_bytes
                .zip(self.file.size_bytes)
                .is_some_and(|(resolved, saved)| resolved != saved)
        {
            return Err(rejected());
        }
        self.credentials(&data)?;
        let parsed = url::Url::parse(&url).map_err(|_| rejected())?;
        if url.contains(self.owner.key.as_str())
            || parsed
                .query_pairs()
                .any(|(k, v)| k.contains(self.owner.key.as_str()) || v.contains(self.owner.key.as_str()))
            || url::form_urlencoded::parse(parsed.path().as_bytes())
                .any(|(k, v)| k.contains(self.owner.key.as_str()) || v.contains(self.owner.key.as_str()))
        {
            return Err(rejected());
        }
        let ticket = self.clone();
        let relay = relay::open_cloud_file(
            &url,
            fixture.as_ref(),
            self.file.size_bytes.or(video_size_bytes),
            Arc::new(move || ticket.active_credentials(&data).is_ok()),
        )
        .await
        .map_err(|_| rejected())?;
        Ok(CloudPlayback {
            relay,
            title: self.display.clone(),
            owner: self,
        })
    }
}

fn private_display(raw: &str, credential: &str) -> String {
    let value = raw.replace(credential, "[hidden]");
    let clean: String = value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(512)
        .collect();
    let lower = clean.to_ascii_lowercase();
    let cutoff = ["https://", "http://", "ftp://", "magnet:", "file://"]
        .into_iter()
        .filter_map(|marker| lower.find(marker))
        .min();
    let rendered = match cutoff {
        Some(i) => format!("{}[private address]", &clean[..i]),
        None => clean,
    };
    rendered.chars().take(256).collect()
}

fn label(id: &str) -> Option<&'static str> {
    match id {
        TORBOX_ID => Some("TorBox"),
        PREMIUMIZE_ID => Some("Premiumize"),
        _ => None,
    }
}

impl Data {
    fn cloud_credentials(&self) -> Result<(Availability, DebridSettings)> {
        self.db.library_sync_state(self.profile).map_err(err)?;
        let mut settings = DebridSettings {
            cloud_library_enabled: self
                .preference(keys::CLOUD_LIBRARY_ENABLED)?
                .is_none_or(|value| value.trim().eq_ignore_ascii_case("true")),
            ..Default::default()
        };
        if !settings.cloud_library_enabled {
            return Ok((Availability::Disabled, settings));
        }
        if !self.db.provider_credentials_available() {
            return Ok((Availability::Locked, settings));
        }
        for id in [TORBOX_ID, PREMIUMIZE_ID] {
            if let Some(value) = self.preference(&keys::provider_api_key(id))? {
                let key = value.trim();
                if !key.is_empty() && key.len() <= 4096 && !key.chars().any(|ch| ch.is_control()) {
                    settings.provider_api_keys.insert(id.into(), key.into());
                }
            }
        }
        let status = if settings.provider_api_keys.is_empty() {
            Availability::Disconnected
        } else {
            Availability::Connected
        };
        Ok((status, settings))
    }

    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub fn cloud_inventory_availability(&self) -> Result<Availability> {
        self.cloud_credentials().map(|(availability, _)| availability)
    }

    /// Whether files can be listed, with a number that changes when other accounts are connected.
    pub fn cloud_accounts(&self) -> Result<(Availability, u64)> {
        use std::hash::{Hash, Hasher};
        let (availability, settings) = self.cloud_credentials()?;
        let mut accounts = std::hash::DefaultHasher::new();
        for id in [TORBOX_ID, PREMIUMIZE_ID] {
            settings.provider_api_keys.get(id).hash(&mut accounts);
        }
        Ok((availability, accounts.finish()))
    }

    pub async fn cloud_inventory(
        &self,
        origins: CloudListingOrigins,
        guard: std::sync::Arc<LocalTargetGuard>,
    ) -> Result<Inventory> {
        let (availability, settings) = self.cloud_credentials()?;
        if availability != Availability::Connected {
            return Err("Cloud Library requires an enabled, connected profile.".into());
        }
        let http = HttpClient::guarded_direct_no_redirect(NetConfig::default(), &guard)
            .map_err(|_| "Could not initialize the private cloud connection.")?;
        let state = tokio::time::timeout(
            Duration::from_secs(30),
            refresh_cloud_library_from(&http, &settings, &origins),
        )
        .await
        .map_err(|_| "The cloud library request timed out.")?;
        let (current, latest) = self.cloud_credentials()?;
        if current != Availability::Connected || settings.provider_api_keys != latest.provider_api_keys {
            return Err("The cloud account changed. Reload the library.".into());
        }
        let providers = state
            .providers
            .into_iter()
            .filter_map(|provider| {
                let name = label(&provider.provider_id)?;
                let credential = settings.provider_api_keys.get(&provider.provider_id)?;
                let owner = Arc::new(CloudOwner {
                    db: Arc::downgrade(&self.db),
                    profile: self.profile,
                    key: credential.clone(),
                    origins: origins.clone(),
                    opened: std::time::Instant::now(),
                });
                Some(Provider {
                    name,
                    unavailable: provider.error_message.is_some(),
                    items: provider
                        .items
                        .into_iter()
                        .take(MAX_ITEMS)
                        .map(|mut item| {
                            let raw_files = std::mem::take(&mut item.files);
                            let item = Arc::new(item);
                            let mut counts = std::collections::HashMap::new();
                            for file in &raw_files {
                                if let Some(id) = &file.id {
                                    *counts.entry(id.as_str()).or_insert(0_u32) += 1;
                                }
                            }
                            let (files, tickets) = raw_files
                                .iter()
                                .take(MAX_FILES)
                                .map(|file| {
                                    let name = private_display(&file.name, credential);
                                    let ticket = (eligible(&item, file)
                                        && file.id.as_deref().is_some_and(|id| counts.get(id) == Some(&1)))
                                    .then(|| {
                                        Arc::new(CloudFileTicket {
                                            owner: owner.clone(),
                                            item: item.clone(),
                                            file: file.clone(),
                                            display: name.clone(),
                                        })
                                    });
                                    (name, ticket)
                                })
                                .unzip();
                            Item {
                                kind: item.kind,
                                name: private_display(&item.name, credential),
                                status: item.status.as_deref().map(|raw| private_display(raw, credential)),
                                size: item.size_bytes,
                                progress_percent: item
                                    .progress_fraction
                                    .filter(|p| p.is_finite())
                                    .map(|p| (p.clamp(0., 1.) * 100.).round() as u8),
                                files,
                                sizes: raw_files
                                    .iter()
                                    .take(MAX_FILES)
                                    .map(|file| file.size_bytes)
                                    .collect(),
                                tickets,
                            }
                        })
                        .collect(),
                })
            })
            .collect();
        Ok(Inventory { providers })
    }
}
