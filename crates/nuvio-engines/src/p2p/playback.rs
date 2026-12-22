//! Framework-neutral playback lease for clients without a persistent P2P shell. The legacy
//! shell keeps its existing cache/reuse policy and shares settings and route validation.
use super::{
    DEFAULT_P2P_TRACKERS, EngineApi, EngineSetup, P2pEngineHandle, P2pSettings, P2pStreamRequest,
    build_p2p_magnet_uri, is_loopback_playback_route,
};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::{Semaphore, oneshot};

const PLAYBACK_PREPARATION_LIMIT: Duration = Duration::from_secs(60);
const MEMORY_ONLY_CAPACITY: u64 = 256 * 1024 * 1024;
// Native clients use one movie route at a time; don't let two engine instances race the
// same account cache after a source switch. The permit is held until worker teardown.
static MOVIE_ROUTE: Semaphore = Semaphore::const_new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Disabled,
    InvalidRequest,
    EngineUnavailable,
    PreparationFailed,
    TimedOut,
}

impl std::fmt::Display for Error {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Disabled => "Torrent playback is disabled for this profile.",
            Self::InvalidRequest => "This torrent does not have a supported source.",
            Self::EngineUnavailable => "The installed torrent engine is not available.",
            Self::PreparationFailed => "The torrent source could not be prepared.",
            Self::TimedOut => "The torrent source did not become ready in one minute.",
        })
    }
}
impl std::error::Error for Error {}

struct Stop {
    cancelled: Arc<AtomicBool>,
    _close: oneshot::Sender<()>,
}
impl Drop for Stop {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release)
    }
}

/// Owns the loopback route. Closing/dropping the lease stops the engine worker even off-runtime.
pub struct PlaybackLease {
    url: String,
    _stop: Stop,
}
impl PlaybackLease {
    pub fn url(&self) -> &str {
        &self.url
    }
}

pub struct Paths {
    /// Client-selected installed engine library, never an addon field or stream URL.
    pub library: PathBuf,
    /// App-owned state/cache roots for this account and profile.
    pub state: PathBuf,
    pub cache: PathBuf,
}

async fn start_worker<E: Send + 'static>(
    prepare: impl FnOnce(&AtomicBool) -> Result<(String, E), Error> + Send + 'static,
    timeout: Duration,
) -> Result<PlaybackLease, Error> {
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_flag = cancelled.clone();
    let (closing, closed) = oneshot::channel();
    // Created before awaiting readiness: aborting the caller cancels even a blocking prepare.
    let stop = Stop {
        cancelled,
        _close: closing,
    };
    let (ready, route) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        match prepare(&worker_flag) {
            Ok((url, engine)) if !worker_flag.load(Ordering::Acquire) && is_loopback_playback_route(&url) => {
                if ready.send(Ok(url)).is_ok() {
                    let _ = closed.blocking_recv();
                }
                // Drop on a worker, never the UI thread; the engine's Drop releases the route
                // and joins its event thread.
                drop(engine);
            }
            Ok(_) => {
                let _ = ready.send(Err(Error::PreparationFailed));
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        }
    });
    let url = tokio::time::timeout(timeout, route)
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(|_| Error::PreparationFailed)??;
    Ok(PlaybackLease { url, _stop: stop })
}

fn private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    if !std::fs::symlink_metadata(path)?.is_dir() {
        return Err(std::io::Error::other(
            "Torrent cache path is not a private directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub async fn start(
    paths: Paths,
    settings: P2pSettings,
    request: P2pStreamRequest,
) -> Result<PlaybackLease, Error> {
    if !settings.p2p_enabled {
        return Err(Error::Disabled);
    }
    if !paths.library.is_absolute() || !paths.library.is_file() {
        return Err(Error::EngineUnavailable);
    }
    let mut trackers: Vec<String> = DEFAULT_P2P_TRACKERS.iter().map(|s| s.to_string()).collect();
    trackers.extend(request.trackers.into_iter().take(32).filter(|s| {
        s.len() <= 1024
            && url::Url::parse(s).is_ok_and(|u| {
                matches!(u.scheme(), "http" | "https" | "udp")
                    && u.has_host()
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.fragment().is_none()
            })
    }));
    let magnet = build_p2p_magnet_uri(&request.info_hash, &trackers).map_err(|_| Error::InvalidRequest)?;
    let begun = std::time::Instant::now();
    let permit = tokio::time::timeout(PLAYBACK_PREPARATION_LIMIT, MOVIE_ROUTE.acquire())
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(|_| Error::EngineUnavailable)?;
    start_worker(
        move |cancelled| {
            let cancelled = || cancelled.load(Ordering::Acquire);
            if cancelled() {
                return Err(Error::PreparationFailed);
            }
            private_dir(&paths.state).map_err(|_| Error::EngineUnavailable)?;
            private_dir(&paths.cache).map_err(|_| Error::EngineUnavailable)?;
            let api = EngineApi::load(&paths.library).map_err(|_| Error::EngineUnavailable)?;
            let engine = P2pEngineHandle::create(
                api,
                EngineSetup {
                    state_directory: &paths.state,
                    cache_directory: &paths.cache,
                    settings: &settings,
                    memory_storage_capacity_bytes: MEMORY_ONLY_CAPACITY,
                },
            )
            .map_err(|_| Error::EngineUnavailable)?;
            let torrent = engine
                .add_magnet(&magnet, &cancelled)
                .map_err(|_| Error::PreparationFailed)?;
            let stream = engine
                .prepare_stream(
                    &torrent,
                    request.file_idx,
                    request.filename.as_deref(),
                    &cancelled,
                )
                .map_err(|_| Error::PreparationFailed)?;
            Ok((stream.local_url, (engine, permit)))
        },
        PLAYBACK_PREPARATION_LIMIT.saturating_sub(begun.elapsed()),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn playback_lease_accepts_only_an_engine_route_and_releases_worker_on_drop() {
        struct DropNotice(Option<oneshot::Sender<()>>);
        impl Drop for DropNotice {
            fn drop(&mut self) {
                let _ = self.0.take().unwrap().send(());
            }
        }
        let (notice, finished) = oneshot::channel();
        let lease = start_worker(
            move |_| {
                Ok((
                    format!("http://127.0.0.1:4567/stream/{}", "a".repeat(64)),
                    DropNotice(Some(notice)),
                ))
            },
            Duration::from_secs(1),
        )
        .await
        .unwrap();
        assert!(is_loopback_playback_route(lease.url()));
        drop(lease);
        tokio::time::timeout(Duration::from_secs(1), finished)
            .await
            .unwrap()
            .unwrap();
        for url in [
            "https://127.0.0.1:4567/stream/",
            "http://localhost:4567/stream/",
            "file:///local/private.mp4",
            "http://127.0.0.1:1/other",
        ] {
            let invalid = format!("{url}{}", "a".repeat(64));
            let result = start_worker(move |_| Ok((invalid, ())), Duration::from_secs(1)).await;
            assert!(matches!(result, Err(Error::PreparationFailed)));
        }
    }

    #[tokio::test]
    async fn readiness_timeout_notifies_the_blocking_worker_to_cancel() {
        let (seen, cancelled) = oneshot::channel();
        let error = start_worker(
            move |flag| {
                while !flag.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let _ = seen.send(());
                Err::<(String, ()), _>(Error::PreparationFailed)
            },
            Duration::from_millis(10),
        )
        .await;
        assert!(matches!(error, Err(Error::TimedOut)));
        tokio::time::timeout(Duration::from_secs(1), cancelled)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn p2p_profile_keys_keep_opt_in_and_the_historical_aliases() {
        let settings = P2pSettings::from_storage(|k| match k {
            "p2p_enabled" => Some("true".into()),
            "enable_upload" => Some("false".into()),
            "p2p_enable_upload" => Some("true".into()),
            "p2p_torrent_profile" => Some("FAST".into()),
            "p2p_cache_size" => Some("MEMORY_ONLY".into()),
            _ => None,
        });
        assert!(settings.p2p_enabled);
        assert!(!settings.enable_upload);
        assert_eq!(settings.torrent_profile, super::super::P2pTorrentProfile::Fast);
        assert_eq!(settings.cache_size, super::super::P2pCacheSize::MemoryOnly);
        assert!(!P2pSettings::from_storage(|_| None).p2p_enabled);
    }
}
