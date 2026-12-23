//! Debrid accounts behind stream results: which torrents the account already holds, and the link
//! a chosen result plays from. Keys and links stay in this module and the player, never in the UI.
use super::{Data, Result};
use nuvio_core::streams::StreamItem;
use nuvio_engines::debrid::{
    direct_resolver::{DirectDebridPlayableResult, DirectDebridPlaybackResolver},
    provider_apis::DebridProviderApis,
    settings::{DebridSettings, DebridSettingsRepository, DebridSettingsStore},
};
use nuvio_net::{HttpClient, NetConfig, NetError};
use std::{
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

/// The upstream desktop client's connect and read timeout.
const TIMEOUT: Duration = Duration::from_secs(60);

/// `DirectDebridPlaybackResolver` with the links it resolved for this profile, and the settings
/// the last search or playback read, so drawing a result never reads the database.
#[derive(Clone)]
pub(crate) struct Debrid {
    resolver: Arc<DirectDebridPlaybackResolver>,
    current: Arc<RwLock<Arc<DebridSettings>>>,
}

impl Debrid {
    pub(super) fn new() -> std::result::Result<Self, NetError> {
        let http = HttpClient::with_read_timeout(NetConfig::default(), TIMEOUT, TIMEOUT)?;
        Ok(Self::with_apis(DebridProviderApis::new(http, Default::default())))
    }

    pub(super) fn with_apis(apis: DebridProviderApis) -> Self {
        Self {
            resolver: Arc::new(DirectDebridPlaybackResolver::new(Arc::new(apis))),
            current: Default::default(),
        }
    }

    pub(super) fn apis(&self) -> &DebridProviderApis {
        self.resolver.apis()
    }

    fn current(&self) -> Arc<DebridSettings> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The profile's saved debrid settings, read only: a stream search never rewrites them.
struct SavedSettings<'a>(&'a Data);

impl DebridSettingsStore for SavedSettings<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0.preference(key).ok().flatten()
    }
    fn set(&self, _: &str, _: &str) {}
    fn remove(&self, _: &str) {}
}

impl Data {
    /// `DebridSettingsRepository.snapshot()` for this profile.
    pub(super) fn debrid_settings(&self) -> Arc<DebridSettings> {
        let settings = Arc::new(DebridSettingsRepository::load(&SavedSettings(self)).into_settings());
        *self
            .debrid
            .current
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings.clone();
        settings
    }

    /// Whether some engine or account of this profile can open the result.
    pub(crate) fn can_play(&self, row: &StreamItem) -> bool {
        self.engines.can_play(row)
            || super::downloads::is_local(row)
            || (row.behavior_hints.clear_keys.is_none()
                && DirectDebridPlaybackResolver::should_resolve_to_playable_stream(
                    &self.debrid.current(),
                    row,
                ))
    }

    /// `resolveToPlayableStream`: the result with the account's own link, or the result itself
    /// when no debrid account applies to it.
    pub(crate) async fn resolve_debrid(
        &self,
        row: &StreamItem,
        season: Option<i32>,
        episode: Option<i32>,
    ) -> Result<StreamItem> {
        let settings = self.debrid_settings();
        let result = self
            .debrid
            .resolver
            .resolve_to_playable_stream(&settings, row, season, episode, false)
            .await;
        match result {
            DirectDebridPlayableResult::Success { stream } => Ok(*stream),
            other => Err(other
                .toast_message()
                .unwrap_or("The debrid service could not open this result.")
                .into()),
        }
    }
}
