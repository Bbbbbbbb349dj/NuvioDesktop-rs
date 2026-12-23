//! Built-in Usenet candidate provenance and sidecar playback. Newznab URLs, provider credentials
//! and the sidecar capability never become UI data or an addon-supplied playback directive.
use super::{Data, Result, err, now};
use futures::future::{BoxFuture, ready};
use nuvio_core::{
    meta::MetaDetails,
    paths::{HostOs, app_dir},
    streams::StreamItem,
};
use nuvio_engines::usenet::{
    engine_host::{ProcessEngineHost, engine_file_name, resolve_engine_binary},
    engine_urls,
    metadata::{
        UsenetEpisodeSummary, UsenetMetadataSource, UsenetSeriesDetails, UsenetTitleMetadata, year_of,
    },
    model::{UsenetConfiguration, UsenetSourceConfiguration},
    newznab::{client::NewznabClient, state::NewznabStateStorage},
    service::{BuiltInUsenetService, UsenetLabels, UsenetSearchParams},
    sidecar::UsenetSidecar,
    streams::{BUILT_IN_USENET_GROUP_ID, BUILT_IN_USENET_GROUP_NAME, can_search},
    unplayable::{UnplayableReleaseStorage, UnplayableReleases},
};
use nuvio_storage::Database;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) mod measurements;

const SOURCE_PREFIX: &str = "gpui-usenet:";
const MAX_PENDING: usize = 160;
type Cache = Arc<Mutex<VecDeque<Candidate>>>;

/// Strictly profile-local in-memory mapping from display-only rows to private release records.
#[derive(Clone, Default)]
pub struct Access {
    engine: Option<PathBuf>,
    cache: Cache,
    ready: Arc<AtomicBool>,
    measurements: Arc<Mutex<measurements::Measurements>>,
}

struct Candidate {
    display: StreamItem,
    media: String,
    video: String,
    config: Arc<UsenetSourceConfiguration>,
    release: StreamItem,
}

/// The built-in search for one title, with the sources it was set up with.
pub(super) struct StreamTarget {
    config: Arc<UsenetSourceConfiguration>,
    video: String,
    season: Option<i32>,
    episode: Option<i32>,
}
impl StreamTarget {
    /// Changes with any source setting, so a held search for an older setup is not reused.
    pub(super) fn configuration_key(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&self.config)
            .unwrap_or_default()
            .hash(&mut hasher);
        format!("usenet:{:x}", hasher.finish())
    }
    /// The addons listed above built-in Usenet, by manifest URL.
    pub(super) fn addons_above(&self) -> Option<&[String]> {
        self.config.addons_above.as_deref()
    }
}

struct Slot {
    db: Arc<Database>,
    key: &'static str,
}
impl NewznabStateStorage for Slot {
    fn load(&self) -> Option<String> {
        self.db.get_setting(self.key).ok().flatten()
    }
    fn save(&self, value: &str) {
        let _ = self.db.set_setting(self.key, value);
    }
}
impl UnplayableReleaseStorage for Slot {
    fn load(&self) -> Option<String> {
        self.db.get_setting(self.key).ok().flatten()
    }
    fn save(&self, value: &str) {
        let _ = self.db.set_setting(self.key, value);
    }
}

struct Metadata(UsenetTitleMetadata);
impl UsenetMetadataSource for Metadata {
    fn title(
        &self,
        imdb_id: Option<String>,
        tmdb_id: Option<String>,
        _: String,
        _: bool,
        _: Option<UsenetSeriesDetails>,
    ) -> BoxFuture<'static, std::result::Result<UsenetTitleMetadata, String>> {
        let mut metadata = self.0.clone();
        if metadata.imdb_id.is_none() {
            metadata.imdb_id = imdb_id;
        }
        metadata.tmdb_id = tmdb_id;
        Box::pin(ready(Ok(metadata)))
    }
    fn series(&self, _: Option<String>, _: String) -> BoxFuture<'static, Option<UsenetSeriesDetails>> {
        Box::pin(ready(None))
    }
    fn episode(&self, _: String, _: i32, _: i32) -> BoxFuture<'static, Option<UsenetEpisodeSummary>> {
        Box::pin(ready(None))
    }
}

pub struct Lease {
    pub url: String,
    service: Arc<UsenetSidecar>,
    runtime: tokio::runtime::Handle,
}
impl Drop for Lease {
    fn drop(&mut self) {
        let service = self.service.clone();
        let url = std::mem::take(&mut self.url);
        self.runtime.spawn(async move {
            if !url.is_empty() {
                let _ = service.release(Some(&url)).await;
            }
            service.shutdown().await;
        });
    }
}
impl Lease {
    pub fn first_frame(&self) {
        self.service.first_frame(&self.url);
    }
}

fn engine_binary() -> Option<PathBuf> {
    let candidate = {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let mut paths = Vec::new();
        if cfg!(target_os = "macos")
            && let Some(contents) = dir.parent()
        {
            paths.push(contents.join("Resources/binaries").join(engine_file_name()));
            paths.push(contents.join("Resources").join(engine_file_name()));
        }
        paths.push(dir.join("binaries").join(engine_file_name()));
        paths.push(dir.join(engine_file_name()));
        paths
    };
    let override_path = nuvio_player::mpv_ffi::path_override(
        nuvio_player::mpv_ffi::READS_PATH_OVERRIDES,
        "NUVIO_USENET_ENGINE",
    );
    if override_path.as_ref().is_some_and(|p| !p.is_absolute()) {
        return None;
    }
    resolve_engine_binary(override_path.as_deref(), &candidate)
}

fn release_label(raw: Option<String>, config: &UsenetSourceConfiguration) -> Option<String> {
    raw.map(|label| {
        let mut safe = nuvio_engines::usenet::urls::redact_urls(&label);
        for key in config
            .indexers
            .iter()
            .map(|i| i.api_key.as_str())
            .chain(config.providers.iter().map(|p| p.password.as_str()))
            .filter(|s| !s.is_empty())
        {
            safe = safe.replace(key, "[hidden]");
        }
        safe.chars()
            .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
            .take(4096)
            .collect()
    })
}

impl Access {
    pub fn detect(db: &Database, profile: i32) -> Self {
        let ready = db.provider_credentials_available()
            && db
                .get_setting(&format!("nuvio_usenet_sources.profile_{profile}"))
                .ok()
                .flatten()
                .and_then(|v| serde_json::from_str::<UsenetSourceConfiguration>(&v).ok())
                .is_some_and(|c| c.ready() && c.first_use_accepted);
        Self {
            engine: engine_binary(),
            ready: Arc::new(AtomicBool::new(ready)),
            ..Default::default()
        }
    }

    pub fn configured(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn installed(&self) -> bool {
        self.engine.is_some()
    }

    pub fn forget(&self) {
        self.entries().clear();
    }

    fn entries(&self) -> MutexGuard<'_, VecDeque<Candidate>> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn can_play(&self, row: &StreamItem) -> bool {
        self.engine.is_some() && Self::is_private_row(row) && self.entries().iter().any(|e| &e.display == row)
    }
    pub fn is_private_row(row: &StreamItem) -> bool {
        row.addon_id == BUILT_IN_USENET_GROUP_ID
            && row
                .stream_type
                .as_deref()
                .is_some_and(|v| v.starts_with(SOURCE_PREFIX))
    }
    fn publish(
        &self,
        m: &MetaDetails,
        video: &str,
        config: Arc<UsenetSourceConfiguration>,
        items: Vec<StreamItem>,
    ) -> Vec<StreamItem> {
        let mut cache = self.entries();
        cache.retain(|candidate| candidate.media != m.id || candidate.video != video);
        items
            .into_iter()
            .take(MAX_PENDING)
            .filter(|r| r.is_usenet())
            .map(|mut release| {
                release.name = release_label(release.name, &config);
                release.title = release_label(release.title, &config);
                release.description = release_label(release.description, &config);
                let display = StreamItem {
                    name: release.name.clone(),
                    title: release.title.clone(),
                    description: release.description.clone(),
                    addon_id: BUILT_IN_USENET_GROUP_ID.into(),
                    addon_name: BUILT_IN_USENET_GROUP_NAME.into(),
                    stream_type: Some(format!("{SOURCE_PREFIX}{}", uuid::Uuid::new_v4())),
                    badges: release.badges.clone(),
                    ..Default::default()
                };
                while cache.len() >= MAX_PENDING {
                    cache.pop_front();
                }
                cache.push_back(Candidate {
                    display: display.clone(),
                    media: m.id.clone(),
                    video: video.into(),
                    config: config.clone(),
                    release,
                });
                display
            })
            .collect()
    }
    fn take_for_playback(
        &self,
        row: &StreamItem,
        media: &str,
        video: &str,
        config: &UsenetSourceConfiguration,
    ) -> Result<StreamItem> {
        self.entries()
            .iter()
            .find(|candidate| {
                &candidate.display == row
                    && candidate.media == media
                    && candidate.video == video
                    && candidate.config.as_ref() == config
            })
            .map(|c| c.release.clone())
            .ok_or_else(|| {
                "This Usenet release expired or its source settings changed. Refresh the sources.".into()
            })
    }
}

fn sources(data: &Data) -> Result<Option<UsenetSourceConfiguration>> {
    let key = format!("nuvio_usenet_sources.profile_{}", data.profile);
    data.db
        .get_setting(&key)
        .map_err(err)?
        .map(|s| {
            let config: UsenetSourceConfiguration =
                serde_json::from_str(&s).map_err(|_| "Usenet settings could not be read.")?;
            config
                .validate()
                .map_err(|_| "Usenet settings are invalid. Review them before playing.")?;
            Ok(config)
        })
        .transpose()
}
fn configuration(data: &Data) -> UsenetConfiguration {
    data.db
        .get_setting("nuvio_usenet_performance.configuration")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<UsenetConfiguration>(&s).ok())
        .map(|settings| settings.sanitized())
        .unwrap_or_default()
}

impl Data {
    pub fn usenet_profile_config(&self) -> Result<UsenetSourceConfiguration> {
        Ok(sources(self)?.unwrap_or_default())
    }
    pub fn save_usenet_profile_config(&self, config: &UsenetSourceConfiguration) -> Result<()> {
        if !self.db.provider_credentials_available() {
            return Err("Unlock the operating system credential store to save Usenet sources.".into());
        }
        config.validate().map_err(|error| error.to_string())?;
        let key = format!("nuvio_usenet_sources.profile_{}", self.profile);
        self.db
            .set_setting(&key, &serde_json::to_string(config).map_err(err)?)
            .map_err(err)?;
        self.engines.usenet.forget();
        self.engines
            .usenet
            .ready
            .store(config.ready() && config.first_use_accepted, Ordering::Release);
        Ok(())
    }

    /// Built-in Usenet is there and switched on, so it can offer streams.
    pub(crate) fn usenet_streams(&self) -> bool {
        self.engines.usenet.installed() && self.usenet_profile_config().is_ok_and(|config| config.enabled)
    }

    /// `UsenetStreamSource.create`: the search for this title, or `None` when built-in Usenet is
    /// off, incomplete or cannot search it.
    pub(super) fn usenet_stream_target(&self, m: &MetaDetails, video: &str) -> Option<StreamTarget> {
        let access = &self.engines.usenet;
        if !access.installed() || !access.configured() {
            return None;
        }
        let config = sources(self)
            .ok()
            .flatten()
            .filter(|c| c.ready() && c.first_use_accepted)?;
        let episode = m.videos.iter().find(|e| e.id == video);
        let season = episode.and_then(|e| e.season);
        let episode = episode.and_then(|e| e.episode);
        can_search(&m.kind, video, season, episode).then(|| StreamTarget {
            config: Arc::new(config),
            video: video.to_owned(),
            season,
            episode,
        })
    }

    /// `UsenetStreamSource.search`: `update` gets the releases found so far as each indexer
    /// answers; the result is the whole list, or an error when no indexer could be reached.
    pub(super) async fn search_usenet(
        &self,
        m: &MetaDetails,
        target: &StreamTarget,
        update: &mut (dyn FnMut(Vec<StreamItem>) + Send),
    ) -> Result<Vec<StreamItem>> {
        let access = &self.engines.usenet;
        let StreamTarget {
            config,
            video,
            season,
            episode,
        } = target;
        let meta = UsenetTitleMetadata {
            imdb_id: m
                .imdb_id
                .clone()
                .or_else(|| m.id.starts_with("tt").then(|| m.id.clone())),
            title: Some(m.name.clone()),
            year: m.release_info.as_deref().and_then(year_of),
            last_year: m.last_air_date.as_deref().and_then(year_of),
            ..Default::default()
        };
        let settings = configuration(self);
        let templates = self.debrid_settings();
        let stats = access.measure(config);
        let slot = |key| {
            Arc::new(Slot {
                db: self.db.clone(),
                key,
            })
        };
        let runtime = tokio::runtime::Handle::current();
        let service = BuiltInUsenetService {
            client: Arc::new(NewznabClient::new(
                slot("nuvio_usenet_indexer_state.indexers"),
                stats.clone(),
                Arc::new(move || settings.search_agent()),
                Arc::new(now),
            )),
            metadata: Arc::new(Metadata(meta)),
            unplayable: Some(Arc::new(UnplayableReleases::new(
                slot("nuvio_usenet_unplayable_releases.releases"),
                Arc::new(now),
            ))),
            labels: Arc::new(UsenetLabels::default),
            stats,
            catalog: None,
            size_badges: Arc::new(|| true),
            stream_templates: Arc::new(move || Some((*templates).clone())),
            clock_time: Arc::new(|_| String::new()),
            now: Arc::new(now),
            runtime,
        };
        let params = UsenetSearchParams {
            content_type: m.kind.clone(),
            video_id: video.clone(),
            season: *season,
            episode: *episode,
            group_name: BUILT_IN_USENET_GROUP_NAME.into(),
            group_id: BUILT_IN_USENET_GROUP_ID.into(),
            content_id: Some(m.id.clone()),
        };
        let mut rows = Vec::new();
        let mut failed = false;
        service
            .search(config, &params, &mut |progress| {
                failed |= progress.failure.is_some();
                if let Some(group) = progress.group {
                    if group.is_loading && !group.streams.is_empty() {
                        update(access.publish(m, video, config.clone(), group.streams.clone()));
                    }
                    rows = group.streams;
                }
            })
            .await;
        if rows.is_empty() && failed {
            return Err("Built-in Usenet could not reach a configured indexer.".into());
        }
        Ok(access.publish(m, video, config.clone(), rows))
    }

    pub async fn prepare_usenet(
        &self,
        row: &StreamItem,
        media: &str,
        video: &str,
        season: Option<i32>,
        episode: Option<i32>,
    ) -> Result<Lease> {
        let access = &self.engines.usenet;
        let engine = access
            .engine
            .clone()
            .ok_or("The Usenet engine is not installed.")?;
        let config = sources(self)?
            .filter(|c| c.ready() && c.first_use_accepted)
            .ok_or("Configure an enabled Usenet provider and indexer for this profile first.")?;
        let release = access.take_for_playback(row, media, video, &config)?;
        let cache = dirs::cache_dir().ok_or("The app cache directory is unavailable.")?;
        let account = self
            .db
            .get_or_init_setting("account.cache_id", |old| {
                old.and_then(|s| uuid::Uuid::parse_str(s).ok())
                    .unwrap_or_else(uuid::Uuid::new_v4)
                    .to_string()
            })
            .map_err(err)?;
        let cache = app_dir(&cache, HostOs::current())
            .join("gpui-usenet")
            .join(account)
            .join(format!("profile-{}", self.profile));
        nuvio_secret_store::create_private_dir(&cache)
            .map_err(|_| "Could not create the private Usenet cache.")?;
        let settings = configuration(self);
        let runtime = tokio::runtime::Handle::current();
        let stats = access.measure(&config);
        let diagnostics = stats.clone();
        let mut lease = Lease {
            url: String::new(),
            service: UsenetSidecar::new(
                Arc::new(ProcessEngineHost::new(move || Some(engine.clone()), cache)),
                Arc::new(move || settings.clone()),
                Arc::new(UnplayableReleases::new(
                    Arc::new(Slot {
                        db: self.db.clone(),
                        key: "nuvio_usenet_unplayable_releases.releases",
                    }),
                    Arc::new(now),
                )),
                stats,
                Arc::new(move |report| diagnostics.received_report(&report)),
                Arc::new(now),
                runtime.clone(),
            ),
            runtime,
        };
        let resolved=tokio::time::timeout(std::time::Duration::from_secs(60),lease.service.resolve(&release,season,episode,Some(self.profile))).await
            .map_err(|_|"The selected Usenet release did not become ready in one minute.")?
            .map_err(|_|"The Usenet engine could not prepare this release. Check your providers or try another source.")?;
        lease.url = resolved
            .url
            .filter(|u| engine_urls::is_session(u) && nuvio_core::media_source::is_allowed_player_source(u))
            .ok_or("The Usenet engine did not provide a valid local playback route.")?;
        Ok(lease)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_display_token_from_this_search_can_recover_private_credentials() {
        let access = Access {
            engine: Some(PathBuf::from("/engine-fixture")),
            ..Default::default()
        };
        let meta = MetaDetails {
            id: "tt01".into(),
            ..Default::default()
        };
        let config = Arc::new(UsenetSourceConfiguration::default());
        let release = StreamItem {
            nzb_url: Some("https://indexer.invalid/fixture?apikey=fake".into()),
            nzb_servers: vec!["nntps://fixture:password@provider.invalid".into()],
            ..Default::default()
        };
        let display = access
            .publish(&meta, "tt01", config.clone(), vec![release.clone()])
            .pop()
            .unwrap();
        assert!(access.can_play(&display));
        assert!(display.nzb_url.is_none() && display.nzb_servers.is_empty());
        assert_eq!(
            access
                .take_for_playback(&display, "tt01", "tt01", &config)
                .unwrap(),
            release
        );
        assert!(
            access
                .take_for_playback(&display, "tt02", "tt02", &config)
                .is_err()
        );
        let mut forged = display.clone();
        forged.nzb_servers.push("nntp://fake.invalid".into());
        assert!(
            access
                .take_for_playback(&forged, "tt01", "tt01", &config)
                .is_err()
        );
        assert!(!Access::default().can_play(&display));
    }
    #[tokio::test]
    #[ignore = "requires tools/verify-usenet-local.py with the pinned sidecar and generated media"]
    async fn local_indexer_sidecar_and_article_range_round_trip() {
        use nuvio_engines::usenet::model::{UsenetIndexer, UsenetProvider};
        use std::{
            io::{Read, Write},
            net::TcpStream,
        };
        let base = std::env::var("NUVIO_USENET_FIXTURE_INDEXER").unwrap();
        let endpoint = url::Url::parse(&base).unwrap();
        assert_eq!(endpoint.scheme(), "http");
        assert_eq!(endpoint.host_str(), Some("127.0.0.1"));
        assert_eq!(endpoint.path(), "/");
        let port = std::env::var("NUVIO_USENET_FIXTURE_NNTP")
            .unwrap()
            .parse::<i32>()
            .unwrap();
        assert!((1..=65535).contains(&port));
        let fixture = PathBuf::from(std::env::var_os("NUVIO_USENET_FIXTURE_MEDIA").unwrap());
        let binary = PathBuf::from(std::env::var_os("NUVIO_USENET_FIXTURE_BINARY").unwrap());
        let fixture_policy = nuvio_storage::secrets::SecretProtection::required(Some(Arc::new(
            nuvio_storage::secrets::AesGcmCipher::new(&[0x72; 32]),
        )));
        let db = Arc::new(Database::open_in_memory_with_protection(fixture_policy).unwrap());
        let config = UsenetSourceConfiguration {
            enabled: true,
            first_use_accepted: true,
            providers: vec![UsenetProvider {
                host: "127.0.0.1".into(),
                port,
                tls: false,
                connections: 1,
                name: "Generated NNTP".into(),
                ..Default::default()
            }],
            indexers: vec![UsenetIndexer {
                api_url: base,
                api_key: "generated-fixture-only".into(),
                name: "Generated Newznab".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        db.set_setting(
            "nuvio_usenet_sources.profile_3",
            &serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        let settings = UsenetConfiguration {
            allow_private_network: true,
            fast_mkv_startup: false,
            ..Default::default()
        };
        db.set_setting(
            "nuvio_usenet_performance.configuration",
            &serde_json::to_string(&settings).unwrap(),
        )
        .unwrap();
        let mut data = Data::new(db, 3, 3).unwrap();
        data.engines.usenet = Access {
            engine: Some(binary),
            ready: Arc::new(AtomicBool::new(true)),
            ..Default::default()
        };
        let title = MetaDetails {
            id: "tt0000042".into(),
            kind: "movie".into(),
            name: "Fixture Movie".into(),
            release_info: Some("2026".into()),
            ..Default::default()
        };
        let target = data.usenet_stream_target(&title, &title.id).unwrap();
        let rows = data
            .search_usenet(&title, &target, &mut |_| ())
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "expected one parsed Newznab release");
        let row = &rows[0];
        assert!(!format!("{row:?}").contains("generated-fixture-only"));
        assert!(row.nzb_url.is_none() && row.nzb_servers.is_empty());
        let prepared = data
            .prepare_playback(row, &title.id, &title.id, None, None)
            .await
            .unwrap();
        assert!(prepared.torrent.is_none() && prepared.usenet.is_some() && prepared.headers.is_empty());
        let local = url::Url::parse(&prepared.url).unwrap();
        assert_eq!(local.host_str(), Some("127.0.0.1"));
        let address = ("127.0.0.1", local.port().unwrap());
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(8)))
            .unwrap();
        write!(
            stream,
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nRange: bytes=0-63\r\nConnection: close\r\n\r\n",
            local.path(),
            local.port().unwrap()
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let head = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        assert!(
            answer.starts_with(b"HTTP/1.1 206"),
            "local returned status other than Partial Content"
        );
        let expected = std::fs::read(fixture).unwrap();
        assert_eq!(&answer[head + 4..], &expected[..64]);
        #[cfg(target_os = "linux")]
        nuvio_player::mpv_ffi::init_linux_locale();
        let connection = crate::player::open_config(nuvio_core::PlayerInitConfig {
            source_url: prepared.url.clone(),
            decoder_priority: nuvio_core::DecoderPriority::Software,
            ..Default::default()
        })
        .expect("Open the owned Usenet route in the real native decoder");
        let (decoder, mut output) = connection;
        let checkpoint = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            output.wait_for(|o| o.frame.is_some() && o.playback.position_ms > 0),
        )
        .await
        .expect("Usenet generated frame must actually decode")
        .expect("decoder state still active");
        assert!(checkpoint.error.is_none());
        drop(checkpoint);
        prepared.usenet.as_ref().unwrap().first_frame();
        let stats_config = data.usenet_profile_config().unwrap();
        let sample = data.engines.usenet.measurements(&stats_config);
        let counts = sample.indexers[0].1.counts.unwrap();
        assert!(counts.requests > 0 && counts.searches > 0);
        assert!(counts.grabs > 0 && counts.played > 0);
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            while data.engines.usenet.last_startup_report().is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
        })
        .await
        .expect("first-frame callback recorded measurements");
        drop(decoder);
        drop(prepared);
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while TcpStream::connect(address).is_ok() {
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
        })
        .await
        .unwrap();
        let finished = data.engines.usenet.measurements(&stats_config);
        let provider = finished.providers[0].1.counts.unwrap();
        assert_eq!(provider.sessions, 1);
        assert!(provider.articles > 0 && provider.bytes > 0);
    }
}

use nuvio_engines::usenet::{
    model::UsenetSort,
    ranking::profile::{StreamRankingPreset, StreamRankingProfile, StreamRankingSettings},
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sorting {
    pub(crate) sort: UsenetSort,
    pub(crate) ranking: StreamRankingSettings,
}

impl From<UsenetSourceConfiguration> for Sorting {
    fn from(sources: UsenetSourceConfiguration) -> Self {
        Self {
            sort: sources.sort,
            ranking: sources.ranking,
        }
    }
}

impl Data {
    pub(crate) fn usenet_sorting(&self) -> Result<Sorting> {
        if !self.db.provider_credentials_available() {
            return Err("Unlock the operating system credential store to edit Usenet sorting.".into());
        }
        self.usenet_profile_config().map(Into::into)
    }

    pub(crate) fn save_usenet_sorting(
        &self,
        expected: &Sorting,
        custom: StreamRankingProfile,
    ) -> Result<Sorting> {
        use nuvio_storage::StorageError;
        use serde_json::{Value, json};
        let mut permitted =
            nuvio_engines::usenet::ranking::editing::starting_draft(&expected.ranking, expected.sort);
        permitted.sort = custom.sort.clone();
        if permitted != custom {
            return Err("Only sorting priorities can be edited here.".into());
        }
        custom.validate().map_err(err)?;
        let mut next = expected.clone();
        next.ranking.preset = StreamRankingPreset::Custom;
        next.ranking.custom = Some(custom.clone());
        self.db
            .edit_usenet_sources(self.profile, |current| {
                let map_err = |e: serde_json::Error| StorageError::Serde(e.to_string());
                let mut raw = current
                    .map(serde_json::from_str::<Value>)
                    .transpose()
                    .map_err(map_err)?
                    .unwrap_or_else(|| json!({}));
                if !raw.is_object() {
                    return Err(StorageError::Serde(
                        "Usenet sources are not a settings object.".into(),
                    ));
                }
                let actual: Sorting = serde_json::from_value::<UsenetSourceConfiguration>(raw.clone())
                    .map_err(map_err)?
                    .into();
                if &actual != expected {
                    return Err(StorageError::Io(
                        "Sorting changed since this editor opened. Reopen it before saving.".into(),
                    ));
                }
                let rank = raw
                    .as_object_mut()
                    .expect("checked object")
                    .entry("ranking")
                    .or_insert_with(|| json!({}));
                let rank = rank
                    .as_object_mut()
                    .ok_or_else(|| StorageError::Serde("Invalid sorting settings.".into()))?;
                rank.insert("preset".into(), json!("CUSTOM"));
                // Existing editor only changes priorities: retain rules, tiers, and unknown custom fields.
                if let Some(current_custom) = rank.get_mut("custom").and_then(Value::as_object_mut) {
                    current_custom.insert(
                        "sort".into(),
                        serde_json::to_value(&custom.sort).map_err(map_err)?,
                    );
                } else {
                    rank.insert("custom".into(), serde_json::to_value(&custom).map_err(map_err)?);
                }
                Ok(raw.to_string())
            })
            .map_err(err)?;
        self.engines.usenet.forget();
        Ok(next)
    }
}

pub(crate) fn sorting_preview(
    profile: &StreamRankingProfile,
) -> Result<nuvio_engines::usenet::ranking::editing::RankingPreview> {
    use nuvio_engines::usenet::ranking::editing::{RankingSample, preview};
    let samples = [
        RankingSample {
            title: "Sample.Movie.2026.2160p.WEB-DL".into(),
            size_gb: Some(12.),
            age_days: Some(20.),
            indexer: "Sample A".into(),
        },
        RankingSample {
            title: "Sample.Movie.2026.1080p.WEB-DL".into(),
            size_gb: Some(2.),
            age_days: Some(2.),
            indexer: "Sample B".into(),
        },
    ];
    preview(profile, &samples, "movie", &Default::default(), now())
}

#[cfg(test)]
mod sorting_tests {
    use super::*;
    use nuvio_engines::usenet::ranking::{editing::starting_draft, profile::StreamRankingKey};

    #[test]
    fn usenet_sorting_changes_real_rank_order_and_preserves_scoped_source_document() {
        use nuvio_storage::secrets::{AesGcmCipher, SecretProtection};
        let locked = Database::open_in_memory_with_protection(SecretProtection::required(None)).unwrap();
        let locked = crate::services::library::test_profile_data(Arc::new(locked), 2).unwrap();
        assert!(locked.usenet_sorting().unwrap_err().contains("credential store"));

        let db = Database::open_in_memory_with_protection(SecretProtection::required(Some(Arc::new(
            AesGcmCipher::new(&[0x43; 32]),
        ))))
        .unwrap();
        let data = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 2).unwrap();
        let sibling = crate::services::library::test_profile_data(Arc::new(db.session_handle()), 3).unwrap();
        db.set_setting(
            "nuvio_usenet_sources.profile_2",
            r#"{"future":{"preserve":true},"ranking":{"future":17}}"#,
        )
        .unwrap();
        let original = data.usenet_sorting().unwrap();
        let mut draft = starting_draft(&original.ranking, original.sort);
        assert!(
            sorting_preview(&draft).unwrap().results[0]
                .title
                .contains("2160p")
        );
        let size = draft
            .sort
            .iter()
            .position(|row| row.key == StreamRankingKey::Size)
            .unwrap();
        draft.sort.swap(0, size);
        draft.sort[0].descending = false;
        let saved = data.save_usenet_sorting(&original, draft.clone()).unwrap();
        assert_eq!(saved.ranking.custom.as_ref(), Some(&draft));
        assert!(
            sorting_preview(&data.usenet_sorting().unwrap().ranking.profile().unwrap())
                .unwrap()
                .results[0]
                .title
                .contains("1080p")
        );
        assert_eq!(
            sibling.usenet_sorting().unwrap().ranking,
            StreamRankingSettings::default()
        );
        let raw = db.get_setting("nuvio_usenet_sources.profile_2").unwrap().unwrap();
        assert!(raw.contains(r#""preserve":true"#) && raw.contains(r#""future":17"#));
        assert!(data.save_usenet_sorting(&original, draft.clone()).is_err());
        db.replace_session("{}", true).unwrap();
        assert!(data.save_usenet_sorting(&saved, draft).is_err());
    }
}
